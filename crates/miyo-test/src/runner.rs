//! 测试运行器（SPEC §17.2）：按配置执行单个接口的测试流程。
//!
//! 并发模型：`run_endpoint` 为单接口串行入口；`run_collection` 为集合入口，
//! worker 数恒为并发度，经原子计数器领任务，运行时变量表由
//! `tokio::sync::Mutex` 共享（锁仅在快照/回写瞬间持有，发送与断言不持锁）。

use std::collections::HashMap;
use std::sync::{
    atomic::{AtomicUsize, Ordering},
    Arc,
};

use miyo_core::model::{Endpoint, RequestSpec};
use miyo_http::client::{send_request, send_request_cancel, HttpResponseData, RequestSnapshot};
use serde_json::Value;
use tokio::sync::{mpsc, Mutex as AsyncMutex};
use uuid::Uuid;

use crate::assert::{evaluate, evaluate_javascript, Outcome};
use crate::config::TestSpec;
use crate::extract::extract_variables;

/// 步骤响应快照（JSON 安全，随 [`EndpointResult`] 序列化给前端）。
///
/// `body` 为响应全文（HTTP 层已按 20MB 上限截断并标记 `truncated`）；
/// IPC 预览截断（>2MB）与全文缓存由 miyo-tauri 命令层落地——与单请求
/// 流程同口径（`get_response_body` 按需取回），本结构不感知缓存。
/// Deserialize 供运行历史落库回读（scenario_runs.results_json）。
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct StepResponse {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: String,
    pub content_type: String,
    /// 毫秒（浮点，保留亚毫秒精度）。
    pub duration_ms: f64,
    pub size_bytes: usize,
    pub truncated: bool,
    /// 正文是否仅为 IPC 预览（命令层超限截断时置位）。
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub body_omitted: bool,
    /// 正文是否为历史落库截断版（64KB 上限；全文不可再取回，仅提示）。
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub history_truncated: bool,
    /// 实际发出形态（变量渲染 / 认证注入 / Cookie 回放后的最终值）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub request: Option<RequestSnapshot>,
}

impl StepResponse {
    fn from_resp(resp: &HttpResponseData) -> Self {
        StepResponse {
            status: resp.status,
            headers: resp.headers.clone(),
            body: resp.body_text(),
            content_type: resp.content_type(),
            duration_ms: resp.duration_ms,
            size_bytes: resp.size_bytes,
            truncated: resp.truncated,
            body_omitted: false,
            history_truncated: false,
            request: resp.request.clone(),
        }
    }
}

/// 单个接口的测试结果。
/// Deserialize 供运行历史落库回读（scenario_runs.results_json）。
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct EndpointResult {
    pub endpoint_id: Uuid,
    pub endpoint_name: String,
    pub method: String,
    pub path: String,
    pub ok: bool,
    pub status: Option<u16>,
    pub duration_ms: Option<f64>,
    /// 请求级错误（发送失败 / 配置错误）。
    pub request_error: Option<String>,
    /// 断言明细。
    pub outcomes: Vec<Outcome>,
    /// 本步提取到的变量（场景链路的时间线展示与调试用）。
    #[serde(default, skip_serializing_if = "HashMap::is_empty")]
    pub extracted: HashMap<String, String>,
    /// 实际发送的渲染后 URL（含变量替换）；配置错误未发送时为 None。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    /// 场景链路中的步骤位次（启用步骤 0-based）；单接口 / 集合运行为 None。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub step_index: Option<usize>,
    /// 该步因取消而中止（在途请求被 cancel 中止，区别于真实失败）。
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub cancelled: bool,
    /// 响应快照（发送成功时存在；failed_fast 无响应）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub response: Option<StepResponse>,
    /// 场景步骤执行状态（六态：success / failed / blocked / skipped /
    /// cancelled / 旧数据 None）。单接口 / 集合运行为 None。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub step_status: Option<String>,
    /// Blocked 原因（缺哪个变量、应产自哪一步）；仅 blocked 状态有值。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub blocked_reason: Option<String>,
    /// 循环步骤的已执行轮数（>1 时前端展示「×N」；非循环 / 单次为 None）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub loop_runs: Option<u32>,
    /// 执行阶段：None = 主步骤；"setup" / "teardown" = 生命周期步骤
    ///（随主结果一并落库，前端按阶段分组展示；旧历史行缺省 = 主步骤）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub phase: Option<String>,
    /// 步骤开始执行时刻（RFC3339；结果增强：请求时间追踪。旧历史行缺省）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub started_at: Option<String>,
    /// 重试日志（显式配置重试且发生重试时非空；最终结果 = 最后一次尝试）。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub retry_log: Vec<RetryAttempt>,
}

/// 一次重试尝试的记录（结果增强：重试追踪）。
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct RetryAttempt {
    /// 尝试序号（1-based；1 = 首次发送）。
    pub attempt: u32,
    /// 该次尝试的 HTTP 状态码（网络失败为 None）。
    pub status: Option<u16>,
    /// 该次尝试的错误（请求级）。
    pub error: Option<String>,
    /// 重试前等待毫秒（首次尝试为 0）。
    pub delay_ms: u64,
    /// 该次尝试耗时毫秒。
    pub duration_ms: Option<f64>,
}

/// 场景步骤执行状态常量（`EndpointResult.step_status`）。
pub mod step_status {
    pub const SUCCESS: &str = "success";
    pub const FAILED: &str = "failed";
    pub const BLOCKED: &str = "blocked";
    pub const SKIPPED: &str = "skipped";
    pub const CANCELLED: &str = "cancelled";
}

impl EndpointResult {
    fn failed_fast(
        id: Uuid,
        ep: &Endpoint,
        url: Option<String>,
        reason: impl Into<String>,
    ) -> Self {
        EndpointResult {
            endpoint_id: id,
            endpoint_name: ep.name.clone(),
            method: ep.method.to_string(),
            path: ep.path.clone(),
            ok: false,
            status: None,
            duration_ms: None,
            request_error: Some(reason.into()),
            outcomes: Vec::new(),
            extracted: HashMap::new(),
            url,
            step_index: None,
            cancelled: false,
            response: None,
            step_status: None,
            blocked_reason: None,
            loop_runs: None,
            phase: None,
            started_at: None,
            retry_log: Vec::new(),
        }
    }

    /// 派生执行状态：显式 `step_status` 优先；旧结果（无该字段）按
    /// cancelled / ok 推导，兼容历史 JSON 回读。
    pub fn effective_status(&self) -> &'static str {
        match self.step_status.as_deref() {
            Some(s) => match s {
                step_status::BLOCKED => step_status::BLOCKED,
                step_status::SKIPPED => step_status::SKIPPED,
                step_status::CANCELLED => step_status::CANCELLED,
                step_status::FAILED => step_status::FAILED,
                _ => step_status::SUCCESS,
            },
            None if self.cancelled => step_status::CANCELLED,
            None if self.ok => step_status::SUCCESS,
            None => step_status::FAILED,
        }
    }
}

/// 运行单个接口测试。
///
/// - `runtime_vars`：此前由 extract 得到的运行时变量，会被本轮 pre_request / extract
///   更新，并传递给后续接口（共享运行时上下文）。
///
/// 返回测试结果与原始响应。
pub async fn run_endpoint(
    ep: &Endpoint,
    url: &str,
    spec: &RequestSpec,
    runtime_vars: &mut HashMap<String, String>,
    timeout_ms: Option<u64>,
) -> (EndpointResult, Option<HttpResponseData>) {
    // 配置解析由 run_one 统一处理（含"无测试配置跳过"与"配置错误"语义）；
    // 运行时变量经互斥表访问（串行入口独占，集合入口多 worker 共享）。
    let shared = AsyncMutex::new(std::mem::take(runtime_vars));
    let (result, resp) = run_one(ep, url, spec, &shared, timeout_ms, None, false).await;
    *runtime_vars = shared.into_inner();
    (result, resp)
}

/// 单接口测试的可取消变体：`cancel` 触发时中止在途请求，结果标记
/// `cancelled = true`（测试用例单跑的「取消」按钮走这里）。
/// `force_send`：无断言也照常发送（用例 = 请求快照，发送本身就是目的）。
pub async fn run_endpoint_with_cancel(
    ep: &Endpoint,
    url: &str,
    spec: &RequestSpec,
    runtime_vars: &mut HashMap<String, String>,
    timeout_ms: Option<u64>,
    cancel: Option<&tokio_util::sync::CancellationToken>,
    force_send: bool,
) -> (EndpointResult, Option<HttpResponseData>) {
    let shared = AsyncMutex::new(std::mem::take(runtime_vars));
    let (result, resp) = run_one(ep, url, spec, &shared, timeout_ms, cancel, force_send).await;
    *runtime_vars = shared.into_inner();
    (result, resp)
}

/// 单接口四步核心（pre→send→assert→extract），运行时变量表由调用方提供：
///
/// - 锁只在快照/回写瞬间持有，网络发送与断言求值全程不持锁；
/// - 集合并发下多个 worker 共享同一张表：extract 按完成顺序合并，
///   强顺序依赖的链路请用 `concurrency=1`（等价串行）。
async fn run_one(
    ep: &Endpoint,
    url: &str,
    spec: &RequestSpec,
    runtime: &AsyncMutex<HashMap<String, String>>,
    timeout_ms: Option<u64>,
    cancel: Option<&tokio_util::sync::CancellationToken>,
    force_send: bool,
) -> (EndpointResult, Option<HttpResponseData>) {
    let config = match TestSpec::from_request_value(ep.request.tests.as_ref()) {
        Ok(c) => c,
        Err(reason) => {
            return (
                EndpointResult::failed_fast(
                    ep.id,
                    ep,
                    Some(url.to_string()),
                    format!("测试配置错误：{reason}"),
                ),
                None,
            );
        }
    };
    // force_send = true（测试用例执行）：无断言也照常发送并返回响应快照，
    // 「空配置跳过」只适用于接口断言集合的旧语义。
    if config.is_empty() && !force_send {
        return (
            EndpointResult {
                endpoint_id: ep.id,
                endpoint_name: ep.name.clone(),
                method: ep.method.to_string(),
                path: ep.path.clone(),
                ok: true,
                status: None,
                duration_ms: None,
                request_error: Some("无测试配置（跳过）".into()),
                outcomes: Vec::new(),
                extracted: HashMap::new(),
                url: Some(url.to_string()),
                step_index: None,
                cancelled: false,
                response: None,
                step_status: None,
                blocked_reason: None,
                loop_runs: None,
                phase: None,
                started_at: None,
                retry_log: Vec::new(),
            },
            None,
        );
    }
    run_one_core(ep, url, spec, config, runtime, timeout_ms, cancel).await
}

