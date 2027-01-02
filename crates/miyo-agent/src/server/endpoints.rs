//! 接口列表、详情、执行与 cURL 导入 API。

use super::*;

/// POST `/agent/curl` 请求体。字段同时接受 camelCase 与 snake_case。
#[derive(Debug, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportCurlRequest {
    /// 完整 cURL 命令字符串。
    pub command: String,
    /// 目标项目 id；缺省时：仅一个项目 → 自动选中，零个项目 → 创建「Agent 导入」，
    /// 多个项目 → 返回错误并列出候选。
    #[serde(alias = "project_id")]
    pub project_id: Option<uuid::Uuid>,
    /// 接口名称；缺省从 URL 路径推导。
    #[serde(default)]
    pub name: Option<String>,
    /// 归属文件夹 id（可选）。
    #[serde(alias = "folder_id")]
    pub folder_id: Option<uuid::Uuid>,
}

/// POST `/agent/curl` 响应体。
#[derive(Debug, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportCurlResult {
    pub endpoint_id: uuid::Uuid,
    pub project_id: uuid::Uuid,
    pub name: String,
    pub method: String,
    pub path: String,
    /// 项目变量 `base_url` 的最终值（可能因本次导入而新建）。
    pub base_url: String,
    /// 非致命提示（如项目已有不同 base_url），Agent 应转达用户。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub warning: Option<String>,
}

// ---------- 场景（脚本协作）DTO ----------

/// MCP 返回体的单步 / 单请求正文截断上限（AI 只需要读出链路字段，超大响应
/// 全量进模型上下文既慢又贵；全文仍在应用内结果面板可查）。
pub(super) const EXEC_BODY_LIMIT: usize = 64 * 1024;

/// run_scenario 每步正文预览上限（多步叠加，比单请求更紧）。
pub(super) const STEP_BODY_LIMIT: usize = 4 * 1024;

/// 历史中每步响应正文的保留上限（与 Tauri 命令层同口径）。
pub(super) const HISTORY_BODY_BYTES: usize = 64 * 1024;

/// POST `/agent/endpoints/{id}/execute` 请求体。全部字段可选——缺省即按
/// 接口当前配置原样发送（`{{var}}` 由变量池渲染）。
#[derive(Debug, Default, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExecuteEndpointRequest {
    /// 覆盖完整 URL 模板（保留 `{{var}}` 占位，执行期渲染）。
    #[serde(default)]
    pub url: Option<String>,
    /// 追加 / 覆盖请求头（同名启用键大小写不敏感覆盖）。
    #[serde(default)]
    pub headers: Option<std::collections::HashMap<String, String>>,
    /// 追加 / 覆盖 query 参数。
    #[serde(default)]
    pub query: Option<std::collections::HashMap<String, String>>,
    /// 覆盖请求体原文：Json/Text 类型原位替换；GraphQL 替换 query；
    /// 其余类型降级为 Text（需要特定 Content-Type 时在 headers 里给）。
    #[serde(default)]
    pub body: Option<String>,
    /// 额外变量注入（优先级最高，覆盖环境/项目/全局同名项；链式调用的核心传参通道）。
    #[serde(default)]
    pub variables: Option<std::collections::HashMap<String, String>>,
    /// 环境变量来源（缺省 = 全局 + 项目变量）。
    #[serde(alias = "environment_id", default)]
    pub environment_id: Option<uuid::Uuid>,
    /// 本次请求超时毫秒（缺省按 接口级 → 全局设置 → 300s 兜底）。
    #[serde(alias = "timeout_ms", default)]
    pub timeout_ms: Option<u64>,
}

/// POST `/agent/endpoints/{id}/execute` 响应体。
#[derive(Debug, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExecuteEndpointResult {
    pub endpoint_id: uuid::Uuid,
    pub method: String,
    /// 渲染变量后的实际请求 URL。
    pub url: String,
    pub status: u16,
    pub duration_ms: f64,
    pub content_type: String,
    pub size_bytes: usize,
    pub body: String,
    pub body_truncated: bool,
}

