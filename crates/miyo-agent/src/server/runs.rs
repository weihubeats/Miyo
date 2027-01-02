//! 场景运行执行、运行进度、结果/步骤查询与取消 API。

use super::*;

/// 数据驱动的一行数据（MCP 方言：name 展示名 + vars 变量注入）。
#[derive(Debug, Clone, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct McpDataSet {
    pub name: String,
    #[serde(default)]
    pub vars: std::collections::HashMap<String, String>,
}

/// POST `/agent/scenarios/{id}/run` 请求体。
#[derive(Debug, Clone, Default, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RunScenarioRequest {
    #[serde(alias = "environment_id", default)]
    pub environment_id: Option<uuid::Uuid>,
    /// 默认 true（失败即停），与应用内执行策略一致。
    #[serde(alias = "stop_on_failure", default = "default_true")]
    pub stop_on_failure: bool,
    /// 初始变量注入（优先级最高）。
    #[serde(alias = "variables", default)]
    pub variables: Option<std::collections::HashMap<String, String>>,
    /// 数据驱动：多组数据独立执行（每组变量隔离、独立落历史；
    /// 行变量覆盖 variables / 环境变量）。
    #[serde(alias = "dataSets", default, skip_serializing_if = "Option::is_none")]
    pub data_sets: Option<Vec<crate::server::McpDataSet>>,
    /// false = 异步执行：立即返回 runId，用 GET /agent/runs/{id} 轮询
    ///（长场景避免 MCP 请求超时）；缺省 true 同步等完整结果。
    #[serde(default = "default_true")]
    pub wait: bool,
    /// 运行标识（缺省生成 UUID；落库 id 与之相同——查询口径统一）。
    #[serde(default)]
    pub run_id: Option<String>,
    /// 幂等键自动注入：为写操作步骤（POST/PUT/PATCH/DELETE）补
    /// `Idempotency-Key: {runId}-{步骤位次}`（已有该头的步骤不覆盖）。
    /// 同一步骤循环重试共用一键——AI 重试不会重复下单。
    #[serde(default, rename = "autoIdempotency")]
    pub auto_idempotency: bool,
    /// 只跑这些 0-based 步骤。与 `startFromStep` / `groups` 同时给出时取交集。
    #[serde(default, alias = "step_indices")]
    pub step_indices: Option<Vec<usize>>,
    /// 从该步（含）跑到末尾。前面的步骤记为 skipped，不发请求。
    #[serde(default, alias = "start_from_step")]
    pub start_from_step: Option<usize>,
    /// 只跑这些分支（步骤 `group`）。未标 group 的共享步骤仍执行。
    #[serde(default)]
    pub groups: Option<Vec<String>>,
    /// 把某次运行落库的变量池注入本次（显式 `variables` 优先）。
    /// 脱敏占位符不会注入。用于修完后一步、复用已有 orderNo 而不重下单。
    #[serde(
        default,
        alias = "reuse_variables_from_run_id",
        rename = "reuseVariablesFromRunId"
    )]
    pub reuse_variables_from_run_id: Option<String>,
    /// 是否执行场景的 setup / teardown。缺省：全量运行为 true；
    /// 指定了 stepIndices / startFromStep / reuseVariablesFromRunId 时为 false
    ///（续跑不应再走会创建数据的前置）。
    #[serde(default, alias = "include_lifecycle", rename = "includeLifecycle")]
    pub include_lifecycle: Option<bool>,
    /// 响应是否内联每步 body 预览。缺省 true（HTTP 兼容）；MCP 默认传 false，
    /// 详情用 get_step_result 按需拉取。
    #[serde(
        default = "default_true",
        alias = "include_body",
        rename = "includeBody"
    )]
    pub include_body: bool,
}

/// run_scenario 单步摘要（AI 链式调用所需的全部信息：每步的提取值直接可读）。
#[derive(Debug, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScenarioStepRunResult {
    /// 启用步骤 0-based 位次（与结果数组下标一致）。
    pub index: usize,
    /// 步骤自己的名字（分支里多次复用同一接口时用来区分）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub step_name: Option<String>,
    /// 分支分组。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group: Option<String>,
    pub endpoint_name: String,
    pub method: String,
    /// 渲染变量后的实际 URL；发送失败时为 null。
    pub url: Option<String>,
    pub status: Option<u16>,
    pub duration_ms: Option<f64>,
    pub ok: bool,
    /// 失败断言明细（描述 + 原因）。
    pub assertion_failures: Vec<String>,
    /// 本步提取到的链路变量。
    pub extracted: std::collections::HashMap<String, String>,
    /// 响应正文预览（超 [`STEP_BODY_LIMIT`] 截断）。`includeBody=false` 时省略。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body_preview: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub body_truncated: bool,
    pub error: Option<String>,
    /// 执行阶段（None = 主步骤；"setup" / "teardown"）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub phase: Option<String>,
    /// 重试日志摘要（attempt:status/error 列表；无重试为空）。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub retry_log: Vec<String>,
}

/// POST `/agent/scenarios/{id}/run` 响应体。
#[derive(Debug, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RunScenarioResult {
    /// 运行标识（落库 id 与之相同；get_run_result / get_step_result 按它查询）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run_id: Option<String>,
    pub scenario_id: uuid::Uuid,
    pub scenario_name: String,
    pub passed: usize,
    pub failed: usize,
    /// 失败即停 / 取消时未执行的启用步骤数。
    pub skipped: usize,
    pub cancelled: bool,
    pub stopped_on_failure: bool,
    /// 最终变量池（链上全部提取结果；敏感名已脱敏为占位符，与落库 /
    /// 异步内存路径同口径）。
    pub variables: std::collections::HashMap<String, String>,
    pub steps: Vec<ScenarioStepRunResult>,
    /// Setup 结果摘要（生命周期；空 = 无 setup）。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub setup_results: Vec<ScenarioStepRunResult>,
    /// Teardown 结果摘要（生命周期；空 = 无 teardown / 已关闭自动清理）。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub teardown_results: Vec<ScenarioStepRunResult>,
}

