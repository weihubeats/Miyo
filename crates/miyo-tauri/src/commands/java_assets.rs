//! 项目级 Java 方法资产（目录 + 已保存方法 CRUD + 绑定目标执行 + 方法历史）。
//!
//! 对标 HTTP 的 `folders` + `endpoints`：把「方法定义与默认参数」持久化到
//! Miyo `Project` 下，与易失的 JVM PID / Runtime 连接解耦。执行前渲染参数里的
//! `{{var}}` 环境变量，并路由到当前已连接的 Attach 会话或 Runtime 端点。

use serde::Deserialize;
use tauri::State;
use uuid::Uuid;

use miyo_core::model::{JavaFolder, JavaInvocationRecord, SavedJavaMethod};
use miyo_java::protocol::InvocationStatus;
use miyo_java::{JavaRuntimeClient, SecurityPolicy};
use miyo_java_attach::backend::AgentOp;
use miyo_storage::repository as repo;

use crate::commands::java_gate::{ensure_java_permission, ensure_java_plugin, JAVA_PLUGIN_ID};
use crate::error::{CommandError, CommandErrorCode, CommandResult};
use crate::state::AppState;

const MAX_ARGS_BYTES: usize = 1024 * 1024;
const MAX_PARAMS: usize = 32;
const MAX_TIMEOUT_MS: u64 = 300_000;

fn normalize_arguments(value: serde_json::Value) -> Vec<serde_json::Value> {
    match value {
        serde_json::Value::Array(items) => items,
        serde_json::Value::Null => Vec::new(),
        other => vec![other],
    }
}

/// Agent 协议状态 → 历史落库状态（任务七：保留业务异常 / 参数错误语义）。
/// 未知状态仍归为 runtime_disconnected，避免把协议扩展误记为成功。
fn status_str(status: &str) -> &'static str {
    match status {
        "success" => "success",
        "failed" => "failed",
        "business_exception" => "business_exception",
        "param_error" => "param_error",
        "timeout" => "timeout",
        "cancelled" => "cancelled",
        "disconnected" | "runtime_disconnected" => "runtime_disconnected",
        _ => "runtime_disconnected",
    }
}

fn invocation_status_str(status: InvocationStatus) -> &'static str {
    match status {
        InvocationStatus::Success => "success",
        InvocationStatus::Failed => "failed",
        InvocationStatus::Timeout => "timeout",
        InvocationStatus::Cancelled => "cancelled",
        InvocationStatus::RuntimeDisconnected => "runtime_disconnected",
    }
}

fn split_method_id(method_id: &str) -> Vec<String> {
    let Some((_, rest)) = method_id.split_once('#') else {
        return Vec::new();
    };
    let Some((_, params)) = rest.split_once('(') else {
        return Vec::new();
    };
    let params = params.trim_end_matches(')');
    params
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .collect()
}

async fn audit(db: &sqlx::SqlitePool, message: &str) {
    if let Err(e) = repo::insert_plugin_log(db, JAVA_PLUGIN_ID, "audit", message, None).await {
        tracing::warn!("Java 资产审计写入失败：{e}");
    }
}

// ---------------------------------------------------------------------------
// 目录 CRUD
// ---------------------------------------------------------------------------

#[tauri::command(rename_all = "camelCase")]
pub async fn list_java_folders(
    state: State<'_, AppState>,
    project_id: Uuid,
) -> CommandResult<Vec<JavaFolder>> {
    ensure_java_plugin(&state.db).await?;
    Ok(repo::list_java_folders(&state.db, project_id).await?)
}

#[tauri::command(rename_all = "camelCase")]
pub async fn save_java_folder(
    state: State<'_, AppState>,
    folder: JavaFolder,
) -> CommandResult<JavaFolder> {
    ensure_java_plugin(&state.db).await?;
    repo::get_project(&state.db, folder.project_id).await?;
    let mut folder = folder;
    folder.name = folder.name.trim().to_string();
    if folder.name.is_empty() {
        return Err(CommandError::validation("目录名称不能为空"));
    }
    folder.updated_at = chrono::Utc::now();
    repo::save_java_folder(&state.db, &folder).await?;
    Ok(folder)
}

