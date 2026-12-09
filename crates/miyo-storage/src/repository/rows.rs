//! 行映射与共享工具（内部）。

use chrono::Utc;
use uuid::Uuid;

use miyo_core::model::*;
use miyo_core::{AppError, Result};

#[derive(sqlx::FromRow)]
pub(crate) struct ProjectRow {
    pub(crate) id: String,
    pub(crate) name: String,
    pub(crate) description: String,
    pub(crate) variables_json: String,
    pub(crate) team_id: Option<String>,
    pub(crate) mock_port: Option<i64>,
    pub(crate) created_at: String,
    pub(crate) updated_at: String,
}

impl ProjectRow {
    pub(crate) fn from_model(model: &Project) -> Result<Self> {
        Ok(ProjectRow {
            id: model.id.to_string(),
            name: model.name.clone(),
            description: model.description.clone(),
            // 项目变量常含 base_url / 密钥类占位值，与环境变量同通道加密。
            variables_json: encrypt_project_variables(&model.variables)?,
            team_id: model.team_id.map(|v| v.to_string()),
            mock_port: model.mock_port.map(i64::from),
            created_at: model.created_at.to_rfc3339(),
            updated_at: model.updated_at.to_rfc3339(),
        })
    }

    pub(crate) fn into_model(self) -> Result<Project> {
        Ok(Project {
            id: parse_uuid(&self.id)?,
            name: self.name,
            description: self.description,
            variables: project_variables_from_json(decrypt_env_json(&self.variables_json)?)?,
            team_id: self.team_id.map(|v| parse_uuid(&v)).transpose()?,
            mock_port: self.mock_port.and_then(|p| u16::try_from(p).ok()),
            created_at: parse_time(&self.created_at)?,
            updated_at: parse_time(&self.updated_at)?,
        })
    }
}

#[derive(sqlx::FromRow)]
pub(crate) struct FolderRow {
    pub(crate) id: String,
    pub(crate) project_id: String,
    pub(crate) parent_id: Option<String>,
    pub(crate) name: String,
    pub(crate) sort_order: i64,
    pub(crate) created_at: String,
    pub(crate) updated_at: String,
}

impl FolderRow {
    pub(crate) fn from_model(model: &Folder) -> FolderRow {
        FolderRow {
            id: model.id.to_string(),
            project_id: model.project_id.to_string(),
            parent_id: model.parent_id.map(|v| v.to_string()),
            name: model.name.clone(),
            sort_order: model.sort_order,
            created_at: model.created_at.to_rfc3339(),
            updated_at: model.updated_at.to_rfc3339(),
        }
    }

    pub(crate) fn into_model(self) -> Result<Folder> {
        Ok(Folder {
            id: parse_uuid(&self.id)?,
            project_id: parse_uuid(&self.project_id)?,
            parent_id: self.parent_id.map(|s| parse_uuid(&s)).transpose()?,
            name: self.name,
            sort_order: self.sort_order,
            created_at: parse_time(&self.created_at)?,
            updated_at: parse_time(&self.updated_at)?,
        })
    }
}

#[derive(sqlx::FromRow)]
pub(crate) struct EndpointRow {
    pub(crate) id: String,
    pub(crate) project_id: String,
    pub(crate) folder_id: Option<String>,
    pub(crate) name: String,
    pub(crate) method: String,
    pub(crate) path: String,
    pub(crate) description: String,
    pub(crate) status: String,
    pub(crate) sort_order: i64,
    pub(crate) request_json: String,
    pub(crate) created_at: String,
    pub(crate) updated_at: String,
}

impl EndpointRow {
    pub(crate) fn from_model(model: &Endpoint) -> Result<EndpointRow> {
        Ok(EndpointRow {
            id: model.id.to_string(),
            project_id: model.project_id.to_string(),
            folder_id: model.folder_id.map(|v| v.to_string()),
            name: model.name.clone(),
            method: model.method.as_str().to_string(),
            path: model.path.clone(),
            description: model.description.clone(),
            status: model.status.as_str().to_string(),
            sort_order: model.sort_order,
            // auth 内密钥类字段持久化前加密（AES-256-GCM，见本文件
            // `encrypt_request_secrets`）；加密失败返回错误，写路径整体失败，
            // 不静默降级明文（密钥不可用时落明文等于把保险箱门焊死在墙上）。
            request_json: encrypt_request_secrets(
                &serde_json::to_string(&model.request).unwrap_or_else(|_| "{}".into()),
            )?,
            created_at: model.created_at.to_rfc3339(),
            updated_at: model.updated_at.to_rfc3339(),
        })
    }

