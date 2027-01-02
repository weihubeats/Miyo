//! 接口测试用例 CRUD 与单用例运行 API。

use super::*;

/// 用例快照 → RequestSpec（镜像前端 restoreBody：body_type/body_content 展开为 BodySpec）。
pub(super) fn case_spec(case: &miyo_core::model::TestCase) -> miyo_core::model::RequestSpec {
    use miyo_core::model::{BodySpec, KeyValue, RequestSpec};
    let body: BodySpec = match case.body_type.as_str() {
        "json" => BodySpec::Json {
            raw: case.body_content.clone(),
        },
        "raw" | "text" => BodySpec::Text {
            raw: case.body_content.clone(),
        },
        "urlencoded" => BodySpec::UrlEncoded {
            fields: serde_json::from_str::<Vec<KeyValue>>(&case.body_content).unwrap_or_default(),
        },
        "form-data" | "multipart" => BodySpec::Multipart {
            fields: serde_json::from_str::<Vec<miyo_core::model::MultipartField>>(
                &case.body_content,
            )
            .unwrap_or_default(),
        },
        "graphql" => BodySpec::GraphQL {
            spec: serde_json::from_str(&case.body_content).unwrap_or_default(),
        },
        "binary" => BodySpec::Binary {
            path: case.body_content.clone(),
        },
        _ => BodySpec::None,
    };
    RequestSpec {
        params: case.params.clone(),
        headers: case.headers.clone(),
        path_variables: case.path_variables.clone(),
        auth: case
            .auth
            .clone()
            .unwrap_or(miyo_core::model::AuthSpec::None),
        body,
        active_tab: None,
        timeout_ms: case.timeout_ms,
        follow_redirects: true,
        tests: None,
        disable_cookies: case.disable_cookies,
        body_docs: Default::default(),
        scripts: None,
    }
}

/// GET /agent/endpoints/{id}/test-cases：接口的用例列表。
pub(super) async fn list_test_cases_handler(
    State(state): State<AgentState>,
    AxumPath(id): AxumPath<uuid::Uuid>,
) -> ApiResult<Vec<miyo_core::model::TestCase>> {
    ensure_tool_allowed(&state, "list_test_cases").await?;
    let mut cases = repo::list_test_cases(&state.db, id)
        .await
        .map_err(api_error)?;
    for c in &mut cases {
        redact_test_case(c);
    }
    Ok(Json(cases))
}

/// POST /agent/test-cases：新建用例（body = TestCase JSON；id 缺省自动生成）。
pub(super) async fn create_test_case_handler(
    State(state): State<AgentState>,
    Json(mut case): Json<miyo_core::model::TestCase>,
) -> ApiResult<miyo_core::model::TestCase> {
    ensure_tool_allowed(&state, "create_test_case").await?;
    if case.name.trim().is_empty() {
        return Err(api_error(miyo_core::AppError::Validation(
            "用例名称不能为空".into(),
        )));
    }
    if case.id.is_nil() {
        case.id = uuid::Uuid::new_v4();
    }
    if case.created_at == chrono::DateTime::<chrono::Utc>::UNIX_EPOCH {
        case.created_at = chrono::Utc::now();
    }
    let created = repo::create_test_case(&state.db, &case)
        .await
        .map_err(api_error)?;
    tracing::info!(
        "[agent] create_test_case：{}（{} {}）",
        created.name,
        created.method.as_str(),
        created.url_path
    );
    // 返回给 AI 的定义脱敏（落库保持原样；UI 明文可见）。
    let mut out = created;
    redact_test_case(&mut out);
    Ok(Json(out))
}

/// GET /agent/test-cases/{id}：用例详情。
pub(super) async fn get_test_case_handler(
    State(state): State<AgentState>,
    AxumPath(id): AxumPath<uuid::Uuid>,
) -> ApiResult<miyo_core::model::TestCase> {
    ensure_tool_allowed(&state, "get_test_case").await?;
    let mut case = repo::get_test_case(&state.db, id)
        .await
        .map_err(api_error)?
        .ok_or_else(|| {
            api_error(miyo_core::AppError::NotFound(format!(
                "测试用例 {id} 不存在"
            )))
        })?;
    redact_test_case(&mut case);
    Ok(Json(case))
}

