//! MCP tools/call 具体工具分发实现。

use super::*;

pub(super) async fn call_tool(
    client: &ControlClient,
    params: &Value,
    extra: &mut Vec<String>,
) -> Result<Value, ToolFailure> {
    let name = params["name"].as_str().unwrap_or_default();
    // 注册表兜底：未注册工具在协议层即拒绝（与 tools/list 单源一致）。
    let Some(meta) = miyo_agent::registry::tool_meta(name) else {
        return Err(ToolFailure::new(
            "TOOL_NOT_FOUND",
            format!("未注册的 MCP 工具：{name}"),
        ));
    };
    // 服务端兜底之外的第一道拦截：停用的工具调用即报错（响应 isError）。
    if let Ok(states) = client.list_tool_states().await {
        if let Some(s) = states.iter().find(|s| s.name == name) {
            if !s.enabled {
                return Err(ToolFailure::new(
                    "PERMISSION_DENIED",
                    format!("工具 {name} 已在 Miyo 设置 → MCP 服务中停用"),
                ));
            }
        }
    }
    let args = params.get("arguments").cloned().unwrap_or(json!({}));
    // 并发控制：注册表 concurrent=false 的工具按名串行（防 read-modify-write
    // 交错覆盖，如 save_scenario_script / update_* 系列）。
    let _serial = if meta.concurrent {
        None
    } else {
        Some(serial_gate(name).await)
    };
    let value: Value = match name {
        "save_curl" => {
            let command = str_arg(&args, "command").ok_or_else(|| {
                ToolFailure::new("INVALID_ARGUMENT", "缺少必填参数 command".to_string())
            })?;
            let project_id = opt_uuid_arg(&args, "projectId")
                .map_err(|e| ToolFailure::new("INVALID_ARGUMENT", e))?;
            let folder_id = opt_uuid_arg(&args, "folderId")
                .map_err(|e| ToolFailure::new("INVALID_ARGUMENT", e))?;
            serde_json::to_value(
                client
                    .save_curl(command, str_arg(&args, "name"), project_id, folder_id)
                    .await
                    .map_err(|e| tool_fail("ENDPOINT", &e))?,
            )
            .unwrap_or(serde_json::Value::Null)
        }
        "list_projects" => serde_json::to_value(
            client
                .list_projects()
                .await
                .map_err(|e| tool_fail("PROJECT", &e))?,
        )
        .unwrap_or(serde_json::Value::Null),
        "get_endpoint" => {
            let endpoint_id: Uuid = str_arg(&args, "endpointId")
                .ok_or_else(|| {
                    ToolFailure::new("INVALID_ARGUMENT", "缺少必填参数 endpointId".to_string())
                })?
                .parse()
                .map_err(|_| {
                    ToolFailure::new("INVALID_ARGUMENT", "endpointId 不是合法 UUID".to_string())
                })?;
            serde_json::to_value(
                client
                    .get_endpoint(endpoint_id)
                    .await
                    .map_err(|e| tool_fail("ENDPOINT", &e))?,
            )
            .unwrap_or(serde_json::Value::Null)
        }
        "send_endpoint" => {
            let endpoint_id: Uuid = str_arg(&args, "endpointId")
                .ok_or_else(|| {
                    ToolFailure::new("INVALID_ARGUMENT", "缺少必填参数 endpointId".to_string())
                })?
                .parse()
                .map_err(|_| {
                    ToolFailure::new("INVALID_ARGUMENT", "endpointId 不是合法 UUID".to_string())
                })?;
            let mut payload = serde_json::json!({});
            for key in ["url", "headers", "query", "body", "variables"] {
                if let Some(v) = args.get(key) {
                    if !v.is_null() {
                        payload[key] = v.clone();
                    }
                }
            }
            if let Some(id) = opt_uuid_arg(&args, "environmentId")
                .map_err(|e| ToolFailure::new("INVALID_ARGUMENT", e))?
            {
                payload["environmentId"] = serde_json::json!(id.to_string());
            }
            if let Some(t) = args.get("timeoutMs").and_then(|v| v.as_f64()) {
                payload["timeoutMs"] = serde_json::json!(t as u64);
            }
            serde_json::to_value(
                client
                    .execute_endpoint(endpoint_id, payload)
                    .await
                    .map_err(|e| tool_fail("ENDPOINT", &e))?,
            )
            .unwrap_or(serde_json::Value::Null)
        }
        "run_scenario" => {
            let scenario_id: Uuid = str_arg(&args, "scenarioId")
                .ok_or_else(|| {
                    ToolFailure::new("INVALID_ARGUMENT", "缺少必填参数 scenarioId".to_string())
                })?
                .parse()
                .map_err(|_| {
                    ToolFailure::new("INVALID_ARGUMENT", "scenarioId 不是合法 UUID".to_string())
                })?;
            let mut payload = serde_json::json!({});
            if let Some(v) = args.get("stopOnFailure") {
                if !v.is_null() {
                    payload["stopOnFailure"] = v.clone();
                }
            }
            if let Some(v) = args.get("variables") {
                if !v.is_null() {
                    payload["variables"] = v.clone();
                }
            }
            if let Some(id) = opt_uuid_arg(&args, "environmentId")
                .map_err(|e| ToolFailure::new("INVALID_ARGUMENT", e))?
            {
                payload["environmentId"] = serde_json::json!(id.to_string());
            }
            if let Some(v) = args.get("autoIdempotency").and_then(|v| v.as_bool()) {
                payload["autoIdempotency"] = serde_json::json!(v);
            }
            for key in [
                "stepIndices",
                "startFromStep",
                "groups",
                "reuseVariablesFromRunId",
                "includeLifecycle",
            ] {
                if let Some(v) = args.get(key) {
                    if !v.is_null() {
                        payload[key] = v.clone();
                    }
                }
            }
            // 默认不内联每步正文；调用方显式 includeBody=true 才带上。
            let include_body = args
                .get("includeBody")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            payload["includeBody"] = serde_json::json!(include_body);
            // 数据驱动：多组数据独立执行（每组变量隔离、独立落历史、
            // 响应为逐行汇总——raw 形状，见下方 dataSets 分支）。
            if let Some(ds) = args.get("dataSets").filter(|v| v.is_array()) {
                payload["dataSets"] = ds.clone();
            }
            let wait = args.get("wait").and_then(|v| v.as_bool()).unwrap_or(true);
            payload["wait"] = serde_json::json!(wait);
            // 进度通知：客户端带 _meta.progressToken 时，运行期间轮询
            // /agent/runs/{id}/progress 并转发 notifications/progress。
            let progress_token = params["_meta"]["progressToken"].clone();
            let run_id_owned = uuid::Uuid::new_v4();
            let notify_progress = !progress_token.is_null();
            if notify_progress {
                payload["runId"] = serde_json::json!(run_id_owned.to_string());
            }
            if !wait {
                // 异步：立即返回 runId（JSON 形状与同步不同），原样透传。
                let raw = client
                    .run_scenario_raw(scenario_id, payload)
                    .await
                    .map_err(|e| tool_fail("SCENARIO", &e))?;
                return Ok(tool_result(ok_envelope(raw), false));
            }
            // dataSets 数据驱动：响应为逐行汇总（非 RunScenarioResult 形状），
            // 走 raw 通道透传；进度轮询不适用（响应即全部行）。
            if payload
                .get("dataSets")
                .is_some_and(|v| v.as_array().is_some_and(|a| !a.is_empty()))
            {
                let raw = client
                    .run_scenario_raw(scenario_id, payload)
                    .await
                    .map_err(|e| tool_fail("SCENARIO", &e))?;
                return Ok(tool_result(ok_envelope(raw), false));
            }
            // 同步等待：起进度轮询任务（客户端给了 progressToken 才有输出），
            // 轮询通知经 channel 收集，主调用返回后并入 extra 输出行。
            let (progress_task, progress_rx) = if notify_progress {
                let (tx, rx) = tokio::sync::mpsc::unbounded_channel::<String>();
                (
                    Some(spawn_progress_poller(
                        client.clone(),
                        run_id_owned,
                        progress_token,
                        tx,
                    )),
                    Some(rx),
                )
            } else {
                (None, None)
            };
            let result = serde_json::to_value(
                client
                    .run_scenario(scenario_id, payload)
                    .await
                    .map_err(|e| tool_fail("SCENARIO", &e))?,
            )
            .unwrap_or(serde_json::Value::Null);
            if let Some(task) = progress_task {
                task.abort();
            }
            if let Some(mut rx) = progress_rx {
                while let Ok(line) = rx.try_recv() {
                    extra.push(line);
                }
            }
            result
        }
        "list_scenarios" => {
            let project_id = opt_uuid_arg(&args, "projectId")
                .map_err(|e| ToolFailure::new("INVALID_ARGUMENT", e))?;
            serde_json::to_value(
                client
                    .list_scenarios(project_id)
                    .await
                    .map_err(|e| tool_fail("PROJECT", &e))?,
            )
            .unwrap_or(serde_json::Value::Null)
        }
        "create_scenario" => {
            let name = str_arg(&args, "name")
                .ok_or_else(|| {
                    ToolFailure::new(
                        "INVALID_ARGUMENT",
                        "缺少必填参数 name（不可为空）".to_string(),
                    )
                })?
                .to_string();
            let project_id = opt_uuid_arg(&args, "projectId")
                .map_err(|e| ToolFailure::new("INVALID_ARGUMENT", e))?;
            let description = str_arg(&args, "description").map(str::to_string);
            let endpoint_ids = uuid_list_arg(&args, "endpointIds")
                .map_err(|e| ToolFailure::new("INVALID_ARGUMENT", e))?;
            // steps 完整定义优先（AI 方言由服务端归一化）。
            if let Some(steps) = args.get("steps").and_then(|v| v.as_array()) {
                let category = str_arg(&args, "category");
                serde_json::to_value(
                    client
                        .create_scenario_full(
                            &name,
                            project_id,
                            description.as_deref(),
                            category,
                            steps,
                        )
                        .await
                        .map_err(|e| tool_fail("SCENARIO", &e))?,
                )
                .unwrap_or(serde_json::Value::Null)
            } else {
                serde_json::to_value(
                    client
                        .create_scenario(&name, project_id, description.as_deref(), &endpoint_ids)
                        .await
                        .map_err(|e| tool_fail("SCENARIO", &e))?,
                )
                .unwrap_or(serde_json::Value::Null)
            }
        }
        "get_scenario" => {
            let scenario_id: Uuid = str_arg(&args, "scenarioId")
                .ok_or_else(|| {
                    ToolFailure::new("INVALID_ARGUMENT", "缺少必填参数 scenarioId".to_string())
                })?
                .parse()
                .map_err(|_| {
                    ToolFailure::new("INVALID_ARGUMENT", "scenarioId 不是合法 UUID".to_string())
                })?;
            let include = args
                .get("includeEndpointSnapshot")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            serde_json::to_value(
                client
                    .get_scenario_with(scenario_id, include)
                    .await
                    .map_err(|e| tool_fail("SCENARIO", &e))?,
            )
            .unwrap_or(serde_json::Value::Null)
        }
        "list_scenario_runs" => {
            let scenario_id = uuid_req(&args, "scenarioId")?;
            let limit = args.get("limit").and_then(|v| v.as_i64());
            serde_json::to_value(
                client
                    .list_scenario_runs(scenario_id, limit)
                    .await
                    .map_err(|e| tool_fail("SCENARIO", &e))?,
            )
            .unwrap_or(serde_json::Value::Null)
        }
        "preview_scenario" => {
            let scenario_id = uuid_req(&args, "scenarioId")?;
            serde_json::to_value(
                client
                    .preview_scenario(scenario_id, args.clone())
                    .await
                    .map_err(|e| tool_fail("SCENARIO", &e))?,
            )
            .unwrap_or(serde_json::Value::Null)
        }
        "save_scenario_script" => {
            let scenario_id: Uuid = str_arg(&args, "scenarioId")
                .ok_or_else(|| {
                    ToolFailure::new("INVALID_ARGUMENT", "缺少必填参数 scenarioId".to_string())
                })?
                .parse()
                .map_err(|_| {
                    ToolFailure::new("INVALID_ARGUMENT", "scenarioId 不是合法 UUID".to_string())
                })?;
            let script = args.get("script").and_then(|v| v.as_str()).unwrap_or("");
            serde_json::to_value(
                client
                    .save_scenario_script(
                        scenario_id,
                        if script.is_empty() {
                            None
                        } else {
                            Some(script)
                        },
                    )
                    .await
                    .map_err(|e| tool_fail("SCENARIO", &e))?,
            )
            .unwrap_or(serde_json::Value::Null)
        }
        "list_endpoints" => {
            let project_id: Uuid = str_arg(&args, "projectId")
                .ok_or_else(|| {
                    ToolFailure::new("INVALID_ARGUMENT", "缺少必填参数 projectId".to_string())
                })?
                .parse()
                .map_err(|_| ToolFailure::new("INVALID_ARGUMENT", "projectId 不是合法 UUID"))?;
            // 筛选/分页 query 直传（服务端逐项校验；非法值 400 → VALIDATION_FAILED）。
            let mut query: Vec<String> = Vec::new();
            if let Some(n) = str_arg(&args, "name") {
                query.push(format!("name={}", urlencoding_encode(n)));
            }
            if let Some(p) = str_arg(&args, "path") {
                query.push(format!("path={}", urlencoding_encode(p)));
            }
            if let Some(m) = str_arg(&args, "method") {
                query.push(format!("method={}", urlencoding_encode(m)));
            }
            if let Some(id) = opt_uuid_arg(&args, "folderId")
                .map_err(|e| ToolFailure::new("INVALID_ARGUMENT", e))?
            {
                query.push(format!("folderId={id}"));
            }
            if let Some(v) = args.get("limit").and_then(|v| v.as_u64()) {
                query.push(format!("limit={v}"));
            }
            if let Some(v) = args.get("offset").and_then(|v| v.as_u64()) {
                query.push(format!("offset={v}"));
            }
            serde_json::to_value(
                client
                    .list_endpoints_filtered(project_id, &query.join("&"))
                    .await
                    .map_err(|e| tool_fail("ENDPOINT", &e))?,
            )
            .unwrap_or(serde_json::Value::Null)
        }
        "list_environments" => {
            let project_id = opt_uuid_arg(&args, "projectId")
                .map_err(|e| ToolFailure::new("INVALID_ARGUMENT", e))?;
            serde_json::to_value(
                client
                    .list_environments(project_id)
                    .await
                    .map_err(|e| tool_fail("ENVIRONMENT", &e))?,
            )
            .unwrap_or(serde_json::Value::Null)
        }
        "get_environment" => {
            let env_id = uuid_req(&args, "environmentId")?;
            serde_json::to_value(
                client
                    .get_environment(env_id)
                    .await
                    .map_err(|e| tool_fail("ENVIRONMENT", &e))?,
            )
            .unwrap_or(serde_json::Value::Null)
        }
        "update_scenario" => {
            let scenario_id = uuid_req(&args, "scenarioId")?;
            let mut body = serde_json::json!({});
            for key in ["name", "description", "category", "steps"] {
                if let Some(v) = args.get(key) {
                    if !v.is_null() {
                        body[key] = v.clone();
                    }
                }
            }
            serde_json::to_value(
                client
                    .update_scenario(scenario_id, body)
                    .await
                    .map_err(|e| tool_fail("SCENARIO", &e))?,
            )
            .unwrap_or(serde_json::Value::Null)
        }
        "delete_scenario" => {
            let scenario_id = uuid_req(&args, "scenarioId")?;
            serde_json::to_value(
                client
                    .delete_scenario(scenario_id)
                    .await
                    .map_err(|e| tool_fail("SCENARIO", &e))?,
            )
            .unwrap_or(serde_json::Value::Null)
        }
        "add_scenario_step" => {
            let scenario_id = uuid_req(&args, "scenarioId")?;
            let step = args.get("step").cloned().unwrap_or(serde_json::Value::Null);
            let index = args
                .get("index")
                .and_then(|v| v.as_u64())
                .map(|v| v as usize);
            serde_json::to_value(
                client
                    .add_scenario_step(scenario_id, step, index)
                    .await
                    .map_err(|e| tool_fail("SCENARIO", &e))?,
            )
            .unwrap_or(serde_json::Value::Null)
        }
        "update_scenario_step" => {
            let scenario_id = uuid_req(&args, "scenarioId")?;
            let index = args.get("index").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
            let step = args.get("step").cloned().unwrap_or(serde_json::Value::Null);
            serde_json::to_value(
                client
                    .update_scenario_step(scenario_id, index, step)
                    .await
                    .map_err(|e| tool_fail("SCENARIO", &e))?,
            )
            .unwrap_or(serde_json::Value::Null)
        }
        "delete_scenario_step" => {
            let scenario_id = uuid_req(&args, "scenarioId")?;
            let index = args.get("index").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
            serde_json::to_value(
                client
                    .delete_scenario_step(scenario_id, index)
                    .await
                    .map_err(|e| tool_fail("SCENARIO", &e))?,
            )
            .unwrap_or(serde_json::Value::Null)
        }
        "validate_scenario" => {
            let scenario_id = uuid_req(&args, "scenarioId")?;
            let env = opt_uuid_arg(&args, "environmentId")
                .map_err(|e| ToolFailure::new("INVALID_ARGUMENT", e))?;
            let runtime_vars: Vec<String> = args
                .get("runtimeVariables")
                .and_then(|v| v.as_array())
                .map(|a| {
                    a.iter()
                        .filter_map(|x| x.as_str())
                        .map(str::to_string)
                        .collect()
                })
                .unwrap_or_default();
            serde_json::to_value(
                client
                    .validate_scenario(scenario_id, env, &runtime_vars)
                    .await
                    .map_err(|e| tool_fail("SCENARIO", &e))?,
            )
            .unwrap_or(serde_json::Value::Null)
        }
        "list_test_cases" => {
            let endpoint_id = uuid_req(&args, "endpointId")?;
            serde_json::to_value(
                client
                    .list_test_cases(endpoint_id)
                    .await
                    .map_err(|e| tool_fail("TESTCASE", &e))?,
            )
            .unwrap_or(serde_json::Value::Null)
        }
        "get_test_case" => {
            let case_id = uuid_req(&args, "caseId")?;
            serde_json::to_value(
                client
                    .get_test_case(case_id)
                    .await
                    .map_err(|e| tool_fail("TESTCASE", &e))?,
            )
            .unwrap_or(serde_json::Value::Null)
        }
        "create_test_case" => {
            let endpoint_id = uuid_req(&args, "endpointId")?;
            let case = build_test_case_json(endpoint_id, &args);
            serde_json::to_value(
                client
                    .create_test_case(case)
                    .await
                    .map_err(|e| tool_fail("TESTCASE", &e))?,
            )
            .unwrap_or(serde_json::Value::Null)
        }
        "update_test_case" => {
            let case_id = uuid_req(&args, "caseId")?;
            // 更新 = 读现状 → 覆盖提供的字段（字段缺省保留原值的合并语义）。
            let existing = client
                .get_test_case(case_id)
                .await
                .map_err(|e| tool_fail("TESTCASE", &e))?;
            let case = merge_test_case_json(existing, &args);
            serde_json::to_value(
                client
                    .update_test_case(case_id, case)
                    .await
                    .map_err(|e| tool_fail("TESTCASE", &e))?,
            )
            .unwrap_or(serde_json::Value::Null)
        }
        "delete_test_case" => {
            let case_id = uuid_req(&args, "caseId")?;
            serde_json::to_value(
                client
                    .delete_test_case(case_id)
                    .await
                    .map_err(|e| tool_fail("TESTCASE", &e))?,
            )
            .unwrap_or(serde_json::Value::Null)
        }
        "run_test_case" => {
            let case_id = uuid_req(&args, "caseId")?;
            let env = opt_uuid_arg(&args, "environmentId")
                .map_err(|e| ToolFailure::new("INVALID_ARGUMENT", e))?;
            serde_json::to_value(
                client
                    .run_test_case(case_id, env)
                    .await
                    .map_err(|e| tool_fail("TESTCASE", &e))?,
            )
            .unwrap_or(serde_json::Value::Null)
        }
        "list_test_case_runs" => {
            let case_id = uuid_req(&args, "caseId")?;
            let limit = args.get("limit").and_then(|v| v.as_i64());
            serde_json::to_value(
                client
                    .list_test_case_runs(case_id, limit)
                    .await
                    .map_err(|e| tool_fail("TESTCASE", &e))?,
            )
            .unwrap_or(serde_json::Value::Null)
        }
        "get_test_case_run" => {
            let run_id = uuid_req(&args, "runId")?;
            serde_json::to_value(
                client
                    .get_test_case_run(run_id)
                    .await
                    .map_err(|e| tool_fail("TESTCASE", &e))?,
            )
            .unwrap_or(serde_json::Value::Null)
        }
        "get_run_result" => {
            let run_id = uuid_req(&args, "runId")?;
            serde_json::to_value(
                client
                    .get_run_result(run_id)
                    .await
                    .map_err(|e| tool_fail("RUN", &e))?,
            )
            .unwrap_or(serde_json::Value::Null)
        }
        "get_step_result" => {
            let run_id = uuid_req(&args, "runId")?;
            let index = args.get("stepIndex").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
            serde_json::to_value(
                client
                    .get_run_step(run_id, index)
                    .await
                    .map_err(|e| tool_fail("RUN", &e))?,
            )
            .unwrap_or(serde_json::Value::Null)
        }
        "analyze_run_failure" => {
            let run_id = uuid_req(&args, "runId")?;
            serde_json::to_value(
                client
                    .analyze_run(run_id)
                    .await
                    .map_err(|e| tool_fail("RUN", &e))?,
            )
            .unwrap_or(serde_json::Value::Null)
        }
        // ---- AI 测试中心：分析 / 生成类（只读，产出草稿不落库）----
        "analyze_api_dependencies" => {
            let project_id = opt_uuid_arg(&args, "projectId")
                .map_err(|e| ToolFailure::new("INVALID_ARGUMENT", e))?;
            serde_json::to_value(
                client
                    .analyze_dependencies(project_id)
                    .await
                    .map_err(|e| tool_fail("PROJECT", &e))?,
            )
            .unwrap_or(serde_json::Value::Null)
        }
        "analyze_project_test_coverage" => {
            let project_id = opt_uuid_arg(&args, "projectId")
                .map_err(|e| ToolFailure::new("INVALID_ARGUMENT", e))?;
            serde_json::to_value(
                client
                    .analyze_test_coverage(project_id)
                    .await
                    .map_err(|e| tool_fail("PROJECT", &e))?,
            )
            .unwrap_or(serde_json::Value::Null)
        }
        "generate_test_cases" => {
            let endpoint_id = uuid_req(&args, "endpointId")?;
            serde_json::to_value(
                client
                    .generate_test_case_drafts(endpoint_id)
                    .await
                    .map_err(|e| tool_fail("TEST_CASE", &e))?,
            )
            .unwrap_or(serde_json::Value::Null)
        }
        "generate_integration_scenario" => {
            let project_id = opt_uuid_arg(&args, "projectId")
                .map_err(|e| ToolFailure::new("INVALID_ARGUMENT", e))?;
            let mut body = args.clone();
            body["projectId"] = project_id
                .map(|u| json!(u.to_string()))
                .unwrap_or(serde_json::Value::Null);
            serde_json::to_value(
                client
                    .generate_scenario_draft(body)
                    .await
                    .map_err(|e| tool_fail("SCENARIO", &e))?,
            )
            .unwrap_or(serde_json::Value::Null)
        }
        "propose_scenario_fix" => {
            let run_id = uuid_req(&args, "runId")?;
            let notes = args
                .get("notes")
                .and_then(|v| v.as_str())
                .map(str::to_string);
            serde_json::to_value(
                client
                    .propose_fix(run_id, notes)
                    .await
                    .map_err(|e| tool_fail("SCENARIO", &e))?,
            )
            .unwrap_or(serde_json::Value::Null)
        }
        "cancel_run" => {
            let run_id = uuid_req(&args, "runId")?;
            serde_json::to_value(
                client
                    .cancel_run(run_id)
                    .await
                    .map_err(|e| tool_fail("RUN", &e))?,
            )
            .unwrap_or(serde_json::Value::Null)
        }
        "get_context" => serde_json::to_value(
            client
                .get_context()
                .await
                .map_err(|e| tool_fail("CONTEXT", &e))?,
        )
        .unwrap_or(serde_json::Value::Null),
        "agent_info" => json!({
            "address": client.base(),
            "tokenPath": miyo_agent::token::token_path(&miyo_agent::default_data_dir()),
            "auth": "Authorization: Bearer <token 文件内容>",
            "docs": "POST /agent/curl | GET /agent/projects | GET /agent/endpoints/:projectId（支持 name/method/folderId/limit/offset 过滤）| GET /agent/endpoints/:id/detail | POST /agent/endpoints/:id/execute | GET /agent/environments?projectId= | GET /agent/environments/:id | GET /agent/scenarios?projectId= | POST /agent/scenarios（完整 steps）| GET /agent/scenarios/:id | PUT /agent/scenarios/:id | DELETE /agent/scenarios/:id | POST /agent/scenarios/:id/steps | PUT/DELETE /agent/scenarios/:id/steps/:index | GET /agent/scenarios/:id/validate | POST /agent/scenarios/:id/run（wait=false 异步）| GET /agent/runs/:id | POST /agent/runs/:id/cancel | GET /agent/runs/:id/steps/:index | GET /agent/runs/:id/analysis | PUT /agent/scenarios/:id/script"
        }),
        // ---- Java 方法实时调试（发现 / 读取 / 校验 / 执行 / 历史）----
        "list_java_projects" => serde_json::to_value(
            client
                .list_java_projects()
                .await
                .map_err(|e| tool_fail("JAVA", &e))?,
        )
        .unwrap_or(serde_json::Value::Null),
        "get_java_project" => {
            let project_id = uuid_req(&args, "projectId")?;
            serde_json::to_value(
                client
                    .get_java_project(project_id)
                    .await
                    .map_err(|e| tool_fail("JAVA", &e))?,
            )
            .unwrap_or(serde_json::Value::Null)
        }
        "list_java_classes" => {
            let project_id = uuid_req(&args, "projectId")?;
            let search = str_arg(&args, "search");
            serde_json::to_value(
                client
                    .list_java_classes(project_id, search)
                    .await
                    .map_err(|e| tool_fail("JAVA", &e))?,
            )
            .unwrap_or(serde_json::Value::Null)
        }
        "list_java_methods" => {
            let project_id = uuid_req(&args, "projectId")?;
            let class_name = str_arg(&args, "className").ok_or_else(|| {
                ToolFailure::new("INVALID_ARGUMENT", "缺少必填参数 className".to_string())
            })?;
            serde_json::to_value(
                client
                    .list_java_methods(project_id, class_name)
                    .await
                    .map_err(|e| tool_fail("JAVA", &e))?,
            )
            .unwrap_or(serde_json::Value::Null)
        }
        "get_java_method" => {
            let project_id = uuid_req(&args, "projectId")?;
            let method_id = str_arg(&args, "methodId").ok_or_else(|| {
                ToolFailure::new("INVALID_ARGUMENT", "缺少必填参数 methodId".to_string())
            })?;
            serde_json::to_value(
                client
                    .get_java_method(project_id, method_id)
                    .await
                    .map_err(|e| tool_fail("JAVA", &e))?,
            )
            .unwrap_or(serde_json::Value::Null)
        }
        "create_java_invocation" => {
            let project_id = uuid_req(&args, "projectId")?;
            let method_id = str_arg(&args, "methodId").ok_or_else(|| {
                ToolFailure::new("INVALID_ARGUMENT", "缺少必填参数 methodId".to_string())
            })?;
            let arguments = args.get("arguments").cloned().unwrap_or(json!([]));
            serde_json::to_value(
                client
                    .validate_java_invocation(project_id, method_id, arguments)
                    .await
                    .map_err(|e| tool_fail("JAVA", &e))?,
            )
            .unwrap_or(serde_json::Value::Null)
        }
        "run_java_method" => {
            let project_id = uuid_req(&args, "projectId")?;
            let method_id = str_arg(&args, "methodId").ok_or_else(|| {
                ToolFailure::new("INVALID_ARGUMENT", "缺少必填参数 methodId".to_string())
            })?;
            let arguments = args.get("arguments").cloned().unwrap_or(json!([]));
            let timeout_ms = args.get("timeoutMs").and_then(|v| v.as_u64());
            serde_json::to_value(
                client
                    .run_java_method(project_id, method_id, arguments, timeout_ms)
                    .await
                    .map_err(|e| tool_fail("JAVA", &e))?,
            )
            .unwrap_or(serde_json::Value::Null)
        }
        "get_java_execution_result" => {
            let invocation_id = uuid_req(&args, "invocationId")?;
            serde_json::to_value(
                client
                    .get_java_execution_result(invocation_id)
                    .await
                    .map_err(|e| tool_fail("JAVA", &e))?,
            )
            .unwrap_or(serde_json::Value::Null)
        }
        "list_java_execution_history" => {
            let project_id = uuid_req(&args, "projectId")?;
            let limit = args.get("limit").and_then(|v| v.as_u64()).map(|v| v as u32);
            serde_json::to_value(
                client
                    .list_java_execution_history(project_id, limit)
                    .await
                    .map_err(|e| tool_fail("JAVA", &e))?,
            )
            .unwrap_or(serde_json::Value::Null)
        }
        other => {
            return Err(ToolFailure::new(
                "TOOL_NOT_FOUND",
                format!("未注册的 MCP 工具：{other}"),
            ))
        }
    };
    Ok(tool_result(ok_envelope(value), false))
}

/// MCP 工具结果：信封 JSON 放 content（AI 解析用），isError 标记执行失败。
pub(super) fn tool_result(envelope: Value, is_error: bool) -> Value {
    json!({
        "content": [{ "type": "text", "text": serde_json::to_string_pretty(&envelope).expect("格式化失败") }],
        "isError": is_error
    })
}