/// POST `/agent/scenarios/{id}/run`：运行整个场景（串行 + 链路变量传递），
/// 返回分步摘要与最终变量池，供 AI 一次性执行预编排的接口链路。
pub(super) async fn run_scenario_handler(
    State(state): State<AgentState>,
    AxumPath(id): AxumPath<uuid::Uuid>,
    body: Option<Json<RunScenarioRequest>>,
) -> ApiResult<serde_json::Value> {
    ensure_tool_allowed(&state, "run_scenario").await?;
    let req = body.map(|Json(v)| v).unwrap_or_default();
    let run_id = req
        .run_id
        .clone()
        .unwrap_or_else(|| uuid::Uuid::new_v4().to_string());

    // ---- 异步模式：立即返回 runId，后台执行（长场景避免 MCP 超时）----
    if !req.wait {
        // 数据驱动矩阵要求同步等待（逐行汇总即响应；异步轮询语义与
        // 「每组独立 runId」组合会让轮询方无法区分行）。
        if req.data_sets.as_ref().is_some_and(|d| !d.is_empty()) {
            return Err(api_error(miyo_core::AppError::Validation(
                "dataSets（数据驱动）需要 wait=true：逐行汇总即为响应；长场景请拆分后按行调用"
                    .into(),
            )));
        }
        // 前置校验场景存在（fail fast，不建出注定失败的运行）。
        let _scenario = repo::get_scenario(&state.db, id).await.map_err(api_error)?;
        state.sweep_runs();
        let handle = RunHandle {
            status: Arc::new(std::sync::Mutex::new("running")),
            result: Arc::new(std::sync::Mutex::new(None)),
            cancel: Arc::new(tokio_util::sync::CancellationToken::new()),
            finished_at: Arc::new(std::sync::Mutex::new(None)),
            join: Arc::new(std::sync::Mutex::new(None)),
        };
        // 并发上限：判定与插入在同一把锁内（try_acquire_run_slot），超限即拒绝
        //（资源保护，非功能限制）。
        if !state.try_acquire_run_slot(&run_id, handle.clone()) {
            return Err(api_error(miyo_core::AppError::Validation(format!(
                "并发场景运行已达上限（{MAX_CONCURRENT_RUNS}），请等待现有运行完成或取消后再试"
            ))));
        }
        let state_c = state.clone();
        let run_id_c = run_id.clone();
        let join = tokio::spawn(async move {
            // panic 兜底：任务崩溃时置 failed（否则状态永久卡 running 且
            // 条目成为永久泄漏；AssertUnwindSafe 跨越 state/req 的所有权）。
            let outcome =
                futures::FutureExt::catch_unwind(std::panic::AssertUnwindSafe(execute_scenario(
                    &state_c,
                    id,
                    req,
                    &run_id_c,
                    Some(handle.cancel.clone()),
                    None,
                )))
                .await;
            let mut st = handle.status.lock().unwrap_or_else(|p| p.into_inner());
            match outcome {
                Ok(Ok(result)) => {
                    // RunScenarioResult 构造时已统一脱敏（variables / steps 的
                    // extracted / url / body_preview），内存结果与同步响应同形状。
                    let v = serde_json::to_value(&result).unwrap_or(serde_json::Value::Null);
                    *st = "completed";
                    *handle.result.lock().unwrap_or_else(|p| p.into_inner()) = Some(v);
                }
                Ok(Err(e)) => {
                    *st = "failed";
                    *handle.result.lock().unwrap_or_else(|p| p.into_inner()) =
                        Some(serde_json::json!({ "error": e.user_message() }));
                }
                Err(_panic) => {
                    *st = "failed";
                    *handle.result.lock().unwrap_or_else(|p| p.into_inner()) =
                        Some(serde_json::json!({ "error": "运行任务异常终止（内部错误）" }));
                }
            }
            drop(st);
            *handle.finished_at.lock().unwrap_or_else(|p| p.into_inner()) =
                Some(std::time::Instant::now());
            // TTL 后移除：注册表不随长会话无限增长（期间轮询读内存，
            // 过期后 get_run_result 走 DB 兜底）。
            let state_s = state_c.clone();
            let run_id_s = run_id_c.clone();
            tokio::spawn(async move {
                tokio::time::sleep(RUN_HANDLE_TTL).await;
                state_s
                    .runs
                    .lock()
                    .unwrap_or_else(|p| p.into_inner())
                    .remove(&run_id_s);
            });
        });
        // JoinHandle 挂到句柄上：停机超时可 abort（drain_runs 兜底）。
        *handle.join.lock().unwrap_or_else(|p| p.into_inner()) = Some(join);
        return Ok(Json(serde_json::json!({
            "runId": run_id,
            "scenarioId": id,
            "status": "running",
            "hint": "用 GET /agent/runs/{runId}（MCP: get_run_result）轮询结果",
        })));
    }

    // 数据驱动：多组数据独立执行（每组变量隔离、独立落历史、独立 runId）。
    if let Some(datasets) = req.data_sets.clone().filter(|d| !d.is_empty()) {
        // 组级取消令牌：total-timeout watchdog 不适用于矩阵，行间可被
        // cancel_run（对组 runId）取消——此处用本地令牌承载 watchdog 语义。
        let cancel = Arc::new(tokio_util::sync::CancellationToken::new());
        let total = datasets.len();
        let mut rows = Vec::with_capacity(total);
        for (idx, ds) in datasets.iter().enumerate() {
            if cancel.is_cancelled() {
                break;
            }
            let mut row_req = req.clone();
            row_req.data_sets = None;
            // 行变量覆盖初始变量（行优先级最高）。
            let mut vars = row_req.variables.clone().unwrap_or_default();
            for (k, v) in &ds.vars {
                vars.insert(k.clone(), v.clone());
            }
            row_req.variables = Some(vars);
            let row_run_id = uuid::Uuid::new_v4().to_string();
            let matrix = serde_json::json!({
                "kind": "data",
                "key": ds.name,
                "label": ds.name,
                "index": idx,
                "total": total,
                "groupId": run_id,
            });
            let result = execute_scenario(
                &state,
                id,
                row_req,
                &row_run_id,
                Some(cancel.clone()),
                Some(matrix),
            )
            .await
            .map_err(api_error)?;
            rows.push(serde_json::json!({
                "name": ds.name,
                "runId": result.run_id,
                "passed": result.passed,
                "failed": result.failed,
                "skipped": result.skipped,
                "ok": result.failed == 0,
                "steps": result.steps,
            }));
        }
        return Ok(Json(serde_json::json!({
            "runId": run_id,
            "scenarioId": id,
            "kind": "data-driven",
            "total": total,
            "okRows": rows.iter().filter(|r| r["ok"] == serde_json::json!(true)).count(),
            "rows": rows,
        })));
    }

    let result = execute_scenario(&state, id, req, &run_id, None, None)
        .await
        .map_err(api_error)?;
    Ok(Json(
        serde_json::to_value(result).unwrap_or(serde_json::Value::Null),
    ))
}

/// 场景级总超时：到点自动触发取消令牌，runner 返回已完成的部分结果并按
/// cancelled 落库——防失控循环占住 worker（单步 300s × 循环轮数无上界时
/// 理论可跑数小时）。正常完成后撤销 watchdog。
const SCENARIO_TOTAL_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(30 * 60);

/// 执行场景（同步核心）：物化步骤 → 串行运行（条件/循环/并行按配置）→
/// 落运行历史（响应正文 64KB 截断保留，run_id 即历史行 id）。
/// `cancel`：外部取消令牌（异步运行的注册表句柄；None = 内部新建，
/// 仅服务总超时 watchdog）。
pub(super) fn validate_step_filter(
    len: usize,
    req: &RunScenarioRequest,
) -> Result<(), miyo_core::AppError> {
    if let Some(start) = req.start_from_step {
        if start >= len {
            return Err(miyo_core::AppError::Validation(format!(
                "startFromStep {start} 超出步骤范围（共 {len} 步，0-based）"
            )));
        }
    }
    if let Some(indices) = &req.step_indices {
        for idx in indices {
            if *idx >= len {
                return Err(miyo_core::AppError::Validation(format!(
                    "stepIndices 含越界位次 {idx}（共 {len} 步，0-based）"
                )));
            }
        }
    }
    Ok(())
}

