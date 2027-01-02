//! MCP tools/call 参数校验与请求体构造辅助。

use super::*;

/// Unix 秒 → RFC3339（miyo-mcp 不依赖 chrono，简化实现：足够用于 created_at）。
pub(super) fn time_rfc3339(secs: u64) -> String {
    let days = secs / 86_400;
    let rem = secs % 86_400;
    let (h, m, sec) = (rem / 3600, (rem % 3600) / 60, rem % 60);
    // 天数 → (y, m, d)（民用历反推，1 = 1970-01-01）。
    let z = days as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if month <= 2 { y + 1 } else { y };
    format!("{year:04}-{month:02}-{d:02}T{h:02}:{m:02}:{sec:02}Z")
}

/// create_test_case：args → TestCase JSON（缺省补齐：id / created_at / 空数组）。
pub(super) fn build_test_case_json(
    endpoint_id: uuid::Uuid,
    args: &serde_json::Value,
) -> serde_json::Value {
    let req = &args["request"];
    let kv = |field: &str| req.get(field).cloned().unwrap_or(serde_json::json!([]));
    serde_json::json!({
        "id": uuid::Uuid::new_v4(),
        "request_id": endpoint_id,
        "name": args["name"].as_str().unwrap_or("").trim(),
        "category": args.get("category").and_then(|v| v.as_str()).unwrap_or("正向"),
        "folder": args.get("folder").and_then(|v| v.as_str()).unwrap_or(""),
        "method": req["method"].as_str().unwrap_or("GET"),
        "url_path": req["urlPath"].as_str().unwrap_or("/"),
        "path_variables": kv("pathVariables"),
        "params": kv("params"),
        "headers": kv("headers"),
        "body_type": req.get("bodyType").and_then(|v| v.as_str()).unwrap_or("none"),
        "body_content": req.get("bodyContent").cloned().unwrap_or(serde_json::json!("")),
        "assertions": args.get("assertions").cloned().unwrap_or(serde_json::json!([])),
        "extractors": args.get("extractors").cloned().unwrap_or(serde_json::json!([])),
        "auth": req.get("auth").cloned().unwrap_or(serde_json::Value::Null),
        "timeout_ms": req.get("timeoutMs").cloned().unwrap_or(serde_json::Value::Null),
        "disable_cookies": req.get("disableCookies").and_then(|v| v.as_bool()).unwrap_or(false),
        "last_run_status": "Untested",
        "created_at": std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| time_rfc3339(d.as_secs()))
            .unwrap_or_default(),
    })
}

/// update_test_case：读现状 JSON → 覆盖调用方提供的顶层字段（合并语义）。
pub(super) fn merge_test_case_json(
    mut existing: serde_json::Value,
    args: &serde_json::Value,
) -> serde_json::Value {
    if let Some(name) = args.get("name").and_then(|v| v.as_str()) {
        existing["name"] = serde_json::json!(name.trim());
    }
    if let Some(v) = args.get("category").and_then(|v| v.as_str()) {
        existing["category"] = serde_json::json!(v);
    }
    if let Some(v) = args.get("folder").and_then(|v| v.as_str()) {
        existing["folder"] = serde_json::json!(v);
    }
    if let Some(req) = args.get("request").filter(|v| v.is_object()) {
        for (k, v) in req.as_object().unwrap() {
            let key = match k.as_str() {
                "method" => "method",
                "urlPath" => "url_path",
                "pathVariables" => "path_variables",
                "bodyType" => "body_type",
                "bodyContent" => "body_content",
                "timeoutMs" => "timeout_ms",
                "disableCookies" => "disable_cookies",
                other => other,
            };
            existing[key] = v.clone();
        }
    }
    if let Some(v) = args.get("assertions") {
        existing["assertions"] = v.clone();
    }
    if let Some(v) = args.get("extractors") {
        existing["extractors"] = v.clone();
    }
    existing
}