    pub(crate) fn into_model(self) -> Result<Endpoint> {
        Ok(Endpoint {
            id: parse_uuid(&self.id)?,
            project_id: parse_uuid(&self.project_id)?,
            folder_id: self.folder_id.map(|s| parse_uuid(&s)).transpose()?,
            name: self.name,
            method: self.method.parse()?,
            path: self.path,
            description: self.description,
            status: match self.status.as_str() {
                "designing" => EndpointStatus::Designing,
                "developing" => EndpointStatus::Developing,
                "testing" => EndpointStatus::Testing,
                "released" => EndpointStatus::Released,
                "deprecated" => EndpointStatus::Deprecated,
                _ => EndpointStatus::Developing,
            },
            sort_order: self.sort_order,
            // 读路径：先解密 auth 密钥字段再反序列化（旧库明文原样通过）。
            request: serde_json::from_str(&decrypt_request_secrets(&self.request_json)?)
                .unwrap_or_default(),
            created_at: parse_time(&self.created_at)?,
            updated_at: parse_time(&self.updated_at)?,
        })
    }
}

#[derive(sqlx::FromRow)]
pub(crate) struct EnvironmentRow {
    pub(crate) id: String,
    pub(crate) project_id: String,
    pub(crate) name: String,
    pub(crate) base_url: String,
    pub(crate) variables_json: String,
    pub(crate) created_at: String,
    pub(crate) updated_at: String,
}

impl EnvironmentRow {
    pub(crate) fn from_model(model: &Environment) -> Result<EnvironmentRow> {
        Ok(EnvironmentRow {
            id: model.id.to_string(),
            project_id: model.project_id.to_string(),
            name: model.name.clone(),
            // 基址非敏感信息，明文落库。
            base_url: model.base_url.clone(),
            // M11：变量整体加密后落库；加密失败返回错误（不静默降级明文）。
            variables_json: encrypt_env_json(&model.variables)?,
            created_at: model.created_at.to_rfc3339(),
            updated_at: model.updated_at.to_rfc3339(),
        })
    }

    pub(crate) fn into_model(self) -> Result<Environment> {
        let value = decrypt_env_json(&self.variables_json)?;
        let variables = variables_from_value(value)?;
        Ok(Environment {
            id: parse_uuid(&self.id)?,
            project_id: parse_uuid(&self.project_id)?,
            name: self.name,
            base_url: self.base_url,
            variables,
            created_at: parse_time(&self.created_at)?,
            updated_at: parse_time(&self.updated_at)?,
        })
    }
}

#[derive(sqlx::FromRow)]
pub(crate) struct TestRunRow {
    pub(crate) id: String,
    pub(crate) project_id: String,
    pub(crate) environment_id: Option<String>,
    pub(crate) name: String,
    pub(crate) result_json: String,
    pub(crate) started_at: String,
    pub(crate) finished_at: Option<String>,
}

impl TestRunRow {
    pub(crate) fn from_model(model: &TestRun) -> Self {
        TestRunRow {
            id: model.id.to_string(),
            project_id: model.project_id.to_string(),
            environment_id: model.environment_id.map(|e| e.to_string()),
            name: model.name.clone(),
            result_json: model.result_json.clone(),
            started_at: model.started_at.to_rfc3339(),
            finished_at: model.finished_at.map(|d| d.to_rfc3339()),
        }
    }

    pub(crate) fn into_model(self) -> Result<TestRun> {
        Ok(TestRun {
            id: parse_uuid(&self.id)?,
            project_id: parse_uuid(&self.project_id)?,
            environment_id: self.environment_id.as_deref().map(parse_uuid).transpose()?,
            name: self.name,
            result_json: self.result_json,
            started_at: parse_time(&self.started_at)?,
            finished_at: self.finished_at.as_deref().map(parse_time).transpose()?,
        })
    }
}

#[derive(sqlx::FromRow)]
pub(crate) struct ScenarioRunRow {
    pub(crate) id: String,
    pub(crate) scenario_id: String,
    pub(crate) environment_id: Option<String>,
    pub(crate) started_at: Option<String>,
    pub(crate) finished_at: String,
    pub(crate) duration_ms: Option<f64>,
    pub(crate) total_steps: i64,
    pub(crate) ok_count: i64,
    pub(crate) fail_count: i64,
    pub(crate) skipped_count: i64,
    pub(crate) cancelled: i64,
    pub(crate) stopped_on_failure: i64,
    pub(crate) results_json: String,
    pub(crate) variables_json: String,
    pub(crate) scenario_name: String,
    pub(crate) folder_id: Option<String>,
    pub(crate) trigger: String,
    pub(crate) batch_id: Option<String>,
    pub(crate) failure_kind: Option<String>,
    pub(crate) failed_step_index: Option<i64>,
    pub(crate) failed_step_name: Option<String>,
    pub(crate) meta_json: Option<String>,
}

