//! 控制面 HTTP 客户端：`miyo-mcp` 等外部工具的复用层。
//!
//! - [`ControlClient::discover_default`]：从 `{data_dir}/agent-token` 读令牌，
//!   优先读 `{data_dir}/agent-port` 直连实际端口，再回退探测 `127.0.0.1:4110~4129`
//!   的 `/agent/health`，命中即建立会话；
//! - 全部方法对应服务端同名端点；非 2xx 统一转 [`AppError`]（携带 code + message）。

use std::time::Duration;

use miyo_core::error::AppError;
use miyo_core::model::{Endpoint, Project};
use reqwest::Client;
use uuid::Uuid;

use crate::server::{
    CreateScenarioResult, DeleteScenarioResult, EnvironmentDetail, EnvironmentSummary,
    ExecuteEndpointResult, ImportCurlResult, McpToolState, RunScenarioResult,
    SaveScenarioScriptResult, ScenarioDetail, ScenarioSummary, StepMutationResult,
    UpdateScenarioResult, MAX_PORT_TRIES,
};

/// 默认起始端口（与服务端一致）。
pub const DEFAULT_AGENT_PORT: u16 = crate::server::DEFAULT_AGENT_PORT;

/// 探测超时（端口未监听时连接立即失败，超时只兜底极端情况）。
const PROBE_TIMEOUT: Duration = Duration::from_millis(800);

/// 执行类调用（send_endpoint / run_scenario）的客户端侧超时上限：真实请求
/// 的服务端超时兜底是 300s（全局默认），这里给到 11 分钟覆盖自定义超时 +
/// 建连/排队余量；客户端全局默认 15s 只适用于元数据类端点。
const EXEC_HTTP_TIMEOUT: Duration = Duration::from_secs(660);

/// Agent 控制面客户端（异步）。
#[derive(Clone)]
pub struct ControlClient {
    http: Client,
    base: String,
    token: String,
}

impl ControlClient {
    /// 指定地址与令牌构造。
    pub fn new(base: impl Into<String>, token: impl Into<String>) -> Self {
        ControlClient {
            http: Client::builder()
                .timeout(Duration::from_secs(15))
                // 控制面地址固定本机（端口文件 / 探测段），跟随重定向纯属
                // 攻击面：307 会把 POST 体（含 Bearer 头重发）带到重定向目标。
                // 一律不跟随，异常 3xx 走 decode 的「请求失败」语义。
                .redirect(reqwest::redirect::Policy::none())
                .build()
                .expect("reqwest Client 构建失败"),
            base: base.into().trim_end_matches('/').to_string(),
            token: token.into(),
        }
    }

    /// 自动发现本机运行中的控制面：优先读 `{data_dir}/agent-port`（用户自定义
    /// 端口 / 自动顺延后的实际端口），再回退扫描默认段 4110~4129。
    pub async fn discover_default() -> Result<Self, AppError> {
        let data_dir = default_data_dir();
        let token = crate::load_or_create_token(&data_dir).map_err(AppError::Io)?;
        if let Some(port) = crate::portfile::read_port(&data_dir) {
            let candidate = Self::new(format!("http://127.0.0.1:{port}"), &token);
            if candidate.health().await.is_ok() {
                return Ok(candidate);
            }
        }
        for port in DEFAULT_AGENT_PORT..DEFAULT_AGENT_PORT + MAX_PORT_TRIES {
            let candidate = Self::new(format!("http://127.0.0.1:{port}"), &token);
            if candidate.health().await.is_ok() {
                return Ok(candidate);
            }
        }
        Err(AppError::Connection(
            "未发现运行中的 Miyo Agent 控制面（端口文件或 127.0.0.1:4110~4129）。请先启动 Miyo 桌面应用。"
                .into(),
        ))
    }

    fn auth(&self) -> String {
        format!("Bearer {}", self.token)
    }

    /// 控制面监听地址（供 `agent_info` 工具回显）。
    pub fn base(&self) -> &str {
        &self.base
    }

