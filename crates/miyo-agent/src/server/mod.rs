//! Agent 控制面 HTTP 服务：axum 路由 + Bearer 令牌鉴权。
//!
//! 端口从 4110 起探测（避开 Mock 的 4010~4029 段），只绑定回环地址。

use std::net::SocketAddr;
use std::sync::Arc;

use axum::extract::{Path as AxumPath, Query, Request, State};
use axum::http::StatusCode;
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, post, put};
use axum::{Json, Router};
use jsonpath_rust::JsonPath;
use miyo_core::model::{BodySpec, Endpoint, Project, RequestSpec, Scenario, ScenarioStep};
use miyo_core::perf::record as perf_record;
use miyo_storage::repository as repo;
use sqlx::SqlitePool;
use tokio::sync::broadcast;

use crate::import::endpoint_from_curl;
use crate::redact::{redact_endpoint_result, redact_test_case, redact_url, redact_vars};

mod analysis;
mod auth;
mod common;
mod endpoints;
mod environments;
mod java;
mod projects;
mod runs;
mod scenarios;
mod test_cases;

pub use analysis::*;
use auth::*;
use common::*;
pub use endpoints::*;
pub use environments::*;
pub use java::*;
pub use projects::*;
pub use runs::*;
pub use scenarios::*;
pub use test_cases::*;

/// 默认端口（4110 起探测；与 Mock 的 4010~4029 错开）。用户可在设置中改起始端口。
pub const DEFAULT_AGENT_PORT: u16 = 4110;

/// MCP 工具注册表：单源在 [`crate::registry`]（元数据、Schema、权限等级与
/// 注解），re-export 供 miyo-tauri 设置页与 miyo-mcp 共用。工具停用
/// 按名存于 settings（见 [`MCP_DISABLED_TOOLS_KEY`]）。
pub use crate::registry::{all_tool_meta as mcp_tool_registry, tool_meta, PermissionLevel};

/// 兼容别名：旧调用方（miyo-tauri 设置页）用的注册表入口。
pub const MCP_TOOLS: &[crate::registry::ToolMeta] = crate::registry::TOOL_META;

/// settings 表中「已停用 MCP 工具」的键；值为 JSON 字符串数组。
pub const MCP_DISABLED_TOOLS_KEY: &str = "mcp_disabled_tools";

/// GET `/agent/tools` 列表项。
#[derive(Debug, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct McpToolState {
    pub name: String,
    /// 兼容字段：read_only → "read"，其余 → "write"。
    pub kind: String,
    /// 细分权限等级（read / write / execute / network_execute / destructive）。
    pub permission: String,
    /// 业务模块（设置页分组）。
    pub module: String,
    /// 短标题。
    pub title: String,
    pub enabled: bool,
}
/// 起始端口被占用时最多尝试的次数（自定义端口同样顺延）。
pub const MAX_PORT_TRIES: u16 = 20;

/// 导入成功后广播给 UI 层的事件。
#[derive(Debug, Clone, serde::Serialize)]
#[serde(tag = "type", rename_all = "kebab-case")]
pub enum AgentEvent {
    /// 一个接口由 Agent 导入成功。
    EndpointImported {
        endpoint_id: uuid::Uuid,
        project_id: uuid::Uuid,
        name: String,
    },
}

/// settings 表中「已启用 MCP 权限等级」的键；值为 JSON 字符串数组
///（PermissionLevel::as_str()）。缺省 = read + write + execute；
/// network_execute / destructive 为高风险等级，默认关闭。
pub const MCP_PERMISSIONS_KEY: &str = "mcp_permissions";

