//! XXL-JOB 插件 Sidecar 基础工程：stdio 协议循环、健康检查與私有存储。
//!
//! 传输层复用 `miyo_sidecar` 的握手 / 心跳 / 帧编解码；本 crate 负责插件
//! 应用层操作分发。标准输出仅写协议帧，日志统一写 stderr。

pub mod api;
pub mod auth;
pub mod commands;
mod config;
pub mod error;
pub mod instances;
pub mod manager;
pub mod protocol;

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde_json::{json, Value};
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::sync::{mpsc, Semaphore};
use tokio::task::JoinSet;

use miyo_sidecar::protocol::{host_frame, read_frame, write_frame, FrameError, SidecarFrame};
use miyo_sidecar::SIDECAR_PROTOCOL_VERSION;

use crate::commands::CommandContext;
use crate::config::ConfigStore;
use crate::error::{ErrorCode, OperationError, OperationResponse};
use crate::manager::InstanceManager;
use crate::protocol::Operation;

pub const SIDECAR_VERSION: &str = env!("CARGO_PKG_VERSION");
/// 仅测试模式可用的崩溃钩子开关（正式安装默认关闭）。
pub const TEST_MODE_ENV: &str = "MIYO_XXL_JOB_SIDECAR_TEST_MODE";
/// 单实例请求并发上限；超出时立即返回明确的并发错误，避免无界派生任务。
pub const MAX_CONCURRENT_REQUESTS: usize = 32;

#[derive(Debug, thiserror::Error)]
pub enum ServeError {
    #[error("等待 sidecar 握手超时")]
    HandshakeTimeout,
    #[error("sidecar 握手无效：{0}")]
    BadHandshake(String),
    #[error(transparent)]
    Frame(#[from] FrameError),
}

/// 运行选项：生产环境由宿主注入插件数据目录；测试可显式注入临时目录。
#[derive(Debug, Clone)]
pub struct ServerOptions {
    pub plugin_data_dir: PathBuf,
    /// 仅测试时显式指定主密钥目录；生产为 None（沿用 MIYO_DATA_DIR / 默认主密钥）。
    pub data_dir: Option<PathBuf>,
    pub test_mode: bool,
}

impl ServerOptions {
    pub fn from_env() -> Self {
        let plugin_data_dir = std::env::var_os("MIYO_PLUGIN_DATA_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| {
                std::env::temp_dir()
                    .join("miyo-xxl-job-sidecar")
                    .join("data")
            });
        let test_mode = std::env::var(TEST_MODE_ENV).as_deref() == Ok("1");
        Self {
            plugin_data_dir,
            data_dir: None,
            test_mode,
        }
    }
}

/// 运行 stdio 协议服务：先握手，再进入并发请求循环；stdin 关闭时退出。
pub async fn serve<R, W>(reader: R, writer: W, options: ServerOptions) -> Result<(), ServeError>
where
    R: AsyncRead + Unpin + Send + 'static,
    W: AsyncWrite + Unpin + Send + 'static,
{
    serve_with_options(reader, writer, options).await
}