    /// 存活探针（challenge-proof 发现协议）：
    /// **不携带 Bearer**——随机 challenge 换 `sha256(token||challenge)` 证明，
    /// 验证通过才算发现真控制面。4110~4129 段的恶意监听者既收不到 token，
    /// 也无法伪造证明（ discovery 阶段零凭据暴露）。
    pub async fn health(&self) -> Result<(), AppError> {
        let challenge = miyo_sign::random_nonce_hex(16);
        let res = self
            .http
            .get(format!(
                "{}/agent/health?challenge={}",
                self.base, challenge
            ))
            .timeout(PROBE_TIMEOUT)
            .send()
            .await
            .map_err(miyo_http::network::from_reqwest)?;
        if !res.status().is_success() {
            return Err(AppError::Connection(format!(
                "/agent/health 返回 {}",
                res.status()
            )));
        }
        let body: serde_json::Value = res.json().await.map_err(miyo_http::network::from_reqwest)?;
        let proof = body["proof"]
            .as_str()
            .ok_or_else(|| AppError::Connection("存活探针缺少证明（非 Miyo 控制面？）".into()))?;
        let expected = miyo_sign::sha256_hex(
            format!("{}{}", self.token, challenge)
                .into_bytes()
                .as_slice(),
        );
        if proof != expected {
            return Err(AppError::Connection(
                "存活探针证明不匹配（目标端口疑似伪装控制面）".into(),
            ));
        }
        Ok(())
    }

    /// 导入 cURL 为接口。
    #[allow(clippy::too_many_arguments)]
    pub async fn save_curl(
        &self,
        command: &str,
        name: Option<&str>,
        project_id: Option<Uuid>,
        folder_id: Option<Uuid>,
    ) -> Result<ImportCurlResult, AppError> {
        let mut body = serde_json::json!({ "command": command });
        if let Some(n) = name {
            body["name"] = serde_json::Value::String(n.to_string());
        }
        if let Some(p) = project_id {
            body["projectId"] = serde_json::Value::String(p.to_string());
        }
        if let Some(f) = folder_id {
            body["folderId"] = serde_json::Value::String(f.to_string());
        }
        self.post_json("/agent/curl", body).await
    }

    /// 项目列表。
    pub async fn list_projects(&self) -> Result<Vec<Project>, AppError> {
        self.get_json("/agent/projects").await
    }

    /// 项目下的完整接口列表（自动翻页；需要全量上下文的资源读取用）。
    pub async fn list_endpoints(&self, project_id: Uuid) -> Result<Vec<Endpoint>, AppError> {
        const PAGE_SIZE: usize = 100;
        let mut all = Vec::new();
        let mut offset = 0usize;
        loop {
            let query = format!("limit={PAGE_SIZE}&offset={offset}");
            let page = self.list_endpoints_filtered(project_id, &query).await?;
            let count = page.len();
            all.extend(page);
            if count < PAGE_SIZE {
                break;
            }
            offset = offset.saturating_add(count);
        }
        Ok(all)
    }

    /// 单个接口完整定义（大项目避免全量拉取）。
    pub async fn get_endpoint(&self, endpoint_id: Uuid) -> Result<Endpoint, AppError> {
        self.get_json(&format!("/agent/endpoints/{endpoint_id}/detail"))
            .await
    }

    /// 执行单个接口（按接口当前配置 + 覆盖项发送真实请求，返回完整响应）。
    pub async fn execute_endpoint(
        &self,
        endpoint_id: Uuid,
        args: serde_json::Value,
    ) -> Result<ExecuteEndpointResult, AppError> {
        let res = self
            .http
            .post(format!(
                "{}/agent/endpoints/{endpoint_id}/execute",
                self.base
            ))
            .timeout(EXEC_HTTP_TIMEOUT)
            .header("Authorization", self.auth())
            .json(&args)
            .send()
            .await
            .map_err(miyo_http::network::from_reqwest)?;
        decode(res).await
    }

    /// 运行整个场景（串行 + 链路变量传递），返回分步摘要与最终变量池。
    pub async fn run_scenario(
        &self,
        scenario_id: Uuid,
        args: serde_json::Value,
    ) -> Result<RunScenarioResult, AppError> {
        let res = self
            .http
            .post(format!("{}/agent/scenarios/{scenario_id}/run", self.base))
            .timeout(EXEC_HTTP_TIMEOUT)
            .header("Authorization", self.auth())
            .json(&args)
            .send()
            .await
            .map_err(miyo_http::network::from_reqwest)?;
        decode(res).await
    }