/// 服务共享状态：连接池 + 鉴权令牌 + 事件广播。
#[derive(Clone)]
pub struct AgentState {
    pub db: SqlitePool,
    token: Arc<String>,
    events: broadcast::Sender<AgentEvent>,
    /// 长任务进度（run_id → (done, total)）：wait=true 的运行在 HTTP 等待
    /// 期间，miyo-mcp 经 /agent/runs/{id}/progress 轮询并转发
    /// notifications/progress。运行结束即清除。
    pub progress: Arc<std::sync::Mutex<std::collections::HashMap<String, (u64, u64)>>>,
    /// 异步场景运行的内存注册表（run_id → 句柄）：wait=false 的运行在后台
    /// 执行，get_run_result 据此轮询；运行结束落 scenario_runs 后查询走 DB。
    pub runs: Arc<std::sync::Mutex<std::collections::HashMap<String, RunHandle>>>,
    /// Java Debug 2.0 AttachManager（attach 模式 Java 步骤 / MCP 调用路由；
    /// miyo-tauri 启动 Agent 控制面时注入，独立运行默认 None）。
    pub java_attach: Option<Arc<miyo_java_attach::AttachManager>>,
}

/// 一次异步运行的状态句柄（标准锁：持有期间不 await）。
#[derive(Clone)]
pub struct RunHandle {
    pub status: Arc<std::sync::Mutex<&'static str>>,
    pub result: Arc<std::sync::Mutex<Option<serde_json::Value>>>,
    /// 取消令牌：cancel_run 工具 / HTTP 端点触发，引擎在步间与在途请求处
    /// 响应（返回已完成步骤，cancelled=true，正常落库）。
    pub cancel: Arc<tokio_util::sync::CancellationToken>,
    /// 终态时刻（None = 运行中）；注册表 TTL 清理据此淘汰过期条目。
    pub finished_at: Arc<std::sync::Mutex<Option<std::time::Instant>>>,
    /// 任务 JoinHandle：停机超时后 abort 兜底（协作式取消无响应的任务
    /// 不能长期挂住进程退出）。
    pub join: Arc<std::sync::Mutex<Option<tokio::task::JoinHandle<()>>>>,
}

/// wait=false 异步运行的最大并发数：超限时拒绝新运行（无上限的 tokio::spawn
/// 会让持有 token 的调用方把内存与出口连接打满）。
pub const MAX_CONCURRENT_RUNS: usize = 8;
/// 终态句柄在内存注册表的保留时长：期间轮询读内存（含步骤摘要形状），
/// 过期后经 get_run_result 走 DB 兜底（结果已落库，两形状关键字段同义）。
const RUN_HANDLE_TTL: std::time::Duration = std::time::Duration::from_secs(10 * 60);
/// 终态句柄的内存驻留上限（结果 JSON 各持有数 KB~数 MB；条目数封顶防
/// 高频运行 × TTL 窗口把注册表撑爆）：清扫时按 finished_at 淘汰最老的。
const MAX_COMPLETED_RUNS: usize = 32;
/// 停机时等待在途运行落库的最长时间：超时后 abort（不能无限期挂住退出）。
const RUNS_SHUTDOWN_GRACE: std::time::Duration = std::time::Duration::from_secs(8);

impl AgentState {
    pub fn new(db: SqlitePool, token: impl Into<String>) -> Self {
        let (events, _) = broadcast::channel(64);
        AgentState {
            db,
            token: Arc::new(token.into()),
            events,
            progress: Arc::new(std::sync::Mutex::new(std::collections::HashMap::new())),
            runs: Arc::new(std::sync::Mutex::new(std::collections::HashMap::new())),
            java_attach: None,
        }
    }

    /// 注入 AttachManager（miyo-tauri 启动 Agent 控制面时调用）。
    pub fn with_java_attach(mut self, manager: Arc<miyo_java_attach::AttachManager>) -> Self {
        self.java_attach = Some(manager);
        self
    }

    /// 已启用的 MCP 权限等级（每次实时读 settings：开关即时生效）。
    /// 未配置或缺省时 = read + write + execute（高风险等级需显式启用）。
    pub async fn enabled_permissions(&self) -> Vec<crate::registry::PermissionLevel> {
        let raw = repo::get_setting(&self.db, MCP_PERMISSIONS_KEY)
            .await
            .ok()
            .flatten();
        crate::registry::parse_enabled_levels(raw.as_deref())
    }

    /// 某权限等级是否已启用（[`Self::enabled_permissions`] 的单等级版）。
    pub async fn permission_enabled(&self, level: crate::registry::PermissionLevel) -> bool {
        self.enabled_permissions().await.contains(&level)
    }

