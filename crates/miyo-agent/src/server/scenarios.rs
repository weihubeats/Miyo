//! 集成测试场景 CRUD、步骤编辑、预览与校验 API。

use super::*;

/// GET `/agent/scenarios` 列表项。
#[derive(Debug, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScenarioSummary {
    pub id: uuid::Uuid,
    pub project_id: uuid::Uuid,
    pub name: String,
    pub description: String,
    pub step_count: usize,
    /// 是否存在自定义脚本（scenario.script 非空）。
    pub has_custom_script: bool,
    pub updated_at: String,
}

impl ScenarioSummary {
    pub(super) fn from_scenario(s: &Scenario) -> Self {
        ScenarioSummary {
            id: s.id,
            project_id: s.project_id,
            name: s.name.clone(),
            description: s.description.clone(),
            step_count: s.steps.len(),
            has_custom_script: s.script.as_deref().is_some_and(|v| !v.trim().is_empty()),
            updated_at: s.updated_at.to_rfc3339(),
        }
    }
}

/// 场景步骤 + 生效请求配置（AI 写脚本的完整上下文）。
///
/// 引用式步骤 `endpointId` 有值、配置取自接口当前形态；内联步骤
/// `endpointId` 为 `None`、配置取自步骤内联请求。
#[derive(Debug, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScenarioStepDetail {
    pub endpoint_id: Option<uuid::Uuid>,
    /// 步骤名（内联步骤用步骤名；引用步骤用接口名）。
    pub step_name: Option<String>,
    pub endpoint_name: String,
    pub method: String,
    /// 接口路径 / 内联 URL 模板（含 {{var}} 占位，未做路径变量代入）。
    pub path: String,
    pub enabled: bool,
    pub extract: serde_json::Value,
    pub assertions: serde_json::Value,
    /// 执行控制（保存后原样读回——此前 get_scenario 不回显这些字段，
    /// AI 写完 waitMs / loop / condition 后读不到，误判为被静默丢弃，issue #156）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub condition: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub r#loop: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub wait_ms: Option<u64>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub parallel: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub overrides: Option<serde_json::Value>,
    /// 分支分组（按组运行时用来区分平行链路）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group: Option<String>,
    /// 生效请求规格。`includeEndpointSnapshot=false` 时省略，避免 15 步场景把每个接口的完整快照塞进上下文。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub request: Option<RequestSpec>,
}

/// GET `/agent/scenarios/{id}` 详情。
#[derive(Debug, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScenarioDetail {
    pub id: uuid::Uuid,
    pub project_id: uuid::Uuid,
    pub name: String,
    pub description: String,
    pub steps: Vec<ScenarioStepDetail>,
    /// 启用步骤将提取的变量名（链路变量，按步序去重）。
    pub chain_variables: Vec<String>,
    /// 项目变量（含 base_url——脚本里服务地址的兜底）。
    pub project_variables: std::collections::HashMap<String, String>,
    /// 当前自定义脚本；None = 未自定义（视图实时由步骤生成）。
    pub script: Option<String>,
}

/// POST `/agent/scenarios` 请求体。
///
/// 新建场景必须带 `name`；`endpointIds` 按数组顺序落为步骤（首个即链路起点的
/// 典型形态），每步默认启用、无提取 / 断言——后续用 `get_scenario` 读回、
/// 再 `save_scenario_script` 补脚本。
#[derive(Debug, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateScenarioRequest {
    /// 场景名（去空白后不得为空）。
    pub name: String,
    /// 项目 id；缺省时：仅一个项目 → 自动选中，多项目 → 报错列候选。
    #[serde(default)]
    pub project_id: Option<uuid::Uuid>,
    #[serde(default)]
    pub description: Option<String>,
    /// 分类标签（可选）。
    #[serde(default)]
    pub category: Option<String>,
    /// 按顺序作为步骤的接口 UUID 列表（可空 = 先建空场景再逐步加）。
    #[serde(default)]
    pub endpoint_ids: Vec<uuid::Uuid>,
    /// 完整步骤列表（引擎或 AI 方言；提供时优先于 endpointIds）。
    #[serde(default)]
    pub steps: Option<Vec<serde_json::Value>>,
    /// 前置步骤（主步骤之前；失败则主步骤跳过）。
    #[serde(default)]
    pub setup: Option<Vec<serde_json::Value>>,
    /// 清理步骤（主步骤结束后，失败时仍尽量执行）。
    #[serde(default)]
    pub teardown: Option<Vec<serde_json::Value>>,
    /// 缺省 true。
    #[serde(default, rename = "teardownEnabled")]
    pub teardown_enabled: Option<bool>,
    /// 单次运行变量：每次运行开始时按顺序求值一次。
    #[serde(default)]
    pub variables: Vec<miyo_core::model::ScenarioVariable>,
}

/// POST `/agent/scenarios` 响应体。
#[derive(Debug, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateScenarioResult {
    pub id: uuid::Uuid,
    pub project_id: uuid::Uuid,
    pub name: String,
    pub step_count: usize,
}

/// PUT `/agent/scenarios/{id}/script` 请求体。
#[derive(Debug, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveScenarioScriptRequest {
    /// 自定义脚本全文；null / 空 = 清除自定义（回到实时生成）。
    #[serde(default)]
    pub script: Option<String>,
}

/// PUT `/agent/scenarios/{id}/script` 响应体。
#[derive(Debug, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveScenarioScriptResult {
    pub id: uuid::Uuid,
    /// true = 已写入自定义脚本；false = 已清除。
    pub script_set: bool,
}

// ---------- 执行类 DTO（send_endpoint / run_scenario / get_endpoint） ----------

/// 把 MCP / AI 方言步骤数组归一成引擎步骤，并校验引用接口属于本项目。
pub(super) async fn normalize_incoming_steps(
    db: &SqlitePool,
    project_id: uuid::Uuid,
    raw_steps: &[serde_json::Value],
    label: &str,
) -> Result<Vec<ScenarioStep>, (StatusCode, Json<ApiErrorBody>)> {
    let mut out = Vec::with_capacity(raw_steps.len());
    for (i, raw) in raw_steps.iter().enumerate() {
        let step = normalize_step_json(raw).map_err(|e| {
            api_error(miyo_core::AppError::Validation(format!(
                "{label}第 {} 步无效：{e}",
                i + 1
            )))
        })?;
        if let Some(ep_id) = step.endpoint_id {
            match repo::get_endpoint(db, ep_id).await {
                Ok(ep) if ep.project_id == project_id => {}
                _ => {
                    return Err(api_error(miyo_core::AppError::Validation(format!(
                        "{label}第 {} 步引用的接口 {ep_id} 不存在或不属于本项目",
                        i + 1
                    ))))
                }
            }
        }
        out.push(step);
    }
    Ok(out)
}

/// POST `/agent/scenarios`：新建场景（可带初始步骤）。
///
/// 写路径：`projectId` 缺省时沿用「唯一项目自动选中」，多项目报错列候选，
/// 但**不**自动建项目（项目是用户资产，AI 随手创建会污染侧栏）。
/// 丢掉空名，修剪名字。内置变量名（`$uuid` 等）保留给引擎跳过，不在这里拒绝。
pub(super) fn normalize_run_variables(
    vars: Vec<miyo_core::model::ScenarioVariable>,
) -> Vec<miyo_core::model::ScenarioVariable> {
    vars.into_iter()
        .filter_map(|mut v| {
            let name = v.name.trim();
            if name.is_empty() {
                return None;
            }
            v.name = name.to_string();
            Some(v)
        })
        .collect()
}