    /// 运行场景（原始 JSON 返回——wait=false 时响应形状不同）。
    pub async fn run_scenario_raw(
        &self,
        scenario_id: Uuid,
        args: serde_json::Value,
    ) -> Result<serde_json::Value, AppError> {
        let res = self
            .http
            .post(format!("{}/agent/scenarios/{scenario_id}/run", self.base))
            .timeout(EXEC_HTTP_TIMEOUT)
            .header("Authorization", self.auth())
            .json(&args)
            .send()
            .await
            .map_err(miyo_http::network::from_reqwest)?;
        decode(res).await
    }

    /// 接口列表（筛选/分页参数直传 query）。
    pub async fn list_endpoints_filtered(
        &self,
        project_id: Uuid,
        query: &str,
    ) -> Result<Vec<Endpoint>, AppError> {
        let suffix = if query.is_empty() {
            String::new()
        } else {
            format!("?{query}")
        };
        self.get_json(&format!("/agent/endpoints/{project_id}{suffix}"))
            .await
    }

    /// 校验场景（结构化问题清单）。`runtime_variables`：运行期将注入的
    /// 变量名——校验不再对它们的引用报 VARIABLE_NOT_FOUND（issue #157）。
    pub async fn validate_scenario(
        &self,
        scenario_id: Uuid,
        environment_id: Option<Uuid>,
        runtime_variables: &[String],
    ) -> Result<serde_json::Value, AppError> {
        let mut query = url::form_urlencoded::Serializer::new(String::new());
        if let Some(id) = environment_id {
            query.append_pair("environmentId", &id.to_string());
        }
        if !runtime_variables.is_empty() {
            query.append_pair("runtimeVariables", &runtime_variables.join(","));
        }
        let query = query.finish();
        let suffix = if query.is_empty() {
            String::new()
        } else {
            format!("?{query}")
        };
        self.get_json(&format!("/agent/scenarios/{scenario_id}/validate{suffix}"))
            .await
    }

    /// 运行结果（内存 / DB 双源；running 时返回 {runId, status}）。
    pub async fn get_run_result(&self, run_id: Uuid) -> Result<serde_json::Value, AppError> {
        self.get_json(&format!("/agent/runs/{run_id}")).await
    }

    /// 取消在途异步运行（返回 {runId, status: cancelling | already-finished}）。
    pub async fn cancel_run(&self, run_id: Uuid) -> Result<serde_json::Value, AppError> {
        self.post_json(
            &format!("/agent/runs/{run_id}/cancel"),
            serde_json::json!({}),
        )
        .await
    }

    // ---------- 测试用例（AI/MCP：创建 / 查询 / 执行 / 历史） ----------

    pub async fn list_test_cases(&self, endpoint_id: Uuid) -> Result<serde_json::Value, AppError> {
        self.get_json(&format!("/agent/endpoints/{endpoint_id}/test-cases"))
            .await
    }

    pub async fn get_test_case(&self, case_id: Uuid) -> Result<serde_json::Value, AppError> {
        self.get_json(&format!("/agent/test-cases/{case_id}")).await
    }

    pub async fn create_test_case(
        &self,
        case: serde_json::Value,
    ) -> Result<serde_json::Value, AppError> {
        self.post_json("/agent/test-cases", case).await
    }

    pub async fn update_test_case(
        &self,
        case_id: Uuid,
        case: serde_json::Value,
    ) -> Result<serde_json::Value, AppError> {
        self.put_json(&format!("/agent/test-cases/{case_id}"), case)
            .await
    }

    /// 删除测试用例（控制面 DELETE 无专用返回体，按 {deleted:true} 解析）。
    pub async fn delete_test_case(&self, case_id: Uuid) -> Result<serde_json::Value, AppError> {
        let res = self
            .http
            .delete(format!("{}/agent/test-cases/{case_id}", self.base))
            .header("Authorization", self.auth())
            .send()
            .await
            .map_err(miyo_http::network::from_reqwest)?;
        decode(res).await
    }