    /// 订阅事件（需在 `start` 前调用，避免漏掉最早的导入）。
    pub fn subscribe(&self) -> broadcast::Receiver<AgentEvent> {
        self.events.subscribe()
    }

    /// 已停用的 MCP 工具名集合（每次实时读 settings：开关即时生效、免重启）。
    pub async fn disabled_tools(&self) -> Vec<String> {
        match repo::get_setting(&self.db, MCP_DISABLED_TOOLS_KEY).await {
            Ok(Some(raw)) => serde_json::from_str::<Vec<String>>(&raw).unwrap_or_default(),
            _ => Vec::new(),
        }
    }

    /// 工具是否被停用（[`Self::disabled_tools`] 的单工具版）。
    pub async fn tool_disabled(&self, name: &str) -> bool {
        self.disabled_tools().await.iter().any(|n| n == name)
    }

    /// 内存注册表中 running 状态的条目数（并发上限判定）。
    fn running_count(runs: &std::collections::HashMap<String, RunHandle>) -> usize {
        runs.values()
            .filter(|h| *h.status.lock().unwrap_or_else(|p| p.into_inner()) == "running")
            .count()
    }

    /// 淘汰终态超过 [`RUN_HANDLE_TTL`] 的句柄（插入新运行前顺带清扫，
    /// 兜底延迟移除任务失效的极端情况）；终态条目数超 [`MAX_COMPLETED_RUNS`]
    /// 时按 finished_at 淘汰最老的（注册表内存封顶）。
    fn sweep_runs(&self) {
        let mut runs = self.runs.lock().unwrap_or_else(|p| p.into_inner());
        runs.retain(|_, h| {
            if *h.status.lock().unwrap_or_else(|p| p.into_inner()) == "running" {
                return true;
            }
            let finished = h.finished_at.lock().unwrap_or_else(|p| p.into_inner());
            matches!(&*finished, Some(t) if t.elapsed() < RUN_HANDLE_TTL)
        });
        let mut completed: Vec<(String, Option<std::time::Instant>)> = runs
            .iter()
            .filter(|(_, h)| *h.status.lock().unwrap_or_else(|p| p.into_inner()) != "running")
            .map(|(id, h)| {
                (
                    id.clone(),
                    *h.finished_at.lock().unwrap_or_else(|p| p.into_inner()),
                )
            })
            .collect();
        if completed.len() > MAX_COMPLETED_RUNS {
            // finished_at 为 None（异常兜底路径）排最后；最老的先淘汰。
            completed
                .sort_by_key(|(_, t)| t.map(|i| i.elapsed()).unwrap_or(std::time::Duration::ZERO));
            let excess = completed.len() - MAX_COMPLETED_RUNS;
            for (id, _) in completed.into_iter().take(excess) {
                runs.remove(&id);
            }
        }
    }

    /// 并发闸 + 句柄插入（原子）：判定与插入在同一把锁内完成，
    /// 消除「检查通过 → 锁释放 → 并发请求同时插入」的超限窗口。
    /// 满员返回 false（调用方回 429 语义），成功返回 true。
    pub fn try_acquire_run_slot(&self, run_id: &str, handle: RunHandle) -> bool {
        let mut runs = self.runs.lock().unwrap_or_else(|p| p.into_inner());
        if AgentState::running_count(&runs) >= MAX_CONCURRENT_RUNS {
            return false;
        }
        runs.insert(run_id.to_string(), handle);
        true
    }

