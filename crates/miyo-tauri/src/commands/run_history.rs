//! 统一执行历史：项目级筛选 / 分页 / 聚合统计。
//!
//! 只读摘要列（不读 results_json / variables_json），详情仍走
//! `get_scenario_run`；响应正文沿用现有人工截断策略，不新增副本。

use std::collections::HashSet;

use serde::Deserialize;
use tauri::State;
use uuid::Uuid;

use miyo_core::model::{RunHistoryPage, ScenarioFolder};
use miyo_storage::repository as repo;

use crate::error::CommandResult;
use crate::state::AppState;

/// 执行历史筛选入参（嵌套结构走 serde 默认 snake_case）。
#[derive(Debug, Deserialize)]
pub struct RunHistoryArgs {
    pub project_id: Uuid,
    #[serde(default)]
    pub scenario_id: Option<Uuid>,
    /// 目录筛选（含子目录）。
    #[serde(default)]
    pub folder_id: Option<Uuid>,
    /// 仅未分类场景（folder_id 为空）。
    #[serde(default)]
    pub uncategorized: bool,
    #[serde(default)]
    pub suite_id: Option<Uuid>,
    #[serde(default)]
    pub batch_id: Option<Uuid>,
    #[serde(default)]
    pub environment_id: Option<Uuid>,
    /// ok / fail / cancelled。
    #[serde(default)]
    pub status: Option<String>,
    /// 失败分类（与 miyo_test::failure 常量一致；空 = 不限）。
    #[serde(default)]
    pub failure_kind: Option<String>,
    /// 修复状态：recovered / unrecovered（空 = 不限）。
    #[serde(default)]
    pub recovery: Option<String>,
    /// RFC3339 起始 / 结束（含边界）。
    #[serde(default)]
    pub from: Option<chrono::DateTime<chrono::Utc>>,
    #[serde(default)]
    pub to: Option<chrono::DateTime<chrono::Utc>>,
    #[serde(default)]
    pub page: Option<i64>,
    #[serde(default)]
    pub page_size: Option<i64>,
}

/// 目录子树（含自身）；与场景目录批量执行同口径。
fn folder_scope(folders: &[ScenarioFolder], root: Uuid) -> HashSet<Uuid> {
    let mut scope = HashSet::new();
    scope.insert(root);
    loop {
        let mut grew = false;
        for folder in folders {
            if let Some(parent) = folder.parent_id {
                if scope.contains(&parent) && scope.insert(folder.id) {
                    grew = true;
                }
            }
        }
        if !grew {
            break;
        }
    }
    scope
}

/// 目录筛选 → 子树展开（含归属校验）；与历史页 / 趋势统计共用。
async fn folder_scope_for_args(
    state: &AppState,
    args: &RunHistoryArgs,
) -> CommandResult<Option<Vec<Uuid>>> {
    match args.folder_id {
        Some(id) => {
            let folder = repo::get_scenario_folder(&state.db, id).await?;
            if folder.project_id != args.project_id {
                return Err(crate::error::CommandError::validation("目录不属于当前项目"));
            }
            let folders = repo::list_scenario_folders(&state.db, args.project_id).await?;
            Ok(Some(folder_scope(&folders, id).into_iter().collect()))
        }
        None => Ok(None),
    }
}

/// 入参 → 筛选结构（趋势统计共用；page / page_size 只对历史列表有意义）。
fn filter_from_args(args: RunHistoryArgs, folder_ids: Option<Vec<Uuid>>) -> repo::RunHistoryFilter {
    repo::RunHistoryFilter {
        project_id: args.project_id,
        scenario_id: args.scenario_id,
        folder_ids,
        uncategorized: args.uncategorized,
        suite_id: args.suite_id,
        batch_id: args.batch_id,
        environment_id: args.environment_id,
        status: args.status,
        failure_kind: args.failure_kind,
        recovery: args.recovery,
        from: args.from,
        to: args.to,
        page: args.page.unwrap_or(1),
        page_size: args.page_size.unwrap_or(20),
    }
}

/// 项目执行历史（分页 + 当前筛选聚合）。
#[tauri::command(rename_all = "camelCase")]
pub async fn list_run_history(
    state: State<'_, AppState>,
    args: RunHistoryArgs,
) -> CommandResult<RunHistoryPage> {
    repo::get_project(&state.db, args.project_id).await?;
    let folder_ids = folder_scope_for_args(&state, &args).await?;
    let filter = filter_from_args(args, folder_ids);
    Ok(repo::list_run_history(&state.db, &filter).await?)
}

/// 执行历史趋势分桶（成功率时间序列；与历史页同筛选口径）。
#[derive(Debug, serde::Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct RunTrendBucketDto {
    /// 分桶键：day = 'YYYY-MM-DD'（UTC）；hour = 'MM-DD HH:00'。
    pub bucket: String,
    pub total: i64,
    pub ok_count: i64,
    pub fail_count: i64,
    pub cancelled_count: i64,
}

/// 执行历史成功率趋势（`bucket`：day / hour，默认 day；空桶不返回）。
#[tauri::command(rename_all = "camelCase")]
pub async fn run_history_trend(
    state: State<'_, AppState>,
    args: RunHistoryArgs,
    bucket: Option<String>,
) -> CommandResult<Vec<RunTrendBucketDto>> {
    repo::get_project(&state.db, args.project_id).await?;
    let folder_ids = folder_scope_for_args(&state, &args).await?;
    let filter = filter_from_args(args, folder_ids);
    let bucket = match bucket.as_deref() {
        Some("hour") => "hour",
        _ => "day",
    };
    let rows = repo::run_history_trend(&state.db, &filter, bucket).await?;
    Ok(rows
        .into_iter()
        .map(|r| RunTrendBucketDto {
            bucket: r.bucket,
            total: r.total,
            ok_count: r.ok_count,
            fail_count: r.fail_count,
            cancelled_count: r.cancelled_count,
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folder_scope_includes_descendants() {
        let root = Uuid::new_v4();
        let child = Uuid::new_v4();
        let grandchild = Uuid::new_v4();
        let other = Uuid::new_v4();
        let folder = |id: Uuid, parent: Option<Uuid>| ScenarioFolder {
            id,
            project_id: Uuid::new_v4(),
            parent_id: parent,
            name: "f".into(),
            sort_order: 0,
            created_at: chrono::Utc::now(),
            updated_at: chrono::Utc::now(),
        };
        let folders = vec![
            folder(root, None),
            folder(child, Some(root)),
            folder(grandchild, Some(child)),
            folder(other, None),
        ];
        let scope = folder_scope(&folders, root);
        assert_eq!(scope.len(), 3);
        assert!(scope.contains(&grandchild));
        assert!(!scope.contains(&other));
    }
}