impl ScenarioRunRow {
    pub(crate) fn from_model(model: &ScenarioRun) -> Self {
        ScenarioRunRow {
            id: model.id.to_string(),
            scenario_id: model.scenario_id.to_string(),
            environment_id: model.environment_id.map(|e| e.to_string()),
            started_at: model.started_at.map(|t| t.to_rfc3339()),
            finished_at: model.finished_at.to_rfc3339(),
            duration_ms: model.duration_ms,
            total_steps: model.total_steps,
            ok_count: model.ok_count,
            fail_count: model.fail_count,
            skipped_count: model.skipped_count,
            cancelled: model.cancelled as i64,
            stopped_on_failure: model.stopped_on_failure as i64,
            results_json: model.results_json.clone(),
            variables_json: model.variables_json.clone(),
            scenario_name: model.scenario_name.clone(),
            folder_id: model.folder_id.map(|f| f.to_string()),
            trigger: model.trigger.clone(),
            batch_id: model.batch_id.map(|b| b.to_string()),
            failure_kind: model.failure_kind.clone(),
            failed_step_index: model.failed_step_index,
            failed_step_name: model.failed_step_name.clone(),
            meta_json: model.meta_json.clone(),
        }
    }

    pub(crate) fn into_model(self) -> Result<ScenarioRun> {
        Ok(ScenarioRun {
            id: parse_uuid(&self.id)?,
            scenario_id: parse_uuid(&self.scenario_id)?,
            environment_id: self.environment_id.as_deref().map(parse_uuid).transpose()?,
            started_at: self.started_at.as_deref().map(parse_time).transpose()?,
            finished_at: parse_time(&self.finished_at)?,
            duration_ms: self.duration_ms,
            total_steps: self.total_steps,
            ok_count: self.ok_count,
            fail_count: self.fail_count,
            skipped_count: self.skipped_count,
            cancelled: self.cancelled != 0,
            stopped_on_failure: self.stopped_on_failure != 0,
            results_json: self.results_json,
            variables_json: self.variables_json,
            scenario_name: self.scenario_name,
            folder_id: self.folder_id.as_deref().map(parse_uuid).transpose()?,
            trigger: self.trigger,
            batch_id: self.batch_id.as_deref().map(parse_uuid).transpose()?,
            failure_kind: self.failure_kind,
            failed_step_index: self.failed_step_index,
            failed_step_name: self.failed_step_name,
            meta_json: self.meta_json,
        })
    }
}

#[derive(sqlx::FromRow)]
pub(crate) struct HistoryRow {
    pub(crate) id: String,
    pub(crate) project_id: String,
    pub(crate) endpoint_id: Option<String>,
    pub(crate) method: String,
    pub(crate) url: String,
    pub(crate) status: Option<i64>,
    pub(crate) duration_ms: Option<i64>,
    pub(crate) request_summary_json: String,
    pub(crate) response_summary_json: String,
    pub(crate) created_at: String,
}

impl HistoryRow {
    pub(crate) fn from_model(model: &RequestHistory) -> Self {
        HistoryRow {
            id: model.id.to_string(),
            project_id: model.project_id.to_string(),
            endpoint_id: model.endpoint_id.map(|e| e.to_string()),
            method: model.method.clone(),
            url: model.url.clone(),
            status: model.status.map(|s| s as i64),
            duration_ms: model.duration_ms.map(|d| d as i64),
            request_summary_json: model.request_summary_json.clone(),
            response_summary_json: model.response_summary_json.clone(),
            created_at: model.created_at.to_rfc3339(),
        }
    }

    pub(crate) fn into_model(self) -> Result<RequestHistory> {
        Ok(RequestHistory {
            id: parse_uuid(&self.id)?,
            project_id: parse_uuid(&self.project_id)?,
            endpoint_id: match self.endpoint_id {
                Some(v) => Some(parse_uuid(&v)?),
                None => None,
            },
            method: self.method,
            url: self.url,
            status: self.status.map(|v| v as u16),
            duration_ms: self.duration_ms.map(|d| d as u64),
            request_summary_json: self.request_summary_json,
            response_summary_json: self.response_summary_json,
            created_at: parse_time(&self.created_at)?,
        })
    }
}