/// PUT /agent/test-cases/{id}：整体更新（全字段覆盖语义）。
pub(super) async fn update_test_case_handler(
    State(state): State<AgentState>,
    AxumPath(id): AxumPath<uuid::Uuid>,
    Json(case): Json<miyo_core::model::TestCase>,
) -> ApiResult<miyo_core::model::TestCase> {
    ensure_tool_allowed(&state, "update_test_case").await?;
    let existing = repo::get_test_case(&state.db, id)
        .await
        .map_err(api_error)?
        .ok_or_else(|| {
            api_error(miyo_core::AppError::NotFound(format!(
                "测试用例 {id} 不存在"
            )))
        })?;
    repo::update_test_case_meta(
        &state.db,
        id,
        case.name.trim(),
        &case.category,
        &case.folder,
    )
    .await
    .map_err(api_error)?;
    repo::update_test_case_content(
        &state.db,
        id,
        case.method,
        &case.url_path,
        &case.path_variables,
        &case.params,
        &case.headers,
        &case.body_type,
        &case.body_content,
        &case.assertions,
        &case.extractors,
        &case.auth,
        case.timeout_ms,
        case.disable_cookies,
    )
    .await
    .map_err(api_error)?;
    let updated = repo::get_test_case(&state.db, id)
        .await
        .map_err(api_error)?
        .unwrap_or(existing);
    let mut out = updated;
    redact_test_case(&mut out);
    Ok(Json(out))
}

/// DELETE /agent/test-cases/{id}。
pub(super) async fn delete_test_case_handler(
    State(state): State<AgentState>,
    AxumPath(id): AxumPath<uuid::Uuid>,
) -> ApiResult<serde_json::Value> {
    ensure_tool_allowed(&state, "delete_test_case").await?;
    repo::delete_test_case(&state.db, id)
        .await
        .map_err(api_error)?;
    Ok(Json(serde_json::json!({ "deleted": true, "id": id })))
}

/// POST /agent/test-cases/{id}/run：执行用例（同一 miyo-test 引擎，强制发送；
/// 落执行历史并回写摘要；64KB 截断 + 脱敏与场景运行同口径）。
pub(super) async fn run_test_case_handler(
    State(state): State<AgentState>,
    AxumPath(id): AxumPath<uuid::Uuid>,
    body: Option<Json<RunTestCaseRequest>>,
) -> ApiResult<serde_json::Value> {
    use miyo_core::{apply_global_params, render_spec, resolve_variables};
    ensure_tool_allowed(&state, "run_test_case").await?;
    let req = body.map(|Json(v)| v).unwrap_or_default();
    let case = repo::get_test_case(&state.db, id)
        .await
        .map_err(api_error)?
        .ok_or_else(|| {
            api_error(miyo_core::AppError::NotFound(format!(
                "测试用例 {id} 不存在"
            )))
        })?;
    let ep = repo::get_endpoint(&state.db, case.request_id)
        .await
        .map_err(api_error)?;
    let vars = merged_variables(&state.db, ep.project_id, req.environment_id, None)
        .await
        .map_err(api_error)?;

    // 运行用例的合成 Endpoint：请求快照来自用例，tests 挂断言 / 提取（引擎求值）。
    let mut run_ep = ep.clone();
    run_ep.name = case.name.clone();
    run_ep.method = case.method;
    run_ep.request.tests = Some(serde_json::json!({
        "assertions": case.assertions,
        "extract": case.extractors,
    }));
    let spec = case_spec(&case);
    let global_params = repo::get_global_params(&state.db)
        .await
        .map_err(api_error)?;
    let mut spec = render_spec(&spec, &vars);
    apply_global_params(&mut spec, &global_params, &vars);

    // URL：绝对直用；否则 {{base_url}} 前缀 + 路径变量代入（url_template_for 同构）。
    let is_abs = case.url_path.contains("://");
    let with_vars = apply_path_vars(&case.url_path, &case.path_variables);
    let url_template = if is_abs {
        with_vars
    } else if with_vars.starts_with('/') {
        format!("{{{{base_url}}}}{with_vars}")
    } else {
        format!("{{{{base_url}}}}/{with_vars}")
    };
    let url = resolve_variables(&url_template, &vars);
    if !url.starts_with("http://") && !url.starts_with("https://") {
        return Err(api_error(miyo_core::AppError::Validation(format!(
            "解析后的 URL 非法：{url}。环境缺少 base_url？"
        ))));
    }

    let timeout_ms = case
        .timeout_ms
        .or(spec.timeout_ms)
        .or(global_timeout_ms(&state.db).await)
        .unwrap_or(miyo_http::client::DEFAULT_TIMEOUT_MS);

    let started_at = chrono::Utc::now();
    let mut runtime = std::collections::HashMap::new();
    let (result, _) = miyo_test::runner::run_endpoint_with_cancel(
        &run_ep,
        &url,
        &spec,
        &mut runtime,
        Some(timeout_ms),
        None,
        true,
    )
    .await;

    // 落执行历史（fail-open）+ 摘要回写：与 Tauri 命令层同口径。
    let run_id = uuid::Uuid::new_v4();
    let ok_count = result.outcomes.iter().filter(|o| o.passed).count() as i64;
    let fail_count = result.outcomes.iter().filter(|o| !o.passed).count() as i64;
    let status = if result.cancelled {
        miyo_core::model::TestCaseStatus::Failed
    } else if result.ok {
        miyo_core::model::TestCaseStatus::Success
    } else {
        miyo_core::model::TestCaseStatus::Failed
    };
    let mut snapshot = result.clone();
    if let Some(resp) = snapshot.response.as_mut() {
        if resp.body.len() > HISTORY_BODY_BYTES {
            let (body, _) = truncate_utf8(&resp.body, HISTORY_BODY_BYTES);
            resp.body = body;
            resp.history_truncated = true;
        }
    }
    // 全量脱敏（请求快照 / 响应头 / body / 提取值 / 断言值）：同一份
    // results_json 会随 list_test_case_runs / get_test_case_run 回读。
    redact_endpoint_result(&mut snapshot);
    let record = miyo_core::model::TestCaseRun {
        id: run_id,
        case_id: case.id,
        endpoint_id: Some(ep.id),
        environment_id: req.environment_id,
        started_at,
        finished_at: chrono::Utc::now(),
        duration_ms: result.duration_ms,
        status,
        status_code: result.status,
        ok_count: ok_count.max(0) as u32,
        fail_count: fail_count.max(0) as u32,
        error: result.request_error.clone(),
        results_json: serde_json::to_string(&snapshot).unwrap_or_else(|_| "{}".to_string()),
    };
    let ran_at = record.finished_at;
    if let Err(e) = async {
        repo::save_test_case_run(&state.db, &record).await?;
        repo::prune_test_case_runs(&state.db, case.id, repo::TEST_CASE_RUN_KEEP).await?;
        repo::update_test_case_run_summary(
            &state.db,
            case.id,
            status,
            ran_at,
            Some(record.ok_count),
            Some(record.fail_count),
        )
        .await
    }
    .await
    {
        tracing::warn!("[agent] run_test_case：落历史失败 {e}");
    }
    tracing::info!(
        "[agent] run_test_case：{} {} {} → {}（{}ms，断言 {}/{}）",
        case.name,
        case.method.as_str(),
        redact_url(&url),
        result
            .status
            .map(|s| s.to_string())
            .unwrap_or_else(|| "—".into()),
        result.duration_ms.unwrap_or(0.0) as u64,
        ok_count,
        ok_count + fail_count,
    );
    Ok(Json(serde_json::json!({
        "runId": run_id,
        "caseId": case.id,
        "result": snapshot,
    })))
}