/// 连接控制面前的参数校验：工具名与必填参数（含 UUID 格式）先过一遍，
/// 返回与 [`call_tool`] 完全一致的 -32602 错误；通过后才建连接。
/// `call_tool` 内部会再取一次值（校验是幂等的，值本就要在那里消费）。
pub(super) fn validate_tool_call(params: &Value) -> Result<(), (i64, String)> {
    let name = params["name"].as_str().unwrap_or_default();
    let args = params.get("arguments").cloned().unwrap_or(json!({}));
    match name {
        "save_curl" => {
            str_arg(&args, "command")
                .ok_or_else(|| (-32602, "缺少必填参数 command".to_string()))?;
            opt_uuid_arg(&args, "projectId")
                .map_err(|e| ToolFailure::new("INVALID_ARGUMENT", e))?;
            opt_uuid_arg(&args, "folderId").map_err(|e| ToolFailure::new("INVALID_ARGUMENT", e))?;
            Ok(())
        }
        "list_projects" | "agent_info" | "get_context" => Ok(()),
        "list_endpoints" => {
            str_arg(&args, "projectId")
                .ok_or_else(|| (-32602, "缺少必填参数 projectId".to_string()))?
                .parse::<Uuid>()
                .map_err(|_| {
                    ToolFailure::new("INVALID_ARGUMENT", "projectId 不是合法 UUID".to_string())
                })?;
            opt_uuid_arg(&args, "folderId").map_err(|e| ToolFailure::new("INVALID_ARGUMENT", e))?;
            Ok(())
        }
        "get_endpoint" => {
            str_arg(&args, "endpointId")
                .ok_or_else(|| (-32602, "缺少必填参数 endpointId".to_string()))?
                .parse::<Uuid>()
                .map_err(|_| {
                    ToolFailure::new("INVALID_ARGUMENT", "endpointId 不是合法 UUID".to_string())
                })?;
            Ok(())
        }
        "send_endpoint" => {
            str_arg(&args, "endpointId")
                .ok_or_else(|| (-32602, "缺少必填参数 endpointId".to_string()))?
                .parse::<Uuid>()
                .map_err(|_| {
                    ToolFailure::new("INVALID_ARGUMENT", "endpointId 不是合法 UUID".to_string())
                })?;
            str_map_arg(&args, "headers").map_err(|e| ToolFailure::new("INVALID_ARGUMENT", e))?;
            str_map_arg(&args, "query").map_err(|e| ToolFailure::new("INVALID_ARGUMENT", e))?;
            str_map_arg(&args, "variables").map_err(|e| ToolFailure::new("INVALID_ARGUMENT", e))?;
            opt_uuid_arg(&args, "environmentId")
                .map_err(|e| ToolFailure::new("INVALID_ARGUMENT", e))?;
            if let Some(t) = args.get("timeoutMs") {
                if t.as_f64().map(|f| f <= 0.0).unwrap_or(true) {
                    return Err(ToolFailure::new(
                        "INVALID_ARGUMENT",
                        "timeoutMs 必须是正数".to_string(),
                    )
                    .into());
                }
            }
            Ok(())
        }
        "run_scenario" => {
            str_arg(&args, "scenarioId")
                .ok_or_else(|| (-32602, "缺少必填参数 scenarioId".to_string()))?
                .parse::<Uuid>()
                .map_err(|_| {
                    ToolFailure::new("INVALID_ARGUMENT", "scenarioId 不是合法 UUID".to_string())
                })?;
            str_map_arg(&args, "variables").map_err(|e| ToolFailure::new("INVALID_ARGUMENT", e))?;
            opt_uuid_arg(&args, "environmentId")
                .map_err(|e| ToolFailure::new("INVALID_ARGUMENT", e))?;
            Ok(())
        }
        "list_scenarios" => {
            opt_uuid_arg(&args, "projectId")
                .map_err(|e| ToolFailure::new("INVALID_ARGUMENT", e))?;
            Ok(())
        }
        "create_scenario" => {
            match str_arg(&args, "name") {
                Some(n) if !n.trim().is_empty() => {}
                _ => {
                    return Err(ToolFailure::new(
                        "INVALID_ARGUMENT",
                        "缺少必填参数 name（不可为空）",
                    )
                    .into())
                }
            }
            opt_uuid_arg(&args, "projectId")
                .map_err(|e| ToolFailure::new("INVALID_ARGUMENT", e))?;
            uuid_list_arg(&args, "endpointIds")
                .map_err(|e| ToolFailure::new("INVALID_ARGUMENT", e))?;
            Ok(())
        }
        "get_scenario" => {
            str_arg(&args, "scenarioId")
                .ok_or_else(|| (-32602, "缺少必填参数 scenarioId".to_string()))?
                .parse::<Uuid>()
                .map_err(|_| {
                    ToolFailure::new("INVALID_ARGUMENT", "scenarioId 不是合法 UUID".to_string())
                })?;
            Ok(())
        }
        "list_scenario_runs" => {
            uuid_req(&args, "scenarioId")?;
            if let Some(v) = args.get("limit") {
                let n = v.as_i64().unwrap_or(0);
                if !(1..=100).contains(&n) {
                    return Err((-32602, "limit 必须是 1-100 的整数".to_string()));
                }
            }
            Ok(())
        }
        "preview_scenario" => {
            uuid_req(&args, "scenarioId")?;
            opt_uuid_arg(&args, "environmentId").map_err(|e| (-32602, e))?;
            str_map_arg(&args, "variables").map_err(|e| (-32602, e))?;
            Ok(())
        }
        "save_scenario_script" => {
            str_arg(&args, "scenarioId")
                .ok_or_else(|| (-32602, "缺少必填参数 scenarioId".to_string()))?
                .parse::<Uuid>()
                .map_err(|_| {
                    ToolFailure::new("INVALID_ARGUMENT", "scenarioId 不是合法 UUID".to_string())
                })?;
            if args.get("script").and_then(|v| v.as_str()).is_none() {
                return Err((
                    -32602,
                    "缺少必填参数 script（传空字符串表示清除自定义）".to_string(),
                ));
            }
            Ok(())
        }
        "list_environments" => {
            opt_uuid_arg(&args, "projectId").map_err(|e| (-32602, e))?;
            Ok(())
        }
        "get_environment" => {
            uuid_req(&args, "environmentId")?;
            Ok(())
        }
        "update_scenario" | "delete_scenario" | "validate_scenario" => {
            uuid_req(&args, "scenarioId")?;
            if name == "validate_scenario" {
                opt_uuid_arg(&args, "environmentId").map_err(|e| (-32602, e))?;
                if let Some(v) = args.get("runtimeVariables") {
                    if !v.is_null()
                        && !v
                            .as_array()
                            .map(|a| a.iter().all(|x| x.is_string()))
                            .unwrap_or(false)
                    {
                        return Err((-32602, "runtimeVariables 必须是字符串数组".to_string()));
                    }
                }
            }
            Ok(())
        }
        "add_scenario_step" => {
            uuid_req(&args, "scenarioId")?;
            if args.get("step").map(|v| v.is_object()).unwrap_or(false) {
                Ok(())
            } else {
                Err((-32602, "缺少必填参数 step（对象）".to_string()))
            }
        }
        "update_scenario_step" | "delete_scenario_step" => {
            uuid_req(&args, "scenarioId")?;
            index_arg(&args, "index")?;
            Ok(())
        }
        "get_run_result" | "analyze_run_failure" | "get_test_case_run" | "cancel_run" => {
            uuid_req(&args, "runId")?;
            Ok(())
        }
        // ---- AI 测试中心：分析 / 生成类（只读）----
        "analyze_api_dependencies" | "analyze_project_test_coverage" => {
            opt_uuid_arg(&args, "projectId").map_err(|e| (-32602, e))?;
            Ok(())
        }
        "generate_test_cases" => {
            uuid_req(&args, "endpointId")?;
            Ok(())
        }
        "generate_integration_scenario" => {
            let req_name = args
                .get("name")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .unwrap_or("");
            if req_name.is_empty() {
                return Err((-32602, "缺少必填参数 name（非空字符串）".to_string()));
            }
            if !args.get("steps").map(|v| v.is_array()).unwrap_or(false) {
                return Err((-32602, "缺少必填参数 steps（数组）".to_string()));
            }
            opt_uuid_arg(&args, "projectId").map_err(|e| (-32602, e))?;
            Ok(())
        }
        "propose_scenario_fix" => {
            uuid_req(&args, "runId")?;
            Ok(())
        }
        "list_test_cases" => {
            uuid_req(&args, "endpointId")?;
            Ok(())
        }
        "get_test_case" | "delete_test_case" | "run_test_case" | "list_test_case_runs" => {
            uuid_req(&args, "caseId")?;
            if name == "run_test_case" {
                opt_uuid_arg(&args, "environmentId").map_err(|e| (-32602, e))?;
            }
            Ok(())
        }
        "create_test_case" => {
            uuid_req(&args, "endpointId")?;
            let req_name = args
                .get("name")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .unwrap_or("");
            if req_name.is_empty() {
                return Err((-32602, "缺少必填参数 name（非空字符串）".to_string()));
            }
            let req = args.get("request").filter(|v| v.is_object());
            if req.is_none() {
                return Err((
                    -32602,
                    "缺少必填参数 request（对象：method/urlPath/…）".to_string(),
                ));
            }
            Ok(())
        }
        "update_test_case" => {
            uuid_req(&args, "caseId")?;
            Ok(())
        }
        "get_step_result" => {
            uuid_req(&args, "runId")?;
            index_arg(&args, "stepIndex")?;
            Ok(())
        }
        // ---- Java 方法实时调试 ----
        "list_java_projects" => Ok(()),
        "get_java_project"
        | "list_java_classes"
        | "list_java_methods"
        | "get_java_method"
        | "create_java_invocation"
        | "run_java_method"
        | "list_java_execution_history" => {
            uuid_req(&args, "projectId")?;
            if matches!(
                name,
                "list_java_methods" | "create_java_invocation" | "run_java_method"
            ) {
                str_arg(&args, "methodId").ok_or_else(|| {
                    (
                        -32602,
                        format!("缺少必填参数 methodId：{name} 需要完整方法标识"),
                    )
                })?;
            } else if name == "list_java_methods" || name == "get_java_method" {
                // className / methodId 由 call_tool 分支校验
            }
            if name == "list_java_methods" {
                str_arg(&args, "className")
                    .ok_or_else(|| (-32602, "缺少必填参数 className".to_string()))?;
            }
            if name == "run_java_method" && args.get("arguments").filter(|v| v.is_array()).is_none()
            {
                return Err((
                    -32602,
                    "缺少必填参数 arguments（JSON 数组，与方法形参一一对应）".to_string(),
                ));
            }
            Ok(())
        }
        "get_java_execution_result" => {
            uuid_req(&args, "invocationId")?;
            Ok(())
        }
        other => Err((-32602, format!("未知工具：{other}"))),
    }
}