#[derive(sqlx::FromRow)]
pub(crate) struct MockRuleRow {
    pub(crate) id: String,
    pub(crate) project_id: String,
    pub(crate) endpoint_id: Option<String>,
    pub(crate) name: String,
    pub(crate) method: String,
    pub(crate) path: String,
    pub(crate) match_query_json: String,
    pub(crate) match_headers_json: String,
    pub(crate) response_status: i64,
    pub(crate) response_headers_json: String,
    pub(crate) response_body_template: String,
    pub(crate) delay_ms: i64,
    pub(crate) fault_rate_pct: i64,
    pub(crate) fault_status: i64,
    pub(crate) enabled: i64,
    pub(crate) priority: i64,
    pub(crate) created_at: String,
    pub(crate) updated_at: String,
}

impl MockRuleRow {
    pub(crate) fn from_model(model: &MockRule) -> Self {
        MockRuleRow {
            id: model.id.to_string(),
            project_id: model.project_id.to_string(),
            endpoint_id: model.endpoint_id.map(|id| id.to_string()),
            name: model.name.clone(),
            method: model.method.as_str().to_string(),
            path: model.path.clone(),
            match_query_json: serde_json::to_string(&model.match_query)
                .unwrap_or_else(|_| "[]".into()),
            match_headers_json: serde_json::to_string(&model.match_headers)
                .unwrap_or_else(|_| "[]".into()),
            response_status: model.response_status as i64,
            response_headers_json: serde_json::to_string(&model.response_headers)
                .unwrap_or_else(|_| "{}".into()),
            response_body_template: model.response_body_template.clone(),
            delay_ms: model.delay_ms as i64,
            fault_rate_pct: model.fault_rate_pct as i64,
            fault_status: model.fault_status as i64,
            enabled: if model.enabled { 1 } else { 0 },
            priority: model.priority,
            created_at: model.created_at.to_rfc3339(),
            updated_at: model.updated_at.to_rfc3339(),
        }
    }

    pub(crate) fn into_model(self) -> Result<MockRule> {
        Ok(MockRule {
            id: parse_uuid(&self.id)?,
            project_id: parse_uuid(&self.project_id)?,
            endpoint_id: match self.endpoint_id {
                Some(id) => Some(parse_uuid(&id)?),
                None => None,
            },
            name: self.name,
            method: self.method.parse()?,
            path: self.path,
            match_query: serde_json::from_str(&self.match_query_json).unwrap_or_default(),
            match_headers: serde_json::from_str(&self.match_headers_json).unwrap_or_default(),
            response_status: self.response_status as u16,
            response_headers: serde_json::from_str(&self.response_headers_json).unwrap_or_default(),
            response_body_template: self.response_body_template,
            delay_ms: self.delay_ms as u64,
            fault_rate_pct: self.fault_rate_pct.clamp(0, 100) as u8,
            fault_status: self.fault_status as u16,
            enabled: self.enabled != 0,
            priority: self.priority,
            created_at: parse_time(&self.created_at)?,
            updated_at: parse_time(&self.updated_at)?,
        })
    }
}

#[derive(sqlx::FromRow)]
pub(crate) struct ResponseExampleRow {
    pub(crate) id: String,
    pub(crate) endpoint_id: String,
    pub(crate) name: String,
    pub(crate) status: i64,
    pub(crate) headers_json: String,
    pub(crate) body: String,
    pub(crate) content_type: String,
    pub(crate) docs_json: String,
    pub(crate) created_at: String,
    pub(crate) updated_at: String,
}

impl ResponseExampleRow {
    pub(crate) fn from_model(model: &ResponseExample) -> Self {
        ResponseExampleRow {
            id: model.id.to_string(),
            endpoint_id: model.endpoint_id.to_string(),
            name: model.name.clone(),
            status: model.status as i64,
            headers_json: serde_json::to_string(&model.headers).unwrap_or_else(|_| "{}".into()),
            body: model.body.clone(),
            content_type: model.content_type.clone(),
            docs_json: serde_json::to_string(&model.docs).unwrap_or_else(|_| "{}".into()),
            created_at: model.created_at.to_rfc3339(),
            updated_at: model.updated_at.to_rfc3339(),
        }
    }

    pub(crate) fn into_model(self) -> Result<ResponseExample> {
        Ok(ResponseExample {
            id: parse_uuid(&self.id)?,
            endpoint_id: parse_uuid(&self.endpoint_id)?,
            name: self.name,
            status: self.status as u16,
            headers: serde_json::from_str(&self.headers_json).unwrap_or_default(),
            body: self.body,
            content_type: self.content_type,
            docs: serde_json::from_str(&self.docs_json).unwrap_or_default(),
            created_at: parse_time(&self.created_at)?,
            updated_at: parse_time(&self.updated_at)?,
        })
    }
}

