//! Scenario Run（场景运行历史）：run_scenario 完成落一行，回看与重开恢复。

use crate::db::db_err;
use sqlx::SqlitePool;
use uuid::Uuid;

use miyo_core::model::ScenarioRun;
use miyo_core::Result;

use super::rows::{parse_time, parse_uuid, ScenarioRunRow};

/// 每场景保留的运行历史条数（插入后修剪更旧的）。
pub const SCENARIO_RUN_KEEP: i64 = 20;

/// 保存一次场景运行历史（同 id 重复落库覆盖——取消重跑同 run_id 不膨胀）。
pub async fn save_scenario_run(db: &SqlitePool, run: &ScenarioRun) -> Result<()> {
    let row = ScenarioRunRow::from_model(run);
    sqlx::query(
        "INSERT OR REPLACE INTO scenario_runs
         (id, scenario_id, environment_id, started_at, finished_at, duration_ms,
          total_steps, ok_count, fail_count, skipped_count,
          cancelled, stopped_on_failure, results_json, variables_json,
          scenario_name, folder_id, trigger, batch_id, failure_kind,
          failed_step_index, failed_step_name, meta_json)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(&row.id)
    .bind(&row.scenario_id)
    .bind(&row.environment_id)
    .bind(&row.started_at)
    .bind(&row.finished_at)
    .bind(row.duration_ms)
    .bind(row.total_steps)
    .bind(row.ok_count)
    .bind(row.fail_count)
    .bind(row.skipped_count)
    .bind(row.cancelled)
    .bind(row.stopped_on_failure)
    .bind(&row.results_json)
    .bind(&row.variables_json)
    .bind(&row.scenario_name)
    .bind(&row.folder_id)
    .bind(&row.trigger)
    .bind(&row.batch_id)
    .bind(&row.failure_kind)
    .bind(row.failed_step_index)
    .bind(&row.failed_step_name)
    .bind(&row.meta_json)
    .execute(db)
    .await
    .map_err(db_err)?;
    Ok(())
}

/// 列出某场景最近的运行历史（新→旧）。
pub async fn list_scenario_runs(
    db: &SqlitePool,
    scenario_id: Uuid,
    limit: i64,
) -> Result<Vec<ScenarioRun>> {
    let rows: Vec<ScenarioRunRow> = sqlx::query_as(
        "SELECT id, scenario_id, environment_id, started_at, finished_at, duration_ms,
                total_steps, ok_count, fail_count, skipped_count,
                cancelled, stopped_on_failure, results_json, variables_json,
                scenario_name, folder_id, trigger, batch_id, failure_kind,
                failed_step_index, failed_step_name, meta_json
         FROM scenario_runs WHERE scenario_id = ? ORDER BY finished_at DESC LIMIT ?",
    )
    .bind(scenario_id.to_string())
    .bind(limit)
    .fetch_all(db)
    .await
    .map_err(db_err)?;
    rows.into_iter().map(|r| r.into_model()).collect()
}

/// 每场景最近一次运行的摘要（不含 results_json / variables_json / meta_json
/// 三个大 JSON 列——场景库列表页只需要计数，全量读出再丢弃是纯浪费）。
#[derive(Debug, sqlx::FromRow)]
pub struct ScenarioRunSummaryRow {
    pub id: String,
    pub scenario_id: String,
    /// 本次运行使用的环境（列表 / 历史行的环境徽章；NULL = 未选环境）。
    pub environment_id: Option<String>,
    pub finished_at: chrono::DateTime<chrono::Utc>,
    pub duration_ms: Option<f64>,
    pub total_steps: i64,
    pub ok_count: i64,
    pub fail_count: i64,
    pub skipped_count: i64,
    pub cancelled: bool,
    pub stopped_on_failure: bool,
}

/// 批量取项目内每个场景最近一次运行的摘要（一次 SQL 替代逐场景 N+1 查询，
/// 且不读大 JSON 列）。窗口函数按 finished_at 新→旧取 rn=1。
pub async fn latest_run_summaries_for_project(
    db: &SqlitePool,
    project_id: Uuid,
) -> Result<Vec<ScenarioRunSummaryRow>> {
    let rows: Vec<ScenarioRunSummaryRow> = sqlx::query_as(
        "SELECT id, scenario_id, environment_id, finished_at, duration_ms, total_steps,
                ok_count, fail_count, skipped_count, cancelled, stopped_on_failure
         FROM (
             SELECT id, scenario_id, environment_id, finished_at, duration_ms, total_steps,
                    ok_count, fail_count, skipped_count, cancelled, stopped_on_failure,
                    ROW_NUMBER() OVER (
                        PARTITION BY scenario_id ORDER BY finished_at DESC
                    ) AS rn
             FROM scenario_runs
             WHERE scenario_id IN (SELECT id FROM scenarios WHERE project_id = ?)
         )
         WHERE rn = 1",
    )
    .bind(project_id.to_string())
    .fetch_all(db)
    .await
    .map_err(db_err)?;
    Ok(rows)
}

/// 列出某场景最近的运行摘要（新→旧；不读 results_json / variables_json /
/// meta_json 三个大列——历史列表只展示计数，全量读出解析再丢弃是纯 IO 浪费，
/// 每条 results_json 最大 64KB × 步数）。详情走 [`get_scenario_run`]。
pub async fn list_scenario_run_summaries(
    db: &SqlitePool,
    scenario_id: Uuid,
    limit: i64,
) -> Result<Vec<ScenarioRunSummaryRow>> {
    let rows: Vec<ScenarioRunSummaryRow> = sqlx::query_as(
        "SELECT id, scenario_id, environment_id, finished_at, duration_ms, total_steps,
                ok_count, fail_count, skipped_count, cancelled, stopped_on_failure
         FROM scenario_runs WHERE scenario_id = ? ORDER BY finished_at DESC LIMIT ?",
    )
    .bind(scenario_id.to_string())
    .bind(limit)
    .fetch_all(db)
    .await
    .map_err(db_err)?;
    Ok(rows)
}

/// 取单条运行历史（回看详情；不存在返回 None）。
pub async fn get_scenario_run(db: &SqlitePool, id: Uuid) -> Result<Option<ScenarioRun>> {
    let row: Option<ScenarioRunRow> = sqlx::query_as(
        "SELECT id, scenario_id, environment_id, started_at, finished_at, duration_ms,
                total_steps, ok_count, fail_count, skipped_count,
                cancelled, stopped_on_failure, results_json, variables_json,
                scenario_name, folder_id, trigger, batch_id, failure_kind,
                failed_step_index, failed_step_name, meta_json
         FROM scenario_runs WHERE id = ?",
    )
    .bind(id.to_string())
    .fetch_optional(db)
    .await
    .map_err(db_err)?;
    row.map(|r| r.into_model()).transpose()
}

/// 按 id 批量取运行历史（报告导出 N+1 治理；传入顺序由调用方按需映射）。
pub async fn get_scenario_runs_by_ids(db: &SqlitePool, ids: &[Uuid]) -> Result<Vec<ScenarioRun>> {
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let placeholders = ids.iter().map(|_| "?").collect::<Vec<_>>().join(", ");
    let sql = format!(
        "SELECT id, scenario_id, environment_id, started_at, finished_at, duration_ms,
                total_steps, ok_count, fail_count, skipped_count,
                cancelled, stopped_on_failure, results_json, variables_json,
                scenario_name, folder_id, trigger, batch_id, failure_kind,
                failed_step_index, failed_step_name, meta_json
         FROM scenario_runs WHERE id IN ({placeholders})"
    );
    let mut query = sqlx::query_as::<_, ScenarioRunRow>(&sql);
    for id in ids {
        query = query.bind(id.to_string());
    }
    let rows: Vec<ScenarioRunRow> = query.fetch_all(db).await.map_err(db_err)?;
    rows.into_iter().map(|r| r.into_model()).collect()
}

/// 删除单条运行历史（历史清理；记录存在返回 true）。
pub async fn delete_scenario_run(db: &SqlitePool, run_id: Uuid) -> Result<bool> {
    let result = sqlx::query("DELETE FROM scenario_runs WHERE id = ?")
        .bind(run_id.to_string())
        .execute(db)
        .await
        .map_err(db_err)?;
    Ok(result.rows_affected() > 0)
}

/// 清空场景的全部运行历史（保留场景本身），返回删除条数。
pub async fn delete_scenario_runs_all(db: &SqlitePool, scenario_id: Uuid) -> Result<u64> {
    let result = sqlx::query("DELETE FROM scenario_runs WHERE scenario_id = ?")
        .bind(scenario_id.to_string())
        .execute(db)
        .await
        .map_err(db_err)?;
    Ok(result.rows_affected())
}

/// 统计场景的运行历史条数（删除场景时回执用；COUNT(*) 免拉全量 JSON）。
pub async fn count_scenario_runs(db: &SqlitePool, scenario_id: Uuid) -> Result<i64> {
    let (n,): (i64,) = sqlx::query_as("SELECT COUNT(*) FROM scenario_runs WHERE scenario_id = ?")
        .bind(scenario_id.to_string())
        .fetch_one(db)
        .await
        .map_err(db_err)?;
    Ok(n)
}

/// 修剪历史：仅保留最近 `keep` 条。
pub async fn prune_scenario_runs(db: &SqlitePool, scenario_id: Uuid, keep: i64) -> Result<()> {
    sqlx::query(
        "DELETE FROM scenario_runs WHERE scenario_id = ? AND id NOT IN (
             SELECT id FROM scenario_runs WHERE scenario_id = ?
             ORDER BY finished_at DESC LIMIT ?
         )",
    )
    .bind(scenario_id.to_string())
    .bind(scenario_id.to_string())
    .bind(keep)
    .execute(db)
    .await
    .map_err(db_err)?;
    Ok(())
}