/// 未标 group 的步骤是共享步骤：按组过滤时仍然执行。
pub(super) fn step_is_selected(idx: usize, group: Option<&str>, req: &RunScenarioRequest) -> bool {
    if let Some(indices) = &req.step_indices {
        if !indices.is_empty() && !indices.contains(&idx) {
            return false;
        }
    }
    if let Some(start) = req.start_from_step {
        if idx < start {
            return false;
        }
    }
    if let Some(groups) = &req.groups {
        let wanted: Vec<&str> = groups
            .iter()
            .map(|g| g.trim())
            .filter(|g| !g.is_empty())
            .collect();
        if !wanted.is_empty() {
            match group.map(str::trim).filter(|g| !g.is_empty()) {
                None => {}
                Some(g) if wanted.iter().any(|w| w.eq_ignore_ascii_case(g)) => {}
                Some(_) => return false,
            }
        }
    }
    true
}

/// 指定位次或复用上次变量 = 续跑。续跑默认不执行 setup/teardown。
pub(super) fn include_lifecycle(req: &RunScenarioRequest) -> bool {
    if let Some(v) = req.include_lifecycle {
        return v;
    }
    let partial = req.step_indices.as_ref().is_some_and(|v| !v.is_empty())
        || req.start_from_step.is_some()
        || req
            .reuse_variables_from_run_id
            .as_ref()
            .is_some_and(|s| !s.trim().is_empty());
    !partial
}

/// 显式 variables 覆盖上次运行的变量；脱敏占位符不注入。
pub(super) async fn reused_variables(
    state: &AgentState,
    scenario_id: uuid::Uuid,
    req: &RunScenarioRequest,
) -> Result<Option<std::collections::HashMap<String, String>>, miyo_core::AppError> {
    let mut extra = req.variables.clone().unwrap_or_default();
    let Some(raw) = req
        .reuse_variables_from_run_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    else {
        return Ok((!extra.is_empty()).then_some(extra));
    };
    let run_id = uuid::Uuid::parse_str(raw).map_err(|_| {
        miyo_core::AppError::Validation("reuseVariablesFromRunId 不是合法 UUID".into())
    })?;
    let prev = repo::get_scenario_run(&state.db, run_id)
        .await?
        .ok_or_else(|| miyo_core::AppError::NotFound(format!("运行（{run_id}）")))?;
    if prev.scenario_id != scenario_id {
        return Err(miyo_core::AppError::Validation(
            "reuseVariablesFromRunId 不属于当前场景".into(),
        ));
    }
    let stored: std::collections::HashMap<String, String> =
        serde_json::from_str(&prev.variables_json).unwrap_or_default();
    let mut merged = std::collections::HashMap::new();
    for (k, v) in stored {
        if !miyo_sync::redact::is_placeholder(&v) {
            merged.insert(k, v);
        }
    }
    for (k, v) in extra.drain() {
        merged.insert(k, v);
    }
    Ok(Some(merged))
}