/// GET /agent/test-cases/{id}/runs：用例执行历史（新→旧）。
pub(super) async fn list_test_case_runs_handler(
    State(state): State<AgentState>,
    AxumPath(id): AxumPath<uuid::Uuid>,
    Query(q): Query<RunsQuery>,
) -> ApiResult<Vec<miyo_core::model::TestCaseRunSummary>> {
    ensure_tool_allowed(&state, "list_test_case_runs").await?;
    // summary 列表：不含 results_json（每条最大 64KB×步数），列表页无需全文，
    // 读取端重脱敏也随之免除（正文经 get_test_case_run 详情按需取、单独脱敏）。
    let runs =
        repo::list_test_case_run_summaries(&state.db, id, q.limit.unwrap_or(50).clamp(1, 200))
            .await
            .map_err(api_error)?;
    Ok(Json(runs))
}

/// GET /agent/test-case-runs/{id}：单条执行历史详情。
pub(super) async fn get_test_case_run_handler(
    State(state): State<AgentState>,
    AxumPath(id): AxumPath<uuid::Uuid>,
) -> ApiResult<miyo_core::model::TestCaseRun> {
    ensure_tool_allowed(&state, "get_test_case_run").await?;
    let mut run = repo::get_test_case_run(&state.db, id)
        .await
        .map_err(api_error)?
        .ok_or_else(|| {
            api_error(miyo_core::AppError::NotFound(format!(
                "执行历史 {id} 不存在"
            )))
        })?;
    if let Ok(mut snap) =
        serde_json::from_str::<miyo_test::runner::EndpointResult>(&run.results_json)
    {
        redact_endpoint_result(&mut snap);
        if let Ok(json) = serde_json::to_string(&snap) {
            run.results_json = json;
        }
    }
    Ok(Json(run))
}

#[derive(Debug, Default, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RunTestCaseRequest {
    pub environment_id: Option<uuid::Uuid>,
}
