//! 控制面公共 DTO、错误响应与无业务状态的请求辅助函数。

use super::*;

/// 运行是否处于终态（completed / failed）。
pub(crate) fn run_status_terminal(status: &str) -> bool {
    matches!(status, "completed" | "failed")
}

pub(super) fn default_true() -> bool {
    true
}

/// 统一错误响应体 `{ code, message }`。
#[derive(Debug, serde::Serialize, serde::Deserialize)]
pub(crate) struct ApiErrorBody {
    pub(super) code: String,
    pub(super) message: String,
}

pub(super) type ApiResult<T> = Result<Json<T>, (StatusCode, Json<ApiErrorBody>)>;

pub(super) fn api_error(err: miyo_core::AppError) -> (StatusCode, Json<ApiErrorBody>) {
    let (status, code) = match &err {
        miyo_core::AppError::Validation(_) | miyo_core::AppError::Json(_) => {
            (StatusCode::BAD_REQUEST, "VALIDATION")
        }
        miyo_core::AppError::NotFound(_) => (StatusCode::NOT_FOUND, "NOT_FOUND"),
        _ => (StatusCode::INTERNAL_SERVER_ERROR, "INTERNAL"),
    };
    (
        status,
        Json(ApiErrorBody {
            code: code.to_string(),
            // 错误出口统一 URL 脱敏：reqwest / 引擎错误的 Display 可能内嵌
            // 带凭证 query 的完整 URL（不得进 MCP 客户端 / AI 上下文）。
            message: miyo_sync::redact::redact_message_urls(&err.user_message()),
        }),
    )
}

// ---------- 中间件 ----------

/// UTF-8 安全截断（多字节字符按 char boundary 回退）。
pub(super) fn truncate_utf8(s: &str, max_bytes: usize) -> (String, bool) {
    // 截断逻辑单源在 miyo-core::text（与 Tauri 命令层同口径）。
    let truncated = s.len() > max_bytes;
    (
        miyo_core::text::byte_truncate(s, max_bytes).to_string(),
        truncated,
    )
}

/// 路径变量代入（镜像前端 `applyPathVars`）：长 key 先替换，`{{k}}` 与 `{k}`
/// 两种占位都支持，禁用/空行跳过。执行期 `{{var}}` 由变量池渲染，此处只
/// 处理接口自带的路径变量设计值。
pub(super) fn apply_path_vars(path: &str, vars: &[miyo_core::model::KeyValue]) -> String {
    let mut rows: Vec<&miyo_core::model::KeyValue> = vars
        .iter()
        .filter(|r| r.enabled && !r.key.trim().is_empty() && !r.value.trim().is_empty())
        .collect();
    rows.sort_by_key(|r| std::cmp::Reverse(r.key.chars().count()));
    let mut out = path.to_string();
    for row in rows {
        out = out
            .replace(&format!("{{{{{}}}}}", row.key), &row.value)
            .replace(&format!("{{{}}}", row.key), &row.value);
    }
    out
}

/// 接口当前配置 → URL 模板（与前端 `urlTemplateFor` 同构；控制面无会话
/// 域名输入，相对路径统一走 `{{base_url}}` 占位交由变量池渲染）。
pub(super) fn url_template_for(ep: &Endpoint) -> String {
    let is_abs = ep.path.contains("://");
    let with_vars = apply_path_vars(&ep.path, &ep.request.path_variables);
    if is_abs {
        with_vars
    } else if with_vars.starts_with('/') {
        format!("{{{{base_url}}}}{with_vars}")
    } else {
        format!("{{{{base_url}}}}/{with_vars}")
    }
}

/// 同名启用键覆盖（大小写不敏感），不存在则追加。
pub(super) fn upsert_kv(rows: &mut Vec<miyo_core::model::KeyValue>, key: &str, value: &str) {
    let lower = key.trim().to_ascii_lowercase();
    if let Some(kv) = rows
        .iter_mut()
        .find(|kv| kv.enabled && kv.key.trim().to_ascii_lowercase() == lower)
    {
        kv.value = value.to_string();
        return;
    }
    rows.push(miyo_core::model::KeyValue::new(key.trim(), value));
}

/// Body 覆盖：Json/Text 原位替换 raw；GraphQL 替换 query；字段表 / 文件 /
/// 二进制等结构化类型无法按原文承载，降级为 Text（Content-Type 由覆盖头决定）。
pub(super) fn apply_body_override(spec: &mut RequestSpec, body: &str) {
    match &mut spec.body {
        BodySpec::Json { raw } | BodySpec::Text { raw } => *raw = body.to_string(),
        BodySpec::GraphQL { spec: gql } => gql.query = body.to_string(),
        _ => {
            spec.body = BodySpec::Text {
                raw: body.to_string(),
            }
        }
    }
}

/// 全局超时设置（settings 表 `http_timeout_ms`，JSON `null` = 未配置）。
pub(super) async fn global_timeout_ms(db: &SqlitePool) -> Option<u64> {
    repo::get_setting(db, "http_timeout_ms")
        .await
        .ok()
        .flatten()
        .and_then(|raw| serde_json::from_str::<Option<u64>>(&raw).ok().flatten())
}

pub(super) async fn perf_metrics_middleware(req: Request, next: Next) -> Response {
    let started = std::time::Instant::now();
    let response = next.run(req).await;
    perf_record(
        "agent.api.request",
        started.elapsed().as_secs_f64() * 1000.0,
        None,
        None,
    );
    response
}