    pub async fn run_test_case(
        &self,
        case_id: Uuid,
        environment_id: Option<Uuid>,
    ) -> Result<serde_json::Value, AppError> {
        let body = serde_json::json!({ "environmentId": environment_id });
        self.post_json(&format!("/agent/test-cases/{case_id}/run"), body)
            .await
    }

    pub async fn list_test_case_runs(
        &self,
        case_id: Uuid,
        limit: Option<i64>,
    ) -> Result<serde_json::Value, AppError> {
        let suffix = limit.map(|v| format!("?limit={v}")).unwrap_or_default();
        self.get_json(&format!("/agent/test-cases/{case_id}/runs{suffix}"))
            .await
    }

    pub async fn get_test_case_run(&self, run_id: Uuid) -> Result<serde_json::Value, AppError> {
        self.get_json(&format!("/agent/test-case-runs/{run_id}"))
            .await
    }

    /// 单步完整详情（请求快照 + 64KB 内响应正文 + 提取 + 断言）。
    pub async fn get_run_step(
        &self,
        run_id: Uuid,
        index: usize,
    ) -> Result<serde_json::Value, AppError> {
        self.get_json(&format!("/agent/runs/{run_id}/steps/{index}"))
            .await
    }

    /// 失败原因分析（启发式）。
    pub async fn analyze_run(&self, run_id: Uuid) -> Result<serde_json::Value, AppError> {
        self.get_json(&format!("/agent/runs/{run_id}/analysis"))
            .await
    }

    // ---- AI 测试中心：分析 / 生成类工具（只读，产出草稿不落库）----

    /// 接口业务依赖分析（projectId 缺省时唯一项目自动选中）。
    pub async fn analyze_dependencies(
        &self,
        project_id: Option<Uuid>,
    ) -> Result<serde_json::Value, AppError> {
        let path = match project_id {
            Some(id) => format!("/agent/analyze/dependencies?projectId={id}"),
            None => "/agent/analyze/dependencies".to_string(),
        };
        self.get_json(&path).await
    }

    /// 项目测试覆盖率（七维；projectId 缺省时唯一项目自动选中）。
    pub async fn analyze_test_coverage(
        &self,
        project_id: Option<Uuid>,
    ) -> Result<serde_json::Value, AppError> {
        let path = match project_id {
            Some(id) => format!("/agent/analyze/test-coverage?projectId={id}"),
            None => "/agent/analyze/test-coverage".to_string(),
        };
        self.get_json(&path).await
    }

    /// 测试用例草稿（不落库）。
    pub async fn generate_test_case_drafts(
        &self,
        endpoint_id: Uuid,
    ) -> Result<serde_json::Value, AppError> {
        self.post_json(
            &format!("/agent/endpoints/{endpoint_id}/test-case-drafts"),
            serde_json::json!({}),
        )
        .await
    }

    /// 场景草稿物化（不落库）。
    pub async fn generate_scenario_draft(
        &self,
        body: serde_json::Value,
    ) -> Result<serde_json::Value, AppError> {
        self.post_json("/agent/scenario-drafts", body).await
    }

    /// 修复草稿（不落库）。
    pub async fn propose_fix(
        &self,
        run_id: Uuid,
        notes: Option<String>,
    ) -> Result<serde_json::Value, AppError> {
        self.post_json(
            &format!("/agent/runs/{run_id}/fix-proposal"),
            serde_json::json!({ "notes": notes }),
        )
        .await
    }

    /// 通用 POST（应用内 AI 循环的工具分发用：路径 + 透传 body）。
    pub async fn post_raw_json(
        &self,
        path: &str,
        body: serde_json::Value,
    ) -> Result<serde_json::Value, AppError> {
        self.post_json(path, body).await
    }

    /// 通用 PUT（同 [`post_raw_json`]）。
    pub async fn put_raw_json(
        &self,
        path: &str,
        body: serde_json::Value,
    ) -> Result<serde_json::Value, AppError> {
        self.put_json(path, body).await
    }

    /// 通用 DELETE（同 [`post_raw_json`]）。
    pub async fn delete_raw_json(&self, path: &str) -> Result<serde_json::Value, AppError> {
        let res = self
            .http
            .delete(format!("{}{path}", self.base))
            .header("Authorization", self.auth())
            .send()
            .await
            .map_err(miyo_http::network::from_reqwest)?;
        decode(res).await
    }

