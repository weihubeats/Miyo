//! XXL-JOB Admin 响应包装统一解析。

use serde_json::Value;

use crate::auth::HttpReply;
use crate::error::{ErrorCode, OperationError};

pub(crate) fn json_code(value: &Value) -> Option<i64> {
    value
        .as_i64()
        .or_else(|| value.as_str().and_then(|s| s.parse::<i64>().ok()))
}

pub(crate) fn sanitize_message(raw: &str) -> String {
    let flat: String = raw
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    if flat.chars().count() > 240 {
        flat.chars().take(240).collect()
    } else {
        flat
    }
}

/// 把 HTTP 层异常转换为统一错误码（认证 / 权限 / HTTP / 版本不兼容）。
pub(crate) fn http_failure(reply: &HttpReply) -> OperationError {
    match reply.status {
        301 | 302 | 303 | 401 => OperationError::with_code(
            ErrorCode::SessionExpired,
            format!("Admin 认证会话已失效（HTTP {}）", reply.status),
        ),
        403 => OperationError::with_code(ErrorCode::PermissionDenied, "Admin 拒绝访问（权限不足）"),
        404 | 405 => OperationError::with_code(
            ErrorCode::ApiIncompatible,
            format!("当前 Admin 不支持该接口（HTTP {}）", reply.status),
        ),
        status if status >= 500 => OperationError::with_code(
            ErrorCode::AdminHttpError,
            format!("Admin 返回错误（HTTP {status}）"),
        ),
        status => OperationError::with_code(
            ErrorCode::AdminHttpError,
            format!("Admin 返回非预期状态（HTTP {status}）"),
        ),
    }
}

/// 解析任意 Admin 响应为 JSON。非 2xx、HTML 登录页、非 JSON 均转为明确错误。
pub(crate) fn parse_json(reply: &HttpReply) -> Result<Value, OperationError> {
    if !(200..300).contains(&reply.status) {
        return Err(http_failure(reply));
    }
    if reply.content_type.contains("text/html") {
        return Err(OperationError::with_code(
            ErrorCode::SessionExpired,
            "Admin 返回了 HTML 页面（可能未登录或接口不存在）",
        ));
    }
    serde_json::from_slice(&reply.body).map_err(|_| {
        OperationError::with_code(
            ErrorCode::ApiIncompatible,
            "Admin 响应不是合法 JSON，可能版本不匹配",
        )
    })
}

/// 解包 XXL-JOB 响应：旧 `ReturnT{content}` 与新 `Response{data}` 统一为内部值。
pub(crate) fn unwrap_envelope(value: Value) -> Result<Value, OperationError> {
    let Some(obj) = value.as_object() else {
        return Ok(value);
    };
    let Some(code_value) = obj.get("code") else {
        return Ok(value);
    };
    let code = json_code(code_value);
    if code != Some(200) {
        let msg = obj
            .get("msg")
            .and_then(Value::as_str)
            .or_else(|| obj.get("message").and_then(Value::as_str))
            .unwrap_or("Admin 返回业务失败");
        let message = sanitize_message(msg);
        let lower = message.to_ascii_lowercase();
        let is_auth = message.contains("登录")
            || message.contains("未登录")
            || lower.contains("login")
            || lower.contains("unauthorized");
        let is_permission = message.contains("权限") || lower.contains("permission");
        return Err(if is_auth {
            OperationError::with_code(ErrorCode::SessionExpired, message)
        } else if is_permission {
            OperationError::with_code(ErrorCode::PermissionDenied, message)
        } else {
            OperationError::with_code(
                ErrorCode::AdminBusinessError,
                format!("Admin 业务失败：{message}"),
            )
        });
    }
    Ok(obj
        .get("data")
        .or_else(|| obj.get("content"))
        .cloned()
        .unwrap_or(Value::Null))
}

pub(crate) fn parse_enveloped(reply: &HttpReply) -> Result<Value, OperationError> {
    let json = parse_json(reply)?;
    unwrap_envelope(json)
}

#[derive(Debug, Clone)]
pub(crate) struct PageData {
    pub items: Vec<Value>,
    pub total: u64,
}

/// 兼容旧 `Map{recordsTotal,data}` 与新 `PageModel{data,total}`。
pub(crate) fn parse_page_value(value: Value) -> PageData {
    let Some(obj) = value.as_object() else {
        return PageData {
            items: Vec::new(),
            total: 0,
        };
    };
    let items = obj
        .get("data")
        .and_then(Value::as_array)
        .cloned()
        .or_else(|| obj.get("list").and_then(Value::as_array).cloned())
        .unwrap_or_default();
    let total = obj
        .get("total")
        .or_else(|| obj.get("recordsTotal"))
        .and_then(json_code)
        .unwrap_or(items.len() as i64)
        .max(0) as u64;
    PageData { items, total }
}

pub(crate) fn parse_page(reply: &HttpReply) -> Result<PageData, OperationError> {
    let json = parse_json(reply)?;
    // 先尝试解包；若没有 code（旧版分页裸 Map）则直接解析。
    let payload = if json.get("code").is_some() {
        unwrap_envelope(json)?
    } else {
        json
    };
    Ok(parse_page_value(payload))
}
