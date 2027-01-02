//! MCP 通知：工具启停轮询、长任务进度与并发串行闸门。

use super::*;

/// 非并发工具（注册表 concurrent=false）的按名串行闸：同名工具调用互斥，
/// 防 read-modify-write 交错互相覆盖；不同工具互不影响。
static SERIAL_GATES: tokio::sync::Mutex<
    Option<std::collections::HashMap<String, std::sync::Arc<tokio::sync::Mutex<()>>>>,
> = tokio::sync::Mutex::const_new(None);

pub(super) async fn serial_gate(name: &str) -> tokio::sync::OwnedMutexGuard<()> {
    let gate = {
        let mut map = SERIAL_GATES.lock().await;
        map.get_or_insert_with(std::collections::HashMap::new)
            .entry(name.to_string())
            .or_insert_with(|| std::sync::Arc::new(tokio::sync::Mutex::new(())))
            .clone()
    };
    gate.lock_owned().await
}

/// 进度轮询任务：每 1.5s 查一次 /agent/runs/{id}/progress，变化即发
/// notifications/progress 行到 channel；主调用返回时 abort（上限约 15 分钟，
/// 防服务端异常时无限轮询）。
pub(super) fn spawn_progress_poller(
    client: ControlClient,
    run_id: Uuid,
    token: Value,
    tx: tokio::sync::mpsc::UnboundedSender<String>,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        let mut last: Option<(u64, u64)> = None;
        for _ in 0..600 {
            if tx.is_closed() {
                return;
            }
            if let Ok(v) = client.get_run_progress(run_id).await {
                let done = v["done"].as_u64().unwrap_or(0);
                let total = v["total"].as_u64().unwrap_or(0);
                if Some((done, total)) != last {
                    last = Some((done, total));
                    let note = json!({
                        "jsonrpc": "2.0",
                        "method": "notifications/progress",
                        "params": {
                            "progressToken": token,
                            "progress": done,
                            "total": total,
                            "message": format!("场景执行中：{done}/{total}"),
                        },
                    });
                    if tx.send(note.to_string()).is_err() {
                        return;
                    }
                }
            }
            tokio::time::sleep(std::time::Duration::from_millis(1500)).await;
        }
    })
}

/// 工具启停变更轮询：每 15s 拉一次 /agent/tools，(name, enabled) 集合变化
/// 即输出 notifications/tools/list_changed（由 main 写 stdout）。
/// 通知只在首次 initialize 之后由 main 启动（协议要求）。
pub fn spawn_list_changed_poller(notify: impl Fn(String) + Send + 'static) {
    tokio::spawn(async move {
        let mut last: Option<String> = None;
        loop {
            tokio::time::sleep(std::time::Duration::from_secs(15)).await;
            let client = match cached_client().await {
                Ok(c) => c,
                Err(_) => continue, // 控制面未就绪：下个周期重试
            };
            let Ok(states) = client.list_tool_states().await else {
                continue;
            };
            // 稳定序列化（按名排序）后比对。
            let mut snapshot: Vec<(String, bool)> =
                states.iter().map(|s| (s.name.clone(), s.enabled)).collect();
            snapshot.sort();
            let snapshot = serde_json::to_string(&snapshot).unwrap_or_default();
            if last.is_some() && last.as_deref() != Some(snapshot.as_str()) {
                notify(
                    json!({
                        "jsonrpc": "2.0",
                        "method": "notifications/tools/list_changed",
                    })
                    .to_string(),
                );
            }
            last = Some(snapshot);
        }
    });
}