    /// 场景列表（projectId 缺省时：唯一项目自动选中，多项目报错列候选）。
    pub async fn list_scenarios(
        &self,
        project_id: Option<Uuid>,
    ) -> Result<Vec<ScenarioSummary>, AppError> {
        let path = match project_id {
            Some(id) => format!("/agent/scenarios?projectId={id}"),
            None => "/agent/scenarios".to_string(),
        };
        self.get_json(&path).await
    }

    /// 场景详情：步骤 + 引用接口当前配置 + 链路变量 + 项目变量——AI 写脚本的完整上下文。
    pub async fn get_scenario(&self, scenario_id: Uuid) -> Result<ScenarioDetail, AppError> {
        self.get_scenario_with(scenario_id, true).await
    }

    /// `include_snapshot=false` 时省略每步的完整请求规格。
    pub async fn get_scenario_with(
        &self,
        scenario_id: Uuid,
        include_snapshot: bool,
    ) -> Result<ScenarioDetail, AppError> {
        let flag = if include_snapshot { "true" } else { "false" };
        self.get_json(&format!(
            "/agent/scenarios/{scenario_id}?includeEndpointSnapshot={flag}"
        ))
        .await
    }

    /// 场景运行历史摘要。
    pub async fn list_scenario_runs(
        &self,
        scenario_id: Uuid,
        limit: Option<i64>,
    ) -> Result<serde_json::Value, AppError> {
        let suffix = limit.map(|v| format!("?limit={v}")).unwrap_or_default();
        self.get_json(&format!("/agent/scenarios/{scenario_id}/runs{suffix}"))
            .await
    }

    /// 场景干跑（不发 HTTP）。
    pub async fn preview_scenario(
        &self,
        scenario_id: Uuid,
        body: serde_json::Value,
    ) -> Result<serde_json::Value, AppError> {
        self.post_json(&format!("/agent/scenarios/{scenario_id}/preview"), body)
            .await
    }

    /// MCP 工具及启停状态（miyo-mcp 的 tools/list 过滤数据源）。
    pub async fn list_tool_states(&self) -> Result<Vec<McpToolState>, AppError> {
        self.get_json("/agent/tools").await
    }

    /// Agent 上下文快照（get_context 工具 / miyo://context 资源的数据源）。
    pub async fn get_context(&self) -> Result<serde_json::Value, AppError> {
        self.get_json("/agent/context").await
    }

    /// 长任务进度（done/total；无在途进度 → 404 语义错误）。
    pub async fn get_run_progress(&self, run_id: Uuid) -> Result<serde_json::Value, AppError> {
        self.get_json(&format!("/agent/runs/{run_id}/progress"))
            .await
    }

    /// 任意 GET 端点的原始 JSON（MCP Resources 读取通道：权限与脱敏由
    /// 控制面对应端点负责，本方法只做透传）。
    pub async fn get_raw_json(&self, path: &str) -> Result<serde_json::Value, AppError> {
        self.get_json(path).await
    }

    /// 新建场景：endpointIds 顺序引用，或 steps 完整定义（引擎或 AI 方言）。
    pub async fn create_scenario(
        &self,
        name: &str,
        project_id: Option<Uuid>,
        description: Option<&str>,
        endpoint_ids: &[Uuid],
    ) -> Result<CreateScenarioResult, AppError> {
        let body = serde_json::json!({
            "name": name,
            "projectId": project_id,
            "description": description,
            "endpointIds": endpoint_ids
                .iter()
                .map(|id| id.to_string())
                .collect::<Vec<_>>(),
        });
        self.post_json("/agent/scenarios", body).await
    }

    /// 新建场景（完整步骤：提取 / 断言 / 条件 / 循环，JSON 直传）。
    pub async fn create_scenario_full(
        &self,
        name: &str,
        project_id: Option<Uuid>,
        description: Option<&str>,
        category: Option<&str>,
        steps: &[serde_json::Value],
    ) -> Result<CreateScenarioResult, AppError> {
        let body = serde_json::json!({
            "name": name,
            "projectId": project_id,
            "description": description,
            "category": category,
            "steps": steps,
        });
        self.post_json("/agent/scenarios", body).await
    }

