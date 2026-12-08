//! 电商 Demo 端到端验证（无头，仅 debug 构建运行）：
//!
//! * 启动真实 Demo API 服务（内存端口随机分配）；
//! * 内存库上执行电商 Demo seed（真实迁移 + 固定 UUID 数据）；
//! * 4 个套件全部通过 `miyo_test::batch::execute_batch` 真实调度 +
//!   `run_scenario_lifecycle` 真实引擎执行——与桌面端「批量执行」同一条
//!   执行路径（内联步骤物化与 CLI / 桌面端一致）；
//! * 套件 A 开启 `pass_vars`，验证登录 → 下单 → 支付 → 查单的跨场景变量链。
//!
//! 场景断言即验收：任何一步失败（含异常场景的「预期失败」断言不成立）
//! 都会让本测试红灯。

#![cfg(debug_assertions)]

use std::collections::HashMap;
use std::iter::FromIterator;

use miyo_core::model::{Endpoint, EndpointStatus, HttpMethod, RequestSpec, Scenario, TestSuite};
use miyo_storage::db::memory_pool;
use miyo_storage::repository as repo;
use miyo_test::batch::{
    execute_batch, BatchMode, BatchPlanItem, BatchPolicy, FailurePolicy, ItemOutcome, ItemStatus,
};
use miyo_test::runner::{
    run_scenario_lifecycle, ScenarioLifecycle, ScenarioOptions, ScenarioStepInput,
};

/// 共享 Demo API 地址（std OnceLock + 专用后台线程 runtime 托管服务：
/// #[tokio::test] 的运行时随测试结束销毁，服务必须活得更久）。
static DEMO_BASE_URL: std::sync::OnceLock<String> = std::sync::OnceLock::new();