/// 四步核心（pre→send→assert→extract），测试配置由调用方给定：
/// 单接口路径读自 `endpoint.tests`；场景步骤传步骤级配置
///（即使为空也照常发送——场景步骤断言可选，发送本身不能跳过）。
///
/// `cancel` 触发时中止在途请求（`send_request_cancel`），本步结果标记
/// `cancelled = true`；仅取消单步语义，是否终止整轮由调用方判定。
async fn run_one_core(
    ep: &Endpoint,
    url: &str,
    spec: &RequestSpec,
    config: TestSpec,
    runtime: &AsyncMutex<HashMap<String, String>>,
    timeout_ms: Option<u64>,
    cancel: Option<&tokio_util::sync::CancellationToken>,
) -> (EndpointResult, Option<HttpResponseData>) {
    // 1. pre_request：快照→本地解析→回写（值支持 {{$timestamp}} 与已提取变量）。
    // 作用域内借用读锁（resolve_text 同步、无 await），免整表 clone。
    let mut injected = HashMap::with_capacity(config.pre_request.len());
    {
        let snapshot = runtime.lock().await;
        for p in &config.pre_request {
            injected.insert(p.name.clone(), resolve_text(&p.value, &snapshot));
        }
    }
    if !injected.is_empty() {
        runtime.lock().await.extend(injected);
    }

    // 2. 发送请求（带取消时中止在途请求，返回 AppError::Cancelled）。
    let sent = match cancel {
        Some(c) => send_request_cancel(ep.method, url, spec, timeout_ms, c).await,
        None => send_request(ep.method, url, spec, timeout_ms).await,
    };
    let resp = match sent {
        Ok(r) => r,
        Err(e) => {
            if matches!(e, miyo_core::AppError::Cancelled(_)) {
                let mut result =
                    EndpointResult::failed_fast(ep.id, ep, Some(url.to_string()), "请求已取消");
                result.cancelled = true;
                return (result, None);
            }
            return (
                EndpointResult::failed_fast(
                    ep.id,
                    ep,
                    Some(url.to_string()),
                    format!("请求失败：{}", e.user_message()),
                ),
                None,
            );
        }
    };

    // 3. 断言（expected 中的 {{变量}} 按快照解析；body 只解析一次复用）。
    let body_value: Option<Value> = serde_json::from_slice(resp.body.as_ref()).ok();
    // JS 沙箱断言（type=javascript）需 await 沙箱回传，故逐条循环而非 map。
    let mut outcomes: Vec<Outcome> = Vec::with_capacity(config.assertions.len());
    for a in &config.assertions {
        let resolved;
        let a: &crate::config::AssertionSpec = if needs_resolve(a) {
            // 同步解析借用读锁；沙箱调用前守卫随作用域释放。
            let snapshot = runtime.lock().await;
            resolved = resolve(a, &snapshot);
            &resolved
        } else {
            a
        };
        if a.r#type == "javascript" {
            outcomes.push(evaluate_javascript(a, &resp).await);
        } else {
            outcomes.push(evaluate(a, &resp, body_value.as_ref()));
        }
    }
    let ok = outcomes.iter().all(|o| o.passed);

    // 4. 提取变量（供后续接口使用）。
    let extracted: HashMap<String, String> =
        extract_variables(&config.extract, &resp, body_value.as_ref());
    if !extracted.is_empty() {
        runtime.lock().await.extend(extracted.clone());
    }

    (
        EndpointResult {
            endpoint_id: ep.id,
            endpoint_name: ep.name.clone(),
            method: ep.method.to_string(),
            path: ep.path.clone(),
            ok,
            status: Some(resp.status),
            duration_ms: Some(resp.duration_ms),
            request_error: None,
            outcomes,
            extracted,
            url: Some(url.to_string()),
            step_index: None,
            cancelled: false,
            response: Some(StepResponse::from_resp(&resp)),
            step_status: None,
            blocked_reason: None,
            loop_runs: None,
            phase: None,
            started_at: None,
            retry_log: Vec::new(),
        },
        Some(resp),
    )
}

/// 集合测试条目（调用方已渲染好 url/spec：变量只需解析一次）。
#[derive(Debug, Clone)]
pub struct CollectionItem {
    pub endpoint: Endpoint,
    pub url: String,
    pub spec: RequestSpec,
    /// 无断言也照常发送（测试用例批量执行 = 请求快照，发送本身是目的；
    /// 接口断言集合保持 false = 空配置跳过旧语义）。
    pub force_send: bool,
}

/// 集合测试选项。
#[derive(Debug, Clone, Default)]
pub struct CollectionOptions {
    /// 并发度（默认 5；1 = 严格串行，extract 按输入顺序传递）。
    pub concurrency: Option<usize>,
    /// 单接口超时毫秒数。
    pub timeout_ms: Option<u64>,
    /// 取消令牌；触发后 worker 停止领新任务。
    pub cancel: Option<tokio_util::sync::CancellationToken>,
}

/// 集合测试结果（results 与输入同序；取消时只含已完成项）。
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct CollectionResult {
    pub results: Vec<EndpointResult>,
    pub cancelled: bool,
}

/// 并发跑集合：固定 worker 池 + 原子计数器领任务 + mpsc 回传聚合。
///
/// 原来前端 N 次 IPC 逐个调 `test_endpoint`（N 次变量加载 + 串行等待）；
/// 现在一次 IPC 跑完整个集合，变量加载一次、发送按并发度并行、可取消。
pub async fn run_collection(
    items: Vec<CollectionItem>,
    runtime_vars: &mut HashMap<String, String>,
    options: &CollectionOptions,
    progress: Option<&(dyn Fn(usize, usize) + Send + Sync)>,
) -> CollectionResult {
    let total = items.len();
    if total == 0 {
        return CollectionResult {
            results: Vec::new(),
            cancelled: false,
        };
    }
    let concurrency = options.concurrency.unwrap_or(5).clamp(1, 64).min(total);
    let runtime = Arc::new(AsyncMutex::new(std::mem::take(runtime_vars)));
    let items = Arc::new(items);
    let next = Arc::new(AtomicUsize::new(0));
    let cancel = options.cancel.clone();
    let timeout_ms = options.timeout_ms;

    let (tx, mut rx) = mpsc::channel::<(usize, EndpointResult)>(concurrency * 2);
    for _ in 0..concurrency {
        let tx = tx.clone();
        let next = next.clone();
        let items = items.clone();
        let runtime = runtime.clone();
        let cancel = cancel.clone();
        tokio::spawn(async move {
            loop {
                if cancel.as_ref().is_some_and(|c| c.is_cancelled()) {
                    break;
                }
                let idx = next.fetch_add(1, Ordering::Relaxed);
                if idx >= items.len() {
                    break;
                }
                let item = &items[idx];
                let (result, _) = run_one(
                    &item.endpoint,
                    &item.url,
                    &item.spec,
                    &runtime,
                    timeout_ms,
                    cancel.as_ref(),
                    item.force_send,
                )
                .await;
                if tx.send((idx, result)).await.is_err() {
                    break;
                }
            }
        });
    }
    drop(tx);

    let mut ordered: Vec<Option<EndpointResult>> = (0..total).map(|_| None).collect();
    let mut done = 0usize;
    while let Some((idx, result)) = rx.recv().await {
        ordered[idx] = Some(result);
        done += 1;
        if let Some(cb) = progress {
            cb(done, total);
        }
    }
    let results: Vec<EndpointResult> = ordered.into_iter().flatten().collect();

    // 回写合并后的运行时变量（extract 成果保留给调用方后续使用）。
    let merged = Arc::try_unwrap(runtime)
        .map(|m| m.into_inner())
        .unwrap_or_default();
    *runtime_vars = merged;

    CollectionResult {
        results,
        cancelled: cancel.as_ref().is_some_and(|c| c.is_cancelled()),
    }
}

/// 场景步骤输入：URL / 规格保留**渲染前模板**（执行期用 runtime 二次渲染，
/// 前步提取的变量即可成为后续请求的入参），提取与断言为步骤级配置
/// （不读 `endpoint.tests`）。
///
/// `enabled = false` 的禁用步骤同样进入 runner：产出 skipped 结果行
/// （不发送请求），结果面板得以完整呈现「为什么这一步没跑」。
/// `condition` / `loop` / `wait_ms` / `parallel` 为阶段三执行控制
///（条件跳过 / 轮询循环 / 限速等待 / 相邻并行批）。
#[derive(Debug, Clone, serde::Serialize)]
pub struct ScenarioStepInput {
    pub endpoint: Endpoint,
    pub url_template: String,
    pub spec_template: RequestSpec,
    pub extract: Vec<crate::config::ExtractSpec>,
    pub assertions: Vec<crate::config::AssertionSpec>,
    pub enabled: bool,
    /// 执行条件（不满足 → skipped，不发送；None = 无条件）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub condition: Option<crate::config::StepCondition>,
    /// 循环配置（count / while；None = 单次）。
    #[serde(default, rename = "loop", skip_serializing_if = "Option::is_none")]
    pub r#loop: Option<crate::config::StepLoop>,
    /// 执行前等待毫秒（0..=60_000）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wait_ms: Option<u64>,
    /// 与相邻 parallel 步骤成批并发（≥2 连续标记才成批）。
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub parallel: bool,
    /// 步骤重试策略（显式配置才启用；None = 不重试）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub retry: Option<miyo_core::model::StepRetry>,
    /// Java 方法调用定义（Some = Java 步骤；endpoint 为合成虚拟端点）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub java_invocation: Option<miyo_core::model::ScenarioJavaInvocation>,
}

/// 场景进度快照（回调参数）。
///
/// 进度分两半：`done` 是本步之前的已完成步数，`step` 是本步（进入时不含结果，
/// 结束 / 失败 / 取消时带上该步结果）——前端据此在等待网络期间就渲染
/// 「第 N 步 · 执行中 · 已发出请求」，而不是只看到一根 0%→100% 的进度条。
/// 并行批内多步同时在途：`done` 语义退化为「该步位次」（前端按 step_index
/// 映射结果行，不依赖 done 的单调性）。
#[derive(Debug, Clone)]
pub struct ScenarioProgress<'a> {
    /// 已完成步数（0-based 位次）；并行批的进入事件为该步位次。
    pub done: usize,
    pub total: usize,
    /// 本步结果：进入本步时为 `None`，本步结束后为 `Some`。
    pub step: Option<&'a EndpointResult>,
    /// 本步渲染后实际发出的 URL（进入本步时已可确定）。
    pub url: Option<&'a str>,
    /// 执行阶段（"main" = 主步骤；"setup" / "teardown" = 生命周期——
    /// done / total 按该阶段内位次计）。生命周期实时进度由
    /// [`run_scenario_lifecycle`] 的 setup / teardown 阶段回调发出。
    pub phase: &'a str,
}

impl<'a> ScenarioProgress<'a> {
    /// 主步骤进度（phase = "main"；既有调用方的简写）。
    fn main(
        done: usize,
        total: usize,
        step: Option<&'a EndpointResult>,
        url: Option<&'a str>,
    ) -> Self {
        ScenarioProgress {
            done,
            total,
            step,
            url,
            phase: "main",
        }
    }
}