    /// 项目环境列表。
    pub async fn list_environments(
        &self,
        project_id: Option<Uuid>,
    ) -> Result<Vec<EnvironmentSummary>, AppError> {
        let path = match project_id {
            Some(id) => format!("/agent/environments?projectId={id}"),
            None => "/agent/environments".to_string(),
        };
        self.get_json(&path).await
    }

    /// 环境详情（敏感变量已脱敏）。
    pub async fn get_environment(
        &self,
        environment_id: Uuid,
    ) -> Result<EnvironmentDetail, AppError> {
        self.get_json(&format!("/agent/environments/{environment_id}"))
            .await
    }

    /// 更新场景（字段缺省保留；steps 提供即整体替换）。
    pub async fn update_scenario(
        &self,
        scenario_id: Uuid,
        body: serde_json::Value,
    ) -> Result<UpdateScenarioResult, AppError> {
        self.put_json(&format!("/agent/scenarios/{scenario_id}"), body)
            .await
    }

    /// 删除场景（响应含被删运行历史条数）。
    pub async fn delete_scenario(
        &self,
        scenario_id: Uuid,
    ) -> Result<DeleteScenarioResult, AppError> {
        let res = self
            .http
            .delete(format!("{}/agent/scenarios/{scenario_id}", self.base))
            .header("Authorization", self.auth())
            .send()
            .await
            .map_err(miyo_http::network::from_reqwest)?;
        decode(res).await
    }

    /// 追加步骤（index 缺省 = 末尾）。
    pub async fn add_scenario_step(
        &self,
        scenario_id: Uuid,
        step: serde_json::Value,
        index: Option<usize>,
    ) -> Result<StepMutationResult, AppError> {
        let body = serde_json::json!({ "step": step, "index": index });
        self.post_json(&format!("/agent/scenarios/{scenario_id}/steps"), body)
            .await
    }

    /// 替换位次上的步骤。
    pub async fn update_scenario_step(
        &self,
        scenario_id: Uuid,
        index: usize,
        step: serde_json::Value,
    ) -> Result<StepMutationResult, AppError> {
        self.put_json(
            &format!("/agent/scenarios/{scenario_id}/steps/{index}"),
            step,
        )
        .await
    }

    /// 删除位次上的步骤。
    pub async fn delete_scenario_step(
        &self,
        scenario_id: Uuid,
        index: usize,
    ) -> Result<StepMutationResult, AppError> {
        let res = self
            .http
            .delete(format!(
                "{}/agent/scenarios/{scenario_id}/steps/{index}",
                self.base
            ))
            .header("Authorization", self.auth())
            .send()
            .await
            .map_err(miyo_http::network::from_reqwest)?;
        decode(res).await
    }

    /// 写入 / 清除场景自定义脚本（null 或空串 = 清除，回到实时生成）。
    pub async fn save_scenario_script(
        &self,
        scenario_id: Uuid,
        script: Option<&str>,
    ) -> Result<SaveScenarioScriptResult, AppError> {
        let body = serde_json::json!({ "script": script });
        self.put_json(&format!("/agent/scenarios/{scenario_id}/script"), body)
            .await
    }

    async fn get_json<T: serde::de::DeserializeOwned>(&self, path: &str) -> Result<T, AppError> {
        let res = self
            .http
            .get(format!("{}{path}", self.base))
            .header("Authorization", self.auth())
            .send()
            .await
            .map_err(miyo_http::network::from_reqwest)?;
        decode(res).await
    }

    async fn post_json<T: serde::de::DeserializeOwned>(
        &self,
        path: &str,
        body: serde_json::Value,
    ) -> Result<T, AppError> {
        let res = self
            .http
            .post(format!("{}{path}", self.base))
            .header("Authorization", self.auth())
            .json(&body)
            .send()
            .await
            .map_err(miyo_http::network::from_reqwest)?;
        decode(res).await
    }

    async fn put_json<T: serde::de::DeserializeOwned>(
        &self,
        path: &str,
        body: serde_json::Value,
    ) -> Result<T, AppError> {
        let res = self
            .http
            .put(format!("{}{path}", self.base))
            .header("Authorization", self.auth())
            .json(&body)
            .send()
            .await
            .map_err(miyo_http::network::from_reqwest)?;
        decode(res).await
    }