#[derive(sqlx::FromRow)]
pub(crate) struct WsMessageRow {
    pub(crate) id: String,
    pub(crate) message_type: String,
    pub(crate) payload: String,
    pub(crate) created_at: String,
}

impl WsMessageRow {
    pub(crate) fn into_model(self) -> Result<WsMessageRecord> {
        Ok(WsMessageRecord {
            id: parse_uuid(&self.id)?,
            message_type: match self.message_type.as_str() {
                "text" => WsMessageType::Text,
                "binary" => WsMessageType::Binary,
                "ping" => WsMessageType::Ping,
                other => {
                    return Err(AppError::Validation(format!("无效的消息类型：{other}")));
                }
            },
            payload: self.payload,
            created_at: parse_time(&self.created_at)?,
        })
    }
}

/// 环境变量加密（AES-256-GCM，密钥见 miyo-secret）。
///
/// 加密失败（密钥文件不可写 / 磁盘满等）返回错误，由上层把整次保存标失败——
/// 不做「降级明文落库」的静默降级：敏感数据在用户不知情时裸奔比保存失败
/// 危险得多，密钥问题修复后重试保存即可。
pub(crate) fn encrypt_env_json(vars: &[EnvironmentVariable]) -> Result<String> {
    let json = serde_json::to_string(vars)
        .map_err(|e| AppError::Validation(format!("环境变量序列化失败：{e}")))?;
    encrypt_blob(&json)
}

/// 项目变量加密（HashMap<String, String>，与环境变量同通道）。
pub(crate) fn encrypt_project_variables(
    vars: &std::collections::HashMap<String, String>,
) -> Result<String> {
    let json = serde_json::to_string(vars)
        .map_err(|e| AppError::Validation(format!("项目变量序列化失败：{e}")))?;
    encrypt_blob(&json)
}

/// 项目变量解密后解析：新格式为 map；兼容旧库明文（decrypt 对明文透传）。
pub(crate) fn project_variables_from_json(
    value: serde_json::Value,
) -> Result<std::collections::HashMap<String, String>> {
    serde_json::from_value(value)
        .map_err(|_| AppError::Decryption("项目变量密文已损坏，无法解析".to_string()))
}

pub(crate) fn encrypt_blob(json: &str) -> Result<String> {
    miyo_secret::ensure_master_key()
        .and_then(|k| miyo_secret::encrypt(&k, json))
        .map_err(|e| AppError::Decryption(format!("加密失败（敏感数据拒绝明文落库）：{e}")))
}

/// 环境变量解密。
///
/// 旧版本明文数据原样返回；明确加密格式但解密失败（主密钥丢失 / 更换、
/// 密文损坏）返回 `AppError::Decryption`，由 UI 层弹窗提示，
/// 避免把 base64 密文当明文解析成空变量而静默丢失。
pub(crate) fn decrypt_env_json(json: &str) -> Result<serde_json::Value> {
    let plain = miyo_secret::ensure_master_key()
        .and_then(|k| miyo_secret::decrypt(&k, json))
        .map_err(|e| AppError::Decryption(e.to_string()))?;
    serde_json::from_str(&plain)
        .map_err(|_| AppError::Decryption("环境变量密文已损坏，无法解析".to_string()))
}

/// 从解密后的 JSON 解析结构化变量。
///
/// 新格式为数组 `[EnvironmentVariable]`；旧格式为 `{key:value}` map，
/// 全部键转为 `EnvironmentVariable { remote_value = value, enabled: true }`。
pub(crate) fn variables_from_value(value: serde_json::Value) -> Result<Vec<EnvironmentVariable>> {
    match value {
        serde_json::Value::Array(items) => {
            let mut vars = Vec::with_capacity(items.len());
            for item in items {
                vars.push(serde_json::from_value(item).map_err(|_| {
                    AppError::Decryption("环境变量密文已损坏，无法解析".to_string())
                })?);
            }
            Ok(vars)
        }
        serde_json::Value::Object(map) => {
            let mut vars = Vec::with_capacity(map.len());
            for (key, value) in map {
                let raw = match value {
                    serde_json::Value::String(s) => s,
                    other => other.to_string(),
                };
                if key.trim().is_empty() || key.starts_with("{{") || key.starts_with('$') {
                    continue;
                }
                vars.push(EnvironmentVariable {
                    key,
                    remote_value: raw,
                    local_value: String::new(),
                    enabled: true,
                    local_override: None,
                    sensitive: None,
                    description: None,
                });
            }
            Ok(vars)
        }
        _ => Err(AppError::Decryption(
            "环境变量密文已损坏，无法解析".to_string(),
        )),
    }
}