/// 项目级最近运行记录（执行历史面板顶部「项目全部运行」流；不读大 JSON 列）。
pub async fn list_recent_run_summaries_for_project(
    db: &SqlitePool,
    project_id: Uuid,
    limit: i64,
) -> Result<Vec<ScenarioRunSummaryRow>> {
    let rows: Vec<ScenarioRunSummaryRow> = sqlx::query_as(
        "SELECT id, scenario_id, environment_id, finished_at, duration_ms, total_steps,
                ok_count, fail_count, skipped_count, cancelled, stopped_on_failure
         FROM scenario_runs
         WHERE scenario_id IN (SELECT id FROM scenarios WHERE project_id = ?)
         ORDER BY finished_at DESC LIMIT ?",
    )
    .bind(project_id.to_string())
    .bind(limit)
    .fetch_all(db)
    .await
    .map_err(db_err)?;
    Ok(rows)
}

/// 项目级运行聚合（历史面板统计条：成功 / 失败 / 取消 / 总运行数）。
/// 只扫摘要列，不碰大 JSON。
#[derive(Debug, sqlx::FromRow)]
pub struct ScenarioRunProjectStats {
    pub total_runs: i64,
    pub ok_runs: i64,
    pub fail_runs: i64,
    pub cancelled_runs: i64,
}