#[tauri::command(rename_all = "camelCase")]
pub async fn delete_java_folder(state: State<'_, AppState>, id: Uuid) -> CommandResult<()> {
    ensure_java_plugin(&state.db).await?;
    Ok(repo::delete_java_folder(&state.db, id).await?)
}

#[tauri::command(rename_all = "camelCase")]
pub async fn apply_java_tree_order(
    state: State<'_, AppState>,
    project_id: Uuid,
    folder_patches: Vec<repo::JavaFolderOrderPatch>,
    method_patches: Vec<repo::JavaMethodOrderPatch>,
) -> CommandResult<()> {
    ensure_java_plugin(&state.db).await?;
    repo::get_project(&state.db, project_id).await?;
    Ok(
        repo::apply_java_tree_order(&state.db, project_id, &folder_patches, &method_patches)
            .await?,
    )
}

// ---------------------------------------------------------------------------
// 已保存方法 CRUD
// ---------------------------------------------------------------------------

#[tauri::command(rename_all = "camelCase")]
pub async fn list_saved_java_methods(
    state: State<'_, AppState>,
    project_id: Uuid,
) -> CommandResult<Vec<SavedJavaMethod>> {
    ensure_java_plugin(&state.db).await?;
    Ok(repo::list_saved_java_methods(&state.db, project_id).await?)
}

#[tauri::command(rename_all = "camelCase")]
pub async fn get_saved_java_method(
    state: State<'_, AppState>,
    id: Uuid,
) -> CommandResult<SavedJavaMethod> {
    ensure_java_plugin(&state.db).await?;
    Ok(repo::get_saved_java_method(&state.db, id).await?)
}

#[tauri::command(rename_all = "camelCase")]
pub async fn save_saved_java_method(
    state: State<'_, AppState>,
    method: SavedJavaMethod,
) -> CommandResult<SavedJavaMethod> {
    ensure_java_plugin(&state.db).await?;
    repo::get_project(&state.db, method.project_id).await?;
    let mut method = method;
    method.name = method.name.trim().to_string();
    method.class_name = method.class_name.trim().to_string();
    method.method_id = method.method_id.trim().to_string();
    method.method_name = method.method_name.trim().to_string();
    if method.name.is_empty() {
        return Err(CommandError::validation("方法显示名称不能为空"));
    }
    if method.class_name.is_empty() {
        return Err(CommandError::validation("类名不能为空"));
    }
    if method.method_id.is_empty() {
        return Err(CommandError::validation("method_id 不能为空"));
    }
    if method.param_types.is_empty() && !method.params.is_empty() {
        method.param_types = method.params.iter().map(|p| p.type_name.clone()).collect();
    }
    method.updated_at = chrono::Utc::now();
    repo::save_saved_java_method(&state.db, &method).await?;
    Ok(method)
}

#[tauri::command(rename_all = "camelCase")]
pub async fn delete_saved_java_method(state: State<'_, AppState>, id: Uuid) -> CommandResult<()> {
    ensure_java_plugin(&state.db).await?;
    Ok(repo::delete_saved_java_method(&state.db, id).await?)
}

#[tauri::command(rename_all = "camelCase")]
pub async fn list_saved_java_method_history(
    state: State<'_, AppState>,
    saved_method_id: Uuid,
    limit: Option<u32>,
) -> CommandResult<Vec<JavaInvocationRecord>> {
    ensure_java_plugin(&state.db).await?;
    Ok(
        repo::list_saved_java_method_invocations(&state.db, saved_method_id, limit.unwrap_or(50))
            .await?,
    )
}

// ---------------------------------------------------------------------------
// 执行已保存方法
// ---------------------------------------------------------------------------

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RunSavedJavaMethodArgs {
    /// Attach 模式指定目标进程 pid（缺省时若唯一连接会话则自动选用）。
    #[serde(default, alias = "pid")]
    pub pid: Option<i64>,
    /// Runtime 模式指定 java_projects.id。
    #[serde(default, alias = "java_project_id")]
    pub java_project_id: Option<Uuid>,
    /// 覆盖参数（JSON 数组；缺省沿用已保存方法的 default_args）。
    #[serde(default)]
    pub arguments: Option<serde_json::Value>,
    /// 覆盖实例解析策略：auto | static | bean | new。
    #[serde(default, alias = "instance_kind")]
    pub instance_kind: Option<String>,
    /// new 策略显式确认。
    #[serde(default, alias = "new_consent")]
    pub new_consent: Option<bool>,
    /// 覆盖超时毫秒。
    #[serde(default, alias = "timeout_ms")]
    pub timeout_ms: Option<u64>,
    /// 用于变量渲染的环境 id（None = 项目激活环境）。
    #[serde(default, alias = "environment_id")]
    pub environment_id: Option<Uuid>,
}

