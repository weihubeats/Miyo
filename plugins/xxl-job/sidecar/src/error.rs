//! 统一错误码与业务错误结构。

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// 稳定错误码（放在业务信封的 `error.code` 中，不随宿主文本错误模型丢失）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ErrorCode {
    InvalidRequest,
    MethodNotFound,
    StorageError,
    NotFound,
    RequestTimeout,
    NotImplemented,
    Internal,
    AdminUnreachable,
    AdminTimeout,
    AdminHttpError,
    AuthFailed,
    SessionExpired,
    PermissionDenied,
    ApiIncompatible,
    FeatureNotSupported,
    AdminBusinessError,
    InstanceExists,
    InstanceNotFound,
    SecretStoreError,
    ConfirmationRequired,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OperationError {
    pub code: ErrorCode,
    pub message: String,
    #[serde(default)]
    pub retryable: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub details: Option<Value>,
}

impl OperationError {
    pub fn new(code: ErrorCode, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            retryable: false,
            details: None,
        }
    }

    pub fn invalid(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::InvalidRequest, message)
    }

    pub fn storage(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::StorageError, message)
    }

    pub fn not_found(message: impl Into<String>) -> Self {
        Self::new(ErrorCode::NotFound, message)
    }

    pub fn timeout(method: &str) -> Self {
        Self {
            retryable: true,
            ..Self::new(
                ErrorCode::RequestTimeout,
                format!("sidecar 操作超时：{method}"),
            )
        }
    }

    pub fn with_code(code: ErrorCode, message: impl Into<String>) -> Self {
        Self::new(code, message)
    }

    pub fn with_details(mut self, details: Value) -> Self {
        self.details = Some(details);
        self
    }
}

/// `res` 帧 `result` 字段中的统一业务信封。
///
/// 业务成功 / 失败都放在 `res.ok=true` 的 `res.result` 中，避免错误码被宿主
/// Supervisor 扁平化为文本；`res.ok=false` 仅用于传输 / 协议级异常。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OperationResponse {
    pub success: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub data: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<OperationError>,
}

impl OperationResponse {
    pub fn success<T: Serialize>(data: T) -> Self {
        Self {
            success: true,
            data: Some(serde_json::to_value(data).unwrap_or(Value::Null)),
            error: None,
        }
    }

    pub fn failure(error: OperationError) -> Self {
        Self {
            success: false,
            data: None,
            error: Some(error),
        }
    }
}
