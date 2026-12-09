//! Mock 服务 Command:启动(规则+接口示例生成定义)/ 停止 / 查询状态。
//! 每个项目一个端口；未指定时从 4010 起自动探测并写回。监听范围由设置 `mock_bind` 决定。

use tauri::State;
use uuid::Uuid;

use miyo_core::model::{EndpointStatus, MockRequestLog};
use miyo_mock::server::{MockBind, MockStartOptions};
use miyo_storage::repository as repo;
use std::collections::HashMap;

use crate::error::{CommandError, CommandErrorCode, CommandResult};
use crate::state::AppState;

/// settings 表中的 Mock 监听范围：`loopback`（默认）或 `lan`。
const MOCK_BIND_KEY: &str = "mock_bind";

/// 当前项目的 Mock 状态（IPC 字段 snake_case）。
#[derive(Debug, Clone, serde::Serialize)]
pub struct MockStatus {
    pub address: Option<String>,
    /// 运行中的端口；未运行时为项目已保存的端口。
    pub port: Option<u16>,
    /// `loopback` 或 `lan`。
    pub bind: String,
    pub running_count: u32,
    /// 局域网模式但没有可用网卡，地址已回退到 127.0.0.1。
    pub lan_fallback: bool,
}

async fn read_bind(db: &sqlx::SqlitePool) -> MockBind {
    match repo::get_setting(db, MOCK_BIND_KEY).await {
        Ok(Some(raw)) => MockBind::parse(&raw),
        _ => MockBind::Loopback,
    }
}

async fn stop_all(state: &AppState) {
    let servers: Vec<_> = {
        let mut guard = state.mock.write().await;
        std::mem::take(&mut *guard).into_values().collect()
    };
    for server in servers {
        server.stop().await;
    }
}

/// 读取 Mock 监听范围。
#[tauri::command(rename_all = "camelCase")]
pub async fn get_mock_bind(state: State<'_, AppState>) -> CommandResult<String> {
    Ok(read_bind(&state.db).await.as_str().to_string())
}

/// 设置 Mock 监听范围。值变化时停掉全部已启动的 Mock（旧进程仍绑在旧地址上）。
#[tauri::command(rename_all = "camelCase")]
pub async fn set_mock_bind(state: State<'_, AppState>, mode: String) -> CommandResult<String> {
    let next = match mode.trim() {
        "lan" => MockBind::Lan,
        "loopback" => MockBind::Loopback,
        _ => {
            return Err(CommandError::validation(
                "Mock 监听范围只能是 loopback 或 lan",
            ))
        }
    };
    let prev = read_bind(&state.db).await;
    if prev != next {
        stop_all(&state).await;
        repo::set_setting(&state.db, MOCK_BIND_KEY, next.as_str()).await?;
    }
    Ok(next.as_str().to_string())
}

/// 启动当前项目的 Mock。同一项目已在运行时直接返回现有地址。
///
/// 并发安全：DB 查询 + 端口 bind 全程不持写锁；bind 成功后写锁 CAS，
/// 竞输者关闭刚启动的服务，避免句柄泄漏。
#[tauri::command(rename_all = "camelCase")]
pub async fn mock_start(state: State<'_, AppState>) -> CommandResult<String> {
    let project = state
        .active_project()
        .await?
        .ok_or_else(|| CommandError::validation("未选择项目，无法启动 Mock 服务"))?;

    if let Some(server) = state.mock.read().await.get(&project.id) {
        return Ok(server.address());
    }

    let defs = build_definitions(&state.db, project.id).await?;
    let bind = read_bind(&state.db).await;
    let reserved: Vec<(Uuid, u16, String)> = {
        let guard = state.mock.read().await;
        let mut rows = Vec::new();
        for (id, server) in guard.iter() {
            if *id == project.id {
                continue;
            }
            let name = repo::get_project(&state.db, *id)
                .await
                .map(|p| p.name)
                .unwrap_or_else(|_| id.to_string());
            rows.push((*id, server.port, name));
        }
        rows
    };
    if let Some(port) = project.mock_port {
        if let Some((_, _, name)) = reserved.iter().find(|(_, p, _)| *p == port) {
            return Err(CommandError::validation(format!(
                "端口 {port} 已被项目「{name}」的 Mock 占用"
            )));
        }
    }

    let store = miyo_mock::server::MockStore::new();
    store.set_definitions(defs);
    let server = miyo_mock::server::start_with(
        store,
        &MockStartOptions {
            bind,
            port: project.mock_port,
            reserved: reserved.iter().map(|(_, port, _)| *port).collect(),
        },
    )
    .await?;
    let address = server.address();
    let port = server.port;
    if project.mock_port != Some(port) {
        repo::set_project_mock_port(&state.db, project.id, Some(port)).await?;
        let mut active = state.active.write().await;
        if active.project_id == Some(project.id) {
            if let Some(cached) = active.project.as_mut() {
                cached.mock_port = Some(port);
            }
        }
    }
    let mut guard = state.mock.write().await;
    if let Some(existing) = guard.get(&project.id) {
        let address = existing.address();
        drop(guard);
        server.stop().await;
        return Ok(address);
    }
    if let Some((_, _, name)) = reserved.iter().find(|(_, p, _)| *p == port) {
        drop(guard);
        server.stop().await;
        return Err(CommandError::validation(format!(
            "端口 {port} 已被项目「{name}」的 Mock 占用"
        )));
    }
    guard.insert(project.id, server);
    Ok(address)
}