/// `overrides` 归一：KV 字段接受行数组或 `{名: 值}`；body 接受字符串或 BodySpec。
/// 未知键拒绝，避免写了 headers 却因形状不对被运行期悄悄忽略。
pub(super) fn normalize_overrides(v: &serde_json::Value) -> Result<serde_json::Value, String> {
    let obj = v
        .as_object()
        .ok_or_else(|| "overrides 必须是对象".to_string())?;
    let mut out = serde_json::Map::new();
    for (key, val) in obj {
        match key.as_str() {
            "url" => {
                let s = val
                    .as_str()
                    .ok_or_else(|| "overrides.url 必须是字符串".to_string())?;
                out.insert("url".into(), serde_json::Value::String(s.to_string()));
            }
            "params" | "headers" | "path_variables" | "pathVariables" => {
                let stored = if key == "pathVariables" {
                    "path_variables"
                } else {
                    key.as_str()
                };
                out.insert(stored.into(), normalize_override_kv(key, val)?);
            }
            "body" => {
                out.insert("body".into(), normalize_override_body(val)?);
            }
            "timeout_ms" | "timeoutMs" => {
                if !val.is_null() && val.as_u64().is_none() {
                    return Err("overrides.timeoutMs 必须是非负整数（毫秒）".into());
                }
                out.insert("timeout_ms".into(), val.clone());
            }
            other => {
                return Err(format!(
                    "overrides 不认识字段「{other}」。支持 url / params / headers / pathVariables / body / timeoutMs"
                ))
            }
        }
    }
    Ok(serde_json::Value::Object(out))
}

pub(super) fn normalize_override_kv(
    field: &str,
    val: &serde_json::Value,
) -> Result<serde_json::Value, String> {
    if let Some(rows) = val.as_array() {
        for (i, row) in rows.iter().enumerate() {
            if row.get("key").and_then(|v| v.as_str()).is_none() {
                return Err(format!(
                    "overrides.{field}[{i}] 缺少 key。用 [{{\"key\",\"value\",\"enabled\"}}]，或对象 {{\"名\":\"值\"}}"
                ));
            }
        }
        return Ok(val.clone());
    }
    if let Some(map) = val.as_object() {
        let rows: Vec<serde_json::Value> = map
            .iter()
            .map(|(k, v)| {
                let value = match v {
                    serde_json::Value::String(s) => s.clone(),
                    other => other.to_string(),
                };
                serde_json::json!({"key": k, "value": value, "enabled": true})
            })
            .collect();
        return Ok(serde_json::Value::Array(rows));
    }
    Err(format!(
        "overrides.{field} 必须是 [{{\"key\",\"value\"}}] 或 {{\"名\":\"值\"}}"
    ))
}

pub(super) fn normalize_override_body(
    val: &serde_json::Value,
) -> Result<serde_json::Value, String> {
    if val.is_null() {
        return Ok(serde_json::Value::Null);
    }
    if let Some(raw) = val.as_str() {
        let trimmed = raw.trim_start();
        let mode = if trimmed.starts_with('{') || trimmed.starts_with('[') {
            "json"
        } else {
            "text"
        };
        return Ok(serde_json::json!({"mode": mode, "raw": raw}));
    }
    if val.is_object() {
        return Ok(val.clone());
    }
    Err(
        "overrides.body 必须是字符串，或 BodySpec 对象（{\"mode\":\"json\",\"raw\":\"...\"}）"
            .into(),
    )
}

/// 变量池合并（控制面版 `variables_for`）：全局（解密 + enabled）> 项目 >
/// 环境（显式传入才生效）> 调用方显式注入（最高优先，链式调用传参通道）。
/// 合并口径与 `AppState::variables_for` 一致（含 base_url 注入），去掉的是
/// 「激活项目 / 环境」UI 态——控制面按显式传参收敛。
pub(super) async fn merged_variables(
    db: &SqlitePool,
    project_id: uuid::Uuid,
    environment_id: Option<uuid::Uuid>,
    extra: Option<std::collections::HashMap<String, String>>,
) -> Result<miyo_core::VariableMap, miyo_core::AppError> {
    let mut vars: miyo_core::VariableMap = repo::get_global_variables(db)
        .await?
        .into_iter()
        .filter(|v| v.enabled)
        // 先求值再 move key：`(v.key, v.effective_value()…)` 会因 key 先被
        // move 触发 E0382（与 state.rs 同款踩坑）。
        .map(|v| {
            let value = v.effective_value().to_string();
            (v.key, value)
        })
        .collect();
    let project = repo::get_project(db, project_id).await?;
    for (k, v) in project.variables {
        vars.insert(k, v);
    }
    if let Some(env_id) = environment_id {
        let env = repo::get_environment(db, env_id).await?;
        let mut env_vars = env.effective_variables();
        if !env_vars.contains_key("base_url") {
            let base = env.base_url.trim();
            if !base.is_empty() {
                env_vars.insert("base_url".into(), base.to_string());
            }
        }
        for (k, v) in env_vars {
            vars.insert(k, v);
        }
    }
    if let Some(extra) = extra {
        for (k, v) in extra {
            vars.insert(k, v);
        }
    }
    Ok(vars)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn truncate_utf8_keeps_char_boundary() {
        let (out, cut) = truncate_utf8("中文abc", 4);
        assert!(cut);
        assert_eq!(out, "中");
    }

    #[test]
    fn normalize_overrides_moves_legacy_fields() {
        let value = normalize_overrides(&serde_json::json!({"headers": []})).expect("normalize");
        assert!(value.get("headers").is_some());
    }
}