#[derive(Debug, serde::Deserialize)]
pub struct EndpointListQuery {
    /// 名称子串过滤（大小写不敏感）。
    #[serde(default)]
    pub name: Option<String>,
    /// HTTP 方法过滤（GET / POST / …，大小写不敏感）。
    #[serde(default)]
    pub method: Option<String>,
    /// 路径子串过滤（大小写不敏感）。
    #[serde(default)]
    pub path: Option<String>,
    /// 分组（文件夹）UUID 过滤。
    #[serde(rename = "folderId", default)]
    pub folder_id: Option<uuid::Uuid>,
    /// 分页偏移（缺省 0）。
    #[serde(default)]
    pub offset: Option<usize>,
    /// 分页条数（缺省 100，单页上限 100）。
    #[serde(default)]
    pub limit: Option<usize>,
}

pub(super) async fn list_endpoints_handler(
    State(state): State<AgentState>,
    AxumPath(project_id): AxumPath<uuid::Uuid>,
    Query(q): Query<EndpointListQuery>,
) -> ApiResult<Vec<Endpoint>> {
    ensure_tool_allowed(&state, "list_endpoints").await?;
    let mut endpoints = repo::list_endpoints_paged(
        &state.db,
        project_id,
        &repo::EndpointPageQuery {
            name: q.name,
            path: q.path,
            method: q.method,
            folder_id: q.folder_id,
            limit: q.limit,
            offset: q.offset.unwrap_or(0),
        },
    )
    .await
    .map_err(api_error)?;
    // 请求配置脱敏：auth / 敏感头 / body 里的凭证不进 AI 上下文（与
    // sync_push 的快照脱敏同口径；执行路径 send_endpoint 另行直读 DB 不受影响）。
    let mut log = miyo_sync::redact::RedactionLog::default();
    for ep in &mut endpoints {
        miyo_sync::redact::redact_request_spec(&mut ep.request, &mut log, &ep.name);
    }
    Ok(Json(endpoints))
}

// ---------- 场景（脚本协作）Handlers ----------

/// GET `/agent/endpoints/{id}/detail`：单个接口完整定义（大项目避免全量拉取）。
pub(super) async fn get_endpoint_handler(
    State(state): State<AgentState>,
    AxumPath(id): AxumPath<uuid::Uuid>,
) -> ApiResult<Endpoint> {
    ensure_tool_allowed(&state, "get_endpoint").await?;
    let mut ep = repo::get_endpoint(&state.db, id).await.map_err(api_error)?;
    let mut log = miyo_sync::redact::RedactionLog::default();
    miyo_sync::redact::redact_request_spec(&mut ep.request, &mut log, &ep.name);
    Ok(Json(ep))
}