    /// 等待全部在途运行到达终态（停机落库窗口）；超 [`RUNS_SHUTDOWN_GRACE`]
    /// 后 abort 残留任务（协作式取消无响应的兜底），并清空注册表。
    pub async fn drain_runs(&self) {
        let deadline = std::time::Instant::now() + RUNS_SHUTDOWN_GRACE;
        loop {
            {
                let runs = self.runs.lock().unwrap_or_else(|p| p.into_inner());
                let in_flight = runs
                    .values()
                    .filter(|h| {
                        !run_status_terminal(*h.status.lock().unwrap_or_else(|p| p.into_inner()))
                    })
                    .count();
                if in_flight == 0 {
                    break;
                }
            }
            if std::time::Instant::now() >= deadline {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        }
        // 超时未完成的：abort 任务体（结果已不可靠，DB 由下次运行兜底）。
        let joins: Vec<tokio::task::JoinHandle<()>> = {
            let runs = self.runs.lock().unwrap_or_else(|p| p.into_inner());
            runs.values()
                .filter_map(|h| h.join.lock().unwrap_or_else(|p| p.into_inner()).take())
                .collect()
        };
        for j in joins {
            j.abort();
        }
    }

    /// 取消全部在途异步运行（应用关闭前调用：给后台任务一个落库窗口，
    /// 避免运行历史随 runtime drop 一起丢失）。
    pub fn cancel_all_runs(&self) {
        let runs = self.runs.lock().unwrap_or_else(|p| p.into_inner());
        for h in runs.values() {
            if !run_status_terminal(*h.status.lock().unwrap_or_else(|p| p.into_inner())) {
                h.cancel.cancel();
            }
        }
    }
}

// ---------- 请求 / 响应体 ----------

/// 构建路由（pub 供 miyo-mcp 集成测试复用）。
pub fn build_router(state: AgentState) -> Router {
    Router::new()
        .route("/agent/health", get(health))
        .route("/agent/java/projects", get(list_java_projects_handler))
        .route("/agent/java/projects/{id}", get(get_java_project_handler))
        .route("/agent/java/classes", get(list_java_classes_handler))
        .route("/agent/java/methods", get(list_java_methods_handler))
        .route("/agent/java/method-detail", get(get_java_method_handler))
        .route(
            "/agent/java/invocations/validate",
            post(validate_java_invocation_handler),
        )
        .route("/agent/java/invoke", post(run_java_method_handler))
        .route(
            "/agent/java/invocations/{id}",
            get(get_java_execution_result_handler),
        )
        .route(
            "/agent/java/history",
            get(list_java_execution_history_handler),
        )
        .route("/agent/projects", get(list_projects_handler))
        .route("/agent/endpoints/{project_id}", get(list_endpoints_handler))
        .route("/agent/environments", get(list_environments_handler))
        .route("/agent/environments/{id}", get(get_environment_handler))
        .route("/agent/endpoints/{id}/detail", get(get_endpoint_handler))
        .route(
            "/agent/endpoints/{id}/execute",
            post(execute_endpoint_handler),
        )
        .route("/agent/scenarios/{id}/run", post(run_scenario_handler))
        .route(
            "/agent/scenarios/{id}/preview",
            post(preview_scenario_handler),
        )
        .route(
            "/agent/scenarios/{id}/runs",
            get(list_scenario_runs_handler),
        )
        .route("/agent/curl", post(import_curl_handler))
        .route(
            "/agent/scenarios",
            get(list_scenarios_handler).post(create_scenario_handler),
        )
        .route("/agent/scenarios/{id}", get(get_scenario_handler))
        .route("/agent/scenarios/{id}", put(update_scenario_handler))
        .route("/agent/scenarios/{id}", delete(delete_scenario_handler))
        .route(
            "/agent/scenarios/{id}/steps",
            post(add_scenario_step_handler),
        )
        .route(
            "/agent/scenarios/{id}/steps/{index}",
            put(update_scenario_step_handler),
        )
        .route(
            "/agent/scenarios/{id}/validate",
            get(validate_scenario_handler),
        )
        .route("/agent/runs/{id}", get(get_run_result_handler))
        .route("/agent/runs/{id}/cancel", post(cancel_run_handler))
        .route("/agent/runs/{id}/progress", get(run_progress_handler))
        .route("/agent/context", get(context_handler))
        .route("/agent/runs/{id}/steps/{index}", get(get_run_step_handler))
        .route("/agent/runs/{id}/analysis", get(analyze_run_handler))
        .route(
            "/agent/scenarios/{id}/steps/{index}",
            delete(delete_scenario_step_handler),
        )
        .route(
            "/agent/scenarios/{id}/script",
            put(save_scenario_script_handler),
        )
        .route(
            "/agent/endpoints/{id}/test-cases",
            get(list_test_cases_handler),
        )
        .route("/agent/test-cases", post(create_test_case_handler))
        .route(
            "/agent/test-cases/{id}",
            get(get_test_case_handler)
                .put(update_test_case_handler)
                .delete(delete_test_case_handler),
        )
        .route("/agent/test-cases/{id}/run", post(run_test_case_handler))
        .route(
            "/agent/test-cases/{id}/runs",
            get(list_test_case_runs_handler),
        )
        .route("/agent/test-case-runs/{id}", get(get_test_case_run_handler))
        .route("/agent/tools", get(list_tools_handler))
        // ---- AI 测试中心：分析 / 生成类（只读，产出草稿不落库）----
        .route(
            "/agent/analyze/dependencies",
            get(analyze_dependencies_handler),
        )
        .route(
            "/agent/analyze/test-coverage",
            get(analyze_coverage_handler),
        )
        .route(
            "/agent/endpoints/{id}/test-case-drafts",
            post(generate_test_case_drafts_handler),
        )
        .route(
            "/agent/scenario-drafts",
            post(generate_scenario_draft_handler),
        )
        .route("/agent/runs/{id}/fix-proposal", post(propose_fix_handler))
        .layer(middleware::from_fn(perf_metrics_middleware))
        .layer(middleware::from_fn_with_state(state.clone(), auth))
        .with_state(state)
}

/// 正在运行的 Agent 服务句柄。
pub struct AgentServer {
    pub port: u16,
    /// 持有共享状态引用：停止时先取消全部在途异步运行，给后台任务一个
    /// 落库窗口（否则运行历史随 runtime drop 一起丢失）。
    state: AgentState,
    shutdown: tokio::sync::oneshot::Sender<()>,
    handle: Option<tokio::task::JoinHandle<()>>,
}

impl AgentServer {
    pub fn address(&self) -> String {
        format!("http://127.0.0.1:{}", self.port)
    }

