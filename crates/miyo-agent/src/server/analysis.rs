//! AI 分析、草稿生成与修复建议 API（分析层封装在 crate::analysis）。

use super::*;

/// 同一断言连续失败的历史对比信息。
#[derive(Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecurringFailure {
    /// 含本次在内连续失败的运行次数。
    pub consecutive_runs: i64,
    /// 最近一次失败的时间（RFC3339）。
    pub last_seen_at: String,
}

/// GET `/agent/runs/{id}/analysis`：失败原因分析（启发式规则，标注为推测）。
/// 分类与加载逻辑在 [`crate::analysis::failure`]（供 Tauri 层复用）。
pub(super) async fn analyze_run_handler(
    State(state): State<AgentState>,
    AxumPath(id): AxumPath<uuid::Uuid>,
) -> ApiResult<crate::analysis::failure::FailureAnalysis> {
    ensure_tool_allowed(&state, "analyze_run_failure").await?;
    crate::analysis::failure::analyze_run(&state.db, id)
        .await
        .map(Json)
        .map_err(api_error)
}

// ---------- AI 测试中心：分析 / 生成类 Handlers（只读，产出草稿不落库） ----------

/// GET `/agent/analyze/dependencies?projectId=`（工具 analyze_api_dependencies）。
pub(super) async fn analyze_dependencies_handler(
    State(state): State<AgentState>,
    Query(q): Query<ProjectQuery>,
) -> ApiResult<crate::analysis::dependencies::DependencyReport> {
    ensure_tool_allowed(&state, "analyze_api_dependencies").await?;
    let project = resolve_project_read(&state.db, q.project_id)
        .await
        .map_err(api_error)?;
    let report = crate::analysis::dependencies::analyze_api_dependencies(&state.db, project.id)
        .await
        .map_err(api_error)?;
    Ok(Json(report))
}

/// GET `/agent/analyze/test-coverage?projectId=`（工具 analyze_project_test_coverage）。
pub(super) async fn analyze_coverage_handler(
    State(state): State<AgentState>,
    Query(q): Query<ProjectQuery>,
) -> ApiResult<crate::analysis::coverage::CoverageReport> {
    ensure_tool_allowed(&state, "analyze_project_test_coverage").await?;
    let project = resolve_project_read(&state.db, q.project_id)
        .await
        .map_err(api_error)?;
    let report = crate::analysis::coverage::analyze_project_test_coverage(&state.db, project.id)
        .await
        .map_err(api_error)?;
    Ok(Json(report))
}

/// POST `/agent/endpoints/{id}/test-case-drafts`（工具 generate_test_cases）。
pub(super) async fn generate_test_case_drafts_handler(
    State(state): State<AgentState>,
    AxumPath(id): AxumPath<uuid::Uuid>,
    body: Option<Json<serde_json::Value>>,
) -> ApiResult<Vec<crate::analysis::testcase_gen::TestCaseDraft>> {
    ensure_tool_allowed(&state, "generate_test_cases").await?;
    let _ = body; // 预留参数位；当前生成不需要额外选项
    let drafts = crate::analysis::testcase_gen::generate_test_case_drafts(&state.db, id)
        .await
        .map_err(api_error)?;
    Ok(Json(drafts))
}

/// POST `/agent/scenario-drafts`（工具 generate_integration_scenario）：
/// 步骤意图 → 场景草稿（不落库）。projectId 缺省时唯一项目自动选中。
pub(super) async fn generate_scenario_draft_handler(
    State(state): State<AgentState>,
    Json(mut draft): Json<crate::analysis::scenario_gen::ScenarioDraftRequest>,
) -> ApiResult<crate::analysis::scenario_gen::ScenarioDraftResult> {
    ensure_tool_allowed(&state, "generate_integration_scenario").await?;
    if draft.project_id.is_none() {
        let project = resolve_project_read(&state.db, None)
            .await
            .map_err(api_error)?;
        draft.project_id = Some(project.id);
    }
    let result = crate::analysis::scenario_gen::materialize_scenario_draft(&state.db, &draft)
        .await
        .map_err(api_error)?;
    Ok(Json(result))
}

/// POST `/agent/runs/{id}/fix-proposal` 的请求体。
#[derive(Debug, serde::Deserialize)]
pub struct FixProposalBody {
    /// 用户附加的修复要求（如「只修断言，不动请求参数」）。
    #[serde(default)]
    pub notes: Option<String>,
}

/// POST `/agent/runs/{id}/fix-proposal`（工具 propose_scenario_fix）：
/// 基于失败运行生成修复草稿（不落库）。
pub(super) async fn propose_fix_handler(
    State(state): State<AgentState>,
    AxumPath(run_id): AxumPath<uuid::Uuid>,
    body: Option<Json<FixProposalBody>>,
) -> ApiResult<crate::analysis::fix::FixProposal> {
    ensure_tool_allowed(&state, "propose_scenario_fix").await?;
    let notes = body.and_then(|Json(b)| b.notes);
    crate::analysis::fix::propose_fix_for_run(&state.db, run_id, notes)
        .await
        .map(Json)
        .map_err(api_error)
}