/// POST `/agent/endpoints/{id}/execute`：按接口当前配置发送一次真实请求
/// （可覆盖 url/headers/query/body/变量），返回完整响应供 AI 提取链路字段。
pub(super) async fn execute_endpoint_handler(
    State(state): State<AgentState>,
    AxumPath(id): AxumPath<uuid::Uuid>,
    body: Option<Json<ExecuteEndpointRequest>>,
) -> ApiResult<ExecuteEndpointResult> {
    ensure_tool_allowed(&state, "send_endpoint").await?;
    let req = body.map(|Json(v)| v).unwrap_or_default();
    let ep = repo::get_endpoint(&state.db, id).await.map_err(api_error)?;
    let vars = merged_variables(
        &state.db,
        ep.project_id,
        req.environment_id,
        req.variables.clone(),
    )
    .await
    .map_err(api_error)?;

    let mut spec = ep.request.clone();
    if let Some(headers) = &req.headers {
        for (k, v) in headers {
            upsert_kv(&mut spec.headers, k, v);
        }
    }
    if let Some(query) = &req.query {
        for (k, v) in query {
            upsert_kv(&mut spec.params, k, v);
        }
    }
    if let Some(body) = &req.body {
        apply_body_override(&mut spec, body);
    }
    let global_params = repo::get_global_params(&state.db)
        .await
        .map_err(api_error)?;
    // 变量渲染（与 Tauri execute_request 同一 prepare_request 链）：
    // 全局参数补缺 → 规格全文渲染 → URL 渲染。
    let url_template = req.url.clone().unwrap_or_else(|| url_template_for(&ep));
    let (spec, url) = miyo_core::prepare_request(&spec, &url_template, &global_params, &vars);
    if !url.starts_with("http://") && !url.starts_with("https://") {
        return Err(api_error(miyo_core::AppError::Validation(format!(
            "解析后的 URL 非法：{url}。项目缺少 base_url 变量？可在 variables 中显式传入 base_url 或用 url 参数覆盖完整地址。"
        ))));
    }

    let timeout_ms = req
        .timeout_ms
        .or(spec.timeout_ms)
        .or(global_timeout_ms(&state.db).await)
        .unwrap_or(miyo_http::client::DEFAULT_TIMEOUT_MS);
    let resp = miyo_http::client::send_request(ep.method, &url, &spec, Some(timeout_ms))
        .await
        .map_err(api_error)?;
    let content_type = resp
        .headers
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case("content-type"))
        .map(|(_, v)| v.clone())
        .unwrap_or_default();
    let (body, truncated) = truncate_utf8(&resp.body_text(), EXEC_BODY_LIMIT);
    // 日志记脱敏后的 URL：凭据在 query（?access_token=…）时不落明文日志。
    tracing::info!(
        "[agent] send_endpoint：{} {} → {}（{}ms）",
        ep.method.as_str(),
        redact_url(&url),
        resp.status,
        resp.duration_ms
    );
    // 返回体脱敏：URL query 与响应 body（JSON 敏感字段，如登录响应里的
    // token）不进 AI 上下文；非 JSON body 保守保留（无法可靠判定）。
    let (body, _) = miyo_sync::redact::redact_json_text(&body);
    Ok(Json(ExecuteEndpointResult {
        endpoint_id: ep.id,
        method: ep.method.as_str().to_string(),
        url: redact_url(&url),
        status: resp.status,
        duration_ms: resp.duration_ms,
        content_type,
        size_bytes: resp.size_bytes,
        body,
        body_truncated: truncated,
    }))
}

pub(super) async fn import_curl_handler(
    State(state): State<AgentState>,
    Json(req): Json<ImportCurlRequest>,
) -> ApiResult<ImportCurlResult> {
    ensure_tool_allowed(&state, "save_curl").await?;
    let parsed = miyo_core::parse_curl(&req.command).map_err(api_error)?;
    let project = resolve_project(&state.db, req.project_id)
        .await
        .map_err(api_error)?;
    let (mut endpoint, origin) =
        endpoint_from_curl(parsed, project.id, req.folder_id, req.name).map_err(api_error)?;
    let (base_url, warning) = ensure_base_url(&state.db, &project, &origin)
        .await
        .map_err(api_error)?;

    repo::save_endpoint(&state.db, &endpoint)
        .await
        .map_err(api_error)?;
    repo::touch_project(&state.db, &endpoint.project_id)
        .await
        .map_err(api_error)?;

    let _ = state.events.send(AgentEvent::EndpointImported {
        endpoint_id: endpoint.id,
        project_id: endpoint.project_id,
        name: endpoint.name.clone(),
    });
    tracing::info!(
        "[agent] cURL 已导入为接口 {} {}（项目 {}）",
        endpoint.method.as_str(),
        endpoint.path,
        project.name
    );

    Ok(Json(ImportCurlResult {
        endpoint_id: endpoint.id,
        project_id: endpoint.project_id,
        name: std::mem::take(&mut endpoint.name),
        method: endpoint.method.as_str().to_string(),
        path: std::mem::take(&mut endpoint.path),
        base_url,
        warning,
    }))
}

// ---------------------------------------------------------------------------
// Java 方法实时调试（miyo-java 协议；发现 / 读取 = Read 工具，执行 = run_java_method
// NetworkExecute 高风险门）。执行走 java_hook 单源（历史落库 + 安全策略）。
// ---------------------------------------------------------------------------