pub(crate) fn parse_uuid(s: &str) -> Result<Uuid> {
    Uuid::parse_str(s).map_err(|e| AppError::Validation(format!("无效 ID：{s}（{e}）")))
}

// ---------------------------------------------------------------------------
// 请求内鉴权密钥字段加密（AES-256-GCM，密钥见 miyo-secret）。
//
// endpoints.request_json 整包以 JSON 持久化，其中 `auth` 子树携带各鉴权方式
// 的密钥字段（Bearer token、Basic/Digest 密码、ApiKey value、OAuth2 secret/
// 令牌、DynamicSignature app_secret、Hawk key、AWS/HMAC secret_key 等）。
//
// 1. 写路径：`EndpointRow::from_model` 序列化后调用 `encrypt_request_secrets`，
//    把 auth 子树内的密钥字符串替换为密文；加密失败整体返回错误，不静默降级。
// 2. 读路径：`EndpointRow::into_model` 反序列化前调用 `decrypt_request_secrets`，
//    还原明文后照常解析。旧库明文数据 decrypt 透传（miyo-secret 兼容策略），
//    下次保存时自然转为密文。
/// 把请求 JSON 中 `auth` 子树的密钥字段加密为密文。
pub(crate) fn encrypt_request_secrets(request_json: &str) -> Result<String> {
    let value: serde_json::Value = match serde_json::from_str(request_json) {
        Ok(v) => v,
        // JSON 损坏：原样返回，交由反序列化兜底（与历史容错口径一致）。
        Err(_) => return Ok(request_json.to_string()),
    };
    let out = walk_secrets(value, true)?;
    Ok(serde_json::to_string(&out).unwrap_or_else(|_| request_json.to_string()))
}

/// 把请求 JSON 中 `auth` 子树的密钥字段解密回明文。
///
/// 加密格式解不开（主密钥丢失/更换）时返回 `AppError::Decryption` 由上层
/// 提示用户，避免把密文当明文继续使用。JSON 损坏时原样返回（与旧版
/// `unwrap_or_default` 容错行为一致，交由反序列化兜底）。
pub(crate) fn decrypt_request_secrets(request_json: &str) -> Result<String> {
    let Ok(value) = serde_json::from_str(request_json) else {
        return Ok(request_json.to_string());
    };
    let out = walk_secrets(value, false)
        .map_err(|e| AppError::Decryption(format!("请求密文解密失败：{e}")))?;
    Ok(serde_json::to_string(&out).unwrap_or_else(|_| request_json.to_string()))
}

/// auth 子树内需要加密的字符串字段（按 key 名匹配，与 AuthSpec 字段对应）：
///
/// - `token`：Bearer.token（OAuth2.token 为对象，递归进内部键）；
/// - `password`：Basic / Digest / OAuth2 资源所有者密码；
/// - `value`：ApiKey.value（auth 子树内无 KeyValue 列表，无同名冲突）；
/// - `key`：Hawk 共享密钥（ApiKey.key 为键名，误加密仅损可读性、解密无损）；
/// - `client_secret` / `app_secret`：OAuth2 / DynamicSignature；
/// - `secret_key` / `session_token`：AwsV4 / Hmac；
/// - `access_token` / `refresh_token`：OAuth2.token 对象内部。
const AUTH_SECRET_KEYS: &[&str] = &[
    "token",
    "password",
    "value",
    "key",
    "client_secret",
    "app_secret",
    "secret_key",
    "session_token",
    "access_token",
    "refresh_token",
];

/// 递归遍历 JSON：进入 `auth` 对象后按 [`AUTH_SECRET_KEYS`] 加/解密字符串值。
///
/// 用 key 名匹配而非深度绑定到具体 Auth 结构：未来新增鉴权方式 / 字段改名
/// 时无需改这里。进入 auth 子树后嵌套对象（DynamicSignature.config、
/// OAuth2.token 等）仍视为子树内。非字符串值递归后原样返回。
fn walk_secrets(value: serde_json::Value, encrypt: bool) -> Result<serde_json::Value> {
    walk_node(value, encrypt, false)
}

