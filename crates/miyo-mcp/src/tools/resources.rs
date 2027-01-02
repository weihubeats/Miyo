//! MCP Resources：列出与读取项目/接口/环境/场景/运行资源。

use super::*;

/// 资源清单：具体资源（projects / context）+ URI 模板（项目子资源 / 环境 /
/// 运行）。读取走既有控制面端点——权限（read）与数据脱敏由服务端统一负责。
pub(super) fn resources_list() -> Value {
    json!({
        "resources": [
            {
                "uri": "miyo://context",
                "name": "Agent 上下文快照",
                "description": "当前项目 / 当前环境 / 接口与环境清单摘要 / 场景清单 / 最近一次运行（变量与敏感值已脱敏；不含请求规格明细）",
                "mimeType": "application/json"
            },
            {
                "uri": "miyo://projects",
                "name": "全部项目",
                "description": "Miyo 中全部项目（id / 名称 / 描述 / 变量，敏感变量已脱敏）",
                "mimeType": "application/json"
            }
        ],
        "resourceTemplates": [
            {
                "uriTemplate": "miyo://projects/{projectId}/endpoints",
                "name": "项目接口清单",
                "description": "指定项目下的接口（方法 / 路径 / 名称 / 请求规格，认证与敏感头已脱敏）",
                "mimeType": "application/json"
            },
            {
                "uriTemplate": "miyo://projects/{projectId}/environments",
                "name": "项目环境清单",
                "description": "指定项目的执行环境（名称 / Base URL / 启用变量数）",
                "mimeType": "application/json"
            },
            {
                "uriTemplate": "miyo://projects/{projectId}/scenarios",
                "name": "项目场景清单",
                "description": "指定项目的集成测试场景摘要（步骤数 / 最近运行）",
                "mimeType": "application/json"
            },
            {
                "uriTemplate": "miyo://environments/{environmentId}",
                "name": "环境详情",
                "description": "环境 Base URL 与启用变量（敏感值已脱敏为占位符）",
                "mimeType": "application/json"
            },
            {
                "uriTemplate": "miyo://runs/{runId}",
                "name": "场景运行结果",
                "description": "一次场景运行的结果摘要与分步状态（响应正文不含全文）",
                "mimeType": "application/json"
            }
        ]
    })
}

/// 资源读取：URI → 控制面端点。未知 URI → NOT_FOUND（资源不在服务端
/// 白名单内一律拒绝，不做自由路径拼接）。
pub(super) async fn resource_read(client: &ControlClient, uri: &str) -> Result<Value, ToolFailure> {
    let payload = match uri.strip_prefix("miyo://") {
        Some("context") => client
            .get_context()
            .await
            .map_err(|e| tool_fail("CONTEXT", &e))?,
        Some("projects") => serde_json::to_value(
            client
                .list_projects()
                .await
                .map_err(|e| tool_fail("PROJECT", &e))?,
        )
        .unwrap_or(Value::Null),
        Some(rest) if rest.starts_with("projects/") => {
            let rest = &rest["projects/".len()..];
            let (project_id, sub) = rest
                .split_once('/')
                .ok_or_else(|| ToolFailure::new("NOT_FOUND", format!("资源 URI 不完整：{uri}")))?;
            let project_id: Uuid = project_id.parse().map_err(|_| {
                ToolFailure::new("VALIDATION_FAILED", "projectId 不是合法 UUID".to_string())
            })?;
            match sub {
                "endpoints" => serde_json::to_value(
                    client
                        .list_endpoints(project_id)
                        .await
                        .map_err(|e| tool_fail("ENDPOINT", &e))?,
                )
                .unwrap_or(Value::Null),
                "environments" => serde_json::to_value(
                    client
                        .list_environments(Some(project_id))
                        .await
                        .map_err(|e| tool_fail("ENVIRONMENT", &e))?,
                )
                .unwrap_or(Value::Null),
                "scenarios" => serde_json::to_value(
                    client
                        .list_scenarios(Some(project_id))
                        .await
                        .map_err(|e| tool_fail("SCENARIO", &e))?,
                )
                .unwrap_or(Value::Null),
                _ => {
                    return Err(ToolFailure::new(
                        "NOT_FOUND",
                        format!("未知资源子路径：{sub}"),
                    ))
                }
            }
        }
        Some(rest) if rest.starts_with("environments/") => {
            let env_id: Uuid = rest["environments/".len()..].parse().map_err(|_| {
                ToolFailure::new(
                    "VALIDATION_FAILED",
                    "environmentId 不是合法 UUID".to_string(),
                )
            })?;
            serde_json::to_value(
                client
                    .get_environment(env_id)
                    .await
                    .map_err(|e| tool_fail("ENVIRONMENT", &e))?,
            )
            .unwrap_or(Value::Null)
        }
        Some(rest) if rest.starts_with("runs/") => {
            let run_id: Uuid = rest["runs/".len()..].parse().map_err(|_| {
                ToolFailure::new("VALIDATION_FAILED", "runId 不是合法 UUID".to_string())
            })?;
            client
                .get_run_result(run_id)
                .await
                .map_err(|e| tool_fail("RUN", &e))?
        }
        _ => {
            return Err(ToolFailure::new(
                "NOT_FOUND",
                format!("未知资源：{uri}（可用清单见 resources/list）"),
            ))
        }
    };
    Ok(json!({
        "uri": uri,
        "mimeType": "application/json",
        "text": serde_json::to_string_pretty(&payload).unwrap_or_default(),
    }))
}

// ---------- Prompts（标准化测试 / 编排 / 分析模板） ----------