pub async fn project_run_stats(
    db: &SqlitePool,
    project_id: Uuid,
) -> Result<ScenarioRunProjectStats> {
    let stats: ScenarioRunProjectStats = sqlx::query_as(
        "SELECT COUNT(*) AS total_runs,
                COALESCE(SUM(CASE WHEN fail_count = 0 AND cancelled = 0 THEN 1 ELSE 0 END), 0) AS ok_runs,
                COALESCE(SUM(CASE WHEN fail_count > 0 THEN 1 ELSE 0 END), 0) AS fail_runs,
                COALESCE(SUM(CASE WHEN cancelled = 1 THEN 1 ELSE 0 END), 0) AS cancelled_runs
         FROM scenario_runs
         WHERE scenario_id IN (SELECT id FROM scenarios WHERE project_id = ?)",
    )
    .bind(project_id.to_string())
    .fetch_one(db)
    .await.map_err(db_err)? ;
    Ok(stats)
}

// ---------------------------------------------------------------------------
// 统一执行历史（项目级筛选 / 分页 / 聚合 / 修复状态）
// ---------------------------------------------------------------------------

/// 执行历史筛选条件（空 = 不限）。
#[derive(Debug, Clone)]
pub struct RunHistoryFilter {
    pub project_id: Uuid,
    pub scenario_id: Option<Uuid>,
    /// 目录子树（命令层展开；`Some([])` = 该目录下无场景，返回空页）。
    pub folder_ids: Option<Vec<Uuid>>,
    /// 仅未分类场景（folder_id IS NULL）。
    pub uncategorized: bool,
    pub suite_id: Option<Uuid>,
    pub batch_id: Option<Uuid>,
    pub environment_id: Option<Uuid>,
    /// ok / fail / cancelled。
    pub status: Option<String>,
    /// 失败分类（http_request / http_status / assertion / extract / script /
    /// environment / timeout / other）。
    pub failure_kind: Option<String>,
    /// 修复状态：recovered（失败后已有成功运行）/ unrecovered（仍失败）。
    pub recovery: Option<String>,
    pub from: Option<chrono::DateTime<chrono::Utc>>,
    pub to: Option<chrono::DateTime<chrono::Utc>>,
    pub page: i64,
    pub page_size: i64,
}