pub(super) fn str_arg<'a>(args: &'a Value, key: &str) -> Option<&'a str> {
    args[key].as_str().filter(|s| !s.is_empty())
}

/// 可选的「字符串 → 字符串」对象参数（headers / query / variables）。
/// 提供时必须是对象且值全为字符串。
pub(super) fn str_map_arg(args: &Value, key: &str) -> Result<Option<()>, String> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(v) if v.is_object() => {
            if v.as_object()
                .unwrap()
                .iter()
                .all(|(_, val)| val.is_string())
            {
                Ok(Some(()))
            } else {
                Err(format!("{key} 的值必须全是字符串"))
            }
        }
        Some(_) => Err(format!("{key} 必须是对象（键值对，值为字符串）")),
    }
}

/// 必填 UUID 参数（返回解析后的 Uuid；MCP 层 -32602 通道）。
pub(super) fn uuid_req(args: &Value, key: &str) -> Result<Uuid, (i64, String)> {
    str_arg(args, key)
        .ok_or_else(|| (-32602, format!("缺少必填参数 {key}")))?
        .parse::<Uuid>()
        .map_err(|_| (-32602, format!("{key} 不是合法 UUID")))
}

/// 必填非负整数参数（步骤位次）。
pub(super) fn index_arg(args: &Value, key: &str) -> Result<(), (i64, String)> {
    match args.get(key) {
        Some(v) if v.is_u64() => Ok(()),
        _ => Err((-32602, format!("缺少必填参数 {key}（非负整数）"))),
    }
}