pub(super) async fn create_scenario_handler(
    State(state): State<AgentState>,
    Json(body): Json<CreateScenarioRequest>,
) -> ApiResult<CreateScenarioResult> {
    ensure_tool_allowed(&state, "create_scenario").await?;
    let name = body.name.trim();
    if name.is_empty() {
        return Err(api_error(miyo_core::AppError::Validation(
            "场景名不能为空".into(),
        )));
    }
    let project = resolve_project_read(&state.db, body.project_id)
        .await
        .map_err(api_error)?;
    // 步骤引用的接口必须真实存在于同一项目：先校验再落库，
    // 避免建出指向不存在接口的「空壳步骤」（执行期才会暴露）。
    for id in &body.endpoint_ids {
        match repo::get_endpoint(&state.db, *id).await {
            Ok(ep) if ep.project_id == project.id => {}
            Ok(_) => {
                return Err(api_error(miyo_core::AppError::Validation(format!(
                    "接口 {id} 不属于项目 {}",
                    project.id
                ))))
            }
            Err(_) => {
                return Err(api_error(miyo_core::AppError::NotFound(format!(
                    "接口（{id}）"
                ))))
            }
        }
    }
    let now = chrono::Utc::now();
    // 步骤来源：steps（完整定义，AI 方言或引擎形状）优先；否则 endpointIds 顺序引用。
    let steps: Vec<ScenarioStep> = match &body.steps {
        Some(raw_steps) => normalize_incoming_steps(&state.db, project.id, raw_steps, "").await?,
        None => body
            .endpoint_ids
            .iter()
            .map(|id| ScenarioStep::referenced(*id))
            .collect(),
    };
    let setup = match &body.setup {
        Some(rows) => normalize_incoming_steps(&state.db, project.id, rows, "setup ").await?,
        None => Vec::new(),
    };
    let teardown = match &body.teardown {
        Some(rows) => normalize_incoming_steps(&state.db, project.id, rows, "teardown ").await?,
        None => Vec::new(),
    };
    // sort_order 接在该项目现有场景之后，列表里排在末尾（与手动新建一致）。
    let sort_order = repo::list_scenarios(&state.db, project.id)
        .await
        .map_err(api_error)?
        .len() as i64;
    let scenario = Scenario {
        setup,
        teardown,
        teardown_enabled: body.teardown_enabled.unwrap_or(true),
        data_sets: Vec::new(),
        variables: normalize_run_variables(body.variables),
        id: uuid::Uuid::new_v4(),
        project_id: project.id,
        name: name.to_string(),
        description: body.description.unwrap_or_default(),
        category: body.category.unwrap_or_default(),
        sort_order,
        steps,
        script: None,
        folder_id: None,
        tags: Vec::new(),
        favorite: false,
        created_at: now,
        updated_at: now,
    };
    repo::save_scenario(&state.db, &scenario)
        .await
        .map_err(api_error)?;
    Ok(Json(CreateScenarioResult {
        id: scenario.id,
        project_id: scenario.project_id,
        name: scenario.name,
        step_count: scenario.steps.len(),
    }))
}

pub(super) async fn list_scenarios_handler(
    State(state): State<AgentState>,
    Query(params): Query<std::collections::HashMap<String, String>>,
) -> ApiResult<Vec<ScenarioSummary>> {
    ensure_tool_allowed(&state, "list_scenarios").await?;
    let project_id = match params.get("projectId").filter(|s| !s.is_empty()) {
        Some(raw) => Some(raw.parse::<uuid::Uuid>().map_err(|_| {
            api_error(miyo_core::AppError::Validation(
                "projectId 不是合法 UUID".into(),
            ))
        })?),
        None => None,
    };
    let project = resolve_project_read(&state.db, project_id)
        .await
        .map_err(api_error)?;
    let scenarios = repo::list_scenarios(&state.db, project.id)
        .await
        .map_err(api_error)?;
    Ok(Json(
        scenarios
            .iter()
            .map(ScenarioSummary::from_scenario)
            .collect(),
    ))
}

#[derive(Debug, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct ScenarioDetailQuery {
    /// 缺省 true：HTTP 旧客户端仍拿到完整请求规格。MCP 默认传 false。
    #[serde(default = "default_true")]
    include_endpoint_snapshot: bool,
}

pub(super) async fn get_scenario_handler(
    State(state): State<AgentState>,
    AxumPath(id): AxumPath<uuid::Uuid>,
    Query(q): Query<ScenarioDetailQuery>,
) -> ApiResult<ScenarioDetail> {
    ensure_tool_allowed(&state, "get_scenario").await?;
    let scenario = repo::get_scenario(&state.db, id).await.map_err(api_error)?;
    let mut steps = Vec::with_capacity(scenario.steps.len());
    let mut chain_variables: Vec<String> = Vec::new();
    for step in &scenario.steps {
        // 生效请求配置：内联步骤用步骤自带请求；引用式步骤接口已删除时保留
        // 占位（AI 生成脚本可据此提示用户）。
        let (endpoint_name, method, path, request) = match (&step.request, step.endpoint_id) {
            (Some(inline), _) => (
                step.display_name().unwrap_or("内联请求").to_string(),
                inline.method.clone(),
                inline.url.clone(),
                inline.spec.clone(),
            ),
            (None, Some(endpoint_id)) => match repo::get_endpoint(&state.db, endpoint_id).await {
                Ok(ep) => (ep.name, ep.method.to_string(), ep.path, ep.request),
                Err(_) => (
                    "（接口已删除）".to_string(),
                    "GET".to_string(),
                    String::new(),
                    RequestSpec::default(),
                ),
            },
            (None, None) => (
                step.display_name().unwrap_or("（无效步骤）").to_string(),
                "GET".to_string(),
                String::new(),
                RequestSpec::default(),
            ),
        };
        if step.enabled {
            if let Some(rules) = step.extract.as_array() {
                for rule in rules {
                    if let Some(n) = rule.get("name").and_then(|v| v.as_str()) {
                        if !n.trim().is_empty() && !chain_variables.iter().any(|v| v == n) {
                            chain_variables.push(n.to_string());
                        }
                    }
                }
            }
        }
        // 生效请求配置脱敏：AI 生成脚本需要形状（方法 / 路径 / 头名），
        // 不需要真实凭据。
        let mut request = request;
        {
            let mut log = miyo_sync::redact::RedactionLog::default();
            miyo_sync::redact::redact_request_spec(&mut request, &mut log, &endpoint_name);
        }
        steps.push(ScenarioStepDetail {
            endpoint_id: step.endpoint_id,
            step_name: step.display_name().map(str::to_string),
            endpoint_name,
            method,
            path,
            enabled: step.enabled,
            extract: step.extract.clone(),
            assertions: step.assertions.clone(),
            request: q.include_endpoint_snapshot.then_some(request),
            condition: step.condition.clone(),
            r#loop: step.r#loop.clone(),
            wait_ms: step.wait_ms,
            parallel: step.parallel,
            overrides: step.overrides.clone(),
            group: step.group.clone(),
        });
    }
    let project = repo::get_project(&state.db, scenario.project_id)
        .await
        .map_err(api_error)?;
    Ok(Json(ScenarioDetail {
        id: scenario.id,
        project_id: scenario.project_id,
        name: scenario.name,
        description: scenario.description,
        steps,
        chain_variables,
        project_variables: redact_vars(&project.variables),
        script: scenario.script,
    }))
}

