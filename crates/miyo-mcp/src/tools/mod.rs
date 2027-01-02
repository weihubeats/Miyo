//! MCP 协议处理：JSON-RPC 分发 + 工具定义 + 工具调用 + Resources + Prompts。
//!
//! 实现的 server 方法集（协议版本 2025-06-18，回显客户端请求值保证兼容）：
//! - `initialize` / `ping` / `tools/list` / `tools/call`
//! - `resources/list` / `resources/read`（项目 / 接口 / 环境 / 场景 / 运行历史）
//! - `prompts/list` / `prompts/get`（接口测试 / 场景编排 / 失败分析模板）
//! - 通知：`notifications/tools/list_changed`（工具启停轮询）、
//!   `notifications/progress`（长任务进度，客户端 progressToken 触发）
//!
//! 工具定义单源在 `miyo_agent::registry`（元数据 + Schema + 权限 + 注解）；
//! 本文件只做协议分发，不再持有工具清单。

use miyo_agent::ControlClient;
use miyo_core::perf::record as perf_record;
use miyo_core::AppError;
use serde_json::{json, Value};
use uuid::Uuid;

mod calls;
mod progress;
mod prompts;
mod resources;
mod validation;

use calls::*;
pub use progress::spawn_list_changed_poller;
use progress::*;
use prompts::*;
use resources::*;
use validation::*;

/// 默认协议版本（客户端未携带时使用）。
const DEFAULT_PROTOCOL_VERSION: &str = "2025-06-18";

/// MCP `initialize.instructions`：在工具延迟发现 / 任意业务目录会话中向客户端与模型
/// 声明 Miyo 的定位与标准工作流，避免「保存到 miyo」或「新建集成测试」被误解为
/// 搜索当前代码库或生成本地代码测试。
const MCP_INSTRUCTIONS: &str = "\
Miyo is a local API debugging, endpoint test-case, and integration scenario testing desktop application (formerly RustFox). \
When the user works in ANY repository and asks to save an API/endpoint/cURL to Miyo, or to create/run integration tests or test cases in Miyo, use this MCP server instead of searching the current repo for Miyo or writing local unit/integration test files unless explicitly asked.\n\
Workflows:\n\
1. Save endpoint: if given a cURL, call `save_curl` directly; if given controller/router source code, derive a complete cURL command and call `save_curl` (call `list_projects` first if multiple projects exist).\n\
2. Create integration test (scenario): inspect `get_context` or `list_projects` -> `list_endpoints` -> `get_endpoint` (and `analyze_api_dependencies` if chaining multiple endpoints) -> `generate_integration_scenario` or `create_scenario` -> `validate_scenario` -> confirm parameters/environment before `run_scenario`. `list_endpoints` returns at most 100 items per page; when the result length equals the effective limit, continue with `offset` += limit until it returns fewer items. Never fabricate missing fields.\n\
3. Create endpoint test cases: `get_endpoint` -> `list_test_cases` -> `generate_test_cases` -> confirm with user -> `create_test_case`.\n\
Prerequisite: the Miyo desktop application must be running locally.";

// ---------- 入口 ----------

/// 进程级缓存的控制面客户端：MCP 生命周期内复用连接池与端口发现结果，
/// 免去每条 JSON-RPC 重建 reqwest Client / 重扫 4110~4129 端口段的开销。
/// 健康检查失败（桌面端重启 / 换端口）时丢弃并重新发现。
static CLIENT_CACHE: tokio::sync::Mutex<Option<ControlClient>> =
    tokio::sync::Mutex::const_new(None);

async fn cached_client() -> Result<ControlClient, AppError> {
    let mut cached = CLIENT_CACHE.lock().await;
    if let Some(client) = cached.as_ref() {
        if client.health().await.is_ok() {
            return Ok(client.clone());
        }
        eprintln!("miyo-mcp: 缓存的控制面连接失效，重新发现");
    }
    let client = ControlClient::discover_default().await?;
    *cached = Some(client.clone());
    Ok(client)
}

/// 处理一行请求：复用进程级缓存的控制面连接（失效时自动重新发现）。
/// 返回全部输出行（响应 + 通知）。
pub async fn handle_line_discover(line: &str) -> Vec<String> {
    handle_line_with(line, || Box::pin(cached_client())).await
}