/// `in_auth` = 当前节点位于 auth 子树内（顶层请求对象 / 其它字段为 false）。
fn walk_node(value: serde_json::Value, encrypt: bool, in_auth: bool) -> Result<serde_json::Value> {
    match value {
        serde_json::Value::Object(map) => {
            let mut out = serde_json::Map::with_capacity(map.len());
            for (key, v) in map {
                if in_auth && AUTH_SECRET_KEYS.contains(&key.as_str()) {
                    out.insert(key, transform_secret(v, encrypt)?);
                } else if key == "auth" {
                    // auth 的值即子树根。
                    out.insert(key, walk_node(v, encrypt, true)?);
                } else {
                    // 原地递归消费，避免逐节点 clone。
                    out.insert(key, walk_node(v, encrypt, in_auth)?);
                }
            }
            Ok(serde_json::Value::Object(out))
        }
        serde_json::Value::Array(items) => {
            let mut out = Vec::with_capacity(items.len());
            for item in items {
                out.push(walk_node(item, encrypt, in_auth)?);
            }
            Ok(serde_json::Value::Array(out))
        }
        other => Ok(other),
    }
}

/// 对单个字符串字段做加/解密；非字符串（对象 / 数组 / null）递归后原样返回。
fn transform_secret(v: serde_json::Value, encrypt: bool) -> Result<serde_json::Value> {
    if let serde_json::Value::String(s) = &v {
        // 空串跳过（无秘密可保护；避免给所有空字段造出伪密文格式）。
        if s.is_empty() {
            return Ok(v);
        }
        let secret = miyo_secret::ensure_master_key()
            .and_then(|k| {
                if encrypt {
                    miyo_secret::encrypt(&k, s)
                } else {
                    miyo_secret::decrypt(&k, s)
                }
            })
            .map_err(|e| AppError::Decryption(e.to_string()))?;
        return Ok(serde_json::Value::String(secret));
    }
    // 对象（如 OAuth2.token）与数组：仍在 auth 子树内，递归处理内部字段。
    walk_node(v, encrypt, true)
}

pub(crate) fn parse_time(s: &str) -> Result<chrono::DateTime<Utc>> {
    chrono::DateTime::parse_from_rfc3339(s)
        .map(|d| d.with_timezone(&Utc))
        .map_err(|e| AppError::Validation(format!("无效时间：{s}（{e}）")))
}

#[cfg(test)]
mod secret_tests {
    use super::*;

    #[test]
    fn app_secret_roundtrips_through_encrypt_decrypt() {
        let json = r#"{"auth":{"type":"dynamic_signature","config":{"app_secret":"hunter2","app_key":"k"}}}"#;
        let enc = encrypt_request_secrets(json).unwrap();
        assert_ne!(enc, json);
        assert!(enc.contains(":"), "密文应为 nonce:ciphertext 格式");
        assert!(!enc.contains("hunter2"), "明文不得残留");
        let dec = decrypt_request_secrets(&enc).unwrap();
        assert!(dec.contains("hunter2"));
    }

    /// auth 子树内全部密钥字段加密（9 种鉴权方式逐一覆盖），auth 外的
    /// 同名键（KeyValue 的 key/value）不受影响。
    #[test]
    fn all_auth_kinds_encrypt_their_secrets() {
        let cases: Vec<(&str, serde_json::Value, &str)> = vec![
            (
                "bearer token",
                serde_json::json!({"auth": {"type": "bearer", "token": "tok-1"}}),
                "tok-1",
            ),
            (
                "basic password",
                serde_json::json!({"auth": {"type": "basic", "username": "u", "password": "pw-1"}}),
                "pw-1",
            ),
            (
                "apikey value",
                serde_json::json!({"auth": {"type": "apikey", "key": "X-Key", "value": "ak-1", "in": "header"}}),
                "ak-1",
            ),
            (
                "oauth2 secret + token object",
                serde_json::json!({"auth": {"type": "oauth2", "client_id": "c", "client_secret": "cs-1",
                    "token": {"access_token": "at-1", "refresh_token": "rt-1", "expires_at": "2026-01-01T00:00:00Z"}}}),
                "cs-1",
            ),
            (
                "hawk key",
                serde_json::json!({"auth": {"type": "hawk", "key_id": "id", "key": "hk-1"}}),
                "hk-1",
            ),
            (
                "digest password",
                serde_json::json!({"auth": {"type": "digest", "username": "u", "password": "dp-1"}}),
                "dp-1",
            ),
            (
                "awsv4 secret + session token",
                serde_json::json!({"auth": {"type": "awsv4", "access_key": "AK", "secret_key": "sk-1",
                    "session_token": "st-1"}}),
                "sk-1",
            ),
            (
                "hmac secret",
                serde_json::json!({"auth": {"type": "hmac", "access_key": "AK", "secret_key": "hmk-1"}}),
                "hmk-1",
            ),
        ];
        for (name, value, secret) in cases {
            let plain = serde_json::to_string(&value).unwrap();
            let enc = encrypt_request_secrets(&plain).unwrap();
            assert!(!enc.contains(secret), "{name}: 明文不得残留: {enc}");
            let dec = decrypt_request_secrets(&enc).unwrap();
            let dec_v: serde_json::Value = serde_json::from_str(&dec).unwrap();
            assert_eq!(dec_v, value, "{name}: 加解密往返应还原原文");
        }
    }

