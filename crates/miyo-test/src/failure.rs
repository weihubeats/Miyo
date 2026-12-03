//! 失败分类：把单步执行结果归入可操作的失败类别。
//!
//! 分类只用于展示与统计（批次明细 / 历史页 / 结果详情），不改变执行语义。
//! 判定基于已落库的字段（request_error / 断言输出 / 状态），无需额外网络或
//! 响应正文副本。

use crate::runner::EndpointResult;

pub const HTTP_REQUEST: &str = "http_request";
pub const HTTP_STATUS: &str = "http_status";
pub const ASSERTION: &str = "assertion";
pub const EXTRACT: &str = "extract";
pub const SCRIPT: &str = "script";
pub const ENVIRONMENT: &str = "environment";
pub const TIMEOUT: &str = "timeout";
pub const OTHER: &str = "other";

fn text_of(err: &str) -> &'static str {
    let lower = err.to_ascii_lowercase();
    if lower.contains("超时") || lower.contains("timeout") || lower.contains("timed out") {
        return TIMEOUT;
    }
    if lower.contains("脚本")
        || lower.contains("script")
        || lower.contains("sandbox")
        || lower.contains("quickjs")
    {
        return SCRIPT;
    }
    if lower.contains("环境")
        || lower.contains("base_url")
        || lower.contains("未定义变量")
        || lower.contains("变量未定义")
        || lower.contains("url 无效")
    {
        return ENVIRONMENT;
    }
    if lower.contains("提取") {
        return EXTRACT;
    }
    HTTP_REQUEST
}

/// 单步失败分类；未失败返回 None。
///
/// 优先看请求级错误（发送失败 / 超时 / 脚本 / 环境），其次看断言输出
/// （状态码类断言单独归为 `http_status`，其余为 `assertion`）。
pub fn classify_step(r: &EndpointResult) -> Option<&'static str> {
    if r.cancelled {
        return None;
    }
    let failed = matches!(r.effective_status(), "failed" | "blocked");
    if !failed {
        return None;
    }
    if let Some(err) = r.request_error.as_deref().filter(|s| !s.trim().is_empty()) {
        return Some(text_of(err));
    }
    let failed_outcome = r.outcomes.iter().find(|o| !o.passed);
    if let Some(outcome) = failed_outcome {
        let hay = format!(
            "{} {}",
            outcome.description.to_ascii_lowercase(),
            outcome
                .reason
                .as_deref()
                .unwrap_or_default()
                .to_ascii_lowercase()
        );
        if hay.contains("status") || hay.contains("状态码") || hay.contains("http") {
            return Some(HTTP_STATUS);
        }
        return Some(ASSERTION);
    }
    if let Some(reason) = r.blocked_reason.as_deref().filter(|s| !s.trim().is_empty()) {
        return Some(text_of(reason));
    }
    Some(OTHER)
}

/// 整轮结果的首个失败分类。
pub fn classify_run(results: &[EndpointResult]) -> Option<&'static str> {
    results.iter().find_map(classify_step)
}

/// 首个失败步骤明细（落库到执行历史 / 批次明细，报告定位「哪一步失败」）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FailedStep {
    /// 步骤位次（`EndpointResult.step_index`，启用步骤 0-based；单接口运行为 None）。
    pub step_index: Option<usize>,
    /// 步骤名称（`endpoint_name`）。
    pub name: String,
    /// 失败分类。
    pub kind: &'static str,
}

/// 整轮首个失败步骤（位次 / 名称 / 分类）；与 [`classify_run`] 同一步骤口径。
pub fn first_failed_step(results: &[EndpointResult]) -> Option<FailedStep> {
    results.iter().find_map(|r| {
        classify_step(r).map(|kind| FailedStep {
            step_index: r.step_index,
            name: r.endpoint_name.clone(),
            kind,
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assert::Outcome;
    use std::collections::HashMap;
    use uuid::Uuid;

    fn step(status: &str, error: Option<&str>, outcomes: Vec<Outcome>) -> EndpointResult {
        EndpointResult {
            endpoint_id: Uuid::new_v4(),
            endpoint_name: "步骤".into(),
            method: "POST".into(),
            path: "/x".into(),
            ok: status == "success",
            status: Some(200),
            duration_ms: Some(1.0),
            request_error: error.map(str::to_string),
            outcomes,
            extracted: HashMap::new(),
            url: None,
            step_index: Some(0),
            cancelled: false,
            response: None,
            step_status: Some(status.to_string()),
            blocked_reason: None,
            loop_runs: None,
            phase: None,
            started_at: None,
            retry_log: Vec::new(),
        }
    }

    fn failed_outcome(desc: &str) -> Outcome {
        Outcome {
            description: desc.into(),
            passed: false,
            reason: Some("mismatch".into()),
            expected: None,
            actual: None,
        }
    }

    #[test]
    fn classifies_request_timeout_script_environment() {
        assert_eq!(
            classify_step(&step("failed", Some("请求超时（30s）"), vec![])),
            Some(TIMEOUT)
        );
        assert_eq!(
            classify_step(&step("failed", Some("脚本沙箱异常：boom"), vec![])),
            Some(SCRIPT)
        );
        assert_eq!(
            classify_step(&step("failed", Some("环境缺少 base_url"), vec![])),
            Some(ENVIRONMENT)
        );
        assert_eq!(
            classify_step(&step("failed", Some("connection refused"), vec![])),
            Some(HTTP_REQUEST)
        );
    }

    #[test]
    fn classifies_status_and_assertion() {
        assert_eq!(
            classify_step(&step("failed", None, vec![failed_outcome("状态码断言")])),
            Some(HTTP_STATUS)
        );
        assert_eq!(
            classify_step(&step("failed", None, vec![failed_outcome("JSONPath 值")])),
            Some(ASSERTION)
        );
    }

    #[test]
    fn passes_and_cancels_are_not_failures() {
        assert_eq!(classify_step(&step("success", None, vec![])), None);
        let mut cancelled = step("cancelled", Some("运行被取消"), vec![]);
        cancelled.cancelled = true;
        assert_eq!(classify_step(&cancelled), None);
    }

    #[test]
    fn classify_run_picks_first_failed_step() {
        let results = vec![
            step("success", None, vec![]),
            step("failed", Some("timeout"), vec![]),
            step("failed", Some("connection refused"), vec![]),
        ];
        assert_eq!(classify_run(&results), Some(TIMEOUT));
    }

    #[test]
    fn first_failed_step_returns_index_name_and_kind() {
        let results = vec![step("success", None, vec![]), {
            let mut s = step("failed", Some("connection refused"), vec![]);
            s.step_index = Some(3);
            s
        }];
        let failed = first_failed_step(&results).expect("应有失败步骤");
        assert_eq!(failed.step_index, Some(3));
        assert_eq!(failed.name, "步骤");
        assert_eq!(failed.kind, HTTP_REQUEST);
        assert_eq!(classify_run(&results), Some(failed.kind));
        assert_eq!(first_failed_step(&[step("success", None, vec![])]), None);
    }
}