/// 带显式运行选项的 stdio 服务入口（测试 / 独立进程用）。
pub async fn serve_with_options<R, W>(
    mut reader: R,
    mut writer: W,
    options: ServerOptions,
) -> Result<(), ServeError>
where
    R: AsyncRead + Unpin + Send + 'static,
    W: AsyncWrite + Unpin + Send + 'static,
{
    let hello = tokio::time::timeout(Duration::from_secs(15), read_frame(&mut reader))
        .await
        .map_err(|_| ServeError::HandshakeTimeout)??;
    if hello.kind != "hello" {
        return Err(ServeError::BadHandshake(format!(
            "首帧类型应为 hello，实际为 {}",
            hello.kind
        )));
    }
    let params = hello.params.unwrap_or(Value::Null);
    let token = params
        .get("token")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    let requested_protocol = params.get("protocol").and_then(Value::as_u64).unwrap_or(0) as u32;
    let accepted = requested_protocol == SIDECAR_PROTOCOL_VERSION;
    let ack = SidecarFrame {
        params: Some(json!({
            "token": token,
            "protocol": if accepted { SIDECAR_PROTOCOL_VERSION } else { 0 },
            "sidecar_version": SIDECAR_VERSION,
        })),
        ..host_frame("hello_ack")
    };
    write_frame(&mut writer, &ack).await?;
    if !accepted {
        return Err(ServeError::BadHandshake(format!(
            "协议版本不匹配：请求 {requested_protocol}，支持 {SIDECAR_PROTOCOL_VERSION}"
        )));
    }

    tracing::info!(version = SIDECAR_VERSION, "XXL-JOB sidecar 已完成握手");

    let (tx, mut rx) = mpsc::channel::<SidecarFrame>(256);
    let (closed_tx, mut closed_rx) = mpsc::channel::<()>(1);
    let mut writer_task = tokio::spawn(async move {
        while let Some(frame) = rx.recv().await {
            if write_frame(&mut writer, &frame).await.is_err() {
                break;
            }
        }
        let _ = closed_tx.send(()).await;
    });

    let context = Arc::new(CommandContext {
        store: ConfigStore::open(&options.plugin_data_dir),
        manager: InstanceManager::new(&options.plugin_data_dir, options.data_dir.as_deref()),
        started: Instant::now(),
        test_mode: options.test_mode,
    });
    let request_limit = Arc::new(Semaphore::new(MAX_CONCURRENT_REQUESTS));
    let mut requests: JoinSet<()> = JoinSet::new();

    // 读帧必须在独立任务中进行：主循环还会监听任务完成与关闭信号，
    // 若把 read_frame 直接放进 select!，一次请求完成就会取消正在读取的
    // read_exact，导致半帧残留在 stdin，下一帧从 JSON 中间开始解析成
    // 超大长度并断链。
    let (inbound_tx, mut inbound_rx) = mpsc::channel::<Result<SidecarFrame, FrameError>>(64);
    let reader_task = tokio::spawn(async move {
        loop {
            match read_frame(&mut reader).await {
                Ok(frame) => {
                    if inbound_tx.send(Ok(frame)).await.is_err() {
                        break;
                    }
                }
                Err(err) => {
                    let _ = inbound_tx.send(Err(err)).await;
                    break;
                }
            }
        }
    });

    loop {
        let frame = tokio::select! {
            inbound = inbound_rx.recv() => {
                match inbound {
                    Some(Ok(frame)) => frame,
                    Some(Err(FrameError::Eof)) => break,
                    Some(Err(err)) => {
                        tracing::warn!(error = %err, "读取宿主帧失败");
                        break;
                    }
                    None => break,
                }
            }
            Some(_) = requests.join_next(), if !requests.is_empty() => continue,
            _ = closed_rx.recv() => break,
        };
        match frame.kind.as_str() {
            "ping" => {
                let pong = SidecarFrame {
                    id: frame.id,
                    ..host_frame("pong")
                };
                let _ = tx.send(pong).await;
            }
            "req" => {
                let Some(id) = frame.id.clone() else {
                    tracing::warn!("忽略缺少 id 的 req 帧");
                    continue;
                };
                let Ok(permit) = Arc::clone(&request_limit).try_acquire_owned() else {
                    let response = OperationResponse::failure(OperationError::new(
                        ErrorCode::Internal,
                        "Sidecar 并发请求过多，请稍后重试",
                    ));
                    let _ = tx
                        .send(SidecarFrame {
                            id: Some(id),
                            ok: Some(true),
                            result: Some(serde_json::to_value(response).unwrap_or(Value::Null)),
                            ..host_frame("res")
                        })
                        .await;
                    continue;
                };
                let context = Arc::clone(&context);
                let tx = tx.clone();
                requests.spawn(async move {
                    let _permit = permit;
                    let response = handle_request(&context, frame).await;
                    let _ = tx.send(response).await;
                });
            }
            other => {
                tracing::debug!(kind = other, "忽略未知帧类型");
            }
        }
    }

    // 退出时必须取消仍在途的 Admin 请求，避免关闭插件后任务继续占用资源。
    reader_task.abort();
    requests.abort_all();
    while requests.join_next().await.is_some() {}
    drop(tx);
    if tokio::time::timeout(Duration::from_secs(1), &mut writer_task)
        .await
        .is_err()
    {
        writer_task.abort();
    }
    Ok(())
}

async fn handle_request(context: &Arc<CommandContext>, frame: SidecarFrame) -> SidecarFrame {
    let id = frame.id.unwrap_or_default();
    let method = frame.method.unwrap_or_default();
    let params = frame.params.unwrap_or(Value::Null);

    let response = match Operation::parse(&method) {
        None => OperationResponse::failure(OperationError::new(
            ErrorCode::MethodNotFound,
            format!("未知方法：{method}"),
        )),
        Some(op) => {
            if op.test_only() && !context.test_mode {
                OperationResponse::failure(OperationError::new(
                    ErrorCode::NotImplemented,
                    format!("方法 {method} 仅测试模式可用"),
                ))
            } else if op == Operation::DebugCrash {
                // 仅测试模式：用于验证宿主 Supervisor 的崩溃重启。
                std::process::exit(1);
            } else {
                let result = run_operation(
                    op.timeout(),
                    op.method(),
                    commands::dispatch(context, op.method(), params),
                )
                .await;
                match result {
                    Ok(data) => OperationResponse::success(data),
                    Err(error) => OperationResponse::failure(error),
                }
            }
        }
    };
    SidecarFrame {
        id: Some(id),
        ok: Some(true),
        result: Some(serde_json::to_value(response).unwrap_or(Value::Null)),
        ..host_frame("res")
    }
}