    /// auth 子树外的同名键不加密：请求头 / 查询参数保持明文（ KeyValue 结构），
    /// OAuth2 的 token 对象内 access_token/refresh_token 加密。
    #[test]
    fn secrets_only_inside_auth_subtree() {
        let json = serde_json::json!({
            "headers": [{"key": "Authorization", "value": "Bearer plain-kept"}],
            "params": [{"key": "token", "value": "param-kept"}],
            "auth": {"type": "bearer", "token": "auth-secret"}
        });
        let plain = serde_json::to_string(&json).unwrap();
        let enc = encrypt_request_secrets(&plain).unwrap();
        assert!(enc.contains("plain-kept"), "auth 外的 header 值保持明文");
        assert!(enc.contains("param-kept"), "auth 外的参数值保持明文");
        assert!(!enc.contains("auth-secret"));
        let dec: serde_json::Value =
            serde_json::from_str(&decrypt_request_secrets(&enc).unwrap()).unwrap();
        assert_eq!(dec, json);
    }

    /// OAuth2.token 对象内部字段加密（access_token / refresh_token）。
    #[test]
    fn oauth2_token_object_inner_fields_encrypted() {
        let json = serde_json::json!({
            "auth": {"type": "oauth2", "client_id": "c",
                "token": {"access_token": "at-secret", "refresh_token": "rt-secret",
                          "expires_at": "2026-01-01T00:00:00Z"}}
        });
        let plain = serde_json::to_string(&json).unwrap();
        let enc = encrypt_request_secrets(&plain).unwrap();
        assert!(!enc.contains("at-secret") && !enc.contains("rt-secret"));
        let dec: serde_json::Value =
            serde_json::from_str(&decrypt_request_secrets(&enc).unwrap()).unwrap();
        assert_eq!(dec, json);
    }

    #[test]
    fn non_signature_json_is_passthrough() {
        let json = r#"{"headers":[{"key":"X","value":"1"}]}"#;
        assert_eq!(encrypt_request_secrets(json).unwrap(), json);
        assert_eq!(decrypt_request_secrets(json).unwrap(), json);
    }

    #[test]
    fn decrypt_plaintext_app_secret_passthrough() {
        // 旧库明文 app_secret：解密原样返回，不误报。
        let json = r#"{"config":{"app_secret":"legacy-plain"}}"#;
        assert_eq!(decrypt_request_secrets(json).unwrap(), json);
    }

    #[test]
    fn corrupt_json_is_passthrough() {
        assert_eq!(encrypt_request_secrets("not-json").unwrap(), "not-json");
        assert_eq!(decrypt_request_secrets("not-json").unwrap(), "not-json");
    }

    /// 空值字段不造伪密文（保持空串，往返无损）。serde_json 遍历会重排键序，
    /// 按解析值比较（反序列化对键序不敏感）。
    #[test]
    fn empty_secret_stays_empty() {
        let json = r#"{"auth":{"type":"bearer","token":""}}"#;
        let enc = encrypt_request_secrets(json).unwrap();
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&enc).unwrap(),
            serde_json::from_str::<serde_json::Value>(json).unwrap()
        );
        // 空 token 不得被替换成密文（密文含 ':'，这里仍为空串）。
        assert!(enc.contains(r#""token":""#), "空 token 应保持空串: {enc}");
    }

    /// 项目变量行级加解密往返（明文旧数据经 decrypt 透传）。
    #[test]
    fn project_variables_row_roundtrip() {
        let vars = std::collections::HashMap::from([
            ("base_url".to_string(), "http://127.0.0.1".to_string()),
            ("admin_token".to_string(), "sk-222".to_string()),
        ]);
        let project = Project {
            id: Uuid::new_v4(),
            name: "加密项目".into(),
            description: String::new(),
            variables: vars.clone(),
            team_id: None,
            mock_port: None,
            created_at: Utc::now(),
            updated_at: Utc::now(),
        };
        let row = ProjectRow::from_model(&project).unwrap();
        assert!(!row.variables_json.contains("sk-222"), "明文不得落库");
        let back = row.into_model().unwrap();
        assert_eq!(back.variables, vars);
    }
}