/// Java 步骤执行请求（runner 发给注入的执行器；执行器由调用方构造，
/// 持有 DB / Runtime 客户端访问，runner 本身不依赖存储层）。
#[derive(Debug, Clone)]
pub struct JavaStepRequest {
    pub java_project_id: uuid::Uuid,
    pub class_name: String,
    pub method_id: String,
    /// 渲染后的参数 JSON 数组。
    pub arguments: serde_json::Value,
    pub timeout_ms: Option<u64>,
}

/// Java 步骤执行结果（协议无关的执行器回执；status 取
/// miyo_java::InvocationStatus 的序列化字符串）。
#[derive(Debug, Clone)]
pub struct JavaStepResponse {
    pub status: String,
    pub result: Option<serde_json::Value>,
    pub exception: Option<serde_json::Value>,
    pub duration_ms: Option<f64>,
}

/// Java 步骤执行器：`JavaStepRequest -> JavaStepResponse`（Err = 链路级失败，
/// 如 Runtime 不可达 / 项目配置缺失）。
pub type JavaInvokeFn = dyn Fn(
        JavaStepRequest,
    ) -> std::pin::Pin<
        Box<dyn std::future::Future<Output = Result<JavaStepResponse, String>> + Send>,
    > + Send
    + Sync;

/// 场景运行选项。
#[derive(Clone, Default)]
pub struct ScenarioOptions {
    pub timeout_ms: Option<u64>,
    pub cancel: Option<tokio_util::sync::CancellationToken>,
    /// 失败即停：某步请求失败或断言不过时，不再执行后续步骤。
    pub stop_on_failure: bool,
    /// Java 步骤执行器（None 时 Java 步骤直接 failed：未接通调试能力）。
    pub java_invoke: Option<std::sync::Arc<JavaInvokeFn>>,
    /// 场景级变量模板。运行开始时按顺序求值一次（已有同名键不覆盖），
    /// 写入本次运行变量池，后续步骤用 `{{name}}` 复用同一个值。
    pub run_variables: Vec<miyo_core::model::ScenarioVariable>,
}

impl std::fmt::Debug for ScenarioOptions {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ScenarioOptions")
            .field("timeout_ms", &self.timeout_ms)
            .field("stop_on_failure", &self.stop_on_failure)
            .field("has_cancel", &self.cancel.is_some())
            .field("has_java_invoke", &self.java_invoke.is_some())
            .finish()
    }
}

/// 场景运行结果。
#[derive(Debug, serde::Serialize)]
pub struct ScenarioRunResult {
    pub results: Vec<EndpointResult>,
    /// 因取消而中止（未跑完剩余步骤）。
    pub cancelled: bool,
    /// 因失败即停而中止（results 末步即失败步）。
    pub stopped_on_failure: bool,
    /// 全部步骤结束后的运行时变量（链路产物；含环境静态变量的兜底值）。
    pub variables: HashMap<String, String>,
    /// 每步执行前的 runtime 快照（与 results 同位序）：重跑失败步骤时作为
    /// 初始变量回传，重建当时的链路上下文。随 IPC 下发、不落运行历史。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub vars_snapshots: Vec<HashMap<String, String>>,
    /// 运行前预检警告：执行期仍未定义（环境 / 项目 / 全局 / 前步提取都
    /// 覆盖不到）的变量引用，渲染时按字面量保留。每项如
    /// `"第 2 步：{{payableAmount}} 未定义"`。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<String>,
    /// Setup 步骤结果（生命周期；主步骤之前执行，提取产物流入主步骤）。
    /// 失败 → 主步骤全部 skipped（Teardown 仍执行）。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub setup_results: Vec<EndpointResult>,
    /// Teardown 步骤结果（生命周期；主步骤结束后执行——失败 / 超时 / 取消
    /// 时尽可能执行）。清理失败单独记录，不影响主步骤成败统计。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub teardown_results: Vec<EndpointResult>,
}

/// 一次运行共享的可变执行状态（runtime / 类型层 / 丢失变量 / 最近状态码）。
/// 每次运行独立构造——执行上下文隔离；并行批内多任务共享同一份（提取按
/// 完成序合并）。
struct SharedRunState {
    runtime: AsyncMutex<HashMap<String, String>>,
    typed: AsyncMutex<HashMap<String, serde_json::Value>>,
    lost: AsyncMutex<std::collections::HashSet<String>>,
    last_status: AsyncMutex<Option<u16>>,
}

/// 单步结果行 + 并行批任务与主循环间的事件。
enum BatchMsg {
    /// 已进入发送阶段（渲染后 URL 确定；进度面板显示「执行中」）。
    Enter { pos: usize, url: String },
    /// 该步执行完毕。
    Done {
        pos: usize,
        result: Box<EndpointResult>,
    },
}

/// 步骤循环的执行信息（结果行聚合展示「×N」）。
fn with_loop_runs(mut r: EndpointResult, rounds: u32) -> EndpointResult {
    if rounds > 1 {
        r.loop_runs = Some(rounds);
    }
    r
}

/// 禁用步骤的占位结果行（skipped；不发送请求）。
fn skipped_result(step: &ScenarioStepInput, idx: usize, reason: &str) -> EndpointResult {
    EndpointResult {
        endpoint_id: step.endpoint.id,
        endpoint_name: step.endpoint.name.clone(),
        method: step.endpoint.method.to_string(),
        path: step.endpoint.path.clone(),
        ok: false,
        status: None,
        duration_ms: None,
        request_error: Some(reason.to_string()),
        outcomes: Vec::new(),
        extracted: HashMap::new(),
        url: None,
        step_index: Some(idx),
        cancelled: false,
        response: None,
        step_status: Some(step_status::SKIPPED.to_string()),
        blocked_reason: None,
        loop_runs: None,
        phase: None,
        started_at: None,
        retry_log: Vec::new(),
    }
}

/// Blocked 占位结果行（依赖失败步骤产出的变量；不发送请求）。
fn blocked_result(step: &ScenarioStepInput, idx: usize, reason: String) -> EndpointResult {
    EndpointResult {
        endpoint_id: step.endpoint.id,
        endpoint_name: step.endpoint.name.clone(),
        method: step.endpoint.method.to_string(),
        path: step.endpoint.path.clone(),
        ok: false,
        status: None,
        duration_ms: None,
        request_error: None,
        outcomes: Vec::new(),
        extracted: HashMap::new(),
        url: None,
        step_index: Some(idx),
        cancelled: false,
        response: None,
        step_status: Some(step_status::BLOCKED.to_string()),
        blocked_reason: Some(reason),
        loop_runs: None,
        phase: None,
        started_at: None,
        retry_log: Vec::new(),
    }
}

/// 条件的可读化文本（skipped 原因 / 预检提示用）。
fn condition_text(c: &crate::config::StepCondition) -> String {
    let target = match c.source.as_str() {
        "prevStatus" => "上一步状态码".to_string(),
        "response.status" => "本轮状态码".to_string(),
        "response.body" => format!("响应体 {}", c.expression.as_deref().unwrap_or("")),
        "response.header" => format!("响应头 {}", c.expression.as_deref().unwrap_or("")),
        _ => format!("变量 {{{{{}}}}}", c.name.trim()),
    };
    let expected = c
        .value
        .as_ref()
        .map(|v| match v {
            serde_json::Value::String(s) => s.clone(),
            other => other.to_string(),
        })
        .unwrap_or_default();
    let op = c.op.as_str();
    match c.op.as_str() {
        "exists" | "not_exists" | "empty" | "not_empty" => format!("{target} {op}"),
        _ => format!("{target} {op} {expected}"),
    }
}

/// 求值执行条件：`source = var` 对运行时变量（缺变量按 not_exists 语义），
/// `source = prevStatus` 对最近一个已执行步骤的状态码，
/// `source = response.status / response.body / response.header` 对传入的
/// 本轮响应求值（while 循环每轮结束传入该轮响应；执行条件阶段传 None）。
/// 复用断言的值级比较。
fn eval_condition(
    c: &crate::config::StepCondition,
    vars: &HashMap<String, String>,
    prev_status: Option<u16>,
    last_response: Option<&StepResponse>,
) -> bool {
    let actual: Option<serde_json::Value> = match c.source.as_str() {
        "prevStatus" => prev_status.map(|s| serde_json::Value::Number(s.into())),
        "response.status" => last_response.map(|r| serde_json::Value::Number(r.status.into())),
        "response.header" => {
            let name = c.expression.as_deref().unwrap_or_default().trim();
            last_response.and_then(|r| {
                r.headers
                    .iter()
                    .find(|(k, _)| k.eq_ignore_ascii_case(name))
                    .map(|(_, v)| serde_json::Value::String(v.clone()))
            })
        }
        "response.body" => {
            let path = c.expression.as_deref().unwrap_or_default().trim();
            last_response.and_then(|r| {
                let json = serde_json::from_str::<serde_json::Value>(&r.body).ok();
                crate::extract::extract_body_json_typed(json.as_ref(), path)
            })
        }
        _ => vars
            .get(c.name.trim())
            .map(|v| serde_json::Value::String(v.clone())),
    };
    let expected = c.value.clone().unwrap_or(serde_json::Value::Null);
    crate::assert::compare_values(&c.op, actual, &expected).is_ok()
}

/// 可取消的睡眠：返回 false = 等待期间被取消。
async fn sleep_cancellable(ms: u64, cancel: Option<&tokio_util::sync::CancellationToken>) -> bool {
    if ms == 0 {
        return true;
    }
    let dur = std::time::Duration::from_millis(ms);
    match cancel {
        Some(c) => {
            tokio::select! {
                _ = tokio::time::sleep(dur) => true,
                _ = c.cancelled() => false,
            }
        }
        None => {
            tokio::time::sleep(dur).await;
            true
        }
    }
}