    // ---- Java 方法实时调试（miyo-java 协议）----

    /// Java 调试项目列表。
    pub async fn list_java_projects(&self) -> Result<serde_json::Value, AppError> {
        self.get_json("/agent/java/projects").await
    }

    /// 单个 Java 调试项目详情。
    pub async fn get_java_project(&self, project_id: Uuid) -> Result<serde_json::Value, AppError> {
        self.get_json(&format!("/agent/java/projects/{project_id}"))
            .await
    }

    /// Runtime 白名单类清单（可按类名 / 包名 / Bean 名过滤）。
    pub async fn list_java_classes(
        &self,
        project_id: Uuid,
        search: Option<&str>,
    ) -> Result<serde_json::Value, AppError> {
        let mut path = format!("/agent/java/classes?projectId={project_id}");
        if let Some(term) = search.filter(|s| !s.trim().is_empty()) {
            path.push_str(&format!("&search={}", urlencode_query(term)));
        }
        self.get_json(&path).await
    }

    /// 某类的白名单方法清单。
    pub async fn list_java_methods(
        &self,
        project_id: Uuid,
        class_name: &str,
    ) -> Result<serde_json::Value, AppError> {
        let path = format!(
            "/agent/java/methods?projectId={project_id}&className={}",
            urlencode_query(class_name)
        );
        self.get_json(&path).await
    }

    /// 按 methodId 查询方法详情。
    pub async fn get_java_method(
        &self,
        project_id: Uuid,
        method_id: &str,
    ) -> Result<serde_json::Value, AppError> {
        let path = format!(
            "/agent/java/method-detail?projectId={project_id}&methodId={}",
            urlencode_query(method_id)
        );
        self.get_json(&path).await
    }

    /// 构建并校验调用计划（不执行）。
    pub async fn validate_java_invocation(
        &self,
        project_id: Uuid,
        method_id: &str,
        arguments: serde_json::Value,
    ) -> Result<serde_json::Value, AppError> {
        self.post_json(
            "/agent/java/invocations/validate",
            serde_json::json!({
                "projectId": project_id.to_string(),
                "methodId": method_id,
                "arguments": arguments,
            }),
        )
        .await
    }

    /// 执行 Java 方法（真实副作用；NetworkExecute 门）。
    pub async fn run_java_method(
        &self,
        project_id: Uuid,
        method_id: &str,
        arguments: serde_json::Value,
        timeout_ms: Option<u64>,
    ) -> Result<serde_json::Value, AppError> {
        let mut body = serde_json::json!({
            "projectId": project_id.to_string(),
            "methodId": method_id,
            "arguments": arguments,
        });
        if let Some(t) = timeout_ms {
            body["timeoutMs"] = serde_json::json!(t);
        }
        let res = self
            .http
            .post(format!("{}/agent/java/invoke", self.base))
            .timeout(EXEC_HTTP_TIMEOUT)
            .header("Authorization", self.auth())
            .json(&body)
            .send()
            .await
            .map_err(miyo_http::network::from_reqwest)?;
        decode(res).await
    }

    /// 单次执行记录。
    pub async fn get_java_execution_result(
        &self,
        invocation_id: Uuid,
    ) -> Result<serde_json::Value, AppError> {
        self.get_json(&format!("/agent/java/invocations/{invocation_id}"))
            .await
    }

    /// 项目执行历史。
    pub async fn list_java_execution_history(
        &self,
        project_id: Uuid,
        limit: Option<u32>,
    ) -> Result<serde_json::Value, AppError> {
        let mut path = format!("/agent/java/history?projectId={project_id}");
        if let Some(n) = limit {
            path.push_str(&format!("&limit={n}"));
        }
        self.get_json(&path).await
    }
}