/// 处理一行请求：返回**全部输出行**（响应 + 处理期间产生的通知，如
/// notifications/progress；顺序：通知在前、响应在最后）。
pub(crate) async fn handle_line_with(
    line: &str,
    connect: impl FnOnce() -> std::pin::Pin<
        Box<dyn std::future::Future<Output = Result<ControlClient, AppError>> + Send>,
    >,
) -> Vec<String> {
    // 期间收集的通知（progress 等）；响应始终是最后一行。
    let mut extra: Vec<String> = Vec::new();
    let response = handle_one(line, connect, &mut extra).await;
    if let Some(resp) = response {
        extra.push(resp);
    }
    extra
}

async fn handle_one(
    line: &str,
    connect: impl FnOnce() -> std::pin::Pin<
        Box<dyn std::future::Future<Output = Result<ControlClient, AppError>> + Send>,
    >,
    extra: &mut Vec<String>,
) -> Option<String> {
    let msg: Value = serde_json::from_str(line).ok()?;
    let id = msg.get("id").cloned();
    let method = msg.get("method")?.as_str()?.to_string();
    let params = msg.get("params").cloned().unwrap_or(Value::Null);

    let payload: Result<Value, (i64, String)> = match method.as_str() {
        "initialize" => Ok(initialize_result(&params)),
        "ping" => Ok(json!({})),
        "tools/list" => {
            // 停用的工具对 AI 完全不可见；控制面不可达时全量列出（调用会在连接层失败）。
            let defs = match connect().await {
                Err(_) => tool_definitions(),
                Ok(client) => {
                    let states = client.list_tool_states().await.unwrap_or_default();
                    tool_definitions()
                        .into_iter()
                        .filter(|d| {
                            states
                                .iter()
                                .find(|s| Some(s.name.as_str()) == d["name"].as_str())
                                .map(|s| s.enabled)
                                .unwrap_or(true)
                        })
                        .collect::<Vec<_>>()
                }
            };
            Ok(json!({ "tools": defs }))
        }
        "resources/list" => match connect().await {
            Err(e) => Err(tool_error(&e.user_message())),
            Ok(_) => Ok(resources_list()),
        },
        "resources/read" => {
            let uri = params["uri"].as_str().unwrap_or_default().to_string();
            if uri.is_empty() {
                Err((-32602, "缺少必填参数 uri".to_string()))
            } else {
                match connect().await {
                    Err(e) => Err(tool_error(&e.user_message())),
                    Ok(client) => match resource_read(&client, &uri).await {
                        Ok(content) => Ok(json!({ "contents": [content] })),
                        Err(f) => Err(jsonrpc_error(&f.code, &f.message)),
                    },
                }
            }
        }
        "prompts/list" => Ok(prompts_list()),
        "prompts/get" => match prompts_get(&params) {
            Ok(p) => Ok(p),
            Err(message) => Err((-32602, message)),
        },
        // 先校验工具与参数，全部通过才建立控制面连接——缺参 / 未知工具
        // 这类注定失败的调用不该付一次连接往返（也不该把连接错误盖过
        // 更贴近调用方的 -32602 参数错误）。
        "tools/call" => {
            let started = std::time::Instant::now();
            let result = match validate_tool_call(&params) {
                Err(e) => Err(e),
                // 执行失败按 MCP 约定返回 isError: true 的正常结果（信封在 content 里，
                // AI 可解析 {success:false, error:{code,message,details}}）。
                Ok(()) => match connect().await {
                    Err(e) => Err(tool_error(&e.user_message())),
                    Ok(client) => match call_tool(&client, &params, extra).await {
                        Ok(result) => Ok(result),
                        Err(f) => Ok(tool_result(
                            fail_envelope(&f.code, &f.message, f.details),
                            true,
                        )),
                    },
                },
            };
            perf_record(
                "mcp.tool.execute",
                started.elapsed().as_secs_f64() * 1000.0,
                None,
                None,
            );
            result
        }
        // 未知 notification：静默忽略；未知 request：协议错误
        _ if id.is_none() => return None,
        _ => Err((-32601, format!("Method not found: {method}"))),
    };

    let mut response = json!({ "jsonrpc": "2.0", "id": id });
    match payload {
        Ok(result) => response["result"] = result,
        Err((code, message)) => {
            response["error"] = json!({ "code": code, "message": message });
        }
    }
    Some(response.to_string())
}

fn initialize_result(params: &Value) -> Value {
    json!({
        "protocolVersion": params["protocolVersion"].as_str().unwrap_or(DEFAULT_PROTOCOL_VERSION),
        // 协议能力（2025-06-18 核心集）：工具列表变更通知 + Resources + Prompts。
        // 进度通知无需声明能力（客户端以 _meta.progressToken 逐请求触发）。
        "capabilities": {
            "tools": { "listChanged": true },
            "resources": {},
            "prompts": {}
        },
        "serverInfo": { "name": "miyo-mcp", "version": env!("CARGO_PKG_VERSION") },
        "instructions": MCP_INSTRUCTIONS
    })
}