/// 收集一个步骤全部模板里的变量引用（URL + 规格 + Body + 断言期望值）。
fn step_var_refs(step: &ScenarioStepInput) -> Vec<String> {
    let mut refs = miyo_core::collect_var_refs(&step.url_template);
    for kv in step
        .spec_template
        .params
        .iter()
        .chain(step.spec_template.headers.iter())
        .chain(step.spec_template.path_variables.iter())
    {
        refs.extend(miyo_core::collect_var_refs(&kv.key));
        refs.extend(miyo_core::collect_var_refs(&kv.value));
    }
    // Body 各变体的文本模板（与 render 的覆盖面对齐）。
    match &step.spec_template.body {
        miyo_core::model::BodySpec::None => {}
        miyo_core::model::BodySpec::Json { raw } | miyo_core::model::BodySpec::Text { raw } => {
            refs.extend(miyo_core::collect_var_refs(raw));
        }
        miyo_core::model::BodySpec::UrlEncoded { fields } => {
            for f in fields {
                refs.extend(miyo_core::collect_var_refs(&f.key));
                refs.extend(miyo_core::collect_var_refs(&f.value));
            }
        }
        miyo_core::model::BodySpec::Multipart { fields } => {
            for f in fields {
                refs.extend(miyo_core::collect_var_refs(&f.key));
                refs.extend(miyo_core::collect_var_refs(&f.value));
            }
        }
        miyo_core::model::BodySpec::GraphQL { spec } => {
            refs.extend(miyo_core::collect_var_refs(&spec.query));
            refs.extend(miyo_core::collect_var_refs(&spec.variables));
        }
        miyo_core::model::BodySpec::Binary { path } => {
            refs.extend(miyo_core::collect_var_refs(path));
        }
        miyo_core::model::BodySpec::Grpc { spec } => {
            refs.extend(miyo_core::collect_var_refs(&spec.service));
            refs.extend(miyo_core::collect_var_refs(&spec.method));
            refs.extend(miyo_core::collect_var_refs(&spec.message));
        }
    }
    // 循环条件也参与引用（Blocked 判定 / 预检覆盖）。
    if let Some(l) = &step.r#loop {
        if let Some(wc) = &l.while_condition {
            refs.extend(miyo_core::collect_var_refs(&wc.name));
        }
    }
    for a in &step.assertions {
        if let Some(serde_json::Value::String(s)) = &a.expected {
            refs.extend(miyo_core::collect_var_refs(s));
        }
    }
    refs.sort();
    refs.dedup();
    refs
}

/// 把场景变量模板求值一次并写入运行时变量池。
///
/// 已有同名键（环境、数据集行、重跑快照）保留原值。内置变量名（`$uuid` 等）
/// 不作为用户变量写入，避免冻住内置变量本身。空名跳过。
/// 按声明顺序求值，后面的模板可以引用前面刚写入的值。
pub fn bind_run_variables(
    runtime: &mut HashMap<String, String>,
    vars: &[miyo_core::model::ScenarioVariable],
) {
    for v in vars {
        let name = v.name.trim();
        if name.is_empty() || miyo_core::is_known_builtin(name) {
            continue;
        }
        if runtime.contains_key(name) {
            continue;
        }
        let value = miyo_core::resolve_variables(&v.value, runtime);
        runtime.insert(name.to_string(), value);
    }
}

/// 运行前预检：逐步找「执行到该步时仍无来源」的变量引用（环境静态变量 /
/// 前步提取都覆盖不到）。这些引用渲染时按字面量保留，不阻断执行——
/// 报告给前端做非阻断提示。场景运行变量名计入已有来源。
fn undefined_var_warnings(
    steps: &[ScenarioStepInput],
    base_vars: &HashMap<String, String>,
    run_variables: &[miyo_core::model::ScenarioVariable],
) -> Vec<String> {
    let mut warnings = Vec::new();
    let mut available: std::collections::HashSet<String> = base_vars.keys().cloned().collect();
    for v in run_variables {
        let name = v.name.trim();
        if !name.is_empty() && !miyo_core::is_known_builtin(name) {
            available.insert(name.to_string());
        }
    }
    for (idx, step) in steps.iter().enumerate() {
        if !step.enabled {
            continue;
        }
        let mut missing: Vec<String> = Vec::new();
        for r in step_var_refs(step) {
            // 条件引用的变量允许「不存在」语义（exists / not_exists），
            // 其余仍按未定义告警。
            let is_cond_var = step
                .condition
                .as_ref()
                .is_some_and(|c| c.source == "var" && c.name.trim() == r)
                || step.r#loop.as_ref().is_some_and(|l| {
                    l.while_condition
                        .as_ref()
                        .is_some_and(|c| c.source == "var" && c.name.trim() == r)
                });
            if is_cond_var {
                continue;
            }
            if !available.contains(&r) && !missing.contains(&r) {
                missing.push(r);
            }
        }
        if !missing.is_empty() {
            let list = missing
                .iter()
                .map(|m| format!("{{{{{m}}}}}"))
                .collect::<Vec<_>>()
                .join("、");
            warnings.push(format!(
                "第 {} 步（{}）：{list} 未定义，将按字面量发送",
                idx + 1,
                step.endpoint.name
            ));
        }
        // 本步的提取产出对后续步可见（无论本步成败——预检只看静态来源）。
        for e in &step.extract {
            available.insert(e.name.clone());
        }
    }
    warnings
}

/// 单轮发送（渲染 → scheme 校验 → 发送 / 断言 / 提取 → 簿记）。
///
/// 每轮用最新的 runtime / 类型层快照渲染——while 轮询里上一轮提取的值
/// 当轮即可参与条件求值与下一轮渲染。
#[allow(clippy::too_many_arguments)]
async fn send_round(
    step: &ScenarioStepInput,
    pos: usize,
    shared: &SharedRunState,
    options: &ScenarioOptions,
    emit_enter: Option<&(dyn Fn(String) + Send + Sync)>,
) -> EndpointResult {
    // 渲染输入借用读锁（resolve / render 同步、无 await），免整表 clone。
    let (url, spec) = {
        let render_vars = shared.runtime.lock().await;
        let typed_snapshot = shared.typed.lock().await;
        let url = miyo_core::resolve_variables(&step.url_template, &render_vars);
        let spec = miyo_core::render_spec_typed(&step.spec_template, &render_vars, &typed_snapshot);
        (url, spec)
    };
    let config = TestSpec {
        pre_request: Vec::new(),
        extract: step.extract.clone(),
        assertions: step.assertions.clone(),
    };
    // Java 步骤：不走 HTTP 引擎（无 scheme 校验），调用注入的执行器，
    // 返回值 JSON 作为「响应体」进入同一套断言 / 提取管线。
    if step.endpoint.method.is_java() {
        return java_round(step, pos, shared, options, emit_enter, &config, url, spec).await;
    }
    // scheme 白名单（对齐 execute_request：仅 http/https），防变量替换
    // 把 scheme / host 换成任意协议。
    let scheme_ok = {
        let lower = url.to_ascii_lowercase();
        lower.starts_with("http://") || lower.starts_with("https://")
    };
    if !scheme_ok {
        let mut r = EndpointResult::failed_fast(
            step.endpoint.id,
            &step.endpoint,
            Some(url.clone()),
            format!("URL 仅支持 http/https 协议：{url}"),
        );
        r.step_index = Some(pos);
        r.step_status = Some(step_status::FAILED.to_string());
        let mut lost = shared.lost.lock().await;
        for e in &step.extract {
            lost.insert(e.name.clone());
        }
        return r;
    }
    // 进入本步：先报「已发出」（实际 URL 已确定），让前端在等待网络期间
    // 就能展示正在跑哪一步、打到哪个地址。循环只在首轮报（避免刷屏）。
    if let Some(cb) = emit_enter {
        cb(url.clone());
    }
    let step_timeout = step.endpoint.request.timeout_ms.or(options.timeout_ms);
    let (mut result, _) = run_one_core(
        &step.endpoint,
        &url,
        &spec,
        config,
        &shared.runtime,
        step_timeout,
        options.cancel.as_ref(),
    )
    .await;
    result.step_index = Some(pos);
    result.step_status = Some(if result.cancelled {
        step_status::CANCELLED.to_string()
    } else if result.ok {
        step_status::SUCCESS.to_string()
    } else {
        step_status::FAILED.to_string()
    });
    // 簿记：最近状态码（prevStatus 条件源）+ 失败步提取名进丢失集合 +
    // 成功步 body 提取进类型层。
    if let Some(st) = result.status {
        *shared.last_status.lock().await = Some(st);
    }
    if !result.ok {
        let mut lost = shared.lost.lock().await;
        for e in &step.extract {
            lost.insert(e.name.clone());
        }
    } else {
        let body_value: Option<serde_json::Value> = result
            .response
            .as_ref()
            .and_then(|r| serde_json::from_str(&r.body).ok());
        if let Some(body) = body_value {
            let mut t = shared.typed.lock().await;
            for e in &step.extract {
                if let Some(v) = crate::extract::extract_body_json_typed(Some(&body), &e.path) {
                    if !matches!(v, serde_json::Value::String(_)) {
                        t.insert(e.name.clone(), v);
                    }
                }
            }
        }
    }
    result
}