pub(super) async fn execute_scenario(
    state: &AgentState,
    scenario_id: uuid::Uuid,
    req: RunScenarioRequest,
    run_id: &str,
    cancel: Option<Arc<tokio_util::sync::CancellationToken>>,
    matrix: Option<serde_json::Value>,
) -> Result<RunScenarioResult, miyo_core::AppError> {
    let scenario = repo::get_scenario(&state.db, scenario_id).await?;
    validate_step_filter(scenario.steps.len(), &req)?;
    let injected = reused_variables(state, scenario_id, &req).await?;
    let vars =
        merged_variables(&state.db, scenario.project_id, req.environment_id, injected).await?;
    let global_params = repo::get_global_params(&state.db).await?;

    // 物化步骤（与 Tauri 命令 run_scenario 同口径：全局参数补缺 +
    // TestSpec 解析；URL 模板保留 {{var}} 执行期渲染）。内联步骤用步骤
    // 自带请求合成运行端点；引用式步骤取接口当前配置。禁用步骤照传入
    //（runner 落 skipped 行）。
    let mut steps = Vec::new();
    for (idx, step) in scenario.steps.iter().enumerate() {
        let (ep, mut url_template) = match (&step.request, step.endpoint_id) {
            // Java 步骤：合成虚拟端点（method = JAVA、path = method_id、
            // body.Json.raw = 参数模板）；url_template 仅作展示。
            (None, None) if step.java_invocation.is_some() => {
                let java = step.java_invocation.as_ref().expect("上方已判定");
                let raw = serde_json::to_string(&java.arguments).unwrap_or_else(|_| "[]".into());
                let name = step.display_name().unwrap_or(&java.method_id).to_string();
                (
                    Endpoint {
                        id: uuid::Uuid::new_v4(),
                        project_id: scenario.project_id,
                        folder_id: None,
                        name,
                        method: miyo_core::model::HttpMethod::Java,
                        path: java.method_id.clone(),
                        description: String::new(),
                        status: miyo_core::model::EndpointStatus::Developing,
                        sort_order: idx as i64,
                        request: miyo_core::model::RequestSpec {
                            body: miyo_core::model::BodySpec::Json { raw },
                            timeout_ms: java.timeout_ms,
                            ..miyo_core::model::RequestSpec::default()
                        },
                        created_at: scenario.created_at,
                        updated_at: scenario.updated_at,
                    },
                    format!(
                        "java://{}/{class_name}",
                        java.java_project_id,
                        class_name = java.class_name
                    ),
                )
            }
            (Some(inline), _) => {
                let method = inline
                    .method
                    .parse::<miyo_core::model::HttpMethod>()
                    .map_err(|_| {
                        miyo_core::AppError::Validation(format!(
                            "第 {} 步的 HTTP 方法无效（{}）",
                            idx + 1,
                            inline.method
                        ))
                    })?;
                let name = step.display_name().unwrap_or("内联步骤").to_string();
                let path = inline.url.clone();
                (
                    Endpoint {
                        id: uuid::Uuid::new_v4(),
                        project_id: scenario.project_id,
                        folder_id: None,
                        name,
                        method,
                        path: path.clone(),
                        description: String::new(),
                        status: miyo_core::model::EndpointStatus::Developing,
                        sort_order: idx as i64,
                        request: inline.spec.clone(),
                        created_at: scenario.created_at,
                        updated_at: scenario.updated_at,
                    },
                    path,
                )
            }
            (None, Some(endpoint_id)) => {
                let ep = repo::get_endpoint(&state.db, endpoint_id)
                    .await
                    .map_err(|_| {
                        miyo_core::AppError::Validation(format!(
                            "第 {} 步引用的接口不存在（{endpoint_id}）",
                            idx + 1
                        ))
                    })?;
                let url = url_template_for(&ep);
                (ep, url)
            }
            (None, None) => {
                return Err(miyo_core::AppError::Validation(format!(
                    "第 {} 步既无接口引用也无内联请求或 Java 调用定义",
                    idx + 1
                )))
            }
        };
        // 引用式步骤的 url 覆盖单独替换 url_template（其余交给 materialize_step）。
        if let Some(u) = step
            .overrides
            .as_ref()
            .and_then(|ov| ov.get("url").and_then(|v| v.as_str()))
        {
            url_template = u.to_string();
        }
        // 自动幂等键的注入判定（写方法 + 未显式配置）在 materialize_step 内单源；
        // 这里只决定「是否启用自动幂等」。
        let auto_key = req.auto_idempotency.then(|| format!("{run_id}-{idx}"));
        steps.push(
            miyo_test::materialize::materialize_step(
                miyo_test::materialize::StepMaterialInput {
                    endpoint: ep,
                    url_template,
                    extract_json: step.extract.clone(),
                    assertions_json: step.assertions.clone(),
                    condition_json: step.condition.clone(),
                    loop_json: step.r#loop.clone(),
                    retry: step.retry.clone(),
                    enabled: step.enabled && step_is_selected(idx, step.group.as_deref(), &req),
                    wait_ms: step.wait_ms,
                    parallel: step.parallel,
                    overrides_json: step.overrides.clone(),
                    auto_idempotency_key: auto_key,
                    step_label: format!("第 {} 步", idx + 1),
                    java_invocation: step.java_invocation.clone(),
                },
                &global_params,
                &vars,
            )
            .map_err(miyo_core::AppError::Validation)?,
        );
    }
    if steps.iter().all(|s| !s.enabled) {
        let why = if req.step_indices.is_some()
            || req.start_from_step.is_some()
            || req.groups.as_ref().is_some_and(|g| !g.is_empty())
        {
            "没有匹配 stepIndices / startFromStep / groups 的启用步骤"
        } else {
            "场景没有启用中的步骤"
        };
        return Err(miyo_core::AppError::Validation(why.into()));
    }
    // 生命周期步骤物化（与主步骤同口径：变量渲染 / 全局参数 / 断言解析）。
    async fn materialize_lifecycle(
        state: &AgentState,
        project_id: uuid::Uuid,
        created_at: chrono::DateTime<chrono::Utc>,
        updated_at: chrono::DateTime<chrono::Utc>,
        rows: &[ScenarioStep],
        global_params: &[miyo_core::model::GlobalParam],
        vars: &std::collections::HashMap<String, String>,
    ) -> Result<Vec<miyo_test::runner::ScenarioStepInput>, miyo_core::AppError> {
        let mut out = Vec::with_capacity(rows.len());
        for (idx, step) in rows.iter().enumerate() {
            let (ep, url_template) = match (&step.request, step.endpoint_id) {
                (None, None) if step.java_invocation.is_some() => {
                    let java = step.java_invocation.as_ref().expect("上方已判定");
                    let raw =
                        serde_json::to_string(&java.arguments).unwrap_or_else(|_| "[]".into());
                    (
                        Endpoint {
                            id: uuid::Uuid::new_v4(),
                            project_id,
                            folder_id: None,
                            name: step.display_name().unwrap_or(&java.method_id).to_string(),
                            method: miyo_core::model::HttpMethod::Java,
                            path: java.method_id.clone(),
                            description: String::new(),
                            status: miyo_core::model::EndpointStatus::Developing,
                            sort_order: idx as i64,
                            request: miyo_core::model::RequestSpec {
                                body: miyo_core::model::BodySpec::Json { raw },
                                timeout_ms: java.timeout_ms,
                                ..miyo_core::model::RequestSpec::default()
                            },
                            created_at,
                            updated_at,
                        },
                        format!(
                            "java://{}/{class_name}",
                            java.java_project_id,
                            class_name = java.class_name
                        ),
                    )
                }
                (Some(inline), _) => {
                    let method = inline
                        .method
                        .parse::<miyo_core::model::HttpMethod>()
                        .map_err(|_| {
                            miyo_core::AppError::Validation(format!(
                                "setup/teardown 第 {} 步的 HTTP 方法无效（{}）",
                                idx + 1,
                                inline.method
                            ))
                        })?;
                    let name = step.display_name().unwrap_or("生命周期步骤").to_string();
                    let ep = Endpoint {
                        id: uuid::Uuid::new_v4(),
                        project_id,
                        folder_id: None,
                        name,
                        method,
                        path: inline.url.clone(),
                        description: String::new(),
                        status: miyo_core::model::EndpointStatus::Developing,
                        sort_order: idx as i64,
                        request: inline.spec.clone(),
                        created_at,
                        updated_at,
                    };
                    (ep, inline.url.clone())
                }
                (None, Some(endpoint_id)) => {
                    let ep = repo::get_endpoint(&state.db, endpoint_id).await?;
                    let url = url_template_for(&ep);
                    (ep, url)
                }
                (None, None) => {
                    return Err(miyo_core::AppError::Validation(format!(
                        "setup/teardown 第 {} 步既无接口引用也无内联请求或 Java 调用定义",
                        idx + 1
                    )))
                }
            };
            // 生命周期步骤的提取 / 断言与主步骤同引擎求值（setup 产物
            // 流入主步骤链路）；无条件 / 循环 / 等待 / 并行、无参数覆盖与
            // 自动幂等——均由 materialize_step 单源处理。
            out.push(
                miyo_test::materialize::materialize_step(
                    miyo_test::materialize::StepMaterialInput {
                        endpoint: ep,
                        url_template,
                        extract_json: step.extract.clone(),
                        assertions_json: step.assertions.clone(),
                        condition_json: None,
                        loop_json: None,
                        retry: step.retry.clone(),
                        enabled: step.enabled,
                        wait_ms: None,
                        parallel: false,
                        overrides_json: None,
                        auto_idempotency_key: None,
                        step_label: format!("setup/teardown 第 {} 步", idx + 1),
                        java_invocation: step.java_invocation.clone(),
                    },
                    global_params,
                    vars,
                )
                .map_err(miyo_core::AppError::Validation)?,
            );
        }
        Ok(out)
    }
    let mut setup_steps = materialize_lifecycle(
        state,
        scenario.project_id,
        scenario.created_at,
        scenario.updated_at,
        &scenario.setup,
        &global_params,
        &vars,
    )
    .await?;
    let mut teardown_steps = materialize_lifecycle(
        state,
        scenario.project_id,
        scenario.created_at,
        scenario.updated_at,
        &scenario.teardown,
        &global_params,
        &vars,
    )
    .await?;
    // 指定步骤续跑默认不跑 setup/teardown：前置往往会再创建订单。
    if !include_lifecycle(&req) {
        setup_steps.clear();
        teardown_steps.clear();
    }
    // 写操作 + 重试 → 步骤级幂等键（含 teardown：防重复清理副作用）。
    let idem_prefix = run_id.to_string();
    miyo_test::runner::apply_retry_idempotency(&mut steps, &idem_prefix);
    miyo_test::runner::apply_retry_idempotency(&mut setup_steps, &idem_prefix);
    miyo_test::runner::apply_retry_idempotency(&mut teardown_steps, &idem_prefix);

    let timeout_ms = steps[0]
        .spec_template
        .timeout_ms
        .or(global_timeout_ms(&state.db).await)
        .unwrap_or(miyo_http::client::DEFAULT_TIMEOUT_MS);
    let cancel_token =
        cancel.unwrap_or_else(|| Arc::new(tokio_util::sync::CancellationToken::new()));
    let options = miyo_test::runner::ScenarioOptions {
        timeout_ms: Some(timeout_ms),
        cancel: Some((*cancel_token).clone()),
        stop_on_failure: req.stop_on_failure,
        java_invoke: Some(crate::java_hook::java_invoke_hook(
            state.db.clone(),
            state.java_attach.clone(),
        )),
        run_variables: scenario.variables.clone(),
    };
    // 总超时 watchdog：到点自动 cancel（runner 返回已完成步骤并落库）。
    // AbortOnDrop 守卫：正常完成 / 出错 / panic 三条路径都会撤销 watchdog
    //（原实现在 panic 路径泄漏 30 分钟任务）。
    struct AbortOnDrop(tokio::task::JoinHandle<()>);
    impl Drop for AbortOnDrop {
        fn drop(&mut self) {
            self.0.abort();
        }
    }
    let watchdog = tokio::spawn({
        let token = cancel_token.clone();
        async move {
            tokio::time::sleep(SCENARIO_TOTAL_TIMEOUT).await;
            token.cancel();
        }
    });
    let _watchdog_guard = AbortOnDrop(watchdog);
    // 进度记录：runner 回调写共享表（run_id → done/total），供
    // /agent/runs/{id}/progress 轮询（miyo-mcp 转发 notifications/progress）。
    let progress_run_id = run_id.to_string();
    let progress_cb = {
        let slot = state.progress.clone();
        let run_id = progress_run_id.clone();
        move |p: miyo_test::runner::ScenarioProgress<'_>| {
            slot.lock()
                .unwrap_or_else(|po| po.into_inner())
                .insert(run_id.clone(), (p.done as u64, p.total as u64));
        }
    };
    let lifecycle = miyo_test::runner::ScenarioLifecycle {
        setup: &setup_steps,
        teardown: &teardown_steps,
        teardown_enabled: scenario.teardown_enabled,
    };
    let run_started_at = chrono::Utc::now();
    let result = miyo_test::runner::run_scenario_lifecycle(
        &lifecycle,
        steps,
        &vars,
        &options,
        Some(&progress_cb),
    )
    .await;
    state
        .progress
        .lock()
        .unwrap_or_else(|po| po.into_inner())
        .remove(run_id);
    drop(_watchdog_guard);

    let enabled_steps = scenario.steps.iter().filter(|s| s.enabled).count();
    let mut step_results = Vec::with_capacity(result.results.len());
    for r in &result.results {
        let (body_preview, body_truncated) = match &r.response {
            Some(resp) => {
                let (b, t) = truncate_utf8(&resp.body, STEP_BODY_LIMIT);
                (Some(b), t)
            }
            None => (None, false),
        };
        // 返回体脱敏：URL query / 提取值（链路变量常含 token）/ body 预览
        // （JSON 敏感字段）不进 AI 上下文。
        let body_preview = if req.include_body {
            body_preview.map(|b| miyo_sync::redact::redact_json_text(&b).0)
        } else {
            None
        };
        let index = r.step_index.unwrap_or_default();
        let (step_name, group) = scenario
            .steps
            .get(index)
            .map(|s| {
                (
                    Some(
                        s.display_name()
                            .unwrap_or(r.endpoint_name.as_str())
                            .to_string(),
                    ),
                    s.group.clone(),
                )
            })
            .unwrap_or((None, None));
        step_results.push(ScenarioStepRunResult {
            index,
            step_name,
            group,
            endpoint_name: r.endpoint_name.clone(),
            method: r.method.clone(),
            url: r.url.as_ref().map(|u| redact_url(u)),
            status: r.status,
            duration_ms: r.duration_ms,
            ok: r.ok,
            assertion_failures: r
                .outcomes
                .iter()
                .filter(|o| !o.passed)
                .map(|o| match &o.reason {
                    Some(reason) => format!("{}（{reason}）", o.description),
                    None => o.description.clone(),
                })
                .collect(),
            extracted: redact_vars(&r.extracted),
            body_preview,
            body_truncated: req.include_body && body_truncated,
            error: r
                .request_error
                .as_deref()
                .map(miyo_sync::redact::redact_message_urls),
            phase: r.phase.clone(),
            retry_log: r.retry_log.iter().map(retry_log_summary).collect(),
        });
    }
    // 计数按执行状态（results 含 skipped / blocked 行，不再用差值推算）。
    let passed = result
        .results
        .iter()
        .filter(|r| r.effective_status() == "success")
        .count();
    let failed = result
        .results
        .iter()
        .filter(|r| r.effective_status() == "failed" || r.effective_status() == "cancelled")
        .count();
    let skipped = result
        .results
        .iter()
        .filter(|r| r.effective_status() == "skipped" || r.effective_status() == "blocked")
        .count();

    // 运行历史落库（与 Tauri 命令同库同表：正文 64KB 截断保留可回看，
    // 敏感头 / 变量池 / 响应 body 脱敏，保留最近 N 条）。
    // 结果行 = setup(phase) + 主步骤 + teardown(phase)：同一 results_json
    // 承载全生命周期；成败计数只看主步骤。脱敏含生命周期行。
    let mut history_results = result.setup_results.clone();
    history_results.extend(result.results.clone());
    history_results.extend(result.teardown_results.clone());
    for r in &mut history_results {
        if let Some(resp) = r.response.as_mut() {
            if resp.body.len() > HISTORY_BODY_BYTES {
                resp.body = truncate_utf8(&resp.body, HISTORY_BODY_BYTES).0;
                resp.history_truncated = true;
            }
        }
        // 全量脱敏（响应头 / body / 请求快照 / 提取值 / 断言值）：
        // 同一份 results_json 会被 get_run_result / get_step_result 回读给 AI。
        redact_endpoint_result(r);
    }
    // 失败分类与失败步骤定位（与 Tauri 侧 persist_scenario_run 同口径）。
    let failed_step = miyo_test::failure::first_failed_step(&result.results);
    let record = miyo_core::model::ScenarioRun {
        id: uuid::Uuid::parse_str(run_id).unwrap_or_else(|_| uuid::Uuid::new_v4()),
        scenario_id: scenario.id,
        environment_id: req.environment_id,
        started_at: Some(run_started_at),
        finished_at: chrono::Utc::now(),
        duration_ms: Some(
            result
                .results
                .iter()
                .filter_map(|r| r.duration_ms)
                .sum::<f64>(),
        ),
        // 成败计数只看主步骤（生命周期行 phase = setup/teardown 不计入）。
        total_steps: enabled_steps as i64,
        ok_count: passed as i64,
        fail_count: failed as i64,
        skipped_count: skipped as i64,
        cancelled: result.cancelled,
        stopped_on_failure: result.stopped_on_failure,
        results_json: serde_json::to_string(&history_results).unwrap_or_else(|_| "[]".into()),
        variables_json: serde_json::to_string(&redact_vars(&result.variables))
            .unwrap_or_else(|_| "{}".into()),
        scenario_name: scenario.name.clone(),
        folder_id: scenario.folder_id,
        trigger: if matrix.is_some() {
            "matrix".into()
        } else {
            "manual".into()
        },
        batch_id: None,
        failure_kind: failed_step.as_ref().map(|f| f.kind.to_string()),
        failed_step_index: failed_step
            .as_ref()
            .and_then(|f| f.step_index)
            .map(|i| i as i64),
        failed_step_name: failed_step.as_ref().map(|f| f.name.clone()),
        // 矩阵行标注（数据驱动 / 环境维度），包装为 {"matrix": {...}}——
        // 与 Tauri 侧 meta.matrix 同形状（前端 detail.meta.matrix 单一读取路径）；
        // 单场景运行为 None。
        meta_json: matrix.map(|m| serde_json::json!({ "matrix": m }).to_string()),
    };
    if let Err(e) = repo::save_scenario_run(&state.db, &record).await {
        tracing::warn!("[agent] run_scenario 历史落库失败：{e}");
    } else if let Err(e) =
        repo::prune_scenario_runs(&state.db, scenario.id, repo::SCENARIO_RUN_KEEP).await
    {
        tracing::warn!("[agent] run_scenario 历史清理失败：{e}");
    }
    tracing::info!(
        "[agent] run_scenario：场景「{}」{} 步，通过 {passed} 失败 {failed}",
        scenario.name,
        enabled_steps
    );

    Ok(RunScenarioResult {
        run_id: Some(run_id.to_string()),
        scenario_id: scenario.id,
        scenario_name: scenario.name,
        passed,
        failed,
        skipped,
        cancelled: result.cancelled,
        stopped_on_failure: result.stopped_on_failure,
        // 同步响应与落库 / 异步内存路径同口径：链路变量常含登录 token，
        // 明文返回即把凭据送进模型上下文。
        variables: redact_vars(&result.variables),
        steps: step_results,
        setup_results: phase_summaries(&result.setup_results, &scenario.setup, req.include_body),
        teardown_results: phase_summaries(
            &result.teardown_results,
            &scenario.teardown,
            req.include_body,
        ),
    })
}