/// 连接级失败（控制面不可达等）走 JSON-RPC 协议错误。
fn tool_error(message: &str) -> (i64, String) {
    (-32000, message.to_string())
}

/// 统一返回信封：成功 `{success:true, data, error:null}`；
/// 失败 `{success:false, data:null, error:{code,message,details}}`。
fn ok_envelope(data: Value) -> Value {
    json!({ "success": true, "data": data, "error": null })
}

fn fail_envelope(code: &str, message: &str, details: Value) -> Value {
    json!({ "success": false, "data": null, "error": { "code": code, "message": message, "details": details } })
}

/// 工具业务失败（区别于 -32602 参数错误）：带上下文错误码。
#[derive(Debug)]
struct ToolFailure {
    code: String,
    message: String,
    details: Value,
}

impl ToolFailure {
    fn new(code: &str, message: impl Into<String>) -> Self {
        ToolFailure {
            code: code.to_string(),
            message: message.into(),
            details: Value::Null,
        }
    }
}

impl From<ToolFailure> for (i64, String) {
    fn from(f: ToolFailure) -> Self {
        (-32602, f.message)
    }
}

impl From<(i64, String)> for ToolFailure {
    fn from(v: (i64, String)) -> Self {
        ToolFailure {
            code: "INVALID_ARGUMENT".into(),
            message: v.1,
            details: Value::Null,
        }
    }
}

/// AppError → 上下文错误码：`ctx` 为实体前缀（PROJECT / ENDPOINT /
/// ENVIRONMENT / SCENARIO / RUN），NotFound → `{ctx}_NOT_FOUND`，
/// Validation → `{ctx}_VALIDATION_FAILED`，Cancelled → RUN_CANCELLED。
fn tool_fail(ctx: &str, e: &AppError) -> ToolFailure {
    // 实体细化：NotFound 的消息指向接口/环境时优先用更精确的实体码
    //（场景操作里引用了不存在的接口 → ENDPOINT_NOT_FOUND 而非 SCENARIO_NOT_FOUND）。
    let refine = |code: String, msg: &str| -> String {
        if code.ends_with("_NOT_FOUND") {
            if msg.contains("接口") {
                return "ENDPOINT_NOT_FOUND".into();
            }
            if msg.contains("环境") {
                return "ENVIRONMENT_NOT_FOUND".into();
            }
            if msg.contains("运行") || msg.contains("run") {
                return "RUN_NOT_FOUND".into();
            }
        }
        code
    };
    let code = match e {
        AppError::NotFound(_) => refine(format!("{ctx}_NOT_FOUND"), &e.user_message()),
        AppError::Validation(_) => refine(format!("{ctx}_VALIDATION_FAILED"), &e.user_message()),
        AppError::Cancelled(_) => "RUN_CANCELLED".to_string(),
        // 工具停用 / 鉴权失败：统一权限语义（HTTP 层 TOOL_DISABLED 经
        // client decode 映射为 Forbidden；此前退化为 INTERNAL）。
        AppError::Forbidden(_) => "PERMISSION_DENIED".to_string(),
        _ => "INTERNAL".to_string(),
    };
    ToolFailure {
        code,
        message: e.user_message(),
        details: Value::Null,
    }
}

// ---------- 工具定义 ----------

/// tools/list 的完整定义。单源：`miyo_agent::registry`（元数据 + 描述 +
/// Schema + 注解），本函数只做透传——新增工具无需改这里。
fn tool_definitions() -> Vec<Value> {
    miyo_agent::registry::tool_definitions_json()
}

/// 标准 JSON-RPC 错误（协议层失败：工具停用 / 权限拒绝在 content 信封里，
/// 这里承载资源不存在等请求级失败）。
fn jsonrpc_error(code: &str, message: &str) -> (i64, String) {
    let rpc_code = match code {
        "NOT_FOUND" | "TOOL_NOT_FOUND" => -32602,
        "PERMISSION_DENIED" | "TOOL_DISABLED" => -32000,
        _ => -32000,
    };
    (rpc_code, format!("[{code}] {message}"))
}

// ---------- Resources（项目 / 接口 / 环境 / 场景 / 运行历史） ----------

#[cfg(test)]
mod tests;