/// 启动一次 Demo API（多测试共享；场景设计幂等，状态残留不影响断言）。
/// 用独立临时库：dev 应用可能正开着 4050（同库双进程内存态互相覆盖，
/// 会导致 DUPLICATE_ORDER 等假失败）。
fn base_url() -> String {
    DEMO_BASE_URL
        .get_or_init(|| {
            let (tx, rx) = std::sync::mpsc::channel();
            std::thread::spawn(move || {
                let rt = tokio::runtime::Builder::new_multi_thread()
                    .enable_all()
                    .build()
                    .expect("demo runtime");
                rt.block_on(async move {
                    let db = std::env::temp_dir().join("miyo-demo-shared-test.db");
                    let _ = std::fs::remove_file(&db);
                    let handle = miyo_demo::serve_with_db(0, db)
                        .await
                        .expect("启动 Demo API 失败");
                    let base = handle.base_url.clone();
                    let _ = tx.send(base);
                    // 服务常驻：该 future 永不结束，runtime 与服务随进程退出。
                    std::future::pending::<()>().await;
                });
            });
            let base = rx
                .recv_timeout(std::time::Duration::from_secs(10))
                .expect("Demo API 启动超时");
            // 等端口真正可连（serve 返回即已绑定，双保险）。
            for _ in 0..50 {
                if std::net::TcpStream::connect(base.trim_start_matches("http://")).is_ok() {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            base
        })
        .clone()
}

/// 内联步骤物化（与桌面端 / CLI 的内联步骤处理同口径）。
fn materialize(scenario: &Scenario) -> Vec<ScenarioStepInput> {
    scenario
        .steps
        .iter()
        .enumerate()
        .map(|(i, step)| {
            let inline = step.request.as_ref().expect("电商 Demo 场景全部为内联步骤");
            ScenarioStepInput {
                endpoint: Endpoint {
                    id: uuid::Uuid::new_v4(),
                    project_id: uuid::Uuid::nil(),
                    folder_id: None,
                    name: step
                        .name
                        .clone()
                        .unwrap_or_else(|| format!("step-{}", i + 1)),
                    method: inline.method.parse().unwrap_or(HttpMethod::GET),
                    path: inline.url.clone(),
                    description: String::new(),
                    status: EndpointStatus::Developing,
                    sort_order: i as i64,
                    request: inline.spec.clone(),
                    created_at: chrono::Utc::now(),
                    updated_at: chrono::Utc::now(),
                },
                url_template: inline.url.clone(),
                spec_template: inline.spec.clone(),
                extract: serde_json::from_value(step.extract.clone()).unwrap_or_default(),
                assertions: serde_json::from_value(step.assertions.clone()).unwrap_or_default(),
                enabled: step.enabled,
                condition: step
                    .condition
                    .clone()
                    .filter(|v| !v.is_null())
                    .map(serde_json::from_value)
                    .transpose()
                    .expect("执行条件形状"),
                r#loop: step
                    .r#loop
                    .clone()
                    .filter(|v| !v.is_null())
                    .map(serde_json::from_value)
                    .transpose()
                    .expect("循环配置形状"),
                wait_ms: step.wait_ms,
                parallel: step.parallel,
                retry: step.retry.clone(),
                java_invocation: None,
            }
        })
        .collect()
}

/// 初始变量表 = 环境变量（seed 写入 demo_user / demo_password）+ base_url。
async fn env_vars(db: &sqlx::SqlitePool, project_id: uuid::Uuid) -> HashMap<String, String> {
    let envs = repo::list_environments(db, project_id).await.unwrap();
    let env = envs.first().expect("电商 Demo 环境存在");
    let mut vars: HashMap<String, String> = HashMap::from_iter(env.effective_variables());
    vars.entry("base_url".into()).or_insert(base_url());
    vars
}

/// 套件执行（真实引擎）：串行 + 可选 pass_vars；返回 (outcomes, 最终套件变量)。
async fn run_suite(
    db: &sqlx::SqlitePool,
    suite: &TestSuite,
    base_vars: &HashMap<String, String>,
    pass_vars: bool,
) -> (Vec<ItemOutcome>, HashMap<String, String>) {
    let items = repo::list_test_suite_items(db, suite.id).await.unwrap();
    let plan: Vec<BatchPlanItem> = items
        .iter()
        .map(|item| BatchPlanItem {
            item_id: item.id.to_string(),
            scenario_id: item.scenario_id,
            name: String::new(),
        })
        .collect();
    let mut scenarios: Vec<Scenario> = Vec::with_capacity(items.len());
    for item in &items {
        scenarios.push(repo::get_scenario(db, item.scenario_id).await.unwrap());
    }
    let base = base_vars.clone();
    let policy = BatchPolicy {
        mode: BatchMode::Serial,
        concurrency: 1,
        failure_policy: FailurePolicy::Continue,
        retry_count: 0,
        pass_vars,
    };
    let summary = execute_batch(
        plan,
        policy,
        tokio_util::sync::CancellationToken::new(),
        std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
        |item, _attempt, suite_vars| {
            let scenario = scenarios
                .iter()
                .find(|s| s.id == item.scenario_id)
                .cloned()
                .expect("套件成员场景存在");
            let mut vars = base.clone();
            vars.extend(suite_vars);
            async move {
                let steps = materialize(&scenario);
                let lifecycle = ScenarioLifecycle::empty();
                let options = ScenarioOptions {
                    timeout_ms: Some(10_000),
                    cancel: None,
                    stop_on_failure: false,
                    java_invoke: None,
                    run_variables: Vec::new(),
                };
                let result = run_scenario_lifecycle(&lifecycle, steps, &vars, &options, None).await;
                let has_failure = result
                    .results
                    .iter()
                    .any(|r| matches!(r.effective_status(), "failed" | "blocked"));
                ItemOutcome {
                    item_id: item.item_id.clone(),
                    scenario_id: item.scenario_id,
                    status: if has_failure {
                        ItemStatus::Failed
                    } else {
                        ItemStatus::Passed
                    },
                    attempts: 1,
                    duration_ms: result.results.iter().filter_map(|r| r.duration_ms).sum(),
                    error: result
                        .results
                        .iter()
                        .find(|r| matches!(r.effective_status(), "failed" | "blocked"))
                        .map(|r| {
                            r.request_error
                                .clone()
                                .or_else(|| {
                                    r.outcomes
                                        .iter()
                                        .find(|o| !o.passed)
                                        .map(|o| o.reason.clone().unwrap_or_default())
                                })
                                .unwrap_or_else(|| r.endpoint_name.clone())
                        }),
                    run_id: None,
                    failed_step_index: None,
                    failed_step_name: None,
                    failure_kind: None,
                    // 传入的套件上下文 + 本次 runtime（见 tauri load_and_run_scenario 同口径）。
                    vars: Some({
                        let mut all = vars.clone();
                        all.extend(result.variables);
                        all
                    }),
                }
            }
        },
        |_| {},
        |_| {},
    )
    .await;
    let final_vars = summary.outcomes.iter().filter_map(|o| o.vars.clone()).fold(
        HashMap::new(),
        |mut acc, vars| {
            acc.extend(vars);
            acc
        },
    );
    (summary.outcomes, final_vars)
}

async fn seeded() -> sqlx::SqlitePool {
    let db = memory_pool().await.unwrap();
    miyo_storage::seed::ecom::seed_ecom_demo(&db).await.unwrap();
    db
}

fn assert_all_passed(suite_name: &str, outcomes: &[ItemOutcome]) {
    let failed: Vec<String> = outcomes
        .iter()
        .filter(|o| o.status != ItemStatus::Passed)
        .map(|o| format!("{}: {:?}", o.scenario_id, o.error))
        .collect();
    assert!(
        failed.is_empty(),
        "套件「{suite_name}」有 {} 个场景未通过：{failed:?}",
        failed.len()
    );
    assert!(!outcomes.is_empty(), "套件「{suite_name}」没有执行任何场景");
}

/// 直连 API 测试专用：临时库独立服务（与共享服务互不影响）。
async fn isolated_server() -> String {
    let db = std::env::temp_dir().join(format!("miyo-demo-test-{}.db", uuid::Uuid::new_v4()));
    let handle = miyo_demo::serve_with_db(0, db)
        .await
        .expect("启动隔离 Demo API 失败");
    handle.base_url
}

/// Demo API 基础连通性：健康检查 + 固定商品数据。
#[tokio::test]
async fn demo_api_serves_fixed_seed() {
    let base = isolated_server().await;
    let body: serde_json::Value = reqwest_get(&format!("{base}/api/demo/health")).await;
    assert_eq!(body["status"], "ok");
    let body = reqwest_get(&format!("{base}/api/products")).await;
    assert_eq!(body["products"].as_array().unwrap().len(), 3);
    assert_eq!(body["products"][0]["name"], "无线蓝牙耳机");
    assert_eq!(body["products"][0]["stock"], 100);
    assert_eq!(
        body["products"][2]["stock"], 0,
        "商品 C 库存 0（库存不足演示）"
    );
}

/// 数据重置：POST /api/demo/reset 恢复固定种子。
#[tokio::test]
async fn demo_reset_restores_seed() {
    let base = isolated_server().await;
    // 消耗一笔库存。
    let _: serde_json::Value = reqwest_post(
        &format!("{base}/api/inventory/deduct"),
        serde_json::json!({"productId": 10001, "quantity": 5}),
    )
    .await;
    let body = reqwest_get(&format!("{base}/api/products/10001/stock")).await;
    let before = body["stock"].as_i64().unwrap();
    // 重置。
    let _: serde_json::Value =
        reqwest_post(&format!("{base}/api/demo/reset"), serde_json::json!({})).await;
    let body = reqwest_get(&format!("{base}/api/products/10001/stock")).await;
    assert_eq!(body["stock"].as_i64().unwrap(), 100, "重置后库存恢复种子值");
    let _ = before;
}

/// 四个套件顺序执行（共享 Demo 服务，库存 / 购物车状态不允许并行踩踏）：
/// A 核心流程（pass_vars 跨场景变量链）→ B 订单 → C 支付 → D 异常场景。
#[tokio::test]
async fn all_suites_pass_on_real_engine() {
    let db = seeded().await;
    let project = repo::list_projects(&db)
        .await
        .unwrap()
        .into_iter()
        .find(|p| p.name.contains("电商业务 Demo"))
        .expect("电商 Demo 项目");
    let suites = repo::list_test_suites(&db, project.id).await.unwrap();
    let base_vars = env_vars(&db, project.id).await;

    // ---- 套件 A：电商核心流程回归（9 场景串行 + pass_vars）----
    let suite = suites
        .iter()
        .find(|s| s.name.contains("电商核心流程回归"))
        .expect("套件 A");
    let (outcomes, final_vars) = run_suite(&db, suite, &base_vars, true).await;
    assert_all_passed("电商核心流程回归", &outcomes);
    assert_eq!(outcomes.len(), 9);
    // 跨场景变量链验收：链路产物都在最终上下文里。
    for key in [
        "token",
        "userId",
        "cartItemId",
        "orderId",
        "orderNo",
        "totalAmount",
        "paymentToken",
        "paymentId",
    ] {
        assert!(
            final_vars.get(key).map(|v| !v.is_empty()).unwrap_or(false),
            "套件上下文缺少跨场景变量 {key}（pass_vars 链路断裂）"
        );
    }
    // 199 × 3 = 597：下单金额一路传到查单断言（场景内断言已验证一致），
    // 这里再验证提取值本身。
    let total = final_vars["totalAmount"].parse::<f64>().unwrap();
    assert!(
        (total - 597.0).abs() < f64::EPSILON,
        "totalAmount 应为 597，实际 {total}"
    );
    assert_eq!(final_vars["paymentStatus"], "SUCCESS");

    // ---- 套件 B + C：订单 / 支付回归（自包含场景；套件级上下文传递关闭）----
    for name in ["订单业务回归", "支付业务回归"] {
        let suite = suites.iter().find(|s| s.name.contains(name)).expect(name);
        let (outcomes, _) = run_suite(&db, suite, &base_vars, false).await;
        assert_all_passed(name, &outcomes);
        assert_eq!(outcomes.len(), 3);
    }

    // ---- 套件 D：异常场景（预期失败被断言捕获即通过）----
    let suite = suites
        .iter()
        .find(|s| s.name.contains("异常场景测试"))
        .expect("套件 D");
    let (outcomes, _) = run_suite(&db, suite, &base_vars, false).await;
    assert_all_passed("异常场景测试", &outcomes);
    assert_eq!(outcomes.len(), 7);
}

/* ------------------------------------------------------------------ */
/* HTTP 辅助（直接访问 Demo API，不走测试引擎）                          */
/* ------------------------------------------------------------------ */

async fn reqwest_get(url: &str) -> serde_json::Value {
    http_json(HttpMethod::GET, url, None).await
}

async fn reqwest_post(url: &str, body: serde_json::Value) -> serde_json::Value {
    http_json(HttpMethod::POST, url, Some(body)).await
}

/// 直连 Demo API（不走测试引擎）：健康检查 / 重置 / 种子连通性验证。
async fn http_json(
    method: HttpMethod,
    url: &str,
    body: Option<serde_json::Value>,
) -> serde_json::Value {
    let spec = RequestSpec {
        params: Vec::new(),
        headers: Vec::new(),
        path_variables: Vec::new(),
        auth: miyo_core::model::AuthSpec::None,
        body: match body {
            Some(v) => miyo_core::model::BodySpec::Json { raw: v.to_string() },
            None => miyo_core::model::BodySpec::None,
        },
        active_tab: None,
        timeout_ms: Some(5_000),
        follow_redirects: true,
        tests: None,
        disable_cookies: true,
        body_docs: Default::default(),
        scripts: None,
    };
    let resp = miyo_http::client::send_request(method, url, &spec, Some(5_000))
        .await
        .expect("Demo API 请求失败");
    serde_json::from_str(std::str::from_utf8(&resp.body).expect("响应非 UTF-8"))
        .expect("Demo API 响应非 JSON")
}