/// 单条重试日志摘要（attempt: 状态/错误；错误 URL 脱敏）。
pub(super) fn retry_log_summary(a: &miyo_test::runner::RetryAttempt) -> String {
    format!(
        "#{}: {}{}",
        a.attempt,
        a.status
            .map(|s| s.to_string())
            .unwrap_or_else(|| "网络错误".into()),
        a.error
            .as_deref()
            .map(miyo_sync::redact::redact_message_urls)
            .map(|e| format!(" {e}"))
            .unwrap_or_default()
    )
}

/// 生命周期结果摘要（setup / teardown 行：脱敏口径与主步骤一致）。
pub(super) fn phase_summaries(
    rows: &[miyo_test::runner::EndpointResult],
    defined: &[ScenarioStep],
    include_body: bool,
) -> Vec<ScenarioStepRunResult> {
    rows.iter()
        .map(|r| {
            let (body_preview, body_truncated) = if include_body {
                match &r.response {
                    Some(resp) => {
                        let (b, t) = truncate_utf8(&resp.body, STEP_BODY_LIMIT);
                        (Some(miyo_sync::redact::redact_json_text(&b).0), t)
                    }
                    None => (None, false),
                }
            } else {
                (None, false)
            };
            let index = r.step_index.unwrap_or_default();
            let (step_name, group) = defined
                .get(index)
                .map(|s| {
                    (
                        Some(
                            s.display_name()
                                .unwrap_or(r.endpoint_name.as_str())
                                .to_string(),
                        ),
                        s.group.clone(),
                    )
                })
                .unwrap_or((None, None));
            ScenarioStepRunResult {
                index,
                step_name,
                group,
                endpoint_name: r.endpoint_name.clone(),
                method: r.method.clone(),
                url: r.url.as_ref().map(|u| redact_url(u)),
                status: r.status,
                duration_ms: r.duration_ms,
                ok: r.ok,
                assertion_failures: r
                    .outcomes
                    .iter()
                    .filter(|o| !o.passed)
                    .map(|o| match &o.reason {
                        Some(reason) => format!("{}（{reason}）", o.description),
                        None => o.description.clone(),
                    })
                    .collect(),
                extracted: redact_vars(&r.extracted),
                body_preview,
                body_truncated,
                error: r
                    .request_error
                    .as_deref()
                    .map(miyo_sync::redact::redact_message_urls),
                phase: r.phase.clone(),
                retry_log: r.retry_log.iter().map(retry_log_summary).collect(),
            }
        })
        .collect()
}