pub(super) async fn save_scenario_script_handler(
    State(state): State<AgentState>,
    AxumPath(id): AxumPath<uuid::Uuid>,
    Json(body): Json<SaveScenarioScriptRequest>,
) -> ApiResult<SaveScenarioScriptResult> {
    ensure_tool_allowed(&state, "save_scenario_script").await?;
    let mut scenario = repo::get_scenario(&state.db, id).await.map_err(api_error)?;
    let trimmed = body
        .script
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let script_set = trimmed.is_some();
    scenario.script = trimmed.map(String::from);
    scenario.updated_at = chrono::Utc::now();
    repo::save_scenario(&state.db, &scenario)
        .await
        .map_err(api_error)?;
    Ok(Json(SaveScenarioScriptResult { id, script_set }))
}

// ---------- 执行类（send_endpoint / run_scenario / get_endpoint） ----------

/// 步骤 JSON 归一化：接受两种方言，产出引擎形状的 [`ScenarioStep`]。
///
/// 方言 A（引擎 / 前端 `steps_json` 原生形状）：
/// `{"endpointId" | "request": {"method","url","spec"}, "extract": [{"name","from","path"}],
///   "assertions": [{"type","path","op","expected"}], "condition"/"loop"/"waitMs"/"parallel"}`
///
/// 方言 B（AI 友好形状，自动翻译）：
/// `{"extractors": [{"name","source":"response.body"|"response.header","expression","type","required"}],
///   "assertions": [{"source":"response.status"|"response.body"|"response.header","expression","operator","expected"}]}`
/// operator 映射：equals→eq、notEquals→neq、contains、notContains→not_contains、
/// greaterThan→gt、greaterThanOrEquals→gte、lessThan→lt、lessThanOrEquals→lte、
/// exists、notExists→not_exists、matches（正则）。
/// 步骤对象允许的键（camelCase / snake_case / `get_scenario` 回读别名）。
/// 未列出的键直接拒绝，避免 `stepName` 这类别名被静默丢成空步骤名。
const STEP_KEYS: &[&str] = &[
    "name",
    "stepName",
    "step_name",
    "enabled",
    "extract",
    "extractors",
    "assertions",
    "request",
    "endpointId",
    "endpoint_id",
    "condition",
    "loop",
    "repeat",
    "waitMs",
    "wait_ms",
    "parallel",
    "overrides",
    "group",
    "retry",
    "javaInvocation",
    "java_invocation",
];