#[tauri::command(rename_all = "camelCase")]
pub async fn run_saved_java_method(
    state: State<'_, AppState>,
    id: Uuid,
    args: Option<RunSavedJavaMethodArgs>,
) -> CommandResult<serde_json::Value> {
    ensure_java_permission(&state.db, "java.method.invoke").await?;
    let args = args.unwrap_or_default();
    let saved = repo::get_saved_java_method(&state.db, id).await?;

    let class = saved.class_name.trim();
    if miyo_java::policy::blacklisted(class) {
        return Err(CommandError::with_code(
            CommandErrorCode::Forbidden,
            format!("{class} 属于受限类，禁止通过调试协议调用"),
        ));
    }

    let vars = state.variables_for(args.environment_id).await?;
    let raw_args = args.arguments.unwrap_or_else(|| saved.default_args.clone());
    let rendered_args = miyo_core::render::render_json_with_vars(&raw_args, &vars);
    let arguments = normalize_arguments(rendered_args);
    let timeout_ms = args
        .timeout_ms
        .or(saved.timeout_ms)
        .unwrap_or(150_000)
        .min(MAX_TIMEOUT_MS);

    // 1. 显式传入 Runtime 项目 id，或方法偏好 runtime 且未指定 Attach pid
    let runtime_project_id = args.java_project_id.or_else(|| {
        if args.pid.is_none() && saved.target_mode == "runtime" {
            Uuid::parse_str(saved.target_hint.trim()).ok()
        } else {
            None
        }
    });

    if let Some(jp_id) = runtime_project_id {
        let jp = repo::get_java_project(&state.db, jp_id).await?;
        let policy = SecurityPolicy {
            max_args_bytes: MAX_ARGS_BYTES,
            max_result_bytes: jp.max_result_bytes,
            max_timeout_ms: MAX_TIMEOUT_MS,
            max_params: MAX_PARAMS,
            max_concurrent_invocations: jp.max_concurrent,
        };
        let client = JavaRuntimeClient::new(&jp.runtime_endpoint, jp.auth_token.as_deref(), policy)
            .map_err(CommandError::from)?;
        let invocation_id = Uuid::new_v4();
        let resp = client
            .invoke(&saved.method_id, arguments, Some(timeout_ms), invocation_id)
            .await?;
        let status = invocation_status_str(resp.status).to_string();
        let record = JavaInvocationRecord {
            id: invocation_id,
            project_id: jp.id,
            saved_method_id: Some(saved.id),
            class_name: saved.class_name.clone(),
            method_id: saved.method_id.clone(),
            method_signature: saved.method_signature.clone(),
            arguments: raw_args,
            status: status.clone(),
            result: resp.result.clone(),
            result_truncated: resp.result_truncated,
            exception: resp.exception.as_ref().map(|e| serde_json::json!(e)),
            duration_ms: resp.duration_ms,
            started_at: resp.started_at.clone(),
            finished_at: resp.finished_at.clone(),
            created_at: chrono::Utc::now(),
        };
        if let Err(e) = repo::insert_java_invocation(&state.db, &record).await {
            tracing::warn!("Runtime 已保存方法调用历史落库失败：{e}");
        }
        let _ = repo::touch_saved_java_method_run(&state.db, saved.id, &status).await;
        audit(
            &state.db,
            &format!(
                "saved-runtime-invoke {} status={status} duration={:.0}ms",
                saved.method_id,
                resp.duration_ms.unwrap_or(0.0)
            ),
        )
        .await;
        return Ok(serde_json::to_value(resp).unwrap_or(serde_json::Value::Null));
    }

    // 2. Attach 模式执行：优先使用传入 pid；未传则检查已建立的 Attach 会话
    let pid = match args.pid {
        Some(p) => p,
        None => {
            let snapshots = state.java_backend.all_snapshots().await?;
            match snapshots.as_slice() {
                [] => {
                    return Err(CommandError::validation(
                        "当前未连接目标 JVM：请先在「本地进程」Attach 目标进程（或选择 Runtime 项目）后再执行",
                    ));
                }
                [only] => only.pid,
                many => {
                    return Err(CommandError::validation(format!(
                        "当前已连接 {} 个 Java 进程，请先在顶栏或进程列表中选中目标进程",
                        many.len()
                    )));
                }
            }
        }
    };

    let param_types = if saved.param_types.is_empty() {
        split_method_id(&saved.method_id)
    } else {
        saved.param_types.clone()
    };

    let raw_kind = args
        .instance_kind
        .as_deref()
        .unwrap_or(&saved.instance_kind);
    let resolved_kind = match raw_kind {
        "auto" => {
            if saved.static_method {
                "static"
            } else {
                "bean"
            }
        }
        other => other,
    };
    let mut instance = serde_json::json!({ "kind": resolved_kind });
    if let Some(bean) = saved.bean_name.as_deref().filter(|b| !b.trim().is_empty()) {
        if resolved_kind == "bean" {
            instance["bean_name"] = serde_json::json!(bean);
        }
    }
    if resolved_kind == "new" {
        if let Some(consent) = args.new_consent {
            instance["consent"] = serde_json::json!(consent);
        }
    }

    let invocation_id = Uuid::new_v4();
    let params = serde_json::json!({
        "invocation_id": invocation_id.to_string(),
        "class": class,
        "method": saved.method_name.trim(),
        "param_types": param_types,
        "args": arguments,
        "instance": instance,
        "timeout_ms": timeout_ms,
    });

    let response = state
        .java_backend
        .agent_call(pid, AgentOp::Invoke { params, timeout_ms })
        .await
        .map_err(CommandError::from)?;

    let status = response
        .get("status")
        .and_then(|s| s.as_str())
        .unwrap_or("failed")
        .to_string();
    let duration = response
        .get("duration_ms")
        .and_then(|d| d.as_f64())
        .unwrap_or(0.0);

    // 保证 java_projects 外键存在（按 attach pid 解析或补齐）
    let java_project_id = match repo::find_attach_project_by_pid(&state.db, pid).await? {
        Some(p) => p.id,
        None => repo::upsert_attach_project(&state.db, &format!("PID {pid}"), pid, 0).await?,
    };

    let record = JavaInvocationRecord {
        id: invocation_id,
        project_id: java_project_id,
        saved_method_id: Some(saved.id),
        class_name: saved.class_name.clone(),
        method_id: saved.method_id.clone(),
        method_signature: saved.method_signature.clone(),
        arguments: raw_args,
        status: status_str(&status).to_string(),
        result: response.get("result").cloned(),
        result_truncated: response
            .get("result_truncated")
            .and_then(|t| t.as_bool())
            .unwrap_or(false),
        exception: response.get("exception").cloned(),
        duration_ms: Some(duration),
        started_at: response
            .get("started_at")
            .and_then(|v| v.as_str())
            .map(str::to_owned),
        finished_at: response
            .get("finished_at")
            .and_then(|v| v.as_str())
            .map(str::to_owned),
        created_at: chrono::Utc::now(),
    };
    if let Err(e) = repo::insert_java_invocation(&state.db, &record).await {
        tracing::warn!("Attach 已保存方法调用历史落库失败：{e}");
    }
    let _ = repo::touch_saved_java_method_run(&state.db, saved.id, status_str(&status)).await;
    audit(
        &state.db,
        &format!(
            "saved-attach-invoke {pid} {} status={status} duration={duration:.0}ms",
            saved.method_id
        ),
    )
    .await;
    Ok(response)
}

#[cfg(test)]
mod status_tests {
    use super::status_str;

    /// 任务七：saved 模式复用 attach 响应时，七状态不能被折叠成连接断开。
    #[test]
    fn status_str_keeps_business_and_param_error_semantics() {
        assert_eq!(status_str("success"), "success");
        assert_eq!(status_str("failed"), "failed");
        assert_eq!(status_str("business_exception"), "business_exception");
        assert_eq!(status_str("param_error"), "param_error");
        assert_eq!(status_str("timeout"), "timeout");
        assert_eq!(status_str("cancelled"), "cancelled");
        assert_eq!(status_str("disconnected"), "runtime_disconnected");
        assert_eq!(status_str("future_status"), "runtime_disconnected");
    }
}