#[derive(sqlx::FromRow)]
struct RunHistoryRaw {
    id: String,
    scenario_id: String,
    scenario_name: String,
    folder_id: Option<String>,
    environment_id: Option<String>,
    trigger: String,
    batch_id: Option<String>,
    status: String,
    started_at: Option<String>,
    finished_at: String,
    duration_ms: Option<f64>,
    total_steps: i64,
    ok_count: i64,
    fail_count: i64,
    skipped_count: i64,
    failure_kind: Option<String>,
    failed_step_index: Option<i64>,
    failed_step_name: Option<String>,
}

/// 执行历史筛选 → WHERE 片段 + 绑定值（历史页 / 趋势统计共用；不含分页）。
/// `r` = scenario_runs，`s` = scenarios（JOIN 取项目归属）。
fn history_where(filter: &RunHistoryFilter) -> (Vec<String>, Vec<String>) {
    let mut where_parts: Vec<String> = vec!["s.project_id = ?".to_string()];
    let mut binds: Vec<String> = vec![filter.project_id.to_string()];

    if let Some(scenario_id) = filter.scenario_id {
        where_parts.push("r.scenario_id = ?".to_string());
        binds.push(scenario_id.to_string());
    }
    if filter.uncategorized {
        where_parts.push("r.folder_id IS NULL".to_string());
    }
    if let Some(folder_ids) = &filter.folder_ids {
        if folder_ids.is_empty() {
            where_parts.push("1 = 0".to_string());
        } else {
            let placeholders = folder_ids
                .iter()
                .map(|_| "?")
                .collect::<Vec<_>>()
                .join(", ");
            where_parts.push(format!("r.folder_id IN ({placeholders})"));
            binds.extend(folder_ids.iter().map(|id| id.to_string()));
        }
    }
    if let Some(suite_id) = filter.suite_id {
        // 套件维度 = 该套件发起的批次，或当前仍属于该套件的场景。
        where_parts.push(
            "(r.batch_id IN (SELECT id FROM test_run_batches WHERE suite_id = ?)
              OR r.scenario_id IN (SELECT scenario_id FROM test_suite_items WHERE suite_id = ?))"
                .to_string(),
        );
        binds.push(suite_id.to_string());
        binds.push(suite_id.to_string());
    }
    if let Some(batch_id) = filter.batch_id {
        where_parts.push("r.batch_id = ?".to_string());
        binds.push(batch_id.to_string());
    }
    if let Some(environment_id) = filter.environment_id {
        where_parts.push("r.environment_id = ?".to_string());
        binds.push(environment_id.to_string());
    }
    match filter.status.as_deref() {
        Some("ok") => where_parts.push("r.fail_count = 0 AND r.cancelled = 0".to_string()),
        Some("fail") => where_parts.push("r.fail_count > 0 AND r.cancelled = 0".to_string()),
        Some("cancelled") => where_parts.push("r.cancelled = 1".to_string()),
        _ => {}
    }
    if let Some(kind) = filter.failure_kind.as_deref().filter(|s| !s.is_empty()) {
        where_parts.push("r.failure_kind = ?".to_string());
        binds.push(kind.to_string());
    }
    match filter.recovery.as_deref() {
        // 失败且此后同场景已有成功运行（已修复）/ 尚无成功运行（仍失败）。
        Some("recovered") | Some("unrecovered") => {
            const EXISTS: &str = "EXISTS (SELECT 1 FROM scenario_runs r2
                 WHERE r2.scenario_id = r.scenario_id
                   AND r2.fail_count = 0 AND r2.cancelled = 0
                   AND r2.finished_at > r.finished_at)";
            let negated = filter.recovery.as_deref() == Some("unrecovered");
            where_parts.push(format!(
                "r.fail_count > 0 AND r.cancelled = 0 AND {}{EXISTS}",
                if negated { "NOT " } else { "" }
            ));
        }
        _ => {}
    }
    if let Some(from) = filter.from {
        where_parts.push("r.finished_at >= ?".to_string());
        binds.push(from.to_rfc3339());
    }
    if let Some(to) = filter.to {
        where_parts.push("r.finished_at <= ?".to_string());
        binds.push(to.to_rfc3339());
    }
    (where_parts, binds)
}

