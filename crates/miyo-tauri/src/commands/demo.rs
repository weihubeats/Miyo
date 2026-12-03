//! 电商 Demo API 服务管理（开发环境专用）。
//!
//! dev 构建随应用自动启动（127.0.0.1:4050，端口占用则自动向后探测），
//! 供电商业务 Demo 场景真实执行；正式构建不编译、不启动、无任何调用。
//! 命令仅提供状态查询与手动启停（数据重置走 `POST /api/demo/reset`）。

use serde::Serialize;
use tauri::State;

use crate::error::CommandResult;
use crate::state::AppState;

/// Demo 服务运行状态。
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct DemoApiStatus {
    /// 是否在运行。
    pub running: bool,
    /// 实际监听端口（未运行为 null）。
    pub port: Option<u16>,
    /// 服务地址（未运行为 null）。
    pub base_url: Option<String>,
}

async fn status_of(state: &AppState) -> DemoApiStatus {
    let guard = state.demo.read().await;
    match guard.as_ref() {
        Some(handle) => DemoApiStatus {
            running: true,
            port: Some(handle.port),
            base_url: Some(handle.base_url.clone()),
        },
        None => DemoApiStatus {
            running: false,
            port: None,
            base_url: None,
        },
    }
}

/// 启动电商 Demo API（端口从 4050 起探测；已在运行则幂等返回现状）。
#[tauri::command(rename_all = "camelCase")]
pub async fn demo_start(state: State<'_, AppState>) -> CommandResult<DemoApiStatus> {
    {
        let guard = state.demo.read().await;
        if guard.is_some() {
            drop(guard);
            return Ok(status_of(&state).await);
        }
    }
    let mut handle = None;
    let mut last_err = String::new();
    for port in 4050..4070 {
        match miyo_demo::serve(port).await {
            Ok(h) => {
                handle = Some(h);
                break;
            }
            Err(e) => last_err = e,
        }
    }
    let Some(handle) = handle else {
        return Err(crate::error::CommandError::validation(format!(
            "电商 Demo API 启动失败（4050~4069 均不可用）：{last_err}"
        )));
    };
    tracing::info!("[demo] 电商 Demo API 已启动：{}", handle.base_url);
    *state.demo.write().await = Some(handle);
    Ok(status_of(&state).await)
}

/// 停止电商 Demo API（未运行时幂等）。
#[tauri::command(rename_all = "camelCase")]
pub async fn demo_stop(state: State<'_, AppState>) -> CommandResult<DemoApiStatus> {
    if let Some(handle) = state.demo.write().await.take() {
        handle.stop();
    }
    Ok(status_of(&state).await)
}

/// 查询电商 Demo API 状态。
#[tauri::command(rename_all = "camelCase")]
pub async fn demo_status(state: State<'_, AppState>) -> CommandResult<DemoApiStatus> {
    Ok(status_of(&state).await)
}