/// Java 步骤单轮执行：渲染参数（已在 send_round 完成）→ 调用注入的执行器
/// → 合成响应（status 200/500，body = 返回值 JSON）→ 与 HTTP 步骤共用
/// 断言 / 提取管线。
///
/// 取消：`tokio::select!` 监听取消令牌——取消即丢弃在途调用 future（连接
/// 关闭；目标方法是否停止取决于协作式中断，语义与 SDK 文档一致）。
#[allow(clippy::too_many_arguments)]
async fn java_round(
    step: &ScenarioStepInput,
    pos: usize,
    shared: &SharedRunState,
    options: &ScenarioOptions,
    emit_enter: Option<&(dyn Fn(String) + Send + Sync)>,
    config: &TestSpec,
    url: String,
    spec: miyo_core::model::RequestSpec,
) -> EndpointResult {
    let java = match &step.java_invocation {
        Some(j) => j,
        None => {
            let mut r = EndpointResult::failed_fast(
                step.endpoint.id,
                &step.endpoint,
                Some(url.clone()),
                "步骤声明为 JAVA 方法但缺少 java_invocation 定义",
            );
            r.step_index = Some(pos);
            r.step_status = Some(step_status::FAILED.to_string());
            return r;
        }
    };
    if let Some(cb) = emit_enter {
        cb(url.clone());
    }

    // 渲染后的参数：spec.body.Json.raw（变量已替换、类型层已还原数字）。
    let args: serde_json::Value = match &spec.body {
        miyo_core::model::BodySpec::Json { raw } if !raw.trim().is_empty() => {
            serde_json::from_str(raw).unwrap_or_else(
                |e| serde_json::json!({ "__args_error": format!("参数 JSON 解析失败：{e}") }),
            )
        }
        _ => serde_json::Value::Array(Vec::new()),
    };
    if let Some(err) = args.get("__args_error").and_then(|v| v.as_str()) {
        let mut r = EndpointResult::failed_fast(
            step.endpoint.id,
            &step.endpoint,
            Some(url.clone()),
            err.to_string(),
        );
        r.step_index = Some(pos);
        r.step_status = Some(step_status::FAILED.to_string());
        let mut lost = shared.lost.lock().await;
        for e in &step.extract {
            lost.insert(e.name.clone());
        }
        return r;
    }

    use tokio_util::bytes::Bytes;
    let wall = std::time::Instant::now();
    let started_at = chrono::Utc::now().to_rfc3339();

    // 无执行器（能力未接通）→ failed。
    let Some(hook) = options.java_invoke.clone() else {
        let mut r = EndpointResult::failed_fast(
            step.endpoint.id,
            &step.endpoint,
            Some(url.clone()),
            "Java 调试插件未启用（请在插件管理中安装并启用 Java 方法调试插件）",
        );
        r.step_index = Some(pos);
        r.step_status = Some(step_status::FAILED.to_string());
        r.started_at = Some(started_at);
        let mut lost = shared.lost.lock().await;
        for e in &step.extract {
            lost.insert(e.name.clone());
        }
        return r;
    };

    let request = JavaStepRequest {
        java_project_id: java.java_project_id,
        class_name: java.class_name.clone(),
        method_id: java.method_id.clone(),
        arguments: args,
        timeout_ms: java.timeout_ms.or(step.endpoint.request.timeout_ms),
    };
    // 取消优先：取消即中止等待（丢弃在途调用）。
    let outcome = match options.cancel.as_ref() {
        Some(cancel) => {
            let fut = hook(request);
            tokio::select! {
                biased;
                _ = cancel.cancelled() => Err("运行被取消".to_string()),
                resp = fut => resp,
            }
        }
        None => hook(request).await,
    };
    let wall_ms = wall.elapsed().as_secs_f64() * 1000.0;

    let (resp_data, step_status_value, request_error) = match outcome {
        Ok(resp) => {
            let ok = resp.status == "success";
            let body = resp
                .result
                .as_ref()
                .map(|v| v.to_string())
                .unwrap_or_else(|| "null".to_string());
            let err = resp.exception.as_ref().map(|e| {
                let t = e
                    .get("exception_type")
                    .and_then(|v| v.as_str())
                    .unwrap_or("Exception");
                let m = e
                    .get("message")
                    .and_then(|v| v.as_str())
                    .unwrap_or_default();
                format!("方法抛出异常 {t}：{m}")
            });
            let data = miyo_http::client::HttpResponseData {
                status: if ok { 200 } else { 500 },
                headers: Vec::new(),
                body: Bytes::from(body),
                duration_ms: resp.duration_ms.unwrap_or(wall_ms),
                size_bytes: 0,
                cookies: Vec::new(),
                truncated: false,
                request: None,
            };
            let status_value = match resp.status.as_str() {
                "success" => step_status::SUCCESS,
                "cancelled" => step_status::CANCELLED,
                _ => step_status::FAILED,
            };
            (data, status_value, err)
        }
        Err(reason) => {
            let data = miyo_http::client::HttpResponseData {
                status: 503,
                headers: Vec::new(),
                body: Bytes::from(reason.clone()),
                duration_ms: wall_ms,
                size_bytes: 0,
                cookies: Vec::new(),
                truncated: false,
                request: None,
            };
            (
                data,
                step_status::FAILED,
                Some(format!("Java Runtime 调用失败：{reason}")),
            )
        }
    };

    let body_value: Option<serde_json::Value> =
        serde_json::from_slice(resp_data.body.as_ref()).ok();
    let mut outcomes: Vec<Outcome> = Vec::with_capacity(config.assertions.len());
    for a in &config.assertions {
        let resolved;
        let a: &crate::config::AssertionSpec = if needs_resolve(a) {
            let snapshot = shared.runtime.lock().await;
            resolved = resolve(a, &snapshot);
            &resolved
        } else {
            a
        };
        if a.r#type == "javascript" {
            outcomes.push(crate::assert::evaluate_javascript(a, &resp_data).await);
        } else {
            outcomes.push(crate::assert::evaluate(a, &resp_data, body_value.as_ref()));
        }
    }
    let ok = outcomes.iter().all(|o| o.passed) && step_status_value == step_status::SUCCESS;

    // 提取 + 簿记（与 send_round HTTP 分支同口径）。
    let extracted: HashMap<String, String> =
        crate::extract::extract_variables(&config.extract, &resp_data, body_value.as_ref());
    if !extracted.is_empty() {
        shared.runtime.lock().await.extend(extracted.clone());
    }
    let success = step_status_value == step_status::SUCCESS;
    if !success {
        let mut lost = shared.lost.lock().await;
        for e in &step.extract {
            lost.insert(e.name.clone());
        }
    } else if let Some(body) = &body_value {
        let mut t = shared.typed.lock().await;
        for e in &step.extract {
            if let Some(v) = crate::extract::extract_body_json_typed(Some(body), &e.path) {
                if !matches!(v, serde_json::Value::String(_)) {
                    t.insert(e.name.clone(), v);
                }
            }
        }
    }
    if success || step_status_value == step_status::FAILED {
        *shared.last_status.lock().await = Some(if success { 200 } else { 500 });
    }

    EndpointResult {
        endpoint_id: step.endpoint.id,
        endpoint_name: step.endpoint.name.clone(),
        method: step.endpoint.method.to_string(),
        path: step.endpoint.path.clone(),
        ok,
        status: Some(resp_data.status),
        duration_ms: Some(resp_data.duration_ms),
        request_error,
        outcomes,
        extracted,
        url: Some(url),
        step_index: Some(pos),
        cancelled: step_status_value == step_status::CANCELLED,
        response: Some(StepResponse {
            status: resp_data.status,
            headers: Vec::new(),
            body: String::from_utf8_lossy(&resp_data.body).to_string(),
            content_type: "application/json".to_string(),
            duration_ms: resp_data.duration_ms,
            size_bytes: resp_data.size_bytes,
            truncated: resp_data.truncated,
            body_omitted: false,
            history_truncated: false,
            request: None,
        }),
        step_status: Some(step_status_value.to_string()),
        blocked_reason: None,
        loop_runs: None,
        phase: None,
        started_at: Some(started_at),
        retry_log: Vec::new(),
    }
}

/// 单步执行管线：Blocked 判定 → 执行条件 → 等待 → 循环（或单次）发送。
///
/// 结果自描述（step_index / step_status / loop_runs）；失败步的提取名、
/// 成功步的类型值、最近状态码的簿记都在此收口——串行与并行批共用。
async fn execute_step(
    step: &ScenarioStepInput,
    pos: usize,
    shared: &SharedRunState,
    options: &ScenarioOptions,
    emit_enter: &(dyn Fn(String) + Send + Sync),
) -> EndpointResult {
    // ---- Blocked 判定：缺失变量产自失败 / Blocked / Skipped 步骤时不发送 ----
    // 借用读锁（filter 同步），守卫随作用域释放，避免与下文 lost 写锁互踩。
    let prev_status = *shared.last_status.lock().await;
    let blocked: Vec<String> = {
        let render_vars = shared.runtime.lock().await;
        let lost = shared.lost.lock().await;
        step_var_refs(step)
            .into_iter()
            .filter(|r| !render_vars.contains_key(r) && lost.contains(r))
            .collect()
    };
    if !blocked.is_empty() {
        let list = blocked
            .iter()
            .map(|m| format!("{{{{{m}}}}}"))
            .collect::<Vec<_>>()
            .join("、");
        let mut lostg = shared.lost.lock().await;
        for e in &step.extract {
            lostg.insert(e.name.clone());
        }
        return blocked_result(
            step,
            pos,
            format!("依赖的变量 {list} 因前序步骤失败 / 跳过而缺失"),
        );
    }

    // ---- 执行条件：不满足 → skipped（不发请求；不算失败，不触发失败即停）----
    if let Some(cond) = &step.condition {
        if !cond.is_valid() {
            let mut r = EndpointResult::failed_fast(
                step.endpoint.id,
                &step.endpoint,
                None,
                "执行条件配置无效（source / name / op 组合不合法）",
            );
            r.step_index = Some(pos);
            r.step_status = Some(step_status::FAILED.to_string());
            let mut lostg = shared.lost.lock().await;
            for e in &step.extract {
                lostg.insert(e.name.clone());
            }
            return r;
        }
        if !eval_condition(cond, &*shared.runtime.lock().await, prev_status, None) {
            let mut lostg = shared.lost.lock().await;
            for e in &step.extract {
                lostg.insert(e.name.clone());
            }
            return skipped_result(step, pos, &format!("条件不满足：{}", condition_text(cond)));
        }
    }

    // 步骤墙钟起点：耗时含执行前等待与轮间隔（限速是步骤的真实成本）。
    let wall = std::time::Instant::now();
    // ---- 执行前等待（限速 / 等待上游就绪；可取消）----
    if let Some(w) = step.wait_ms {
        if !sleep_cancellable(
            w.min(crate::config::StepLoop::MAX_INTERVAL_MS),
            options.cancel.as_ref(),
        )
        .await
        {
            let mut r = EndpointResult::failed_fast(
                step.endpoint.id,
                &step.endpoint,
                None,
                "等待期间运行被取消",
            );
            r.step_index = Some(pos);
            r.cancelled = true;
            r.step_status = Some(step_status::CANCELLED.to_string());
            return r;
        }
    }

    // 结果增强：步骤开始执行时刻（含等待 / 条件求值前的墙钟起点）。
    let started_at = chrono::Utc::now().to_rfc3339();
    // ---- 循环（count / while）或单次发送 ----
    let loop_cfg = step.r#loop.clone().filter(|l| l.is_valid());
    if let Some(bad) = &step.r#loop {
        if loop_cfg.is_none() {
            // while 的 source / expression 用法错误直接报真实原因（issue #156）。
            let reason = bad.while_problem().unwrap_or_else(|| {
                "循环配置无效（mode / count / while_condition 组合不合法）".into()
            });
            let mut r = EndpointResult::failed_fast(step.endpoint.id, &step.endpoint, None, reason);
            r.step_index = Some(pos);
            r.step_status = Some(step_status::FAILED.to_string());
            let mut lostg = shared.lost.lock().await;
            for e in &step.extract {
                lostg.insert(e.name.clone());
            }
            return r;
        }
        let _ = bad;
    }

    let mut rounds: u32 = 0;
    let mut last: Option<EndpointResult> = None;
    let mut while_unmet = false;
    let cancel_fired = |o: &ScenarioOptions| o.cancel.as_ref().is_some_and(|c| c.is_cancelled());

    loop {
        if cancel_fired(options) {
            break;
        }
        if rounds > 0 {
            if let Some(l) = &loop_cfg {
                if l.interval() > 0
                    && !sleep_cancellable(l.interval(), options.cancel.as_ref()).await
                {
                    break;
                }
            }
        }
        let (mut r, retry_log) = match &step.retry {
            Some(retry) => {
                let (r, log) =
                    send_with_retry(step, pos, shared, options, emit_enter, retry.clone()).await;
                (r, log)
            }
            None => (
                send_round(step, pos, shared, options, Some(emit_enter)).await,
                Vec::new(),
            ),
        };
        r.started_at = Some(started_at.clone());
        r.retry_log = retry_log;
        rounds += 1;
        let round_failed = !r.ok && !r.cancelled;
        let round_cancelled = r.cancelled;
        last = Some(r);
        if round_cancelled || round_failed {
            break;
        }
        // while 条件求值用「本轮自己的响应」：response.* 源取本轮状态码 /
        // 正文 / 头，prevStatus 也指本轮（并行批内不受其他步骤干扰）。
        // 经 last 借用读取（此前整份 clone 本轮响应；变量池同样借用读锁，
        // 求值为同步调用、持锁期间无 await）。
        let round_resp = last.as_ref().and_then(|x| x.response.as_ref());
        let st_now = round_resp.map(|x| x.status);
        match &loop_cfg {
            // count 模式：跑满即止。
            Some(l) if l.mode == "count" => {
                if rounds >= l.rounds_cap() {
                    break;
                }
            }
            // while 模式：每轮结束后求值，false 退出；达上限仍 true 判失败。
            Some(l) => {
                if rounds >= l.rounds_cap() {
                    if let Some(wc) = &l.while_condition {
                        let vars = shared.runtime.lock().await;
                        if eval_condition(wc, &vars, st_now, round_resp) {
                            while_unmet = true;
                        }
                    }
                    break;
                }
                if let Some(wc) = &l.while_condition {
                    let vars = shared.runtime.lock().await;
                    if !eval_condition(wc, &vars, st_now, round_resp) {
                        break;
                    }
                }
            }
            None => break,
        }
    }

    let mut result = last.unwrap_or_else(|| {
        // 首轮前就被取消（等待 / 取消竞态）：取消行。
        let mut r =
            EndpointResult::failed_fast(step.endpoint.id, &step.endpoint, None, "运行已取消");
        r.step_index = Some(pos);
        r.cancelled = true;
        r.step_status = Some(step_status::CANCELLED.to_string());
        r
    });
    result.duration_ms = Some(wall.elapsed().as_secs_f64() * 1000.0);
    result = with_loop_runs(result, rounds);
    if while_unmet {
        result.ok = false;
        result.status = None;
        result.step_status = Some(step_status::FAILED.to_string());
        result.request_error = Some(format!("循环条件在 {rounds} 轮后仍未满足"));
    }
    result
}