/// 项目级执行历史（分页 + 当前筛选聚合）。
pub async fn list_run_history(
    db: &SqlitePool,
    filter: &RunHistoryFilter,
) -> Result<miyo_core::model::RunHistoryPage> {
    use miyo_core::model::{RunHistoryPage, RunHistoryRow};

    let (where_parts, binds) = history_where(filter);
    let where_sql = where_parts.join(" AND ");
    let from_join = "FROM scenario_runs r JOIN scenarios s ON s.id = r.scenario_id";

    let count_sql = format!(
        "SELECT COUNT(*) AS total,
                COALESCE(SUM(CASE WHEN r.fail_count = 0 AND r.cancelled = 0 THEN 1 ELSE 0 END), 0) AS ok_count,
                COALESCE(SUM(CASE WHEN r.fail_count > 0 AND r.cancelled = 0 THEN 1 ELSE 0 END), 0) AS fail_count,
                COALESCE(SUM(CASE WHEN r.cancelled = 1 THEN 1 ELSE 0 END), 0) AS cancelled_count
         {from_join} WHERE {where_sql}"
    );
    let mut q = sqlx::query_as::<_, (i64, i64, i64, i64)>(&count_sql);
    for b in &binds {
        q = q.bind(b);
    }
    let (total, ok_count, fail_count, cancelled_count) = q.fetch_one(db).await.map_err(db_err)?;

    let page = filter.page.max(1);
    let page_size = filter.page_size.clamp(1, 200);
    let offset = (page - 1) * page_size;
    let rows_sql = format!(
        "SELECT r.id, r.scenario_id, r.scenario_name, r.folder_id, r.environment_id,
                r.trigger, r.batch_id,
                CASE WHEN r.cancelled = 1 THEN 'cancelled'
                     WHEN r.fail_count > 0 THEN 'fail'
                     ELSE 'ok' END AS status,
                r.started_at, r.finished_at, r.duration_ms, r.total_steps, r.ok_count, r.fail_count,
                r.skipped_count, r.failure_kind, r.failed_step_index, r.failed_step_name
         {from_join} WHERE {where_sql}
         ORDER BY r.finished_at DESC, r.id DESC LIMIT ? OFFSET ?"
    );
    let mut q = sqlx::query_as::<_, RunHistoryRaw>(&rows_sql);
    for b in &binds {
        q = q.bind(b);
    }
    let raw = q
        .bind(page_size)
        .bind(offset)
        .fetch_all(db)
        .await
        .map_err(db_err)?;

    // 「失败是否已修复」：同场景之后是否已有成功运行（仅对失败行查询，一页内批量）。
    let failed_scenarios: Vec<String> = raw
        .iter()
        .filter(|r| r.status == "fail")
        .map(|r| r.scenario_id.clone())
        .collect();
    let mut recovered_after: std::collections::HashMap<String, Vec<String>> =
        std::collections::HashMap::new();
    if !failed_scenarios.is_empty() {
        let placeholders = failed_scenarios
            .iter()
            .map(|_| "?")
            .collect::<Vec<_>>()
            .join(", ");
        let sql = format!(
            "SELECT scenario_id, finished_at FROM scenario_runs
             WHERE scenario_id IN ({placeholders})
               AND fail_count = 0 AND cancelled = 0"
        );
        let mut q = sqlx::query_as::<_, (String, String)>(&sql);
        for sid in &failed_scenarios {
            q = q.bind(sid);
        }
        for (sid, finished) in q.fetch_all(db).await.map_err(db_err)? {
            recovered_after.entry(sid).or_default().push(finished);
        }
    }

    let rows = raw
        .into_iter()
        .map(|r| {
            let recovered = r.status == "fail"
                && recovered_after
                    .get(&r.scenario_id)
                    .map(|times| times.iter().any(|t| t.as_str() > r.finished_at.as_str()))
                    .unwrap_or(false);
            Ok(RunHistoryRow {
                id: parse_uuid(&r.id)?,
                scenario_id: parse_uuid(&r.scenario_id)?,
                scenario_name: r.scenario_name,
                folder_id: r.folder_id.as_deref().map(parse_uuid).transpose()?,
                environment_id: r.environment_id.as_deref().map(parse_uuid).transpose()?,
                trigger: r.trigger,
                batch_id: r.batch_id.as_deref().map(parse_uuid).transpose()?,
                status: r.status,
                started_at: r.started_at.as_deref().map(parse_time).transpose()?,
                finished_at: parse_time(&r.finished_at)?,
                duration_ms: r.duration_ms,
                total_steps: r.total_steps,
                ok_count: r.ok_count,
                fail_count: r.fail_count,
                skipped_count: r.skipped_count,
                failure_kind: r.failure_kind,
                failed_step_index: r.failed_step_index,
                failed_step_name: r.failed_step_name,
                recovered,
            })
        })
        .collect::<Result<Vec<_>>>()?;

    Ok(RunHistoryPage {
        rows,
        total,
        ok_count,
        fail_count,
        cancelled_count,
        page,
        page_size,
    })
}

