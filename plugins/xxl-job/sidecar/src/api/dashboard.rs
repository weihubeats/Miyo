//! 调度总览聚合：只使用 Admin API 分页计数与有界明细查询，不一次性拉取全量历史日志。

use chrono::{DateTime, Local, NaiveDate, Utc};
use futures::future::join_all;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;

use crate::api::job::JobListQuery;
use crate::api::log::LogListQuery;
use crate::api::XxlJobAdminClient;
use crate::error::{ErrorCode, OperationError};

const MAX_TREND_DAYS: u64 = 14;
const JOB_SCAN_PAGE_SIZE: u64 = 500;
const JOB_SCAN_MAX_PAGES: u64 = 20;
const EXECUTOR_SCAN_LIMIT: u64 = 50;
const FAILURE_SAMPLE_LIMIT: u64 = 100;
const RECENT_LOG_LIMIT: u64 = 15;

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DashboardQuery {
    #[serde(default = "default_days")]
    pub days: u64,
}

fn default_days() -> u64 {
    7
}

impl Default for DashboardQuery {
    fn default() -> Self {
        Self {
            days: default_days(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DashboardOverview {
    pub generated_at_ms: i64,
    pub profile: String,
    pub job_total: u64,
    pub job_running: Option<u64>,
    pub job_stopped: Option<u64>,
    pub executor_total: u64,
    pub executor_online: Option<u64>,
    pub executor_online_nodes: Option<u64>,
    pub logs_supported: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub logs_unsupported_reason: Option<String>,
    pub today_trigger: Option<u64>,
    pub today_success: Option<u64>,
    pub today_failure: Option<u64>,
    pub trends: Vec<DashboardTrendPoint>,
    pub executors: Vec<DashboardExecutorStatus>,
    pub failure_ranking: Vec<DashboardFailureRank>,
    pub failure_sample_limit: u64,
    pub recent_records: Vec<DashboardLogRecord>,
    pub recent_failures: Vec<DashboardLogRecord>,
    pub recent_executions: Vec<DashboardLogRecord>,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DashboardTrendPoint {
    pub date: String,
    pub total: Option<u64>,
    pub success: Option<u64>,
    pub failure: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DashboardExecutorStatus {
    pub id: i64,
    pub appname: String,
    pub title: String,
    pub online: bool,
    pub online_nodes: usize,
    pub address_list: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DashboardFailureRank {
    pub job_id: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub job_name: Option<String>,
    pub failure_count: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DashboardLogRecord {
    pub id: i64,
    pub job_group: i64,
    pub job_id: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub job_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub trigger_time: Option<String>,
    pub trigger_code: i64,
    pub trigger_msg: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub handle_time: Option<String>,
    pub handle_code: i64,
    pub handle_msg: String,
    pub executor_address: String,
    pub executor_handler: String,
    pub success: bool,
    pub failed: bool,
    pub running: bool,
}

pub async fn overview(
    client: &XxlJobAdminClient,
    query: &DashboardQuery,
) -> Result<DashboardOverview, OperationError> {
    let days = query.days.clamp(1, MAX_TREND_DAYS);
    let now = Local::now();
    let today = now.date_naive();
    let mut warnings = Vec::new();

    let (job_total, job_running, job_stopped, job_names) = scan_jobs(client, &mut warnings).await?;
    let (executor_total, executor_online, executor_online_nodes, executors) =
        scan_executors(client, &mut warnings).await?;

    let mut logs_supported = true;
    let mut logs_unsupported_reason: Option<String> = None;
    let mut today_trigger = None;
    let mut today_success = None;
    let mut today_failure = None;
    let mut trends: Vec<DashboardTrendPoint> = Vec::new();
    let mut failure_ranking = Vec::new();
    let mut recent_records = Vec::new();
    let mut recent_failures = Vec::new();
    let mut recent_executions = Vec::new();

    let today_range = day_range(today);
    match log_count(client, &today_range, -1).await {
        Ok(total) => {
            let (success, failure) = tokio::join!(
                log_count(client, &today_range, 1),
                log_count(client, &today_range, 2)
            );
            match (success, failure) {
                (Ok(s), Ok(f)) => {
                    today_trigger = Some(total);
                    today_success = Some(s);
                    today_failure = Some(f);
                }
                (Err(err), _) | (_, Err(err)) if is_log_scope_error(&err) => {
                    logs_supported = false;
                    logs_unsupported_reason = Some(err.message.clone());
                }
                (Err(err), _) | (_, Err(err)) => return Err(err),
            }
        }
        Err(err) if is_log_scope_error(&err) => {
            logs_supported = false;
            logs_unsupported_reason = Some(err.message.clone());
        }
        Err(err) => return Err(err),
    }

    if logs_supported {
        for offset in (1..days).rev() {
            let day = today - chrono::Duration::days(offset as i64);
            let range = day_range(day);
            let results = join_all([
                log_count(client, &range, -1),
                log_count(client, &range, 1),
                log_count(client, &range, 2),
            ])
            .await;
            match results.into_iter().collect::<Result<Vec<_>, _>>() {
                Ok(counts) => trends.push(DashboardTrendPoint {
                    date: day.format("%m-%d").to_string(),
                    total: Some(counts[0]),
                    success: Some(counts[1]),
                    failure: Some(counts[2]),
                }),
                Err(err) if is_log_scope_error(&err) => {
                    logs_supported = false;
                    logs_unsupported_reason = Some(err.message.clone());
                    trends.clear();
                    today_trigger = None;
                    today_success = None;
                    today_failure = None;
                    break;
                }
                Err(err) => return Err(err),
            }
        }
        if logs_supported {
            trends.push(DashboardTrendPoint {
                date: today.format("%m-%d").to_string(),
                total: today_trigger,
                success: today_success,
                failure: today_failure,
            });

            let window_start_range = day_range(today - chrono::Duration::days((days - 1) as i64));
            let window_start = window_start_range
                .split(" - ")
                .next()
                .unwrap_or("")
                .to_string();
            let window_end = format!("{} 23:59:59", today.format("%Y-%m-%d"));
            let window_range = format!("{window_start} - {window_end}");

            match fetch_logs(
                client,
                LogListQuery {
                    job_group: -1,
                    job_id: 0,
                    log_status: 2,
                    filter_time: window_range,
                    offset: 0,
                    limit: FAILURE_SAMPLE_LIMIT,
                },
            )
            .await?
            {
                Some(items) => {
                    failure_ranking = rank_failures(&items, &job_names);
                    recent_failures = items
                        .iter()
                        .take(8)
                        .map(|item| normalize_log(item, &job_names))
                        .collect();
                }
                None => logs_supported = false,
            }
            if logs_supported {
                match fetch_logs(
                    client,
                    LogListQuery {
                        job_group: -1,
                        job_id: 0,
                        log_status: -1,
                        filter_time: String::new(),
                        offset: 0,
                        limit: RECENT_LOG_LIMIT,
                    },
                )
                .await?
                {
                    Some(items) => {
                        recent_records = items
                            .iter()
                            .map(|item| normalize_log(item, &job_names))
                            .collect();
                        recent_executions = recent_records
                            .iter()
                            .filter(|item| item.handle_time.is_some() && item.handle_code != 0)
                            .take(8)
                            .cloned()
                            .collect();
                    }
                    None => logs_supported = false,
                }
            }
        }
    }

    if !logs_supported {
        warnings.push("LOGS_SCOPE_UNSUPPORTED".to_string());
    }

    Ok(DashboardOverview {
        generated_at_ms: now.timestamp_millis(),
        profile: profile_label(client),
        job_total,
        job_running,
        job_stopped,
        executor_total,
        executor_online,
        executor_online_nodes,
        logs_supported,
        logs_unsupported_reason,
        today_trigger,
        today_success,
        today_failure,
        trends,
        executors,
        failure_ranking,
        failure_sample_limit: FAILURE_SAMPLE_LIMIT,
        recent_records,
        recent_failures,
        recent_executions,
        warnings,
    })
}

fn profile_label(client: &XxlJobAdminClient) -> String {
    match client.profile().family {
        crate::api::ApiFamily::Legacy => "legacy",
        crate::api::ApiFamily::V33 => "v33",
        crate::api::ApiFamily::V35 => "v35",
    }
    .to_string()
}

fn is_log_scope_error(err: &OperationError) -> bool {
    err.code == ErrorCode::AdminBusinessError
}

fn day_range(day: NaiveDate) -> String {
    let start = format!("{} 00:00:00", day.format("%Y-%m-%d"));
    let end = format!("{} 23:59:59", day.format("%Y-%m-%d"));
    format!("{start} - {end}")
}

async fn log_count(
    client: &XxlJobAdminClient,
    range: &str,
    log_status: i64,
) -> Result<u64, OperationError> {
    let page = client
        .logs()
        .page_list(&LogListQuery {
            job_group: -1,
            job_id: 0,
            log_status,
            filter_time: range.to_string(),
            offset: 0,
            limit: 1,
        })
        .await?;
    Ok(page.total)
}

async fn fetch_logs(
    client: &XxlJobAdminClient,
    query: LogListQuery,
) -> Result<Option<Vec<Value>>, OperationError> {
    match client.logs().page_list(&query).await {
        Ok(page) => Ok(Some(page.items)),
        Err(err) if is_log_scope_error(&err) => Ok(None),
        Err(err) => Err(err),
    }
}

async fn scan_jobs(
    client: &XxlJobAdminClient,
    warnings: &mut Vec<String>,
) -> Result<(u64, Option<u64>, Option<u64>, HashMap<i64, String>), OperationError> {
    let first = client
        .jobs()
        .page_list(&JobListQuery {
            offset: 0,
            limit: JOB_SCAN_PAGE_SIZE,
            ..JobListQuery::default()
        })
        .await?;
    let total = first.total;
    if total > JOB_SCAN_PAGE_SIZE * JOB_SCAN_MAX_PAGES {
        warnings.push("JOB_SCAN_LIMIT".to_string());
        let (running, stopped) =
            tokio::join!(job_status_count(client, 1), job_status_count(client, 0));
        return Ok((total, Some(running?), Some(stopped?), HashMap::new()));
    }

    let mut items = first.items;
    let mut page_index = 1;
    while (items.len() as u64) < total && page_index < JOB_SCAN_MAX_PAGES {
        let page = client
            .jobs()
            .page_list(&JobListQuery {
                offset: page_index * JOB_SCAN_PAGE_SIZE,
                limit: JOB_SCAN_PAGE_SIZE,
                ..JobListQuery::default()
            })
            .await?;
        if page.items.is_empty() {
            break;
        }
        items.extend(page.items);
        page_index += 1;
    }

    let mut running = 0u64;
    let mut stopped = 0u64;
    let mut names = HashMap::new();
    for item in items {
        if let Some(id) = item.get("id").and_then(Value::as_i64) {
            if let Some(name) = item
                .get("name")
                .or_else(|| item.get("jobDesc"))
                .and_then(Value::as_str)
            {
                names.insert(id, name.to_string());
            }
            match item.get("triggerStatus").and_then(Value::as_i64) {
                Some(1) => running += 1,
                Some(0) => stopped += 1,
                _ => {}
            }
        }
    }
    Ok((total, Some(running), Some(stopped), names))
}

async fn job_status_count(
    client: &XxlJobAdminClient,
    trigger_status: i64,
) -> Result<u64, OperationError> {
    let page = client
        .jobs()
        .page_list(&JobListQuery {
            trigger_status,
            offset: 0,
            limit: 1,
            ..JobListQuery::default()
        })
        .await?;
    Ok(page.total)
}

async fn scan_executors(
    client: &XxlJobAdminClient,
    warnings: &mut Vec<String>,
) -> Result<(u64, Option<u64>, Option<u64>, Vec<DashboardExecutorStatus>), OperationError> {
    let first = client
        .executors()
        .page_list(&crate::api::executor::ExecutorListQuery {
            offset: 0,
            limit: 100,
            ..Default::default()
        })
        .await?;
    let total = first.total;
    let mut groups = first.items;
    if total <= EXECUTOR_SCAN_LIMIT {
        let mut fetched = groups.len() as u64;
        let mut page_index = 1;
        while fetched < total && page_index < 10 {
            let page = client
                .executors()
                .page_list(&crate::api::executor::ExecutorListQuery {
                    offset: page_index * 100,
                    limit: 100,
                    ..Default::default()
                })
                .await?;
            if page.items.is_empty() {
                break;
            }
            fetched += page.items.len() as u64;
            groups.extend(page.items);
            page_index += 1;
        }
    }
    let scan_complete = total <= EXECUTOR_SCAN_LIMIT && groups.len() as u64 >= total;

    let group_snapshot: Vec<Value> = groups
        .into_iter()
        .take(EXECUTOR_SCAN_LIMIT as usize)
        .collect();
    let ids: Vec<i64> = group_snapshot
        .iter()
        .filter_map(|g| g.get("id").and_then(Value::as_i64))
        .collect();
    let executor_api = client.executors();
    let registry_futures = ids.iter().map(|id| executor_api.registry_nodes(*id));
    let registry_results = join_all(registry_futures).await;

    let mut statuses = Vec::new();
    let mut online_groups = 0u64;
    let mut online_nodes = 0u64;
    let mut failed_registry = false;
    for (group, result) in group_snapshot.iter().zip(registry_results) {
        let id = group.get("id").and_then(Value::as_i64).unwrap_or(0);
        let appname = group
            .get("appname")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        let title = group
            .get("title")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        let address_list = group
            .get("addressList")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        let nodes = match result {
            Ok(value) => value
                .get("registry_nodes")
                .and_then(Value::as_array)
                .map(Vec::len)
                .unwrap_or(0),
            Err(err) => {
                if err.code == ErrorCode::SessionExpired || err.code == ErrorCode::PermissionDenied
                {
                    return Err(err);
                }
                failed_registry = true;
                0
            }
        };
        let online = nodes > 0;
        if online {
            online_groups += 1;
            online_nodes += nodes as u64;
        }
        if statuses.len() < 20 {
            statuses.push(DashboardExecutorStatus {
                id,
                appname,
                title,
                online,
                online_nodes: nodes,
                address_list,
            });
        }
    }
    statuses.sort_by(|a, b| b.online.cmp(&a.online).then_with(|| a.title.cmp(&b.title)));

    if failed_registry {
        warnings.push("REGISTRY_PARTIAL".to_string());
    }
    let (online, nodes) = if scan_complete && !failed_registry {
        (Some(online_groups), Some(online_nodes))
    } else {
        if !scan_complete {
            warnings.push("EXECUTOR_SCAN_LIMIT".to_string());
        }
        (None, None)
    };
    Ok((total, online, nodes, statuses))
}

fn rank_failures(items: &[Value], names: &HashMap<i64, String>) -> Vec<DashboardFailureRank> {
    let mut counts: HashMap<i64, u64> = HashMap::new();
    for item in items {
        if let Some(job_id) = item.get("jobId").and_then(Value::as_i64) {
            *counts.entry(job_id).or_insert(0) += 1;
        }
    }
    let mut rows: Vec<DashboardFailureRank> = counts
        .into_iter()
        .map(|(job_id, failure_count)| DashboardFailureRank {
            job_id,
            job_name: names.get(&job_id).cloned(),
            failure_count,
        })
        .collect();
    rows.sort_by(|a, b| {
        b.failure_count
            .cmp(&a.failure_count)
            .then_with(|| a.job_id.cmp(&b.job_id))
    });
    rows.truncate(5);
    rows
}

fn normalize_log(item: &Value, names: &HashMap<i64, String>) -> DashboardLogRecord {
    let id = item.get("id").and_then(Value::as_i64).unwrap_or(0);
    let job_group = item.get("jobGroup").and_then(Value::as_i64).unwrap_or(0);
    let job_id = item.get("jobId").and_then(Value::as_i64).unwrap_or(0);
    let trigger_code = item.get("triggerCode").and_then(Value::as_i64).unwrap_or(0);
    let handle_code = item.get("handleCode").and_then(Value::as_i64).unwrap_or(0);
    let failed =
        (trigger_code != 0 && trigger_code != 200) || (handle_code != 0 && handle_code != 200);
    DashboardLogRecord {
        id,
        job_group,
        job_id,
        job_name: names.get(&job_id).cloned(),
        trigger_time: normalize_time(item.get("triggerTime")),
        trigger_code,
        trigger_msg: item
            .get("triggerMsg")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        handle_time: normalize_time(item.get("handleTime")),
        handle_code,
        handle_msg: item
            .get("handleMsg")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        executor_address: item
            .get("executorAddress")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        executor_handler: item
            .get("executorHandler")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        success: trigger_code == 200 && handle_code == 200,
        failed,
        running: handle_code == 0,
    }
}

fn normalize_time(value: Option<&Value>) -> Option<String> {
    match value {
        Some(Value::String(s)) if !s.is_empty() => Some(s.clone()),
        Some(Value::Number(n)) => n.as_i64().and_then(|ms| {
            DateTime::<Utc>::from_timestamp_millis(ms).map(|dt| {
                dt.with_timezone(&Local)
                    .format("%Y-%m-%d %H:%M:%S")
                    .to_string()
            })
        }),
        _ => None,
    }
}
