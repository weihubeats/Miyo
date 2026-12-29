//! 调度日志与执行日志接口：`/joblog/*`。
//!
//! 官方没有单独的「执行日志分页」JSON 接口：执行日志通过
//! `logDetailCat(logId, fromLineNum)` 按行号分页拉取。该接口会返回
//! 从 `fromLineNum` 到当前文件末尾的全部内容；Sidecar 在返回前端前按
//! 512 KiB 分段，避免一次把超大日志推给界面。

use serde_json::{json, Value};

use crate::api::job::PageResult;
use crate::api::parse::parse_page;
use crate::api::profile::ApiFamily;
use crate::api::{encode_query, page_params, XxlJobAdminClient};
use crate::auth::{LOG_MAX_BODY_BYTES, LOG_SEGMENT_MAX_BYTES};
use crate::error::{ErrorCode, OperationError};

/// 调度结果筛选最多扫描的日志条数（Admin 没有 trigger_code 过滤参数）。
pub const LOG_TRIGGER_FILTER_SCAN_LIMIT: u64 = 1000;

#[derive(Debug, Clone)]
pub struct LogListQuery {
    pub job_group: i64,
    pub job_id: i64,
    pub log_status: i64,
    pub filter_time: String,
    pub offset: u64,
    pub limit: u64,
}

impl Default for LogListQuery {
    fn default() -> Self {
        Self {
            job_group: -1,
            job_id: 0,
            log_status: -1,
            filter_time: String::new(),
            offset: 0,
            limit: 20,
        }
    }
}

pub struct LogApi<'a> {
    client: &'a XxlJobAdminClient,
}

impl<'a> LogApi<'a> {
    pub(crate) fn new(client: &'a XxlJobAdminClient) -> Self {
        Self { client }
    }

    pub fn meta(&self) -> Value {
        let profile = &self.client.profile;
        json!({
            "profile": profile.variant_name(),
            "family": match profile.family {
                ApiFamily::Legacy => "legacy",
                ApiFamily::V33 => "v33",
                ApiFamily::V35 => "v35",
            },
            "logs_require_job_id": profile.logs_require_job_id(),
            "log_kill_supported": true,
            "log_retry_supported": true,
            "log_segment_max_bytes": LOG_SEGMENT_MAX_BYTES,
            "log_trigger_filter_scan_limit": LOG_TRIGGER_FILTER_SCAN_LIMIT,
        })
    }

    pub async fn page_list(&self, query: &LogListQuery) -> Result<PageResult, OperationError> {
        self.page_list_raw(query).await
    }

    /// 调度结果筛选：Admin 只支持按 handleCode / 综合失败过滤，
    /// 这里按 triggerCode 扫描最近最多 1000 条日志后做内存筛选。
    pub async fn page_list_by_trigger(
        &self,
        query: &LogListQuery,
        trigger_result: i64,
    ) -> Result<PageResult, OperationError> {
        const SCAN_PAGE_SIZE: u64 = 100;
        let want_success = trigger_result == 1;
        let mut matched: Vec<Value> = Vec::new();
        let mut scanned: u64 = 0;
        let mut scan_offset: u64 = 0;
        loop {
            let page_query = LogListQuery {
                offset: scan_offset,
                limit: SCAN_PAGE_SIZE,
                ..query.clone()
            };
            let page = self.page_list_raw(&page_query).await?;
            let returned = page.items.len() as u64;
            for item in &page.items {
                let trigger_code = item.get("triggerCode").and_then(Value::as_i64).unwrap_or(0);
                if (trigger_code == 200) == want_success {
                    matched.push(item.clone());
                }
            }
            scanned += returned;
            scan_offset += returned;
            if returned == 0
                || scan_offset >= page.total
                || scanned >= LOG_TRIGGER_FILTER_SCAN_LIMIT
            {
                break;
            }
        }
        let total = matched.len() as u64;
        let items = matched
            .into_iter()
            .skip(query.offset as usize)
            .take(query.limit as usize)
            .collect();
        Ok(PageResult {
            items,
            total,
            offset: query.offset,
            limit: query.limit,
        })
    }