/// 维护项目变量 `base_url`：
/// - 缺失 → 写入本次导入的 origin（返回新值）；
/// - 已有且一致 → 原样返回；
/// - 已有但不一致 → 不覆盖用户配置，返回 warning 由 Agent 转达。
pub(super) async fn ensure_base_url(
    db: &SqlitePool,
    project: &Project,
    origin: &str,
) -> Result<(String, Option<String>), miyo_core::AppError> {
    match project.variables.get("base_url") {
        Some(existing) if existing == origin => Ok((origin.to_string(), None)),
        Some(existing) => Ok((
            existing.clone(),
            Some(format!(
                "项目「{}」的 base_url 为 {existing}，与导入 URL 的来源 {origin} 不一致；接口已按相对路径保存，发送前请确认 base_url。",
                project.name
            )),
        )),
        None => {
            let mut updated = project.clone();
            updated.variables.insert("base_url".into(), origin.to_string());
            updated.updated_at = chrono::Utc::now();
            repo::save_project(db, &updated).await?;
            Ok((origin.to_string(), None))
        }
    }
}

#[derive(Debug, Default, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RunsQuery {
    pub limit: Option<i64>,
}

// ---------- 运行结果查询 ----------

/// POST `/agent/runs/{id}/cancel`：取消在途异步运行（cancel_run 工具的
/// HTTP 路径）。引擎在步间与在途请求处响应取消，返回已完成步骤并按
/// cancelled=true 落库；已结束 / 不存在的运行给出明确状态（幂等友好）。
/// GET `/agent/runs/{id}/progress`：长任务进度（done/total）。
///
/// wait=true 的场景运行在 HTTP 等待期间，miyo-mcp 据此向客户端转发
/// `notifications/progress`；运行结束即从共享表清除（404 = 无在途进度）。
pub(super) async fn run_progress_handler(
    State(state): State<AgentState>,
    AxumPath(id): AxumPath<uuid::Uuid>,
) -> ApiResult<serde_json::Value> {
    ensure_permission(&state, PermissionLevel::Read).await?;
    let slot = state
        .progress
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .get(&id.to_string())
        .copied();
    match slot {
        Some((done, total)) => Ok(Json(serde_json::json!({
            "runId": id.to_string(),
            "done": done,
            "total": total,
        }))),
        None => Err(api_error(miyo_core::AppError::NotFound(format!(
            "运行（{id}）没有在途进度（已结束或不存在）"
        )))),
    }
}