/// percent-encode（query 值；复用 url crate，与 miyo-agent 客户端同源）。
pub(super) fn urlencoding_encode(s: &str) -> String {
    url::form_urlencoded::byte_serialize(s.as_bytes()).collect()
}

pub(super) fn opt_uuid_arg(args: &Value, key: &str) -> Result<Option<Uuid>, String> {
    match args[key].as_str() {
        None | Some("") => Ok(None),
        Some(s) => s
            .parse::<Uuid>()
            .map(Some)
            .map_err(|_| format!("{key} 不是合法 UUID")),
    }
}

/// 可选的 UUID 数组参数（endpointIds）：缺省 / null → 空列表；
/// 提供时必须是数组且每项为合法 UUID 字符串。
pub(super) fn uuid_list_arg(args: &Value, key: &str) -> Result<Vec<Uuid>, String> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(Vec::new()),
        Some(Value::Array(items)) => items
            .iter()
            .map(|v| {
                v.as_str()
                    .ok_or_else(|| format!("{key} 的元素必须是 UUID 字符串"))?
                    .parse::<Uuid>()
                    .map_err(|_| format!("{key} 含非法 UUID"))
            })
            .collect(),
        Some(_) => Err(format!("{key} 必须是 UUID 字符串数组")),
    }
}

// ---------- 并发控制 / 进度通知 ----------