/// 从数据库构建 Mock 定义（规则 > 接口示例 > 默认；与 Dioxus 版一致）。
async fn build_definitions(
    db: &sqlx::SqlitePool,
    project_id: Uuid,
) -> CommandResult<Vec<miyo_mock::server::MockDefinition>> {
    let rules = repo::list_mock_rules(db, project_id).await?;
    let endpoints = repo::list_endpoints(db, project_id).await?;
    let active_ids: Vec<Uuid> = endpoints
        .iter()
        .filter(|e| e.status != EndpointStatus::Deprecated)
        .map(|e| e.id)
        .collect();
    let examples_by_ep: HashMap<Uuid, Vec<miyo_core::model::ResponseExample>> =
        repo::list_response_examples_by_endpoints(db, &active_ids)
            .await
            .unwrap_or_default();

    let mut defs: Vec<miyo_mock::server::MockDefinition> = Vec::new();
    for rule in rules.iter().filter(|r| r.enabled) {
        defs.push(miyo_mock::server::MockDefinition::from_rule(rule));
    }
    for ep in endpoints
        .iter()
        .filter(|e| e.status != EndpointStatus::Deprecated)
    {
        let example = examples_by_ep.get(&ep.id).and_then(|l| l.first());
        defs.push(miyo_mock::server::MockDefinition::from_endpoint(
            ep.method.as_str(),
            &ep.path,
            example,
        ));
    }
    Ok(defs)
}

/// 热重载 Mock 定义：运行中直接替换路由与模板，无需重启服务。
///
/// 原来修改接口/规则后必须"关闭再启动"Mock 才生效；现在运行中调用即
/// 原子替换（读锁内整体 swap，在途请求不受影响），返回定义条数。
#[tauri::command(rename_all = "camelCase")]
pub async fn mock_reload(state: State<'_, AppState>) -> CommandResult<u64> {
    let project = state
        .active_project()
        .await?
        .ok_or_else(|| CommandError::validation("未选择项目，无法重载 Mock 定义"))?;
    let defs = build_definitions(&state.db, project.id).await?;
    let count = defs.len() as u64;
    let project_id = project.id;
    let guard = state.mock.read().await;
    let Some(server) = guard.get(&project_id) else {
        return Err(CommandError::with_code(
            CommandErrorCode::MockNotRunning,
            "当前项目的 Mock 未运行，请先启动",
        ));
    };
    server.store().set_definitions(defs);
    Ok(count)
}

/// 停止当前项目的 Mock（其他项目不受影响，幂等）。
#[tauri::command(rename_all = "camelCase")]
pub async fn mock_stop(state: State<'_, AppState>) -> CommandResult<()> {
    let Some(project) = state.active_project().await? else {
        return Ok(());
    };
    if let Some(server) = state.mock.write().await.remove(&project.id) {
        server.stop().await;
    }
    Ok(())
}

/// 停止全部项目的 Mock。
#[tauri::command(rename_all = "camelCase")]
pub async fn mock_stop_all(state: State<'_, AppState>) -> CommandResult<()> {
    stop_all(&state).await;
    Ok(())
}

/// 当前项目的 Mock 状态。未运行时 `address` 为空，`port` 仍返回已保存的端口。
#[tauri::command(rename_all = "camelCase")]
pub async fn mock_status(state: State<'_, AppState>) -> CommandResult<MockStatus> {
    let bind = read_bind(&state.db).await;
    let project = state.active_project().await.ok().flatten();
    let guard = state.mock.read().await;
    let server = project.as_ref().and_then(|p| guard.get(&p.id));
    Ok(MockStatus {
        address: server.map(|s| s.address()),
        port: server
            .map(|s| s.port)
            .or_else(|| project.as_ref().and_then(|p| p.mock_port)),
        bind: bind.as_str().to_string(),
        running_count: guard.len() as u32,
        lan_fallback: server.map(|s| s.lan_fallback).unwrap_or(false),
    })
}

/// 最近 Mock 请求日志（新→旧，环形缓冲最近 100 条；当前项目未运行返回空）。
/// 未匹配请求 `matched = false`——Mock 调试「为什么没命中」的诊断入口。
#[tauri::command(rename_all = "camelCase")]
pub async fn mock_request_logs(state: State<'_, AppState>) -> CommandResult<Vec<MockRequestLog>> {
    let Some(project) = state.active_project().await? else {
        return Ok(Vec::new());
    };
    let guard = state.mock.read().await;
    Ok(guard
        .get(&project.id)
        .map(|server| server.store().recent_logs())
        .unwrap_or_default())
}

/// 清空当前项目的 Mock 请求日志（未运行为空操作）。
#[tauri::command(rename_all = "camelCase")]
pub async fn mock_clear_logs(state: State<'_, AppState>) -> CommandResult<()> {
    let Some(project) = state.active_project().await? else {
        return Ok(());
    };
    if let Some(server) = state.mock.read().await.get(&project.id) {
        server.store().clear_logs();
    }
    Ok(())
}