pub(crate) fn normalize_step_json(v: &serde_json::Value) -> Result<ScenarioStep, String> {
    let obj = v.as_object().ok_or_else(|| "步骤必须是对象".to_string())?;
    let unknown: Vec<&str> = obj
        .keys()
        .filter(|k| !STEP_KEYS.contains(&k.as_str()))
        .map(String::as_str)
        .collect();
    if !unknown.is_empty() {
        return Err(format!(
            "步骤含未识别字段 {}。步骤名请用 name（get_scenario 返回的 stepName 也可）；overrides.headers 用 [{{\"key\",\"value\",\"enabled\"}}] 或 {{\"头名\":\"值\"}}",
            unknown.join("、")
        ));
    }
    let get = |k: &str| v.get(k);

    // ---- 名称 / 启用（stepName 是 get_scenario 的回读字段，与 name 等价）----
    let name = get("name")
        .or_else(|| get("stepName"))
        .or_else(|| get("step_name"))
        .and_then(|x| x.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    let enabled = get("enabled").and_then(|x| x.as_bool()).unwrap_or(true);
    let group = get("group")
        .and_then(|x| x.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);

    // ---- 提取：extract（引擎形状）或 extractors（AI 方言）；缺省 = 空数组
    //（引擎 TestSpec 要求序列形状，Null 会在运行期解析失败）----
    let extract = if let Some(arr) = get("extract").and_then(|x| x.as_array()) {
        // 引擎形状透传
        serde_json::Value::Array(arr.clone())
    } else if let Some(arr) = get("extractors").and_then(|x| x.as_array()) {
        let mut out = Vec::new();
        for e in arr {
            let name = e
                .get("name")
                .and_then(|x| x.as_str())
                .ok_or("extractor 缺少 name")?
                .to_string();
            let source = e
                .get("source")
                .and_then(|x| x.as_str())
                .unwrap_or("response.body");
            let expression = e
                .get("expression")
                .and_then(|x| x.as_str())
                .ok_or("extractor 缺少 expression")?
                .to_string();
            let from = match source {
                "response.body" => "body",
                "response.header" | "response.headers" => "header",
                "response.status" => {
                    return Err(format!(
                        "extractor「{name}」source=response.status 不支持提取——请改用断言（source=response.status）"
                    ))
                }
                other => return Err(format!("extractor source 不支持：{other}")),
            };
            let mut item = serde_json::json!({"name": name, "from": from, "path": expression});
            if e.get("required").and_then(|x| x.as_bool()).unwrap_or(false) {
                // required 透传为标记（校验与运行预检读取）。
                item["required"] = serde_json::Value::Bool(true);
            }
            out.push(item);
        }
        serde_json::Value::Array(out)
    } else {
        serde_json::Value::Array(Vec::new())
    };

    // ---- 断言：引擎形状或 AI 方言 ----
    let assertions = if let Some(arr) = get("assertions").and_then(|x| x.as_array()) {
        // 引擎形状：元素含 "type" 字段；AI 方言：元素含 "source"/"operator"。
        let mut out = Vec::new();
        for a in arr {
            let is_engine = a.get("type").is_some();
            if is_engine {
                out.push(a.clone());
                continue;
            }
            let source = a
                .get("source")
                .and_then(|x| x.as_str())
                .unwrap_or("response.status");
            let operator = a
                .get("operator")
                .or_else(|| a.get("op"))
                .and_then(|x| x.as_str())
                .unwrap_or("equals");
            let op = match operator {
                "equals" | "eq" => "eq",
                "notEquals" | "neq" => "neq",
                "contains" => "contains",
                "notContains" => "not_contains",
                "greaterThan" => "gt",
                "greaterThanOrEquals" => "gte",
                "lessThan" => "lt",
                "lessThanOrEquals" => "lte",
                "exists" => "exists",
                "notExists" => "not_exists",
                "matches" | "regex" => "matches",
                "empty" => "empty",
                "notEmpty" => "not_empty",
                other => return Err(format!("断言 operator 不支持：{other}")),
            };
            let (r#type, path) = match source {
                "response.status" => ("status", None),
                "response.body" => (
                    "jsonpath",
                    Some(
                        a.get("expression")
                            .and_then(|x| x.as_str())
                            .ok_or("断言 source=response.body 需要 expression（JSONPath）")?,
                    ),
                ),
                "response.header" | "response.headers" => (
                    "header",
                    Some(
                        a.get("expression")
                            .and_then(|x| x.as_str())
                            .ok_or("断言 source=response.header 需要 expression（Header 名）")?,
                    ),
                ),
                "performance" | "response.time" => ("response_time_ms", None),
                other => return Err(format!("断言 source 不支持：{other}")),
            };
            let mut item = serde_json::json!({"type": r#type, "op": op});
            if let Some(p) = path {
                item["path"] = serde_json::Value::String(p.to_string());
            }
            if let Some(exp) = a.get("expected") {
                if !exp.is_null() {
                    item["expected"] = exp.clone();
                }
            }
            if let Some(nm) = a.get("name").and_then(|x| x.as_str()) {
                if !nm.is_empty() {
                    item["name"] = serde_json::Value::String(nm.to_string());
                }
            }
            out.push(item);
        }
        serde_json::Value::Array(out)
    } else {
        serde_json::Value::Array(Vec::new())
    };

    // ---- 内联请求 / 接口引用 ----
    let request = match get("request") {
        Some(r) if !r.is_null() => {
            let method = r
                .get("method")
                .and_then(|x| x.as_str())
                .unwrap_or("GET")
                .to_uppercase();
            let url = r
                .get("url")
                .and_then(|x| x.as_str())
                .ok_or("内联请求缺少 url")?
                .to_string();
            let spec = r
                .get("spec")
                .cloned()
                .map(serde_json::from_value::<RequestSpec>)
                .transpose()
                .map_err(|e| format!("内联请求 spec 无效：{e}"))?
                .unwrap_or_default();
            Some(miyo_core::model::ScenarioInlineRequest { method, url, spec })
        }
        _ => None,
    };
    let endpoint_id = match get("endpointId").or_else(|| get("endpoint_id")) {
        Some(x) if !x.is_null() => Some(
            x.as_str()
                .ok_or("endpointId 必须是 UUID 字符串")?
                .parse::<uuid::Uuid>()
                .map_err(|_| "endpointId 不是合法 UUID")?,
        ),
        _ => None,
    };
    let java_invocation = match get("javaInvocation").or_else(|| get("java_invocation")) {
        Some(j) if !j.is_null() => Some(
            serde_json::from_value::<miyo_core::model::ScenarioJavaInvocation>(j.clone())
                .map_err(|e| format!("javaInvocation 无效：{e}"))?,
        ),
        _ => None,
    };
    if request.is_none() && endpoint_id.is_none() && java_invocation.is_none() {
        return Err("步骤既无 request（内联请求）也无 endpointId（接口引用）".into());
    }
    let overrides = match get("overrides") {
        Some(ov) if !ov.is_null() => Some(normalize_overrides(ov)?),
        _ => None,
    };

    // ---- 执行控制（条件 / 循环 / 等待 / 并行）----
    let condition = match get("condition") {
        Some(c) if !c.is_null() => Some(
            serde_json::from_value::<miyo_test::config::StepCondition>(c.clone())
                .map_err(|e| format!("condition 无效：{e}"))?,
        ),
        _ => None,
    };
    let r#loop = match get("loop").or_else(|| get("repeat")) {
        Some(l) if !l.is_null() => Some(
            serde_json::from_value::<miyo_test::config::StepLoop>(l.clone())
                .map_err(|e| format!("loop 无效：{e}"))?,
        ),
        _ => None,
    };
    let wait_ms = get("waitMs")
        .or_else(|| get("wait_ms"))
        .and_then(|x| x.as_u64())
        .map(|w| w.min(miyo_test::config::StepLoop::MAX_INTERVAL_MS));
    let parallel = get("parallel").and_then(|x| x.as_bool()).unwrap_or(false);

    let retry = match get("retry") {
        Some(r) if !r.is_null() => Some(
            serde_json::from_value::<miyo_core::model::StepRetry>(r.clone())
                .map_err(|e| format!("retry 无效：{e}"))?,
        ),
        _ => None,
    };

    Ok(ScenarioStep {
        endpoint_id,
        enabled,
        extract,
        assertions,
        name,
        request,
        java_invocation,
        condition: condition.map(|c| serde_json::to_value(c).unwrap_or(serde_json::Value::Null)),
        r#loop: r#loop.map(|l| serde_json::to_value(l).unwrap_or(serde_json::Value::Null)),
        wait_ms,
        parallel,
        retry,
        overrides,
        group,
    })
}

/// PUT `/agent/scenarios/{id}`：更新场景基本配置与步骤（整体覆盖语义，
/// 字段缺省保留原值；steps 提供时整体替换）。
#[derive(Debug, serde::Deserialize)]
pub struct UpdateScenarioRequest {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub category: Option<String>,
    /// 步骤数组（引擎或 AI 方言，normalize_step_json 归一）；提供即整体替换。
    #[serde(default)]
    pub steps: Option<Vec<serde_json::Value>>,
    #[serde(default)]
    pub setup: Option<Vec<serde_json::Value>>,
    #[serde(default)]
    pub teardown: Option<Vec<serde_json::Value>>,
    #[serde(default, rename = "teardownEnabled")]
    pub teardown_enabled: Option<bool>,
    /// 提供则整体替换单次运行变量。
    #[serde(default)]
    pub variables: Option<Vec<miyo_core::model::ScenarioVariable>>,
}

#[derive(Debug, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateScenarioResult {
    pub scenario_id: uuid::Uuid,
    pub step_count: usize,
}

pub(super) async fn update_scenario_handler(
    State(state): State<AgentState>,
    AxumPath(id): AxumPath<uuid::Uuid>,
    Json(body): Json<UpdateScenarioRequest>,
) -> ApiResult<UpdateScenarioResult> {
    ensure_tool_allowed(&state, "update_scenario").await?;
    let mut scenario = repo::get_scenario(&state.db, id).await.map_err(api_error)?;
    if let Some(n) = &body.name {
        let n = n.trim();
        if n.is_empty() {
            return Err(api_error(miyo_core::AppError::Validation(
                "场景名不能为空".into(),
            )));
        }
        scenario.name = n.to_string();
    }
    if let Some(d) = &body.description {
        scenario.description = d.clone();
    }
    if let Some(c) = &body.category {
        scenario.category = c.trim().to_string();
    }
    if let Some(steps) = &body.steps {
        scenario.steps =
            normalize_incoming_steps(&state.db, scenario.project_id, steps, "").await?;
    }
    if let Some(setup) = &body.setup {
        scenario.setup =
            normalize_incoming_steps(&state.db, scenario.project_id, setup, "setup ").await?;
    }
    if let Some(teardown) = &body.teardown {
        scenario.teardown =
            normalize_incoming_steps(&state.db, scenario.project_id, teardown, "teardown ").await?;
    }
    if let Some(enabled) = body.teardown_enabled {
        scenario.teardown_enabled = enabled;
    }
    if let Some(variables) = body.variables {
        scenario.variables = normalize_run_variables(variables);
    }
    scenario.updated_at = chrono::Utc::now();
    repo::save_scenario(&state.db, &scenario)
        .await
        .map_err(api_error)?;
    Ok(Json(UpdateScenarioResult {
        scenario_id: id,
        step_count: scenario.steps.len(),
    }))
}

/// DELETE `/agent/scenarios/{id}`：删除场景（运行历史随 FK 一并清理，
/// 响应中带被删历史条数供确认）。
#[derive(Debug, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeleteScenarioResult {
    pub scenario_id: uuid::Uuid,
    pub deleted_runs: i64,
}

pub(super) async fn delete_scenario_handler(
    State(state): State<AgentState>,
    AxumPath(id): AxumPath<uuid::Uuid>,
) -> ApiResult<DeleteScenarioResult> {
    ensure_tool_allowed(&state, "delete_scenario").await?;
    // 先取历史条数（删除后不可再查）：COUNT(*) 免把全部历史 JSON 拉进内存。
    let deleted_runs = repo::count_scenario_runs(&state.db, id)
        .await
        .map_err(api_error)?;
    repo::delete_scenario(&state.db, id)
        .await
        .map_err(api_error)?;
    Ok(Json(DeleteScenarioResult {
        scenario_id: id,
        deleted_runs,
    }))
}

/// POST `/agent/scenarios/{id}/steps`：追加步骤（index 缺省 = 末尾）。
#[derive(Debug, serde::Deserialize)]
pub struct AddStepRequest {
    /// 步骤定义（引擎或 AI 方言）。
    pub step: serde_json::Value,
    /// 插入位次（0-based；缺省 = 末尾）。
    #[serde(default)]
    pub index: Option<usize>,
}