async fn run_operation<F>(timeout: Duration, method: &str, fut: F) -> Result<Value, OperationError>
where
    F: std::future::Future<Output = Result<Value, OperationError>>,
{
    match tokio::time::timeout(timeout, fut).await {
        Ok(result) => result,
        Err(_) => Err(OperationError::timeout(method)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::collections::VecDeque;
    use tokio::io::duplex;

    struct TestClient {
        to_server: tokio::io::WriteHalf<tokio::io::DuplexStream>,
        from_server: tokio::io::ReadHalf<tokio::io::DuplexStream>,
        buffered: VecDeque<SidecarFrame>,
    }

    impl TestClient {
        async fn send(&mut self, frame: &SidecarFrame) {
            write_frame(&mut self.to_server, frame).await.unwrap();
        }

        async fn read(&mut self) -> SidecarFrame {
            tokio::time::timeout(Duration::from_secs(3), read_frame(&mut self.from_server))
                .await
                .expect("read_frame timeout")
                .unwrap()
        }

        async fn req(&mut self, id: &str, method: &str, params: Value) -> Value {
            self.send(&SidecarFrame {
                id: Some(id.to_string()),
                method: Some(method.to_string()),
                params: Some(params),
                ..host_frame("req")
            })
            .await;
            loop {
                let frame = self.read().await;
                if frame.kind == "res" && frame.id.as_deref() == Some(id) {
                    assert!(frame.ok.unwrap_or(false));
                    return frame.result.unwrap_or(Value::Null);
                }
                if frame.kind == "evt" {
                    self.buffered.push_back(frame);
                }
            }
        }
    }

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "miyo-xxl-job-ipc-{name}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[tokio::test]
    async fn protocol_health_and_storage_roundtrip() {
        let dir = temp_dir("health");
        let (client_stream, server_stream) = duplex(64 * 1024);
        let (mut client_read, mut client_write) = tokio::io::split(client_stream);
        let (server_read, server_write) = tokio::io::split(server_stream);
        let data_dir = temp_dir("health-data");
        let options = ServerOptions {
            plugin_data_dir: dir,
            data_dir: Some(data_dir),
            test_mode: false,
        };
        let task = tokio::spawn(async move {
            let _ = serve_with_options(server_read, server_write, options).await;
        });

        // 握手
        write_frame(
            &mut client_write,
            &SidecarFrame {
                params: Some(
                    json!({"token": "tok", "protocol": 1, "plugin_id": "com.miyo.xxl-job"}),
                ),
                ..host_frame("hello")
            },
        )
        .await
        .unwrap();
        let ack = read_frame(&mut client_read).await.unwrap();
        assert_eq!(ack.kind, "hello_ack");
        assert_eq!(ack.params.unwrap()["token"], "tok");

        let mut client = TestClient {
            to_server: client_write,
            from_server: client_read,
            buffered: VecDeque::new(),
        };

        let health = client.req("1", "health", json!({})).await;
        assert_eq!(health["success"], true);
        assert_eq!(health["data"]["status"], "ok");
        assert_eq!(health["data"]["api_version"], 1);
        assert_eq!(health["data"]["storage_ok"], true);

        let admin_list = client.req("admin-list", "admin.list", json!({})).await;
        assert_eq!(admin_list["success"], true);
        assert_eq!(admin_list["data"]["instances"], json!([]));

        let set = client
            .req(
                "2",
                "storage.set",
                json!({"key": "xxl.ui.prefs", "value": {"pageSize": 50}}),
            )
            .await;
        assert_eq!(set["success"], true);
        let get = client
            .req("3", "storage.get", json!({"key": "xxl.ui.prefs"}))
            .await;
        assert_eq!(get["data"]["value"]["pageSize"], 50);
        let keys = client.req("4", "storage.keys", json!({})).await;
        assert_eq!(keys["data"]["keys"], json!(["xxl.ui.prefs"]));

        let unknown = client.req("5", "does.not.exist", json!({})).await;
        assert_eq!(unknown["success"], false);
        assert_eq!(unknown["error"]["code"], "METHOD_NOT_FOUND");

        drop(client);
        let _ = tokio::time::timeout(Duration::from_secs(1), task).await;
    }

    #[tokio::test]
    async fn concurrent_requests_all_receive_responses() {
        let dir = temp_dir("concurrent");
        let (client_stream, server_stream) = duplex(256 * 1024);
        let (mut client_read, mut client_write) = tokio::io::split(client_stream);
        let (server_read, server_write) = tokio::io::split(server_stream);
        let data_dir = temp_dir("concurrent-data");
        let task = tokio::spawn(async move {
            let _ = serve_with_options(
                server_read,
                server_write,
                ServerOptions {
                    plugin_data_dir: dir,
                    data_dir: Some(data_dir),
                    test_mode: false,
                },
            )
            .await;
        });
        write_frame(
            &mut client_write,
            &SidecarFrame {
                params: Some(
                    json!({"token": "tok", "protocol": 1, "plugin_id": "com.miyo.xxl-job"}),
                ),
                ..host_frame("hello")
            },
        )
        .await
        .unwrap();
        let _ = read_frame(&mut client_read).await.unwrap();
        const REQUESTS: usize = 40;
        for i in 0..REQUESTS {
            write_frame(
                &mut client_write,
                &SidecarFrame {
                    id: Some(format!("c-{i}")),
                    method: Some("health".to_string()),
                    params: Some(json!({})),
                    ..host_frame("req")
                },
            )
            .await
            .unwrap();
        }
        let mut received = std::collections::HashSet::new();
        while received.len() < REQUESTS {
            let frame = tokio::time::timeout(Duration::from_secs(3), read_frame(&mut client_read))
                .await
                .expect("concurrent responses timeout")
                .unwrap();
            if frame.kind == "res" {
                let id = frame.id.unwrap_or_default();
                assert!(id.starts_with("c-"), "unexpected response id: {id}");
                received.insert(id);
            }
        }
        drop(client_write);
        let _ = tokio::time::timeout(Duration::from_secs(1), task).await;
    }

    #[tokio::test]
    async fn stdin_close_aborts_in_flight_admin_request() {
        use std::time::Duration;
        let slow = tiny_http::Server::http("127.0.0.1:0").unwrap();
        let slow_addr = slow.server_addr().to_ip().unwrap();
        std::thread::spawn(move || {
            for request in slow.incoming_requests() {
                std::thread::sleep(Duration::from_secs(5));
                let _ = request.respond(tiny_http::Response::from_string("{}"));
            }
        });

        let dir = temp_dir("abort");
        let (client_stream, server_stream) = duplex(64 * 1024);
        let (mut client_read, mut client_write) = tokio::io::split(client_stream);
        let (server_read, server_write) = tokio::io::split(server_stream);
        let data_dir = temp_dir("abort-data");
        let task = tokio::spawn(async move {
            serve_with_options(
                server_read,
                server_write,
                ServerOptions {
                    plugin_data_dir: dir,
                    data_dir: Some(data_dir),
                    test_mode: false,
                },
            )
            .await
        });
        write_frame(
            &mut client_write,
            &SidecarFrame {
                params: Some(
                    json!({"token": "tok", "protocol": 1, "plugin_id": "com.miyo.xxl-job"}),
                ),
                ..host_frame("hello")
            },
        )
        .await
        .unwrap();
        let _ = read_frame(&mut client_read).await.unwrap();

        write_frame(
            &mut client_write,
            &SidecarFrame {
                id: Some("slow-login".to_string()),
                method: Some("admin.test".to_string()),
                params: Some(json!({
                    "base_url": format!("http://127.0.0.1:{}/xxl-job-admin", slow_addr.port()),
                    "username": "admin",
                    "password": "secret",
                    "timeout_ms": 5000
                })),
                ..host_frame("req")
            },
        )
        .await
        .unwrap();
        tokio::time::sleep(Duration::from_millis(120)).await;
        let started = Instant::now();
        // 模拟宿主关闭 stdin：在途 Admin 登录请求应被取消而不是等待超时。
        drop(client_write);
        drop(client_read);
        let result = tokio::time::timeout(Duration::from_secs(2), task)
            .await
            .expect("sidecar 未在关闭后及时退出")
            .expect("sidecar task panicked");
        assert!(result.is_ok(), "sidecar exit error: {result:?}");
        assert!(
            started.elapsed() < Duration::from_secs(2),
            "sidecar 退出等待了在途请求"
        );
    }
}