/// 确定性配置错误前缀（发送前的 scheme 校验失败）：不参与重试——
/// 重试网络错误策略只针对传输层抖动，配置错误重试必然同样失败。
const NON_RETRYABLE_ERR_PREFIX: &str = "URL 仅支持";

/// 传输层失败是否可重试：状态码命中白名单，或（无状态码的）网络错误且
/// 策略允许；取消与断言失败（2xx 语义失败）绝不重试。
fn is_retryable(retry: &miyo_core::model::StepRetry, r: &EndpointResult) -> bool {
    if r.cancelled {
        return false;
    }
    if r.request_error
        .as_deref()
        .is_some_and(|e| e.starts_with(NON_RETRYABLE_ERR_PREFIX))
    {
        return false;
    }
    match r.status {
        Some(st) => retry.retry_on_status.contains(&st),
        None => retry.retry_on_network && r.request_error.is_some(),
    }
}

/// 带重试的发送：按策略重发传输层失败（状态码白名单 / 网络错误），
/// 每次尝试记入重试日志；最终结果 = 最后一次尝试（最终失败原因即其
/// request_error）。等待期间被取消则放弃剩余尝试（返回取消结果）。
async fn send_with_retry(
    step: &ScenarioStepInput,
    pos: usize,
    shared: &SharedRunState,
    options: &ScenarioOptions,
    emit_enter: &(dyn Fn(String) + Send + Sync),
    retry: miyo_core::model::StepRetry,
) -> (EndpointResult, Vec<RetryAttempt>) {
    let retry = retry.sanitized();
    let attempts = retry.effective_attempts();
    let mut log: Vec<RetryAttempt> = Vec::new();
    let mut n: u32 = 0;
    loop {
        n += 1;
        let started = std::time::Instant::now();
        let r = send_round(step, pos, shared, options, Some(emit_enter)).await;
        if n >= attempts || !is_retryable(&retry, &r) {
            return (r, log);
        }
        let delay = retry.delay_ms(n);
        log.push(RetryAttempt {
            attempt: n,
            status: r.status,
            error: r.request_error.clone(),
            delay_ms: delay,
            duration_ms: Some(started.elapsed().as_secs_f64() * 1000.0),
        });
        if !sleep_cancellable(delay, options.cancel.as_ref()).await {
            return (r, log);
        }
    }
}

/// 写操作步骤 + 重试策略 → 注入步骤级幂等键（`Idempotency-Key`）：
/// 同一步骤的全部重试尝试共用一键（幂等重试不重复执行业务），跨步骤 /
/// 跨运行互不相同。已有显式 Idempotency-Key 不覆盖。
///
/// **有副作用操作不配置重试就绝不重发**——本函数只在 retry 显式存在时生效。
pub fn apply_retry_idempotency(steps: &mut [ScenarioStepInput], key_prefix: &str) {
    for (idx, step) in steps.iter_mut().enumerate() {
        let Some(retry) = &step.retry else {
            continue;
        };
        if retry.max_attempts <= 1 {
            continue;
        }
        let is_write = ["POST", "PUT", "PATCH", "DELETE"]
            .contains(&step.endpoint.method.as_str().to_uppercase().as_str());
        if !is_write {
            continue;
        }
        let has_key = step
            .spec_template
            .headers
            .iter()
            .any(|h| h.enabled && h.key.eq_ignore_ascii_case("Idempotency-Key"));
        if !has_key {
            step.spec_template
                .headers
                .push(miyo_core::model::KeyValue::new(
                    "Idempotency-Key",
                    format!("{key_prefix}-{idx}"),
                ));
        }
    }
}

/// 并发上限：单批并行步数（写操作场景默认谨慎，压测另有专用通道）。
const PARALLEL_BATCH_CAP: usize = 8;