    async fn page_list_raw(&self, query: &LogListQuery) -> Result<PageResult, OperationError> {
        let mut pairs = page_params(&self.client.profile, query.offset, query.limit);
        pairs.push(("jobGroup".to_string(), query.job_group.to_string()));
        pairs.push(("jobId".to_string(), query.job_id.to_string()));
        pairs.push(("logStatus".to_string(), query.log_status.to_string()));
        pairs.push(("filterTime".to_string(), query.filter_time.clone()));
        let url = format!("joblog/pageList?{}", encode_query(&pairs));
        let reply = self.client.session.get(&url).await?;
        let page = parse_page(&reply)?;
        Ok(PageResult {
            items: page.items,
            total: page.total,
            offset: query.offset,
            limit: query.limit,
        })
    }

    /// 按 fromLineNum 拉取执行日志分块（大日志使用 32 MiB 上限 + 流式读取）。
    pub async fn exec_detail(
        &self,
        log_id: i64,
        from_line_num: i64,
    ) -> Result<Value, OperationError> {
        let pairs = vec![
            ("logId".to_string(), log_id.to_string()),
            ("fromLineNum".to_string(), from_line_num.to_string()),
        ];
        let url = format!("joblog/logDetailCat?{}", encode_query(&pairs));
        let reply = self
            .client
            .session
            .get_with_limit(&url, LOG_MAX_BODY_BYTES)
            .await?;
        let value = crate::api::parse::parse_enveloped(&reply)?;
        Ok(normalize_exec_detail(log_id, from_line_num, value))
    }

    /// 按 logId 查找日志记录（Admin 无 log.load 接口，使用任务日志分页有界扫描）。
    pub async fn get(
        &self,
        job_group: i64,
        job_id: i64,
        log_id: i64,
    ) -> Result<Value, OperationError> {
        self.find_log(job_group, job_id, log_id).await
    }

    /// 查询某条日志的运行状态：在指定任务日志列表中扫描对应 id。
    pub async fn status(
        &self,
        job_group: i64,
        job_id: i64,
        log_id: i64,
    ) -> Result<Value, OperationError> {
        let found = self.find_log(job_group, job_id, log_id).await?;
        Ok(normalize_log_status(&found))
    }

    async fn find_log(
        &self,
        job_group: i64,
        job_id: i64,
        log_id: i64,
    ) -> Result<Value, OperationError> {
        const PAGE_SIZE: u64 = 100;
        for page_index in 0..20u64 {
            let query = LogListQuery {
                job_group,
                job_id,
                log_status: -1,
                filter_time: String::new(),
                offset: page_index * PAGE_SIZE,
                limit: PAGE_SIZE,
            };
            let page = self.page_list_raw(&query).await?;
            if let Some(found) = page
                .items
                .iter()
                .find(|item| item.get("id").and_then(Value::as_i64) == Some(log_id))
            {
                return Ok(found.clone());
            }
            if page.items.is_empty() || (page_index + 1) * PAGE_SIZE >= page.total {
                break;
            }
        }
        Err(OperationError::with_code(
            ErrorCode::NotFound,
            format!("调度日志不存在：{log_id}"),
        ))
    }

    /// 终止正在执行的任务：调用 Admin 的 logKill，不等于停止任务调度。
    pub async fn kill(&self, id: i64) -> Result<Value, OperationError> {
        self.client
            .post_form_json("joblog/logKill", &[("id".to_string(), id.to_string())])
            .await
    }
}