#[derive(Debug, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StepMutationResult {
    pub scenario_id: uuid::Uuid,
    /// 操作后步骤总数。
    pub step_count: usize,
    /// 操作位次（0-based）。
    pub index: usize,
}

pub(super) async fn add_scenario_step_handler(
    State(state): State<AgentState>,
    AxumPath(id): AxumPath<uuid::Uuid>,
    Json(body): Json<AddStepRequest>,
) -> ApiResult<StepMutationResult> {
    ensure_tool_allowed(&state, "add_scenario_step").await?;
    let mut scenario = repo::get_scenario(&state.db, id).await.map_err(api_error)?;
    let step = normalize_step_json(&body.step)
        .map_err(|e| api_error(miyo_core::AppError::Validation(format!("步骤无效：{e}"))))?;
    if let Some(ep_id) = step.endpoint_id {
        match repo::get_endpoint(&state.db, ep_id).await {
            Ok(ep) if ep.project_id == scenario.project_id => {}
            _ => {
                return Err(api_error(miyo_core::AppError::Validation(format!(
                    "引用的接口 {ep_id} 不存在或不属于本项目"
                ))))
            }
        }
    }
    let index = body
        .index
        .unwrap_or(scenario.steps.len())
        .min(scenario.steps.len());
    scenario.steps.insert(index, step);
    scenario.updated_at = chrono::Utc::now();
    repo::save_scenario(&state.db, &scenario)
        .await
        .map_err(api_error)?;
    Ok(Json(StepMutationResult {
        scenario_id: id,
        step_count: scenario.steps.len(),
        index,
    }))
}

pub(super) async fn update_scenario_step_handler(
    State(state): State<AgentState>,
    AxumPath((id, index)): AxumPath<(uuid::Uuid, usize)>,
    Json(body): Json<serde_json::Value>,
) -> ApiResult<StepMutationResult> {
    ensure_tool_allowed(&state, "update_scenario_step").await?;
    let mut scenario = repo::get_scenario(&state.db, id).await.map_err(api_error)?;
    if index >= scenario.steps.len() {
        return Err(api_error(miyo_core::AppError::NotFound(format!(
            "步骤位次 {index} 越界（共 {} 步）",
            scenario.steps.len()
        ))));
    }
    let step = normalize_step_json(&body)
        .map_err(|e| api_error(miyo_core::AppError::Validation(format!("步骤无效：{e}"))))?;
    if let Some(ep_id) = step.endpoint_id {
        match repo::get_endpoint(&state.db, ep_id).await {
            Ok(ep) if ep.project_id == scenario.project_id => {}
            _ => {
                return Err(api_error(miyo_core::AppError::Validation(format!(
                    "引用的接口 {ep_id} 不存在或不属于本项目"
                ))))
            }
        }
    }
    scenario.steps[index] = step;
    scenario.updated_at = chrono::Utc::now();
    repo::save_scenario(&state.db, &scenario)
        .await
        .map_err(api_error)?;
    Ok(Json(StepMutationResult {
        scenario_id: id,
        step_count: scenario.steps.len(),
        index,
    }))
}

pub(super) async fn delete_scenario_step_handler(
    State(state): State<AgentState>,
    AxumPath((id, index)): AxumPath<(uuid::Uuid, usize)>,
) -> ApiResult<StepMutationResult> {
    ensure_tool_allowed(&state, "delete_scenario_step").await?;
    let mut scenario = repo::get_scenario(&state.db, id).await.map_err(api_error)?;
    if index >= scenario.steps.len() {
        return Err(api_error(miyo_core::AppError::NotFound(format!(
            "步骤位次 {index} 越界（共 {} 步）",
            scenario.steps.len()
        ))));
    }
    scenario.steps.remove(index);
    scenario.updated_at = chrono::Utc::now();
    repo::save_scenario(&state.db, &scenario)
        .await
        .map_err(api_error)?;
    Ok(Json(StepMutationResult {
        scenario_id: id,
        step_count: scenario.steps.len(),
        index,
    }))
}

// ---------- MCP 集成测试升级：校验 / 运行结果 / 失败分析 ----------

/// 校验问题项（可多条一次性返回）。
#[derive(Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ValidateIssue {
    /// 稳定错误码（VARIABLE_NOT_FOUND / VARIABLE_USED_BEFORE_DEFINED /
    /// STEP_INVALID_URL / STEP_INVALID_ASSERT / STEP_INVALID_CONDITION /
    /// STEP_INVALID_LOOP / ENDPOINT_NOT_FOUND…）。
    pub code: String,
    pub message: String,
    /// 关联步骤位次（0-based；场景级问题为 None）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub step_index: Option<usize>,
}

/// 校验报告。
#[derive(Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ValidateReport {
    pub valid: bool,
    pub errors: Vec<ValidateIssue>,
    pub warnings: Vec<ValidateIssue>,
    /// 写操作步骤（POST/PUT/PATCH/DELETE）——副作用提示。
    pub side_effect_steps: Vec<String>,
    /// 有副作用时的幂等键建议文本。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub idempotency_hint: Option<String>,
}

/// GET `/agent/scenarios/{id}/runs`：场景运行历史摘要（不含响应正文）。
pub(super) async fn list_scenario_runs_handler(
    State(state): State<AgentState>,
    AxumPath(id): AxumPath<uuid::Uuid>,
    Query(q): Query<std::collections::HashMap<String, String>>,
) -> ApiResult<serde_json::Value> {
    ensure_tool_allowed(&state, "list_scenario_runs").await?;
    let _scenario = repo::get_scenario(&state.db, id).await.map_err(api_error)?;
    let limit = q
        .get("limit")
        .and_then(|s| s.parse::<i64>().ok())
        .unwrap_or(20)
        .clamp(1, 100);
    let rows = repo::list_scenario_run_summaries(&state.db, id, limit)
        .await
        .map_err(api_error)?;
    let runs: Vec<serde_json::Value> = rows
        .into_iter()
        .map(|r| {
            serde_json::json!({
                "runId": r.id,
                "scenarioId": r.scenario_id,
                "environmentId": r.environment_id,
                "finishedAt": r.finished_at.to_rfc3339(),
                "durationMs": r.duration_ms,
                "totalSteps": r.total_steps,
                "passed": r.ok_count,
                "failed": r.fail_count,
                "skipped": r.skipped_count,
                "cancelled": r.cancelled,
                "stoppedOnFailure": r.stopped_on_failure,
                "ok": r.fail_count == 0 && !r.cancelled,
            })
        })
        .collect();
    Ok(Json(serde_json::json!({ "scenarioId": id, "runs": runs })))
}

#[derive(Debug, Default, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct PreviewScenarioRequest {
    #[serde(default)]
    environment_id: Option<uuid::Uuid>,
    #[serde(default)]
    variables: Option<std::collections::HashMap<String, String>>,
    #[serde(default)]
    step_indices: Option<Vec<usize>>,
    #[serde(default)]
    start_from_step: Option<usize>,
    #[serde(default)]
    groups: Option<Vec<String>>,
}