/// 执行历史趋势分桶（成功率时间序列；无新表，与历史页同筛选口径）。
#[derive(Debug, Clone, PartialEq, sqlx::FromRow)]
pub struct RunTrendBucketRow {
    pub bucket: String,
    pub total: i64,
    pub ok_count: i64,
    pub fail_count: i64,
    pub cancelled_count: i64,
}

/// 按时间分桶聚合执行历史（成功率趋势）。
///
/// `bucket`：`day` = 'YYYY-MM-DD'（UTC 日）；`hour` = 'MM-DD HH:00'（近 24h）。
/// 空桶不返回；分桶键升序。
pub async fn run_history_trend(
    db: &SqlitePool,
    filter: &RunHistoryFilter,
    bucket: &str,
) -> Result<Vec<RunTrendBucketRow>> {
    let bucket_expr = match bucket {
        "hour" => "strftime('%m-%d %H:00', r.finished_at)",
        _ => "strftime('%Y-%m-%d', r.finished_at)",
    };
    let (where_parts, binds) = history_where(filter);
    let where_sql = where_parts.join(" AND ");
    let sql = format!(
        "SELECT {bucket_expr} AS bucket,
                COUNT(*) AS total,
                COALESCE(SUM(CASE WHEN r.fail_count = 0 AND r.cancelled = 0 THEN 1 ELSE 0 END), 0) AS ok_count,
                COALESCE(SUM(CASE WHEN r.fail_count > 0 AND r.cancelled = 0 THEN 1 ELSE 0 END), 0) AS fail_count,
                COALESCE(SUM(CASE WHEN r.cancelled = 1 THEN 1 ELSE 0 END), 0) AS cancelled_count
         FROM scenario_runs r JOIN scenarios s ON s.id = r.scenario_id
         WHERE {where_sql}
         GROUP BY bucket ORDER BY bucket ASC"
    );
    let mut q = sqlx::query_as::<_, RunTrendBucketRow>(&sql);
    for b in &binds {
        q = q.bind(b);
    }
    q.fetch_all(db).await.map_err(db_err)
}