/// GET `/agent/context`：Agent 上下文快照（get_context 工具的数据源）。
///
/// 只回**摘要**，不回完整请求规格——AI 需要详情时用 get_endpoint 等工具
/// 按需拉取；变量池经统一脱敏（redact_vars / environment_detail 同口径）。
pub(super) async fn context_handler(
    State(state): State<AgentState>,
) -> ApiResult<serde_json::Value> {
    use miyo_core::sensitive;
    ensure_permission(&state, PermissionLevel::Read).await?;

    // 当前项目：settings 激活项；未激活时为 null（不替用户猜）。
    let active_project_id: Option<uuid::Uuid> = repo::get_setting(&state.db, "active_project_id")
        .await
        .ok()
        .flatten()
        .and_then(|raw| serde_json::from_str::<Option<String>>(&raw).ok().flatten())
        .and_then(|s| uuid::Uuid::parse_str(&s).ok());
    let project = match active_project_id {
        Some(id) => repo::get_project(&state.db, id).await.ok(),
        None => None,
    };
    let Some(project) = project else {
        return Ok(Json(serde_json::json!({
            "currentProject": null,
            "hint": "尚未激活项目（或激活项目不存在）。用 list_projects 查看全部项目后，请用户在应用中选择激活。",
        })));
    };

    // 当前环境：按项目记忆的激活环境。
    let env_key = format!("active_environment_id:{}", project.id);
    let active_env_id: Option<uuid::Uuid> = repo::get_setting(&state.db, &env_key)
        .await
        .ok()
        .flatten()
        .and_then(|raw| serde_json::from_str::<Option<String>>(&raw).ok().flatten())
        .and_then(|s| uuid::Uuid::parse_str(&s).ok());
    let current_environment = match active_env_id {
        Some(id) => match repo::get_environment(&state.db, id).await {
            Ok(env) => {
                let detail = environment_detail(env).await;
                Some(serde_json::json!({
                    "id": detail.id,
                    "name": detail.name,
                    "baseUrl": detail.base_url,
                    "variables": detail.variables,
                }))
            }
            Err(_) => None,
        },
        None => None,
    };

    // 项目资产摘要（不含请求规格 / Body —— 详情按需经工具拉取）。
    let endpoints: Vec<serde_json::Value> = repo::list_endpoints(&state.db, project.id)
        .await
        .unwrap_or_default()
        .iter()
        .map(|e| {
            serde_json::json!({
                "id": e.id, "name": e.name,
                "method": e.method.as_str(), "path": e.path,
            })
        })
        .collect();
    let environments: Vec<serde_json::Value> = repo::list_environments(&state.db, project.id)
        .await
        .unwrap_or_default()
        .iter()
        .map(|env| {
            serde_json::json!({
                "id": env.id, "name": env.name, "baseUrl": env.base_url,
                "variableCount": env.variables.iter().filter(|v| v.enabled).count(),
            })
        })
        .collect();
    let scenarios: Vec<serde_json::Value> = repo::list_scenarios(&state.db, project.id)
        .await
        .unwrap_or_default()
        .iter()
        .map(ScenarioSummary::from_scenario)
        .filter_map(|s| serde_json::to_value(s).ok())
        .collect();
    // 用例总数（批量查一次，聚合计数即可）。
    let endpoint_ids: Vec<uuid::Uuid> = repo::list_endpoints(&state.db, project.id)
        .await
        .unwrap_or_default()
        .iter()
        .map(|e| e.id)
        .collect();
    let test_case_count = repo::list_test_cases_by_endpoints(&state.db, &endpoint_ids)
        .await
        .map(|cases| cases.len())
        .unwrap_or(0);

    // 最近一次场景运行（全项目最新一条摘要）。
    let last_run = repo::latest_run_summaries_for_project(&state.db, project.id)
        .await
        .unwrap_or_default()
        .into_iter()
        .max_by(|a, b| a.finished_at.cmp(&b.finished_at))
        .map(|r| {
            serde_json::json!({
                "runId": r.id,
                "scenarioId": r.scenario_id,
                "finishedAt": r.finished_at,
                "okCount": r.ok_count,
                "failCount": r.fail_count,
                "skippedCount": r.skipped_count,
            })
        });

    // 项目变量脱敏（与 list_projects / get_scenario 同口径）。
    let variables: std::collections::HashMap<String, String> = project
        .variables
        .iter()
        .map(|(k, v)| {
            (
                k.clone(),
                if sensitive::is_sensitive_key(k) && !v.is_empty() {
                    sensitive::PLACEHOLDER.to_string()
                } else {
                    v.clone()
                },
            )
        })
        .collect();

    Ok(Json(serde_json::json!({
        "currentProject": {
            "id": project.id,
            "name": project.name,
            "description": project.description,
            "variables": variables,
        },
        "currentEnvironment": current_environment,
        "endpoints": endpoints,
        "environments": environments,
        "scenarios": scenarios,
        "testCaseCount": test_case_count,
        "lastRun": last_run,
    })))
}

/// POST `/agent/runs/{id}/cancel` 的前一节：取消在途异步运行（cancel_run 工具的
/// HTTP 路径）。引擎在步间与在途请求处响应取消，返回已完成步骤并按
/// cancelled=true 落库；已结束 / 不存在的运行给出明确状态（幂等友好）。
pub(super) async fn cancel_run_handler(
    State(state): State<AgentState>,
    AxumPath(id): AxumPath<uuid::Uuid>,
) -> ApiResult<serde_json::Value> {
    ensure_tool_allowed(&state, "cancel_run").await?;
    let handle = {
        let runs = state.runs.lock().unwrap_or_else(|p| p.into_inner());
        runs.get(&id.to_string()).cloned()
    };
    let Some(h) = handle else {
        // 不在内存：已落库 / 已过期 / 未知。查 DB 给出可判定状态。
        let exists = repo::get_scenario_run(&state.db, id)
            .await
            .ok()
            .flatten()
            .is_some();
        if exists {
            return Ok(Json(serde_json::json!({
                "runId": id.to_string(),
                "status": "already-finished",
                "message": "该运行已结束，无需取消",
            })));
        }
        return Err(api_error(miyo_core::AppError::NotFound(format!(
            "运行（{id}）不存在"
        ))));
    };
    let status = *h.status.lock().unwrap_or_else(|p| p.into_inner());
    if run_status_terminal(status) {
        return Ok(Json(serde_json::json!({
            "runId": id.to_string(),
            "status": status,
            "message": "该运行已结束，无需取消",
        })));
    }
    h.cancel.cancel();
    // 注册表同步进入 cancelling：轮询方（get_run_result）可见中间态，
    // 引擎实际返回终态后由运行任务覆盖。
    *h.status.lock().unwrap_or_else(|p| p.into_inner()) = "cancelling";
    tracing::info!("[agent] run {id} 取消请求已受理");
    Ok(Json(serde_json::json!({
        "runId": id.to_string(),
        "status": "cancelling",
        "hint": "引擎将在当前请求中止后返回已完成步骤（cancelled=true），可用 GET /agent/runs/{runId} 轮询终态",
    })))
}