/// POST `/agent/scenarios/{id}/preview`：渲染每步最终请求，不发 HTTP。
pub(super) async fn preview_scenario_handler(
    State(state): State<AgentState>,
    AxumPath(id): AxumPath<uuid::Uuid>,
    body: Option<Json<PreviewScenarioRequest>>,
) -> ApiResult<serde_json::Value> {
    ensure_tool_allowed(&state, "preview_scenario").await?;
    let preview = body.map(|Json(v)| v).unwrap_or_default();
    let filter = RunScenarioRequest {
        environment_id: preview.environment_id,
        variables: preview.variables.clone(),
        step_indices: preview.step_indices.clone(),
        start_from_step: preview.start_from_step,
        groups: preview.groups.clone(),
        ..RunScenarioRequest::default()
    };
    let scenario = repo::get_scenario(&state.db, id).await.map_err(api_error)?;
    validate_step_filter(scenario.steps.len(), &filter).map_err(api_error)?;
    let vars = merged_variables(
        &state.db,
        scenario.project_id,
        preview.environment_id,
        preview.variables,
    )
    .await
    .map_err(api_error)?;
    let global_params = repo::get_global_params(&state.db)
        .await
        .map_err(api_error)?;
    let mut steps = Vec::new();
    for (idx, step) in scenario.steps.iter().enumerate() {
        if !step.enabled {
            continue;
        }
        let selected = step_is_selected(idx, step.group.as_deref(), &filter);
        if !selected {
            steps.push(serde_json::json!({
                "index": idx,
                "stepName": step.display_name(),
                "group": step.group,
                "selected": false,
            }));
            continue;
        }
        let (endpoint, mut url_template, base_source) = match (&step.request, step.endpoint_id) {
            (Some(inline), _) => {
                let method = inline
                    .method
                    .parse::<miyo_core::model::HttpMethod>()
                    .map_err(|_| {
                        api_error(miyo_core::AppError::Validation(format!(
                            "第 {} 步的 HTTP 方法无效（{}）",
                            idx + 1,
                            inline.method
                        )))
                    })?;
                let ep = Endpoint {
                    id: uuid::Uuid::new_v4(),
                    project_id: scenario.project_id,
                    folder_id: None,
                    name: step.display_name().unwrap_or("内联步骤").to_string(),
                    method,
                    path: inline.url.clone(),
                    description: String::new(),
                    status: miyo_core::model::EndpointStatus::Developing,
                    sort_order: idx as i64,
                    request: inline.spec.clone(),
                    created_at: scenario.created_at,
                    updated_at: scenario.updated_at,
                };
                (ep, inline.url.clone(), "inline")
            }
            (None, Some(endpoint_id)) => {
                let ep = repo::get_endpoint(&state.db, endpoint_id)
                    .await
                    .map_err(|_| {
                        api_error(miyo_core::AppError::Validation(format!(
                            "第 {} 步引用的接口不存在（{endpoint_id}）",
                            idx + 1
                        )))
                    })?;
                let url = url_template_for(&ep);
                (ep, url, "endpoint")
            }
            _ => {
                return Err(api_error(miyo_core::AppError::Validation(format!(
                    "第 {} 步既无接口引用也无内联请求",
                    idx + 1
                ))))
            }
        };
        if let Some(u) = step
            .overrides
            .as_ref()
            .and_then(|ov| ov.get("url").and_then(|v| v.as_str()))
        {
            url_template = u.to_string();
        }
        let original_headers: Vec<String> = endpoint
            .request
            .headers
            .iter()
            .map(|h| h.key.clone())
            .collect();
        let original_params: Vec<String> = endpoint
            .request
            .params
            .iter()
            .map(|h| h.key.clone())
            .collect();
        let materialized = miyo_test::materialize::materialize_step(
            miyo_test::materialize::StepMaterialInput {
                endpoint: endpoint.clone(),
                url_template: url_template.clone(),
                extract_json: serde_json::json!([]),
                assertions_json: serde_json::json!([]),
                condition_json: None,
                loop_json: None,
                retry: None,
                enabled: true,
                wait_ms: None,
                parallel: false,
                overrides_json: step.overrides.clone(),
                auto_idempotency_key: None,
                step_label: format!("第 {} 步", idx + 1),
                java_invocation: step.java_invocation.clone(),
            },
            &global_params,
            &vars,
        )
        .map_err(|e| api_error(miyo_core::AppError::Validation(e)))?;
        let (mut spec, url) = miyo_core::prepare_rendered(
            &materialized.spec_template,
            &materialized.url_template,
            &vars,
        );
        {
            let mut log = miyo_sync::redact::RedactionLog::default();
            miyo_sync::redact::redact_request_spec(&mut spec, &mut log, &endpoint.name);
        }
        let url_source = if step
            .overrides
            .as_ref()
            .and_then(|ov| ov.get("url"))
            .is_some()
        {
            "override"
        } else {
            base_source
        };
        let body_source = if step
            .overrides
            .as_ref()
            .and_then(|ov| ov.get("body"))
            .is_some_and(|v| !v.is_null())
        {
            "override"
        } else if matches!(spec.body, miyo_core::model::BodySpec::None) {
            "none"
        } else {
            base_source
        };
        let body_text = match &spec.body {
            miyo_core::model::BodySpec::Json { raw } | miyo_core::model::BodySpec::Text { raw } => {
                Some(raw.clone())
            }
            miyo_core::model::BodySpec::None => None,
            other => Some(serde_json::to_string(other).unwrap_or_default()),
        };
        let header_rows: Vec<serde_json::Value> = spec
            .headers
            .iter()
            .filter(|h| h.enabled)
            .map(|h| {
                serde_json::json!({
                    "key": h.key,
                    "value": h.value,
                    "source": preview_kv_source("headers", &h.key, step.overrides.as_ref(), &original_headers, base_source),
                })
            })
            .collect();
        let query_rows: Vec<serde_json::Value> = spec
            .params
            .iter()
            .filter(|h| h.enabled)
            .map(|h| {
                serde_json::json!({
                    "key": h.key,
                    "value": h.value,
                    "source": preview_kv_source("params", &h.key, step.overrides.as_ref(), &original_params, base_source),
                })
            })
            .collect();
        let mut unresolved = Vec::new();
        let scan = format!(
            "{url} {} {}",
            body_text.clone().unwrap_or_default(),
            spec.headers
                .iter()
                .chain(spec.params.iter())
                .map(|h| h.value.clone())
                .collect::<Vec<_>>()
                .join(" ")
        );
        for name in miyo_core::collect_var_refs(&scan) {
            unresolved.push(format!("{{{{{name}}}}}"));
        }
        for name in miyo_core::collect_dollar_refs(&scan) {
            unresolved.push(format!("{{{{{name}}}}}"));
        }
        let (body_out, body_truncated) = match &body_text {
            Some(raw) => {
                let (b, t) = truncate_utf8(raw, STEP_BODY_LIMIT);
                (Some(b), t)
            }
            None => (None, false),
        };
        steps.push(serde_json::json!({
            "index": idx,
            "stepName": step.display_name().unwrap_or(endpoint.name.as_str()),
            "endpointName": endpoint.name,
            "group": step.group,
            "selected": true,
            "method": endpoint.method.as_str(),
            "url": redact_url(&url),
            "urlSource": url_source,
            "headers": header_rows,
            "query": query_rows,
            "body": body_out,
            "bodyTruncated": body_truncated,
            "bodySource": body_source,
            "unresolvedPlaceholders": unresolved,
        }));
    }
    Ok(Json(serde_json::json!({
        "scenarioId": scenario.id,
        "scenarioName": scenario.name,
        "dryRun": true,
        "builtinVariables": miyo_core::BUILTIN_CATALOG,
        "steps": steps,
    })))
}