/// 运行集成测试场景：按步骤顺序执行；相邻 parallel 步骤成批并发。
///
/// 每步执行前用「环境静态变量 + runtime 快照（提取值优先）」渲染该步的
/// URL / 规格模板——这就是链路数据流的打通点：A 步 extract 出 `token`，
/// B 步模板里的 `{{token}}` 即取到 A 的响应值。
///
/// 执行策略语义（六态状态落 `EndpointResult.step_status`）：
/// - 禁用步骤 → skipped（不发请求）；
/// - 执行条件不满足 → skipped（不算失败，不触发失败即停）；
/// - 引用了「应产自失败 / Blocked / Skipped 步骤」的缺失变量 → blocked
///   （不发请求，不允许用空变量继续）；
/// - 循环：任一轮失败即整步 failed；while 达上限条件仍成立 → failed；
/// - 失败即停 / 取消后的剩余步骤 → skipped；
/// - JSON Body 类型保留渲染（`render_spec_typed`：提取的数字进 Body 仍是数字）；
/// - 每步渲染后校验 URL scheme 仅 http/https（对齐 execute_request）。
pub async fn run_scenario(
    steps: Vec<ScenarioStepInput>,
    base_vars: &HashMap<String, String>,
    options: &ScenarioOptions,
    progress: Option<&(dyn Fn(ScenarioProgress<'_>) + Send + Sync)>,
) -> ScenarioRunResult {
    run_scenario_lifecycle(
        &ScenarioLifecycle::empty(),
        steps,
        base_vars,
        options,
        progress,
    )
    .await
}

/// 场景生命周期：Setup / Teardown 步骤（形状与主步骤一致）。
///
/// - Setup 在主步骤**之前**执行，提取产物（变量）流入主步骤——
///   「创建测试用户 → 执行 → 清理」的生命周期闭环；
/// - Setup 失败 → 主步骤全部 skipped（依赖产物缺失），Teardown 仍执行；
/// - Teardown 在主步骤结束后执行：普通失败 / 失败即停 / 取消都尽可能执行
///   （独立取消令牌，主运行的取消不中止清理）；清理失败单独记录
///   （teardown_results），不影响主步骤成败统计；清理写操作自动注入
///   幂等键防重复清理副作用；
/// - `teardown_enabled = false` 关闭自动清理。
#[derive(Debug, Clone, Copy, Default)]
pub struct ScenarioLifecycle<'a> {
    pub setup: &'a [ScenarioStepInput],
    pub teardown: &'a [ScenarioStepInput],
    pub teardown_enabled: bool,
}

impl<'a> ScenarioLifecycle<'a> {
    pub fn empty() -> Self {
        ScenarioLifecycle {
            setup: &[],
            teardown: &[],
            teardown_enabled: false,
        }
    }
}

/// 单阶段（setup / 主步骤 / teardown）的执行产出。
struct PhaseOutcome {
    results: Vec<EndpointResult>,
    vars_snapshots: Vec<HashMap<String, String>>,
    cancelled: bool,
    stopped_on_failure: bool,
}

/// 运行场景（完整生命周期）：Setup → 主步骤 → Teardown。
///
/// `run_scenario` 即本函数的空生命周期形态（行为与历史版本完全一致）。
/// 进度回调只反映**主步骤**（total = 主步骤数）；Setup / Teardown 的结果
/// 随返回值交付，不发进度事件（历史面板按 phase 分组展示）。
pub async fn run_scenario_lifecycle(
    lifecycle: &ScenarioLifecycle<'_>,
    steps: Vec<ScenarioStepInput>,
    base_vars: &HashMap<String, String>,
    options: &ScenarioOptions,
    progress: Option<&(dyn Fn(ScenarioProgress<'_>) + Send + Sync)>,
) -> ScenarioRunResult {
    let total = steps.len();
    let warnings = undefined_var_warnings(&steps, base_vars, &options.run_variables);
    // runtime 以环境静态变量为底，提取值按步覆盖（runtime 优先级更高）。
    // 场景变量在任何步骤之前求值一次：内置变量只展开一次，后续步骤复用。
    let mut initial = base_vars.clone();
    bind_run_variables(&mut initial, &options.run_variables);
    let shared = std::sync::Arc::new(SharedRunState {
        runtime: AsyncMutex::new(initial),
        typed: AsyncMutex::new(HashMap::new()),
        lost: AsyncMutex::new(std::collections::HashSet::new()),
        last_status: AsyncMutex::new(None),
    });

    // ---- Setup：失败 → 主步骤全部 skipped（Teardown 仍执行）----
    // 阶段实时进度：done/total 按本阶段位次，phase = "setup"（前端按
    // phase 分组渲染生命周期行）。
    let setup_progress = |idx: usize, total: usize, step: Option<&EndpointResult>| {
        if let Some(cb) = progress {
            cb(ScenarioProgress {
                done: idx,
                total,
                step,
                url: None,
                phase: "setup",
            });
        }
    };
    let mut setup_results: Vec<EndpointResult> = Vec::new();
    let mut setup_failed = false;
    for (idx, step) in lifecycle.setup.iter().enumerate() {
        setup_progress(idx, lifecycle.setup.len(), None);
        let enter_cb = |_: String| {};
        let mut r = execute_step(step, idx, &shared, options, &enter_cb).await;
        r.step_index = Some(idx);
        r.phase = Some("setup".into());
        if !r.ok && !r.cancelled {
            setup_failed = true;
        }
        setup_progress(idx + 1, lifecycle.setup.len(), Some(&r));
        setup_results.push(r);
    }

    // ---- 主步骤：Setup 失败时全部 skipped（Blocked 语义：依赖产物缺失）----
    let main = if setup_failed {
        PhaseOutcome {
            results: steps
                .iter()
                .enumerate()
                .map(|(idx, s)| skipped_result(s, idx, "setup 失败，未执行"))
                .collect(),
            vars_snapshots: Vec::new(),
            cancelled: false,
            stopped_on_failure: false,
        }
    } else {
        run_steps_phase(&steps, &shared, options, progress).await
    };
    let _ = total;

    // ---- Teardown：独立取消令牌——主运行的失败 / 超时 / 取消不中止清理；
    // 不因清理失败中断后续清理（stop_on_failure = false）。----
    let mut teardown_results: Vec<EndpointResult> = Vec::new();
    if lifecycle.teardown_enabled && !lifecycle.teardown.is_empty() {
        let teardown_opts = ScenarioOptions {
            java_invoke: None,
            timeout_ms: options.timeout_ms,
            cancel: Some(tokio_util::sync::CancellationToken::new()),
            stop_on_failure: false,
            // 变量已在本轮开始时写入共享变量池，清理阶段不再求值。
            run_variables: Vec::new(),
        };
        let teardown_total = lifecycle.teardown.len();
        for (idx, step) in lifecycle.teardown.iter().enumerate() {
            if let Some(cb) = progress {
                cb(ScenarioProgress {
                    done: idx,
                    total: teardown_total,
                    step: None,
                    url: None,
                    phase: "teardown",
                });
            }
            let enter_cb = |_: String| {};
            let mut r = execute_step(step, idx, &shared, &teardown_opts, &enter_cb).await;
            r.step_index = Some(idx);
            r.phase = Some("teardown".into());
            if let Some(cb) = progress {
                cb(ScenarioProgress {
                    done: idx + 1,
                    total: teardown_total,
                    step: Some(&r),
                    url: None,
                    phase: "teardown",
                });
            }
            teardown_results.push(r);
        }
    }

    // 全阶段结束后回收共享状态（Arc 独占：各 phase 的克隆已随作用域释放）。
    let final_vars = std::sync::Arc::try_unwrap(shared)
        .map(|s| s.runtime.into_inner())
        .unwrap_or_default();
    ScenarioRunResult {
        results: main.results,
        cancelled: main.cancelled,
        stopped_on_failure: main.stopped_on_failure,
        variables: final_vars,
        vars_snapshots: main.vars_snapshots,
        warnings,
        setup_results,
        teardown_results,
    }
}

/// 主步骤执行（原 `run_scenario` 主体）：串行 + 并行批 + 取消 + 失败即停。
async fn run_steps_phase(
    steps: &[ScenarioStepInput],
    shared: &std::sync::Arc<SharedRunState>,
    options: &ScenarioOptions,
    progress: Option<&(dyn Fn(ScenarioProgress<'_>) + Send + Sync)>,
) -> PhaseOutcome {
    let total = steps.len();
    let mut results: Vec<EndpointResult> = Vec::with_capacity(total);
    let mut vars_snapshots = Vec::with_capacity(total);
    let mut cancelled = false;
    let mut stopped_on_failure = false;

    /// 推一行结果并报「该步完成」进度。
    macro_rules! push_row {
        ($step:expr, $result:expr) => {{
            let done = results.len() + 1;
            results.push($result);
            if let Some(cb) = progress {
                cb(ScenarioProgress::main(done, total, results.last(), None));
            }
            let _ = $step;
        }};
    }

    let mut idx = 0usize;
    while idx < total {
        let step = &steps[idx];

        // ---- 禁用步骤：占位 skipped，不发送 ----
        if !step.enabled {
            vars_snapshots.push(shared.runtime.lock().await.clone());
            push_row!(step, skipped_result(step, idx, "步骤已禁用"));
            idx += 1;
            continue;
        }

        if options.cancel.as_ref().is_some_and(|c| c.is_cancelled()) {
            cancelled = true;
            break;
        }

        // ---- 并行批：从 idx 起连续 parallel 启用步骤（≥2 成批并发）----
        if step.parallel {
            let mut end = idx;
            while end < total && steps[end].enabled && steps[end].parallel {
                end += 1;
            }
            if end - idx >= 2 {
                let snapshot = shared.runtime.lock().await.clone();
                let (tx, mut rx) = mpsc::unbounded_channel::<BatchMsg>();
                // 并发上限（信号量）：大批量时在途请求不超过 PARALLEL_BATCH_CAP。
                let permits = std::sync::Arc::new(tokio::sync::Semaphore::new(PARALLEL_BATCH_CAP));
                for (k, s) in steps[idx..end].iter().enumerate() {
                    let step_arc = std::sync::Arc::new(s.clone());
                    let shared_c = shared.clone();
                    let opts_c = options.clone();
                    let tx_c = tx.clone();
                    let permits_c = permits.clone();
                    let pos = idx + k;
                    tokio::spawn(async move {
                        let _permit = match permits_c.acquire_owned().await {
                            Ok(p) => p,
                            Err(_) => return, // 信号量已关闭（不会发生：主循环持引用）
                        };
                        let r = execute_step(&step_arc, pos, &shared_c, &opts_c, &|url| {
                            let _ = tx_c.send(BatchMsg::Enter { pos, url });
                        })
                        .await;
                        drop(_permit);
                        let _ = tx_c.send(BatchMsg::Done {
                            pos,
                            result: Box::new(r),
                        });
                    });
                }
                drop(tx);
                let mut slot: Vec<Option<EndpointResult>> =
                    (0..(end - idx)).map(|_| None).collect();
                let mut batch_entered: std::collections::HashSet<usize> = Default::default();
                while let Some(msg) = rx.recv().await {
                    match msg {
                        BatchMsg::Enter { pos, url } => {
                            batch_entered.insert(pos);
                            if let Some(cb) = progress {
                                cb(ScenarioProgress::main(pos, total, None, Some(&url)));
                            }
                        }
                        BatchMsg::Done { pos, result } => {
                            slot[pos - idx] = Some(*result);
                        }
                    }
                    if slot.iter().all(|s| s.is_some()) {
                        break;
                    }
                }
                for (k, s) in steps[idx..end].iter().enumerate() {
                    vars_snapshots.push(snapshot.clone());
                    let r = slot[k].take().unwrap_or_else(|| {
                        let mut r = EndpointResult::failed_fast(
                            s.endpoint.id,
                            &s.endpoint,
                            None,
                            "并行批任务未返回（取消或调度异常）",
                        );
                        r.step_index = Some(idx + k);
                        r.cancelled = true;
                        r.step_status = Some(step_status::CANCELLED.to_string());
                        r
                    });
                    push_row!(s, r);
                }
                if options.cancel.as_ref().is_some_and(|c| c.is_cancelled()) {
                    cancelled = true;
                    break;
                }
                if options.stop_on_failure
                    && results
                        .iter()
                        .rev()
                        .take(end - idx)
                        .any(|r| !r.ok && !r.cancelled)
                {
                    stopped_on_failure = true;
                    break;
                }
                idx = end;
                continue;
            }
        }

        // ---- 串行步骤：完整管线（Blocked / 条件 / 等待 / 循环 / 发送）----
        vars_snapshots.push(shared.runtime.lock().await.clone());
        let enter_cb = |url: String| {
            if let Some(cb) = progress {
                cb(ScenarioProgress::main(idx, total, None, Some(&url)));
            }
        };
        let r = execute_step(step, idx, shared, options, &enter_cb).await;
        let failed = !r.ok && !r.cancelled;
        push_row!(step, r);
        // 取消优先于失败即停：在途请求被中止的步骤 ok = false 但非真实失败，
        // 先判取消再判失败，避免「取消」被误报为「失败即停」。
        if options.cancel.as_ref().is_some_and(|c| c.is_cancelled()) {
            cancelled = true;
            break;
        }
        if failed && options.stop_on_failure {
            stopped_on_failure = true;
            break;
        }
        idx += 1;
    }

    // ---- 早停补账：失败即停 / 取消后的剩余启用步骤落 skipped 行 ----
    if cancelled || stopped_on_failure {
        let reason = if cancelled {
            "运行已取消"
        } else {
            "失败即停，未执行"
        };
        for (idx, step) in steps.iter().enumerate().skip(results.len()) {
            vars_snapshots.push(shared.runtime.lock().await.clone());
            push_row!(step, skipped_result(step, idx, reason));
        }
    }

    PhaseOutcome {
        results,
        vars_snapshots,
        cancelled,
        stopped_on_failure,
    }
}

// ---------- 数据驱动 / 环境矩阵：多行独立执行 ----------

/// 矩阵的一行（一组数据或一个环境）。
///
/// `key` 稳定标识（数据集 id / 环境 id），`label` 为展示名，`vars` 为该行
/// 注入的基础变量（**每行独立变量池**：行间零污染，提取产物不跨行）。
#[derive(Debug, Clone)]
pub struct MatrixRow {
    pub key: String,
    pub label: String,
    pub vars: HashMap<String, String>,
}

/// 矩阵单行结果。
#[derive(Debug)]
pub struct MatrixRowResult {
    pub key: String,
    pub label: String,
    pub result: ScenarioRunResult,
}

/// 矩阵执行：同一场景 × N 行数据 / N 个环境，**串行逐行**独立执行。
///
/// - 每行以 `row.vars` 为基础变量重建全新执行上下文（步骤模板经
///   `steps_builder` 每行重建，渲染占位保持未解析）——行间变量零污染；
/// - 行内生命周期（setup / teardown / 重试）与单场景运行完全一致；
/// - 串行执行：可预测的资源占用与取消语义（取消令牌跨行生效——
///   用户取消整个矩阵而非单行）；
/// - `row_progress` 报告（行位次, 行总数）；行内步骤进度不外发
///   （矩阵运行的行粒度即够用，逐步实时渲染属于单场景运行）。
pub async fn run_scenario_matrix(
    steps_builder: &(dyn Fn() -> Vec<ScenarioStepInput> + Send + Sync),
    rows: &[MatrixRow],
    lifecycle: &ScenarioLifecycle<'_>,
    options: &ScenarioOptions,
    row_progress: Option<&(dyn Fn(usize, usize) + Send + Sync)>,
) -> Vec<MatrixRowResult> {
    run_scenario_matrix_concurrency(steps_builder, rows, lifecycle, options, row_progress, 1).await
}

/// 矩阵执行（可并行）：`concurrency` = 同时在途行数（1 = 串行；行间变量
/// 隔离与并行度无关——每行独立上下文）。取消令牌跨行生效：取消即不再
/// 启动新行。结果按行序回填（与输入对齐），进度按完成数报告。
pub async fn run_scenario_matrix_concurrency(
    steps_builder: &(dyn Fn() -> Vec<ScenarioStepInput> + Send + Sync),
    rows: &[MatrixRow],
    lifecycle: &ScenarioLifecycle<'_>,
    options: &ScenarioOptions,
    row_progress: Option<&(dyn Fn(usize, usize) + Send + Sync)>,
    concurrency: usize,
) -> Vec<MatrixRowResult> {
    let total = rows.len();
    let cap = concurrency.clamp(1, 16).min(total.max(1));
    if cap <= 1 {
        let mut out = Vec::with_capacity(total);
        for (idx, row) in rows.iter().enumerate() {
            if options.cancel.as_ref().is_some_and(|c| c.is_cancelled()) {
                break;
            }
            let result =
                run_scenario_lifecycle(lifecycle, steps_builder(), &row.vars, options, None).await;
            out.push(MatrixRowResult {
                key: row.key.clone(),
                label: row.label.clone(),
                result,
            });
            if let Some(cb) = row_progress {
                cb(idx + 1, total);
            }
        }
        return out;
    }
    // 并行：固定 worker 池领行 + mpsc 回传（与 run_collection 同款骨架）。
    // 引用全部 Arc 化（worker 为 'static 任务）：步骤每行重建一次后随 Arc 下发，
    // 生命周期切片由 owned Vec 重建。
    let all_steps: std::sync::Arc<Vec<Vec<ScenarioStepInput>>> =
        std::sync::Arc::new(rows.iter().map(|_| steps_builder()).collect());
    let setup_arc: std::sync::Arc<Vec<ScenarioStepInput>> =
        std::sync::Arc::new(lifecycle.setup.to_vec());
    let teardown_arc: std::sync::Arc<Vec<ScenarioStepInput>> =
        std::sync::Arc::new(lifecycle.teardown.to_vec());
    let teardown_enabled = lifecycle.teardown_enabled;
    let options_owned = options.clone();
    let rows_arc = std::sync::Arc::new(rows.to_vec());
    let next = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let (tx, mut rx) = mpsc::channel::<(usize, MatrixRowResult)>(cap * 2);
    let permits = std::sync::Arc::new(tokio::sync::Semaphore::new(cap));
    for _ in 0..cap {
        let all_steps = all_steps.clone();
        let setup_arc = setup_arc.clone();
        let teardown_arc = teardown_arc.clone();
        let rows_c = rows_arc.clone();
        let next_c = next.clone();
        let tx_c = tx.clone();
        let cancel = options_owned.cancel.clone();
        let options_c = options_owned.clone();
        let permits_c = permits.clone();
        tokio::spawn(async move {
            loop {
                if cancel.as_ref().is_some_and(|c| c.is_cancelled()) {
                    break;
                }
                let idx = next_c.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                if idx >= rows_c.len() {
                    break;
                }
                let row = &rows_c[idx];
                let permit = permits_c.clone();
                let _permit = match permit.acquire_owned().await {
                    Ok(p) => p,
                    Err(_) => break,
                };
                let lc = ScenarioLifecycle {
                    setup: &setup_arc,
                    teardown: &teardown_arc,
                    teardown_enabled,
                };
                let result = run_scenario_lifecycle(
                    &lc,
                    all_steps[idx].clone(),
                    &row.vars,
                    &options_c,
                    None,
                )
                .await;
                drop(_permit);
                if tx_c
                    .send((
                        idx,
                        MatrixRowResult {
                            key: row.key.clone(),
                            label: row.label.clone(),
                            result,
                        },
                    ))
                    .await
                    .is_err()
                {
                    break;
                }
            }
        });
    }
    drop(tx);
    let mut ordered: Vec<Option<MatrixRowResult>> = (0..total).map(|_| None).collect();
    let mut done = 0usize;
    while let Some((idx, row_result)) = rx.recv().await {
        ordered[idx] = Some(row_result);
        done += 1;
        if let Some(cb) = row_progress {
            cb(done, total);
        }
    }
    ordered.into_iter().flatten().collect()
}

/// 按目录排序执行顺序：文件夹排序在前，文件夹内按接口 sort_order。
pub fn order_endpoints<'a>(
    endpoints: &'a [Endpoint],
    folder_order: &HashMap<Uuid, i64>,
) -> Vec<&'a Endpoint> {
    let mut pairs: Vec<(i64, i64, &Endpoint)> = endpoints
        .iter()
        .map(|ep| {
            let f = ep
                .folder_id
                .and_then(|id| folder_order.get(&id).copied())
                .unwrap_or(i64::MAX);
            (f, ep.sort_order, ep)
        })
        .collect();
    pairs.sort_by(|a, b| {
        a.0.cmp(&b.0)
            .then(a.1.cmp(&b.1))
            .then(a.2.name.cmp(&b.2.name))
    });
    pairs.into_iter().map(|(_, _, ep)| ep).collect()
}

fn resolve_text(input: &str, vars: &HashMap<String, String>) -> String {
    miyo_core::resolve_variables(input, vars)
}

/// 是否需要解析：expected 为含 `{{}}` 的字符串时才需 clone + 解析。
fn needs_resolve(a: &crate::config::AssertionSpec) -> bool {
    matches!(&a.expected, Some(serde_json::Value::String(s)) if s.contains("{{"))
}

/// 断言 expected 里的 `{{变量}}` 先解析（仅在字符串期望时）。
fn resolve(
    a: &crate::config::AssertionSpec,
    vars: &HashMap<String, String>,
) -> crate::config::AssertionSpec {
    let mut a = a.clone();
    if let Some(serde_json::Value::String(s)) = &a.expected {
        if s.contains("{{") {
            a.expected = Some(serde_json::Value::String(resolve_text(s, vars)));
        }
    }
    a
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;
    use miyo_core::model::{Endpoint, EndpointStatus, HttpMethod, RequestSpec};

    fn ep(name: &str, path: &str, folder_id: Option<Uuid>, sort: i64) -> Endpoint {
        let request = RequestSpec {
            tests: Some(serde_json::json!({})),
            ..Default::default()
        };
        Endpoint {
            id: Uuid::new_v4(),
            project_id: Uuid::new_v4(),
            folder_id,
            name: name.to_string(),
            method: HttpMethod::GET,
            path: path.to_string(),
            description: String::new(),
            status: EndpointStatus::Developing,
            sort_order: sort,
            request,
            created_at: Utc::now(),
            updated_at: Utc::now(),
        }
    }

    fn ep_with_tests(name: &str, path: &str) -> Endpoint {
        let mut e = ep(name, path, None, 0);
        e.request.tests = Some(serde_json::json!({
            "assertions": [{"type": "status", "op": "eq", "expected": 200}],
            "extract": [{"name": "last_n", "from": "body", "path": "$.n"}],
        }));
        e
    }

    #[tokio::test]
    async fn collection_runs_concurrently_in_input_order() {
        use tokio::net::TcpListener;
        let app = axum::Router::new()
            .route("/fast", axum::routing::get(|| async { "{\"n\":1}" }))
            .route(
                "/slow",
                axum::routing::get(|| async {
                    tokio::time::sleep(std::time::Duration::from_millis(150)).await;
                    "{\"n\":2}"
                }),
            );
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            axum::serve(listener, app).await.unwrap();
        });

        let mk = |name: &str, path: &str| {
            let e = ep_with_tests(name, path);
            let url = format!("http://{addr}{path}");
            CollectionItem {
                endpoint: e,
                url,
                spec: RequestSpec::default(),
                force_send: false,
            }
        };
        // slow 在前：串行会是慢→快→慢；并发 2 下结果仍与输入同序。
        let items = vec![
            mk("slow-1", "/slow"),
            mk("fast", "/fast"),
            mk("slow-2", "/slow"),
        ];
        let options = CollectionOptions {
            concurrency: Some(2),
            timeout_ms: Some(5_000),
            cancel: None,
        };
        let mut runtime = HashMap::new();
        let started = std::time::Instant::now();
        let result = run_collection(items, &mut runtime, &options, None).await;
        let elapsed = started.elapsed();

        assert!(!result.cancelled);
        assert_eq!(result.results.len(), 3);
        let names: Vec<&str> = result
            .results
            .iter()
            .map(|r| r.endpoint_name.as_str())
            .collect();
        assert_eq!(names, vec!["slow-1", "fast", "slow-2"]);
        assert!(result.results.iter().all(|r| r.ok), "断言应全过");
        assert!(
            elapsed.as_millis() < 400,
            "并发 2 跑 2×150ms 慢请求应远小于串行 300ms+，实际 {}ms",
            elapsed.as_millis()
        );
        assert!(
            runtime.contains_key("last_n"),
            "extract 成果应回写运行时变量表"
        );
    }

    #[test]
    fn ordering_by_folder_then_sort() {
        let f1 = Uuid::new_v4();
        let f2 = Uuid::new_v4();
        let mut map = HashMap::new();
        map.insert(f1, 2);
        map.insert(f2, 1);
        let eps = vec![
            ep("c", "/c", Some(f1), 10),
            ep("a", "/a", None, 5),
            ep("b", "/b", Some(f2), 1),
            ep("d", "/d", Some(f1), 1),
        ];
        let ordered = order_endpoints(&eps, &map);
        let names: Vec<&str> = ordered.iter().map(|e| e.name.as_str()).collect();
        // f2 (order 1) 的 b 在前；f1（order 2）内按 sort_order：d(1) 在 c(10) 前；根目录最后。
        assert_eq!(names, vec!["b", "d", "c", "a"]);
    }

    #[test]
    fn bind_run_variables_freezes_builtin_and_keeps_existing() {
        let spec = vec![miyo_core::model::ScenarioVariable {
            name: " merchantOrderNo ".into(),
            value: "ORD_{{$uuid}}".into(),
        }];
        let mut fresh = HashMap::new();
        bind_run_variables(&mut fresh, &spec);
        let first = fresh.get("merchantOrderNo").cloned().expect("应写入");
        assert!(first.starts_with("ORD_"));
        assert!(!first.contains("{{"));
        bind_run_variables(&mut fresh, &spec);
        assert_eq!(
            fresh.get("merchantOrderNo").map(String::as_str),
            Some(first.as_str())
        );

        let mut pinned = HashMap::new();
        pinned.insert("merchantOrderNo".into(), "PINNED".into());
        bind_run_variables(&mut pinned, &spec);
        assert_eq!(
            pinned.get("merchantOrderNo").map(String::as_str),
            Some("PINNED")
        );

        let mut chained = HashMap::new();
        bind_run_variables(
            &mut chained,
            &[
                miyo_core::model::ScenarioVariable {
                    name: "merchantOrderNo".into(),
                    value: "ORD_{{$uuid}}".into(),
                },
                miyo_core::model::ScenarioVariable {
                    name: "note".into(),
                    value: "ref-{{merchantOrderNo}}".into(),
                },
                miyo_core::model::ScenarioVariable {
                    name: "$uuid".into(),
                    value: "should-skip".into(),
                },
            ],
        );
        let no = chained.get("merchantOrderNo").cloned().unwrap();
        assert_eq!(
            chained.get("note").map(String::as_str),
            Some(format!("ref-{no}").as_str())
        );
        assert!(!chained.contains_key("$uuid"));
    }
}