/// GET `/agent/runs/{id}`：运行状态与摘要（内存注册表优先，落库后走 DB）。
///
/// completed 响应 = RunScenarioResult 同形状（runId/scenarioId/汇总/每步摘要，
/// 正文只带 4KB 预览）；running 响应 = {runId, status}。
pub(super) async fn get_run_result_handler(
    State(state): State<AgentState>,
    AxumPath(id): AxumPath<uuid::Uuid>,
) -> ApiResult<serde_json::Value> {
    ensure_tool_allowed(&state, "get_run_result").await?;
    // 内存：在途运行。
    {
        let runs = state.runs.lock().unwrap_or_else(|p| p.into_inner());
        if let Some(h) = runs.get(&id.to_string()) {
            let status = *h.status.lock().unwrap_or_else(|p| p.into_inner());
            // running / cancelling 都是在途：终态才返回结果体。
            if !run_status_terminal(status) {
                return Ok(Json(
                    serde_json::json!({ "runId": id.to_string(), "status": status }),
                ));
            }
            if let Some(mut v) = h.result.lock().unwrap_or_else(|p| p.into_inner()).clone() {
                // 统一 status 字段（同步响应形状无 status——轮询方以此判定终态）。
                if let Some(obj) = v.as_object_mut() {
                    obj.insert("status".into(), serde_json::json!(status));
                }
                return Ok(Json(v));
            }
        }
    }
    // DB：已完成（重启后仍可查）。
    let Some(run) = repo::get_scenario_run(&state.db, id)
        .await
        .map_err(api_error)?
    else {
        return Err(api_error(miyo_core::AppError::NotFound(format!(
            "运行（{id}）不存在或尚未开始"
        ))));
    };
    let mut results: Vec<miyo_test::runner::EndpointResult> =
        serde_json::from_str(&run.results_json).unwrap_or_else(|e| {
            tracing::warn!("[get_run_result] results_json 解析失败：{e}");
            Vec::new()
        });
    // 读取端重脱敏：旧历史行（脱敏启用前落库的明文数据）不漏明文凭据。
    for r in &mut results {
        redact_endpoint_result(r);
    }
    let variables: std::collections::HashMap<String, String> =
        serde_json::from_str(&run.variables_json).unwrap_or_default();
    let scenario_for_names = repo::get_scenario(&state.db, run.scenario_id).await.ok();
    let step_summaries: Vec<serde_json::Value> = results
        .iter()
        .map(|r| {
            let index = r.step_index.unwrap_or_default();
            let defined = scenario_for_names.as_ref().and_then(|s| {
                match r.phase.as_deref() {
                    Some("setup") => s.setup.get(index),
                    Some("teardown") => s.teardown.get(index),
                    _ => s.steps.get(index),
                }
            });
            serde_json::json!({
                "index": index,
                "phase": r.phase,
                "stepName": defined.and_then(|s| s.display_name()).unwrap_or(r.endpoint_name.as_str()),
                "group": defined.and_then(|s| s.group.as_deref()),
                "endpointName": r.endpoint_name,
                "name": r.endpoint_name,
                "method": r.method,
                "url": r.url,
                "status": r.status,
                "stepStatus": r.effective_status(),
                "durationMs": r.duration_ms,
                "ok": r.ok,
                "assertionFailures": r.outcomes.iter().filter(|o| !o.passed).count(),
                "assertionsTotal": r.outcomes.len(),
                "extracted": r.extracted,
                "error": r.request_error,
                "blockedReason": r.blocked_reason,
                "loopRuns": r.loop_runs,
            })
        })
        .collect();
    Ok(Json(serde_json::json!({
        "runId": run.id.to_string(),
        "status": if run.cancelled { "cancelled" } else { "completed" },
        "scenarioId": run.scenario_id,
        "durationMs": run.duration_ms,
        "totalSteps": run.total_steps,
        "passed": run.ok_count,
        "failed": run.fail_count,
        "skipped": run.skipped_count,
        "cancelled": run.cancelled,
        "stoppedOnFailure": run.stopped_on_failure,
        "variables": redact_vars(&variables),
        "steps": step_summaries,
    })))
}

/// GET `/agent/runs/{id}/steps/{index}`：单步完整详情（请求快照 + 64KB 内
/// 响应正文 + 提取 + 逐条断言）。
pub(super) async fn get_run_step_handler(
    State(state): State<AgentState>,
    AxumPath((id, index)): AxumPath<(uuid::Uuid, usize)>,
) -> ApiResult<serde_json::Value> {
    ensure_tool_allowed(&state, "get_step_result").await?;
    let Some(run) = repo::get_scenario_run(&state.db, id)
        .await
        .map_err(api_error)?
    else {
        return Err(api_error(miyo_core::AppError::NotFound(format!(
            "运行（{id}）不存在"
        ))));
    };
    let mut results: Vec<miyo_test::runner::EndpointResult> =
        serde_json::from_str(&run.results_json).unwrap_or_default();
    // 读取端重脱敏：兜底旧历史行的明文凭据。
    for r in &mut results {
        redact_endpoint_result(r);
    }
    let scenario_for_names = repo::get_scenario(&state.db, run.scenario_id).await.ok();
    let Some(r) = results.get(index) else {
        return Err(api_error(miyo_core::AppError::NotFound(format!(
            "步骤位次 {index} 越界（该运行共 {} 步结果）",
            results.len()
        ))));
    };
    let outcomes: Vec<serde_json::Value> = r
        .outcomes
        .iter()
        .map(|o| {
            serde_json::json!({
                "description": o.description,
                "passed": o.passed,
                "reason": o.reason,
                "expected": o.expected,
                "actual": o.actual,
            })
        })
        .collect();
    let step_index = r.step_index.unwrap_or_default();
    let defined = scenario_for_names
        .as_ref()
        .and_then(|s| match r.phase.as_deref() {
            Some("setup") => s.setup.get(step_index),
            Some("teardown") => s.teardown.get(step_index),
            _ => s.steps.get(step_index),
        });
    Ok(Json(serde_json::json!({
        "runId": run.id.to_string(),
        "index": index,
        "phase": r.phase,
        "stepName": defined.and_then(|s| s.display_name()).unwrap_or(r.endpoint_name.as_str()),
        "group": defined.and_then(|s| s.group.as_deref()),
        "name": r.endpoint_name,
        "method": r.method,
        "ok": r.ok,
        "stepStatus": r.effective_status(),
        "status": r.status,
        "durationMs": r.duration_ms,
        "loopRuns": r.loop_runs,
        "error": r.request_error,
        "blockedReason": r.blocked_reason,
        "request": r.response.as_ref().and_then(|resp| resp.request.clone()),
        "response": r.response.as_ref().map(|resp| serde_json::json!({
            "status": resp.status,
            "headers": resp.headers,
            "body": resp.body,
            "contentType": resp.content_type,
            "durationMs": resp.duration_ms,
            "sizeBytes": resp.size_bytes,
            "truncated": resp.truncated,
            "historyTruncated": resp.history_truncated,
        })),
        "extracted": r.extracted,
        "assertions": outcomes,
    })))
}