pub(super) fn preview_kv_source(
    field: &str,
    key: &str,
    overrides: Option<&serde_json::Value>,
    original_keys: &[String],
    base_source: &str,
) -> String {
    let overridden = overrides
        .and_then(|ov| ov.get(field))
        .and_then(|v| v.as_array())
        .is_some_and(|rows| {
            rows.iter().any(|row| {
                row.get("key").and_then(|k| k.as_str()).is_some_and(|k| {
                    if field == "headers" {
                        k.eq_ignore_ascii_case(key)
                    } else {
                        k == key
                    }
                })
            })
        });
    if overridden {
        return "override".into();
    }
    let from_base = original_keys.iter().any(|k| {
        if field == "headers" {
            k.eq_ignore_ascii_case(key)
        } else {
            k == key
        }
    });
    if from_base {
        base_source.to_string()
    } else {
        "global".into()
    }
}

/// GET `/agent/scenarios/{id}/validate?environmentId=`：运行前校验。
///
/// 检查：项目 / 环境存在性、步骤配置完整性（内联 URL / 方法 / 断言 /
/// 条件 / 循环）、变量引用分析（缺失 / 先引用后定义）、写操作清单。
pub(super) async fn validate_scenario_handler(
    State(state): State<AgentState>,
    AxumPath(id): AxumPath<uuid::Uuid>,
    Query(q): Query<EnvQuery>,
) -> ApiResult<ValidateReport> {
    ensure_tool_allowed(&state, "validate_scenario").await?;
    let scenario = repo::get_scenario(&state.db, id).await.map_err(api_error)?;
    let project = repo::get_project(&state.db, scenario.project_id)
        .await
        .map_err(api_error)?;

    let mut errors: Vec<ValidateIssue> = Vec::new();
    let mut warnings: Vec<ValidateIssue> = Vec::new();

    // ---- 环境变量池（合并口径：环境 > 项目；base_url 注入）----
    let env = match q.project_id_env() {
        Some(env_id) => match repo::get_environment(&state.db, env_id).await {
            Ok(e) if e.project_id == scenario.project_id => Some(e),
            Ok(_) => {
                errors.push(ValidateIssue {
                    code: "ENVIRONMENT_NOT_FOUND".into(),
                    message: format!("环境 {env_id} 不属于本项目"),
                    step_index: None,
                });
                None
            }
            Err(_) => {
                errors.push(ValidateIssue {
                    code: "ENVIRONMENT_NOT_FOUND".into(),
                    message: format!("环境（{env_id}）不存在"),
                    step_index: None,
                });
                None
            }
        },
        None => None,
    };
    let mut available: std::collections::HashSet<String> =
        project.variables.keys().cloned().collect();
    if let Some(e) = &env {
        for v in e.variables.iter().filter(|v| v.enabled) {
            available.insert(v.key.clone());
        }
        if !e.base_url.trim().is_empty() {
            available.insert("base_url".into());
        }
    } else if !project.variables.contains_key("base_url") {
        // 无环境时 base_url 可能来自全局变量；不在则引用会字面量发送。
    }
    for v in &scenario.variables {
        let name = v.name.trim();
        if !name.is_empty() && !miyo_core::is_known_builtin(name) {
            available.insert(name.to_string());
        }
    }

    // ---- 逐步检查 ----
    let mut produced_later: Vec<std::collections::HashSet<String>> =
        vec![Default::default(); scenario.steps.len() + 1];
    for (i, s) in scenario.steps.iter().enumerate() {
        if !s.enabled {
            continue;
        }
        if let Some(rules) = s.extract.as_array() {
            for r in rules {
                if let Some(n) = r.get("name").and_then(|v| v.as_str()) {
                    if !n.trim().is_empty() {
                        // 记录「第 i 步产出」——先引用后定义判定用。
                        produced_later[i].insert(n.trim().to_string());
                    }
                }
            }
        }
    }

    for (i, s) in scenario.steps.iter().enumerate() {
        if !s.enabled {
            continue;
        }
        // ---- 步骤配置完整性 ----
        if let Some(inline) = &s.request {
            if inline.url.trim().is_empty() {
                errors.push(ValidateIssue {
                    code: "STEP_INVALID_URL".into(),
                    message: "内联请求 URL 为空".into(),
                    step_index: Some(i),
                });
            } else {
                let lower = inline.url.to_lowercase();
                let scheme_ok = lower.starts_with("http://")
                    || lower.starts_with("https://")
                    || lower.starts_with("{{");
                if !scheme_ok {
                    errors.push(ValidateIssue {
                        code: "STEP_INVALID_URL".into(),
                        message: format!(
                            "URL 需以 http(s):// 或 {{base_url}} 开头（当前：{}）",
                            inline.url
                        ),
                        step_index: Some(i),
                    });
                }
            }
            if let Err(e) = inline.method.parse::<miyo_core::model::HttpMethod>() {
                errors.push(ValidateIssue {
                    code: "STEP_INVALID_METHOD".into(),
                    message: format!("HTTP 方法无效：{e}"),
                    step_index: Some(i),
                });
            }
        }
        // 提取规则：body 提取的 JSONPath 可解析性。
        if let Some(rules) = s.extract.as_array() {
            for r in rules {
                let from = r.get("from").and_then(|v| v.as_str()).unwrap_or("body");
                let path = r.get("path").and_then(|v| v.as_str()).unwrap_or("");
                if path.trim().is_empty() {
                    errors.push(ValidateIssue {
                        code: "STEP_INVALID_EXTRACT".into(),
                        message: "提取规则 path 为空".into(),
                        step_index: Some(i),
                    });
                    continue;
                }
                if from == "body" {
                    // 可解析性检查：JSONPath 语法错误在运行期表现为「无匹配」，
                    // 校验期提前拦截（合法但无匹配是正常业务情形，不报错）。
                    // 非法路径在 query 时返回 Err（合法但无匹配返回 Ok(空)）。
                    if serde_json::json!({}).query(path).is_err() {
                        errors.push(ValidateIssue {
                            code: "STEP_INVALID_EXTRACT".into(),
                            message: format!("JSONPath「{path}」无效"),
                            step_index: Some(i),
                        });
                    }
                }
            }
        }
        // 断言：类型 / 算子 / JSONPath。
        if let Some(rules) = s.assertions.as_array() {
            for a in rules {
                let r#type = a.get("type").and_then(|v| v.as_str()).unwrap_or("");
                let op = a.get("op").and_then(|v| v.as_str()).unwrap_or("eq");
                const TYPES: &[&str] = &[
                    "status",
                    "header",
                    "body",
                    "jsonpath",
                    "response_time_ms",
                    "graphql_errors",
                    "length",
                ];
                if !TYPES.contains(&r#type) {
                    errors.push(ValidateIssue {
                        code: "STEP_INVALID_ASSERT".into(),
                        message: format!("断言类型不支持：{type}"),
                        step_index: Some(i),
                    });
                    continue;
                }
                if matches!(r#type, "jsonpath" | "header" | "length")
                    && a.get("path")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .is_empty()
                {
                    errors.push(ValidateIssue {
                        code: "STEP_INVALID_ASSERT".into(),
                        message: format!("断言类型 {type} 需要 path"),
                        step_index: Some(i),
                    });
                    continue;
                }
                if r#type == "jsonpath" {
                    let p = a.get("path").and_then(|v| v.as_str()).unwrap_or("");
                    if serde_json::json!({}).query(p).is_err() {
                        errors.push(ValidateIssue {
                            code: "STEP_INVALID_ASSERT".into(),
                            message: format!("断言 JSONPath「{p}」无效"),
                            step_index: Some(i),
                        });
                    }
                }
                let _ = op;
            }
        }
        // 条件 / 循环合法性。
        if let Some(c) = &s.condition {
            let parsed = serde_json::from_value::<miyo_test::config::StepCondition>(c.clone());
            match parsed {
                Ok(c) if c.is_valid() => {}
                _ => errors.push(ValidateIssue {
                    code: "STEP_INVALID_CONDITION".into(),
                    message: "执行条件配置无效（source/name/op 组合不合法）".into(),
                    step_index: Some(i),
                }),
            }
        }
        if let Some(l) = &s.r#loop {
            let parsed = serde_json::from_value::<miyo_test::config::StepLoop>(l.clone());
            match parsed {
                Ok(l) if l.is_valid() => {}
                Ok(l) => {
                    // while 的 source / expression 用法错误报真实原因（issue #156）
                    let message = l.while_problem().unwrap_or_else(|| {
                        "循环配置无效（mode/count/while_condition 组合不合法）".into()
                    });
                    errors.push(ValidateIssue {
                        code: "STEP_INVALID_LOOP".into(),
                        message,
                        step_index: Some(i),
                    });
                }
                Err(e) => errors.push(ValidateIssue {
                    code: "STEP_INVALID_LOOP".into(),
                    message: format!("循环配置无效：{e}"),
                    step_index: Some(i),
                }),
            }
        }
        // ---- 变量引用分析 ----
        let mut refs: Vec<String> = Vec::new();
        match (&s.request, s.endpoint_id) {
            (Some(inline), _) => {
                refs.extend(miyo_core::collect_var_refs(&inline.url));
                for kv in inline
                    .spec
                    .params
                    .iter()
                    .chain(inline.spec.headers.iter())
                    .chain(inline.spec.path_variables.iter())
                {
                    refs.extend(miyo_core::collect_var_refs(&kv.value));
                }
                match &inline.spec.body {
                    miyo_core::model::BodySpec::Json { raw }
                    | miyo_core::model::BodySpec::Text { raw } => {
                        refs.extend(miyo_core::collect_var_refs(raw));
                    }
                    miyo_core::model::BodySpec::UrlEncoded { fields } => {
                        for f in fields {
                            refs.extend(miyo_core::collect_var_refs(&f.value));
                        }
                    }
                    _ => {}
                }
            }
            (None, Some(ep_id)) => {
                if let Ok(ep) = repo::get_endpoint(&state.db, ep_id).await {
                    refs.extend(miyo_core::collect_var_refs(&ep.path));
                    for kv in ep
                        .request
                        .params
                        .iter()
                        .chain(ep.request.headers.iter())
                        .chain(ep.request.path_variables.iter())
                    {
                        refs.extend(miyo_core::collect_var_refs(&kv.value));
                    }
                } else {
                    errors.push(ValidateIssue {
                        code: "ENDPOINT_NOT_FOUND".into(),
                        message: format!("引用的接口（{ep_id}）不存在"),
                        step_index: Some(i),
                    });
                }
            }
            (None, None) => {}
        }
        for a in s.assertions.as_array().into_iter().flatten() {
            if let Some(v) = a.get("expected").and_then(|v| v.as_str()) {
                refs.extend(miyo_core::collect_var_refs(v));
            }
        }
        if let Some(c) = &s.condition {
            if c.get("source").and_then(|v| v.as_str()) != Some("prevStatus") {
                if let Some(n) = c.get("name").and_then(|v| v.as_str()) {
                    refs.push(n.to_string());
                }
            }
        }
        refs.sort();
        refs.dedup();

        // 运行期注入变量（runtimeVariables）：运行开始即存在，任何步骤引用
        // 都合法——不再报 VARIABLE_NOT_FOUND / VARIABLE_USED_BEFORE_DEFINED。
        let runtime_vars: std::collections::HashSet<&str> = q
            .runtime_variables
            .split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .collect();

        // 可用集合：静态变量 + 本步之前的提取产出。
        let mut avail_now = available.clone();
        for earlier in produced_later.iter().take(i) {
            avail_now.extend(earlier.iter().cloned());
        }
        for r in refs {
            if avail_now.contains(&r) || r == "base_url" {
                continue;
            }
            if runtime_vars.contains(r.as_str()) {
                continue;
            }
            if produced_later
                .iter()
                .skip(i + 1)
                .any(|set| set.contains(&r))
            {
                errors.push(ValidateIssue {
                    code: "VARIABLE_USED_BEFORE_DEFINED".into(),
                    message: format!("变量 {{{{{r}}}}} 由后续步骤才提取——执行到本步时它还不存在",),
                    step_index: Some(i),
                });
            } else {
                warnings.push(ValidateIssue {
                    code: "VARIABLE_NOT_FOUND".into(),
                    message: format!(
                        "变量 {{{{{r}}}}} 未在任何步骤提取、也不在环境/项目变量中——将按字面量发送"
                    ),
                    step_index: Some(i),
                });
            }
        }
        // 未知 {{$...}} 会原样发出（例如把 {{$timestampMs}} 写成别的名字），
        // 同秒撞幂等键或单号不唯一时很难从运行结果倒推。
        let mut dynamic_text = String::new();
        if let Some(inline) = &s.request {
            dynamic_text.push_str(&inline.url);
            dynamic_text.push(' ');
            dynamic_text.push_str(&serde_json::to_string(&inline.spec).unwrap_or_default());
        }
        if let Some(ov) = &s.overrides {
            dynamic_text.push(' ');
            dynamic_text.push_str(&ov.to_string());
        }
        if let Some(ep_id) = s.endpoint_id {
            if let Ok(ep) = repo::get_endpoint(&state.db, ep_id).await {
                dynamic_text.push(' ');
                dynamic_text.push_str(&ep.path);
                dynamic_text.push(' ');
                dynamic_text.push_str(&serde_json::to_string(&ep.request).unwrap_or_default());
            }
        }
        let mut unknown_dynamic = Vec::new();
        for name in miyo_core::collect_dollar_refs(&dynamic_text) {
            if !miyo_core::is_known_builtin(&name) && !unknown_dynamic.iter().any(|n| n == &name) {
                unknown_dynamic.push(name);
            }
        }
        for name in unknown_dynamic {
            errors.push(ValidateIssue {
                code: "UNKNOWN_DYNAMIC_VARIABLE".into(),
                message: format!(
                    "不认识的内置变量 {{{{{name}}}}}，会按字面量发送。支持：{}",
                    miyo_core::BUILTIN_CATALOG
                ),
                step_index: Some(i),
            });
        }
    }

    // ---- 写操作清单（副作用提示）----
    let write_methods = ["POST", "PUT", "PATCH", "DELETE"];
    let mut side_effect_steps: Vec<String> = Vec::new();
    for (i, s) in scenario.steps.iter().enumerate() {
        if !s.enabled {
            continue;
        }
        let method = match &s.request {
            Some(inline) => inline.method.clone(),
            None => match s.endpoint_id {
                Some(ep_id) => repo::get_endpoint(&state.db, ep_id)
                    .await
                    .map(|ep| ep.method.to_string())
                    .unwrap_or_default(),
                None => String::new(),
            },
        };
        if write_methods.contains(&method.to_uppercase().as_str()) {
            let name = s.display_name().unwrap_or("（未命名）");
            side_effect_steps.push(format!("第 {} 步 {method} {name}", i + 1));
        }
    }
    let idempotency_hint = if side_effect_steps.is_empty() {
        None
    } else {
        Some(
            "场景包含写操作：重复执行可能重复下单/支付。建议为写操作步骤配置幂等键（如 Idempotency-Key 请求头），并在执行前与用户确认目标环境。"
                .to_string(),
        )
    };

    Ok(Json(ValidateReport {
        valid: errors.is_empty(),
        errors,
        warnings,
        side_effect_steps,
        idempotency_hint,
    }))
}