fn normalize_exec_detail(log_id: i64, from_line_num: i64, value: Value) -> Value {
    let Some(obj) = value.as_object() else {
        return json!({
            "log_id": log_id,
            "from_line_num": from_line_num,
            "to_line_num": 0,
            "log_content": "",
            "is_end": true,
            "truncated": false,
            "next_from_line_num": from_line_num,
        });
    };
    let num = |key: &str| obj.get(key).and_then(Value::as_i64).unwrap_or(0);
    let bool_flag = |key: &str| obj.get(key).and_then(Value::as_bool).unwrap_or(false);
    let total_line_num = num("toLineNum");
    let original_content = obj.get("logContent").and_then(Value::as_str).unwrap_or("");
    let (log_content, truncated, consumed) = truncate_segment(original_content);
    let next_from_line_num = if truncated {
        from_line_num + consumed
    } else if total_line_num >= from_line_num {
        total_line_num + 1
    } else {
        from_line_num
    };
    let is_end = bool_flag("isEnd") || bool_flag("end");
    json!({
        "log_id": log_id,
        "from_line_num": from_line_num,
        "to_line_num": total_line_num,
        "log_content": log_content,
        "is_end": if truncated { false } else { is_end },
        "truncated": truncated,
        "next_from_line_num": next_from_line_num,
    })
}

fn truncate_segment(content: &str) -> (String, bool, i64) {
    if content.len() <= LOG_SEGMENT_MAX_BYTES {
        let lines = content.split_inclusive('\n').count().max(1) as i64;
        return (content.to_string(), false, lines);
    }
    let mut cut = LOG_SEGMENT_MAX_BYTES;
    while cut > 0 && !content.is_char_boundary(cut) {
        cut -= 1;
    }
    if let Some(newline) = content[..cut].rfind('\n') {
        cut = newline + 1;
    }
    let segment = &content[..cut];
    let lines = segment.split_inclusive('\n').count().max(1) as i64;
    (segment.to_string(), true, lines)
}

fn normalize_log_status(entry: &Value) -> Value {
    let handle_code = entry.get("handleCode").and_then(Value::as_i64).unwrap_or(0);
    json!({
        "id": entry.get("id").cloned().unwrap_or(Value::Null),
        "job_group": entry.get("jobGroup").cloned().unwrap_or(Value::Null),
        "job_id": entry.get("jobId").cloned().unwrap_or(Value::Null),
        "trigger_code": entry.get("triggerCode").cloned().unwrap_or(Value::Null),
        "trigger_msg": entry.get("triggerMsg").cloned().unwrap_or(Value::Null),
        "handle_code": entry.get("handleCode").cloned().unwrap_or(Value::Null),
        "handle_msg": entry.get("handleMsg").cloned().unwrap_or(Value::Null),
        "trigger_time": entry.get("triggerTime").cloned().unwrap_or(Value::Null),
        "handle_time": entry.get("handleTime").cloned().unwrap_or(Value::Null),
        "running": handle_code == 0,
        "success": handle_code == 200,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn large_log_segments_are_line_aligned_and_cursor_advances() {
        let line = format!("{}\n", "x".repeat(100));
        let content = line.repeat(10_000);
        let (segment, truncated, consumed) = truncate_segment(&content);
        assert!(truncated);
        assert_eq!(consumed, 5_190);
        assert!(segment.len() <= LOG_SEGMENT_MAX_BYTES);
        assert!(segment.ends_with('\n'));
        let detail = normalize_exec_detail(
            7,
            1,
            json!({
                "fromLineNum": 1,
                "toLineNum": 10_000,
                "logContent": content,
                "isEnd": false,
            }),
        );
        assert_eq!(detail["truncated"], true);
        assert_eq!(detail["is_end"], false);
        assert_eq!(detail["next_from_line_num"], 5_191);
    }

    #[test]
    fn small_log_reaches_end_cursor() {
        let detail = normalize_exec_detail(
            7,
            3,
            json!({
                "fromLineNum": 3,
                "toLineNum": 10,
                "logContent": "line3\nline4\n",
                "isEnd": true,
            }),
        );
        assert_eq!(detail["truncated"], false);
        assert_eq!(detail["is_end"], true);
        assert_eq!(detail["next_from_line_num"], 11);
    }
}