    /// 停止服务（幂等）：先取消全部在途运行并等待落库窗口（有界，超时
    /// abort），再关停 HTTP 服务——原实现只给 axum 优雅排空时间，长场景
    /// 的落库窗口不可靠。
    pub async fn stop(mut self) {
        self.state.cancel_all_runs();
        self.state.drain_runs().await;
        let _ = self.shutdown.send(());
        if let Some(h) = self.handle.take() {
            let _ = h.await;
        }
    }
}

/// 启动服务：默认从 4110 起依次尝试（测试与未配置端口时的入口）。
pub async fn start(state: AgentState) -> Result<AgentServer, miyo_core::AppError> {
    start_at(state, DEFAULT_AGENT_PORT).await
}

/// 启动服务：从 `preferred_port` 起依次尝试，最多 [`MAX_PORT_TRIES`] 个端口
/// （贴近 `u16::MAX` 时提前截止）。绑定成功即返回，调用方应把**实际端口**
/// 写入 `{data_dir}/agent-port` 供 `miyo-mcp` 发现。
pub async fn start_at(
    state: AgentState,
    preferred_port: u16,
) -> Result<AgentServer, miyo_core::AppError> {
    let max_tries =
        u32::from(MAX_PORT_TRIES).min(u32::from(u16::MAX) - u32::from(preferred_port) + 1) as u16;
    for offset in 0..max_tries {
        let port = preferred_port + offset;
        let addr: SocketAddr = ([127, 0, 0, 1], port).into();
        let Ok(listener) = tokio::net::TcpListener::bind(addr).await else {
            continue;
        };
        let router = build_router(state.clone());
        let (tx, rx) = tokio::sync::oneshot::channel();
        let handle = tokio::spawn(async move {
            let _ = axum::serve(listener, router)
                .with_graceful_shutdown(async move {
                    let _ = rx.await;
                })
                .await;
        });
        tracing::info!("[agent] Agent 控制面已启动：http://127.0.0.1:{port}");
        return Ok(AgentServer {
            port,
            state,
            shutdown: tx,
            handle: Some(handle),
        });
    }
    Err(miyo_core::AppError::PortBind(format!(
        "端口 {}~{} 均被占用，无法启动 Agent 控制面",
        preferred_port,
        preferred_port + (max_tries - 1)
    )))
}

// ---------- MCP 集成测试升级（2026-11）：步骤归一化 + 环境 + 场景管理 ----------

#[cfg(test)]
mod tests;