/// 极简 query 值编码（字母数字与 . _ - ~ $ 之外百分号编码）。
fn urlencode_query(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for b in value.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'.' | b'_' | b'-' | b'~' | b'$' => {
                out.push(b as char)
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// 非 2xx → 解析 `{code,message}` 转语义化错误；2xx → 反序列化目标类型。
///
/// 错误体读取上限 64KB：异常 / 恶意服务端返回的超大错误体不进内存
///（正常控制面错误体是 `{code,message}` 两行 JSON）。
async fn decode<T: serde::de::DeserializeOwned>(mut res: reqwest::Response) -> Result<T, AppError> {
    const ERROR_BODY_LIMIT: usize = 64 * 1024;
    let status = res.status();
    if !status.is_success() {
        // 流式读取并截断：恶意 / 异常服务端的超大错误体不整体进内存。
        let mut buf: Vec<u8> = Vec::new();
        while let Some(chunk) = res
            .chunk()
            .await
            .map_err(miyo_http::network::from_reqwest)?
        {
            let room = ERROR_BODY_LIMIT - buf.len();
            if room == 0 {
                break;
            }
            let take = chunk.len().min(room);
            buf.extend_from_slice(&chunk[..take]);
        }
        let mut text = String::from_utf8_lossy(&buf).to_string();
        text = miyo_core::sensitive::redact_message_urls(&text);
        // 服务端错误体形如 {code, message}
        if let Ok(body) = serde_json::from_str::<serde_json::Value>(&text) {
            let code = body["code"].as_str().unwrap_or("INTERNAL");
            let message = body["message"].as_str().unwrap_or(text.trim());
            return Err(match code {
                "VALIDATION" => AppError::Validation(message.to_string()),
                "NOT_FOUND" => AppError::NotFound(message.to_string()),
                // 工具停用 / 鉴权失败：保持语义，MCP 层统一映射为
                // PERMISSION_DENIED（此前退化为 Connection → INTERNAL，
                // 同一停用状态报两种错误码）。
                "TOOL_DISABLED" | "UNAUTHORIZED" => {
                    AppError::Forbidden(format!("工具不可用：{message}"))
                }
                // 权限拒绝走 Forbidden：user_message 原样透传具体原因
                //（Connection 变体的 user_message 是固定文案，会吞掉等级说明）。
                "PERMISSION_DENIED" => AppError::Forbidden(message.to_string()),
                _ => AppError::Connection(format!("[{code}] {message}")),
            });
        }
        return Err(AppError::Connection(format!("请求失败：HTTP {status}")));
    }
    res.json::<T>()
        .await
        .map_err(|e| AppError::Validation(format!("响应解析失败：{e}")))
}
/// 默认数据目录（与 miyo-storage 一致：debug 构建 → Miyo-dev）。
pub fn default_data_dir() -> std::path::PathBuf {
    miyo_storage::db::data_dir()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::server::{build_router, AgentState};
    use miyo_storage::db::init_db;

    async fn spawn_server() -> (String, String) {
        let dir = std::env::temp_dir().join(format!("miyo-agent-cli-{}", Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let db = init_db(&dir.join("t.db")).await.unwrap();
        let token = "test-token".to_string();
        let state = AgentState::new(db.clone(), token.clone());
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move { axum::serve(listener, build_router(state)).await });
        (format!("http://{addr}"), token)
    }

    #[tokio::test]
    async fn client_roundtrip_save_and_list() {
        let (url, token) = spawn_server().await;
        let client = ControlClient::new(url, token);

        client.health().await.expect("探活");
        let saved = client
            .save_curl("curl https://api.example.com/ping?x=1", None, None, None)
            .await
            .expect("导入");
        assert_eq!(saved.path, "/ping");
        assert_eq!(saved.method, "GET");

        let projects = client.list_projects().await.expect("项目列表");
        assert_eq!(projects.len(), 1);
        let endpoints = client
            .list_endpoints(projects[0].id)
            .await
            .expect("接口列表");
        assert_eq!(endpoints.len(), 1);

        // 未知项目 → 服务端返回空列表（list 端点不校验项目存在性）
        let empty = client.list_endpoints(Uuid::new_v4()).await.expect("空列表");
        assert!(empty.is_empty());
    }

    #[tokio::test]
    async fn wrong_token_surfaces_unauthorized() {
        let (url, _token) = spawn_server().await;
        let client = ControlClient::new(url, "bad");
        let err = client.health().await.expect_err("应 401");
        assert!(matches!(err, AppError::Connection(_)));
    }
}
