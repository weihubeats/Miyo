//! 环境与变量展示 API。

use super::*;

/// 环境摘要（列表用；不含变量明细）。
#[derive(Debug, serde::Serialize, serde::Deserialize)]
pub struct EnvironmentSummary {
    pub id: uuid::Uuid,
    pub project_id: uuid::Uuid,
    pub name: String,
    #[serde(rename = "baseUrl")]
    pub base_url: String,
    pub variable_count: usize,
}

/// 环境详情（敏感变量值脱敏——Token / 密钥不进入 MCP 返回）。
#[derive(Debug, serde::Serialize, serde::Deserialize)]
pub struct EnvironmentDetail {
    pub id: uuid::Uuid,
    pub project_id: uuid::Uuid,
    pub name: String,
    #[serde(rename = "baseUrl")]
    pub base_url: String,
    pub variables: Vec<EnvironmentVarLite>,
}

#[derive(Debug, serde::Serialize, serde::Deserialize)]
pub struct EnvironmentVarLite {
    pub key: String,
    /// 生效值（敏感变量为占位符）。
    pub value: String,
    pub sensitive: bool,
    pub enabled: bool,
    pub description: String,
}

pub(super) async fn environment_detail(env: miyo_core::model::Environment) -> EnvironmentDetail {
    let variables = env
        .variables
        .iter()
        .filter(|v| v.enabled)
        .map(|v| {
            // 双保险：显式 sensitive 标记 或 键名命中敏感词根（与落库脱敏
            // 同口径）都视为敏感——用户漏勾选的真实凭据不明文回给 AI。
            let sensitive =
                v.sensitive.unwrap_or(false) || miyo_sync::redact::is_sensitive_key(&v.key);
            let value = if sensitive && !v.effective_value().is_empty() {
                miyo_sync::redact::PLACEHOLDER.to_string()
            } else {
                v.effective_value().to_string()
            };
            EnvironmentVarLite {
                key: v.key.clone(),
                value,
                sensitive,
                enabled: v.enabled,
                description: v.description.clone().unwrap_or_default(),
            }
        })
        .collect();
    EnvironmentDetail {
        id: env.id,
        project_id: env.project_id,
        name: env.name,
        base_url: env.base_url,
        variables,
    }
}

/// GET `/agent/environments?projectId=`：项目环境列表。
pub(super) async fn list_environments_handler(
    State(state): State<AgentState>,
    Query(q): Query<EnvQuery>,
) -> ApiResult<Vec<EnvironmentSummary>> {
    ensure_tool_allowed(&state, "list_environments").await?;
    let project = resolve_project_read(&state.db, q.project_id)
        .await
        .map_err(api_error)?;
    let envs = repo::list_environments(&state.db, project.id)
        .await
        .map_err(api_error)?;
    Ok(Json(
        envs.into_iter()
            .map(|e| EnvironmentSummary {
                id: e.id,
                project_id: e.project_id,
                name: e.name,
                base_url: e.base_url,
                variable_count: e.variables.iter().filter(|v| v.enabled).count(),
            })
            .collect(),
    ))
}

#[derive(Debug, serde::Deserialize)]
pub struct EnvQuery {
    #[serde(rename = "projectId", default)]
    pub project_id: Option<uuid::Uuid>,
    /// validate_scenario 专用：运行期将经 run_scenario 的 variables 注入的
    /// 变量名（逗号分隔）——命中的引用不再报 VARIABLE_NOT_FOUND，
    /// 避免每次运行传唯一值（订单号 / 幂等键）的合法用法刷一屏 warning
    /// 淹没真问题（issue #157）。
    #[serde(rename = "runtimeVariables", default)]
    pub runtime_variables: String,
}

/// GET `/agent/environments/{id}`：环境详情（敏感值脱敏）。
pub(super) async fn get_environment_handler(
    State(state): State<AgentState>,
    AxumPath(id): AxumPath<uuid::Uuid>,
) -> ApiResult<EnvironmentDetail> {
    ensure_tool_allowed(&state, "get_environment").await?;
    let env = repo::get_environment(&state.db, id)
        .await
        .map_err(api_error)?;
    Ok(Json(environment_detail(env).await))
}

impl EnvQuery {
    pub(super) fn project_id_env(&self) -> Option<uuid::Uuid> {
        self.project_id
    }
}

// ---------- 测试用例（issue #154 相关能力：AI/MCP 可创建 / 查询 / 执行用例） ----------
