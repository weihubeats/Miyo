use super::*;

#[test]
fn endpoint_result_roundtrip_with_response() {
    let r = miyo_test::runner::EndpointResult {
        endpoint_id: uuid::Uuid::new_v4(),
        endpoint_name: "登录".into(),
        method: "POST".into(),
        path: "/login".into(),
        ok: true,
        status: Some(200),
        duration_ms: Some(12.0),
        request_error: None,
        outcomes: vec![],
        extracted: Default::default(),
        url: Some("http://x".into()),
        step_index: Some(0),
        cancelled: false,
        response: Some(miyo_test::runner::StepResponse {
            status: 200,
            headers: vec![],
            body: "{\"ok\":true}".into(),
            content_type: "application/json".into(),
            duration_ms: 12.0,
            size_bytes: 9,
            truncated: false,
            body_omitted: false,
            history_truncated: true,
            request: Some(miyo_http::client::RequestSnapshot {
                method: "POST".into(),
                url: "http://x".into(),
                url_template: None,
                headers: vec![],
                cookies: vec![],
                body: String::new(),
                body_omitted: false,
            }),
        }),
        step_status: Some("success".into()),
        blocked_reason: None,
        loop_runs: Some(2),
        phase: None,
        started_at: None,
        retry_log: Vec::new(),
    };
    let json = serde_json::to_string(&r).unwrap();
    let back: miyo_test::runner::EndpointResult =
        serde_json::from_str(&json).unwrap_or_else(|e| panic!("回读失败：{e}｜{json}"));
    assert_eq!(back.endpoint_name, "登录");
    assert_eq!(back.loop_runs, Some(2));
}

#[test]
fn normalize_step_ai_dialect() {
    // AI 方言：extractors + source/operator 断言 → 引擎形状。
    let raw = serde_json::json!({
        "name": "创建订单",
        "request": {"method": "POST", "url": "{{base_url}}/shop/orders", "spec": {}},
        "extractors": [
            {"name": "orderNo", "source": "response.body", "expression": "$.data.orderNo", "type": "jsonpath", "required": true},
            {"name": "sign", "source": "response.header", "expression": "x-sign"}
        ],
        "assertions": [
            {"source": "response.status", "operator": "equals", "expected": 200},
            {"source": "response.body", "expression": "$.data.status", "operator": "equals", "expected": "SUCCESS"},
            {"source": "response.body", "expression": "$.data.amount", "operator": "greaterThan", "expected": 0},
            {"source": "response.header", "expression": "x-req-id", "operator": "exists"},
            {"source": "performance", "operator": "lessThan", "expected": 2000}
        ]
    });
    let step = normalize_step_json(&raw).expect("归一化");
    assert_eq!(step.request.as_ref().unwrap().method, "POST");
    // 提取：body/header 两源。
    assert_eq!(step.extract.as_array().unwrap().len(), 2);
    assert_eq!(step.extract[0]["from"], "body");
    assert_eq!(step.extract[0]["path"], "$.data.orderNo");
    assert_eq!(step.extract[1]["from"], "header");
    // 断言：status/jsonpath×2/header/response_time_ms 五条。
    let arr = step.assertions.as_array().unwrap();
    assert_eq!(arr.len(), 5);
    assert_eq!(arr[0]["type"], "status");
    assert_eq!(arr[0]["op"], "eq");
    assert_eq!(arr[1]["type"], "jsonpath");
    assert_eq!(arr[2]["op"], "gt");
    assert_eq!(arr[3]["type"], "header");
    assert_eq!(arr[4]["type"], "response_time_ms");
    assert_eq!(arr[4]["op"], "lt");
}

#[test]
fn normalize_step_accepts_get_scenario_aliases_and_header_map() {
    let id = uuid::Uuid::new_v4();
    let step = normalize_step_json(&serde_json::json!({
        "stepName": "分支A-查询履约",
        "endpointId": id,
        "group": "wallet",
        "assertions": [{"source": "response.status", "op": "eq", "expected": 200}],
        "overrides": {
            "headers": {"X-Branch": "wallet"},
            "body": "{\"orderNo\":\"{{orderNo}}\"}"
        }
    }))
    .expect("别名与对象头应被接受");
    assert_eq!(step.name.as_deref(), Some("分支A-查询履约"));
    assert_eq!(step.group.as_deref(), Some("wallet"));
    assert_eq!(step.assertions[0]["op"], "eq");
    let headers = step.overrides.as_ref().unwrap()["headers"]
        .as_array()
        .unwrap();
    assert_eq!(headers[0]["key"], "X-Branch");
    assert_eq!(headers[0]["value"], "wallet");
    assert_eq!(step.overrides.as_ref().unwrap()["body"]["mode"], "json");
    let err = normalize_step_json(&serde_json::json!({
        "endpointId": id,
        "stepTitle": "不会被保存"
    }))
    .unwrap_err();
    assert!(err.contains("stepTitle"), "{err}");
}

#[test]
fn normalize_step_rejects_bad_shapes() {
    // 缺 request 与 endpointId。
    assert!(normalize_step_json(&serde_json::json!({"name": "x"})).is_err());
    // 不支持的 extractor source。
    assert!(normalize_step_json(&serde_json::json!({
        "endpointId": uuid::Uuid::new_v4(),
        "extractors": [{"name": "a", "source": "response.status", "expression": "$"}]
    }))
    .is_err());
    // 不支持的 operator。
    assert!(normalize_step_json(&serde_json::json!({
        "endpointId": uuid::Uuid::new_v4(),
        "assertions": [{"source": "response.status", "operator": "powerEquals", "expected": 1}]
    }))
    .is_err());
}

use crate::token::load_or_create_token;

async fn spawn_test_server() -> (String, String, SqlitePool, AgentState) {
    let dir = std::env::temp_dir().join(format!("miyo-agent-srv-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    let db_path = dir.join("test.db");
    let db = miyo_storage::db::init_db(&db_path).await.expect("建库");
    // 测试默认放开全部权限等级（默认集会拒 network_execute/destructive，
    // 干扰行为测试；权限专项测试自行收窄等级）。
    repo::set_setting(
        &db,
        MCP_PERMISSIONS_KEY,
        &serde_json::json!(["read", "write", "execute", "network_execute", "destructive"])
            .to_string(),
    )
    .await
    .unwrap();
    let token = load_or_create_token(&dir).expect("token");
    let state = AgentState::new(db.clone(), token.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let router = build_router(state.clone());
    tokio::spawn(async move {
        let _ = axum::serve(listener, router).await;
    });
    let url = format!("http://{addr}");
    (url, token, db, state)
}

fn client() -> reqwest::Client {
    reqwest::Client::new()
}

// ---------- 执行类路由测试（本地 echo 上游） ----------

/// 本地回显上游：/orders 返回固定 JSON（供提取），/pay 回显收到的 JSON
/// body，/echo 回显 Authorization 头与原文 body（供覆盖项断言）。
async fn spawn_upstream() -> String {
    use axum::routing::post;
    let app =
        axum::Router::new()
            .route(
                "/orders",
                get(|| async { Json(serde_json::json!({ "orderId": "A1024" })) }),
            )
            .route(
                "/pay",
                post(|body: String| async move {
                    Json(serde_json::json!({ "paid": true, "got": body }))
                }),
            )
            .route(
                "/echo",
                post(|headers: axum::http::HeaderMap, body: String| async move {
                    Json(serde_json::json!({
                        "auth": headers
                            .get("authorization")
                            .and_then(|v| v.to_str().ok())
                            .unwrap_or(""),
                        "body": body,
                    }))
                }),
            )
            .route(
                "/users/{id}",
                get(|AxumPath(id): AxumPath<String>| async move {
                    Json(serde_json::json!({ "userId": id }))
                }),
            );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    format!("http://{addr}")
}

fn make_endpoint(project_id: uuid::Uuid, name: &str, method: &str, path: &str) -> Endpoint {
    Endpoint {
        id: uuid::Uuid::new_v4(),
        project_id,
        folder_id: None,
        name: name.into(),
        method: method.parse().unwrap(),
        path: path.into(),
        description: String::new(),
        status: miyo_core::model::EndpointStatus::Developing,
        sort_order: 0,
        request: RequestSpec::default(),
        created_at: chrono::Utc::now(),
        updated_at: chrono::Utc::now(),
    }
}

#[tokio::test]
async fn execute_endpoint_sends_with_overrides() {
    let (url, token, db, _state) = spawn_test_server().await;
    let upstream = spawn_upstream().await;
    let project = repo::create_project(&db, "执行", "").await.unwrap();
    let ep = make_endpoint(project.id, "回显", "POST", &format!("{upstream}/echo"));
    repo::save_endpoint(&db, &ep).await.unwrap();

    let res = client()
        .post(format!("{url}/agent/endpoints/{}/execute", ep.id))
        .header("Authorization", &format!("Bearer {token}"))
        .json(&serde_json::json!({
            "headers": { "Authorization": "Bearer test-token" },
            "body": "hello-{{greeting}}",
            "variables": { "greeting": "你好" }
        }))
        .send()
        .await
        .unwrap();
    let status = res.status();
    let raw = res.text().await.unwrap_or_default();
    assert_eq!(status, StatusCode::OK, "执行应成功，响应：{raw}");
    let result: serde_json::Value = serde_json::from_str(&raw).unwrap();
    assert_eq!(result["status"], 200);
    assert_eq!(result["method"], "POST");
    // 覆盖头与变量渲染（{{greeting}} → 你好）都在上游回显中可见
    let echoed: serde_json::Value = serde_json::from_str(result["body"].as_str().unwrap()).unwrap();
    assert_eq!(echoed["auth"], "Bearer test-token");
    assert!(echoed["body"].as_str().unwrap().contains("hello-你好"));
    assert_eq!(result["bodyTruncated"], false);
    db.close().await;
}

#[tokio::test]
async fn execute_endpoint_relative_path_uses_base_url_variable() {
    let (url, token, db, _state) = spawn_test_server().await;
    let upstream = spawn_upstream().await;
    let project = repo::create_project(&db, "相对路径", "").await.unwrap();
    let mut with_base = repo::get_project(&db, project.id).await.unwrap();
    with_base
        .variables
        .insert("base_url".into(), upstream.clone());
    repo::save_project(&db, &with_base).await.unwrap();
    let ep = make_endpoint(project.id, "订单", "GET", "/orders");
    repo::save_endpoint(&db, &ep).await.unwrap();

    // 相对路径 → {{base_url}} 占位由项目变量渲染
    let res = client()
        .post(format!("{url}/agent/endpoints/{}/execute", ep.id))
        .header("Authorization", &format!("Bearer {token}"))
        .json(&serde_json::json!({}))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let result: serde_json::Value = res.json().await.unwrap();
    assert_eq!(result["status"], 200);
    assert_eq!(result["url"], format!("{upstream}/orders"));
    assert!(result["body"].as_str().unwrap().contains("A1024"));
    db.close().await;
}

#[tokio::test]
async fn execute_endpoint_without_base_url_is_validation_error() {
    let (url, token, db, _state) = spawn_test_server().await;
    let project = repo::create_project(&db, "无 base", "").await.unwrap();
    let ep = make_endpoint(project.id, "订单", "GET", "/orders");
    repo::save_endpoint(&db, &ep).await.unwrap();

    let res = client()
        .post(format!("{url}/agent/endpoints/{}/execute", ep.id))
        .header("Authorization", &format!("Bearer {token}"))
        .json(&serde_json::json!({}))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::BAD_REQUEST);
    let body: serde_json::Value = res.json().await.unwrap();
    assert_eq!(body["code"], "VALIDATION");
    db.close().await;
}

#[tokio::test]
async fn run_scenario_chains_variables_and_persists_history() {
    let (url, token, db, _state) = spawn_test_server().await;
    let upstream = spawn_upstream().await;
    let project = repo::create_project(&db, "链路执行", "").await.unwrap();
    let mut with_base = repo::get_project(&db, project.id).await.unwrap();
    with_base
        .variables
        .insert("base_url".into(), upstream.clone());
    repo::save_project(&db, &with_base).await.unwrap();

    // 步骤 1 下单（提取 orderId）→ 步骤 2 支付（body 引用 {{orderId}}）
    let order = make_endpoint(project.id, "下单", "GET", "/orders");
    let mut pay = make_endpoint(project.id, "支付", "POST", "/pay");
    pay.request.body = miyo_core::model::BodySpec::Json {
        raw: r#"{"orderId":"{{orderId}}"}"#.into(),
    };
    repo::save_endpoint(&db, &order).await.unwrap();
    repo::save_endpoint(&db, &pay).await.unwrap();
    let scenario = Scenario {
        setup: Vec::new(),
        teardown: Vec::new(),
        teardown_enabled: true,
        data_sets: Vec::new(),
        variables: Vec::new(),
        id: uuid::Uuid::new_v4(),
        project_id: project.id,
        name: "下单支付链路".into(),
        description: String::new(),
        category: String::new(),
        sort_order: 0,
        steps: vec![
            miyo_core::model::ScenarioStep {
                endpoint_id: Some(order.id),
                enabled: true,
                extract: serde_json::json!([{ "name": "orderId", "from": "body", "path": "$.orderId" }]),
                assertions: serde_json::json!([{ "type": "status", "op": "eq", "expected": "200" }]),
                retry: None,
                ..Default::default()
            },
            miyo_core::model::ScenarioStep {
                endpoint_id: Some(pay.id),
                enabled: true,
                extract: serde_json::json!([]),
                assertions: serde_json::json!([]),
                retry: None,
                ..Default::default()
            },
        ],
        script: None,
        folder_id: None,
        tags: Vec::new(),
        favorite: false,
        created_at: chrono::Utc::now(),
        updated_at: chrono::Utc::now(),
    };
    repo::save_scenario(&db, &scenario).await.unwrap();

    let res = client()
        .post(format!("{url}/agent/scenarios/{}/run", scenario.id))
        .header("Authorization", &format!("Bearer {token}"))
        .json(&serde_json::json!({ "stopOnFailure": true }))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let result: serde_json::Value = res.json().await.unwrap();
    assert_eq!(result["passed"], 2, "两步都应通过：{result}");
    assert_eq!(result["failed"], 0);
    // 链路变量：步 1 提取 orderId → 步 2 body 渲染 + 最终变量池可读
    assert_eq!(result["variables"]["orderId"], "A1024");
    assert_eq!(result["steps"][0]["extracted"]["orderId"], "A1024");
    let pay_body = result["steps"][1]["bodyPreview"].as_str().unwrap();
    assert!(
        pay_body.contains("A1024"),
        "支付步应收到链路变量：{pay_body}"
    );
    assert_eq!(result["steps"][0]["endpointName"], "下单");

    // 运行历史已落库（与 Tauri 命令同表）
    let runs = repo::list_scenario_runs(&db, scenario.id, 5).await.unwrap();
    assert_eq!(runs.len(), 1);
    assert_eq!(runs[0].ok_count, 2);
    db.close().await;
}

/// 续跑只打选中步骤：预览不发 HTTP，未知 {{$...}} 校验失败，
/// stepIndices + 上次变量不再重放下单。
#[tokio::test]
async fn scenario_preview_partial_rerun_and_dynamic_vars() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::{Arc, Mutex};

    #[derive(Clone)]
    struct Hits {
        orders: Arc<AtomicUsize>,
        pays: Arc<AtomicUsize>,
        setups: Arc<AtomicUsize>,
        last_pay: Arc<Mutex<String>>,
    }
    let hits = Hits {
        orders: Arc::new(AtomicUsize::new(0)),
        pays: Arc::new(AtomicUsize::new(0)),
        setups: Arc::new(AtomicUsize::new(0)),
        last_pay: Arc::new(Mutex::new(String::new())),
    };
    let app = axum::Router::new()
        .route(
            "/orders",
            get(
                |axum::extract::State(h): axum::extract::State<Hits>| async move {
                    h.orders.fetch_add(1, Ordering::SeqCst);
                    Json(serde_json::json!({ "orderId": "A1024" }))
                },
            ),
        )
        .route(
            "/pay",
            post(
                |axum::extract::State(h): axum::extract::State<Hits>, body: String| async move {
                    h.pays.fetch_add(1, Ordering::SeqCst);
                    *h.last_pay.lock().unwrap() = body.clone();
                    Json(serde_json::json!({ "paid": true, "got": body }))
                },
            ),
        )
        .route(
            "/setup",
            post(
                |axum::extract::State(h): axum::extract::State<Hits>| async move {
                    h.setups.fetch_add(1, Ordering::SeqCst);
                    Json(serde_json::json!({ "ready": true }))
                },
            ),
        )
        .with_state(hits.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let upstream = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });

    let (url, token, db, _state) = spawn_test_server().await;
    let project = repo::create_project(&db, "续跑", "").await.unwrap();
    let mut order = make_endpoint(project.id, "下单", "GET", &format!("{upstream}/orders"));
    order.request.body = miyo_core::model::BodySpec::Json {
        raw: r#"{"sku":"A"}"#.into(),
    };
    let pay = make_endpoint(project.id, "支付", "POST", &format!("{upstream}/pay"));
    repo::save_endpoint(&db, &order).await.unwrap();
    repo::save_endpoint(&db, &pay).await.unwrap();
    let auth = format!("Bearer {token}");

    let bad = client()
        .post(format!("{url}/agent/scenarios"))
        .header("Authorization", &auth)
        .json(&serde_json::json!({
            "name": "坏步骤",
            "projectId": project.id,
            "steps": [{ "endpointId": order.id, "stepTitle": "丢了" }]
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(bad.status(), StatusCode::BAD_REQUEST);
    let bad_body: serde_json::Value = bad.json().await.unwrap();
    assert!(
        bad_body["message"].as_str().unwrap().contains("stepTitle"),
        "{bad_body}"
    );

    let created = client()
            .post(format!("{url}/agent/scenarios"))
            .header("Authorization", &auth)
            .json(&serde_json::json!({
                "name": "下单后支付",
                "projectId": project.id,
                "setup": [{
                    "stepName": "准备库存",
                    "request": { "method": "POST", "url": format!("{upstream}/setup"), "spec": {} }
                }],
                "steps": [
                    {
                        "stepName": "创建订单",
                        "endpointId": order.id,
                        "extractors": [{ "name": "orderId", "source": "response.body", "expression": "$.orderId" }],
                        "assertions": [{ "source": "response.status", "op": "eq", "expected": 200 }]
                    },
                    {
                        "stepName": "支付订单",
                        "endpointId": pay.id,
                        "group": "wallet",
                        "overrides": {
                            "headers": { "X-Branch": "wallet" },
                            "body": "{\"orderId\":\"{{orderId}}\",\"ts\":\"{{$timestampMs}}\"}"
                        }
                    }
                ]
            }))
            .send()
            .await
            .unwrap();
    assert_eq!(created.status(), StatusCode::OK);
    let created: serde_json::Value = created.json().await.unwrap();
    let scenario_id = created["id"].as_str().unwrap();

    let slim = client()
        .get(format!(
            "{url}/agent/scenarios/{scenario_id}?includeEndpointSnapshot=false"
        ))
        .header("Authorization", &auth)
        .send()
        .await
        .unwrap();
    assert_eq!(slim.status(), StatusCode::OK);
    let slim: serde_json::Value = slim.json().await.unwrap();
    assert_eq!(slim["steps"][0]["stepName"], "创建订单");
    assert!(slim["steps"][0].get("request").is_none());
    assert_eq!(slim["steps"][1]["group"], "wallet");
    assert_eq!(slim["steps"][1]["stepName"], "支付订单");

    let preview = client()
        .post(format!("{url}/agent/scenarios/{scenario_id}/preview"))
        .header("Authorization", &auth)
        .json(&serde_json::json!({}))
        .send()
        .await
        .unwrap();
    assert_eq!(preview.status(), StatusCode::OK);
    let preview: serde_json::Value = preview.json().await.unwrap();
    assert_eq!(preview["dryRun"], true);
    assert_eq!(
        preview["steps"][0]["bodySource"], "endpoint",
        "没写 overrides.body 时应标出将发送接口里保存的示例 body"
    );
    assert!(preview["steps"][0]["body"]
        .as_str()
        .unwrap()
        .contains("sku"));
    assert_eq!(preview["steps"][1]["bodySource"], "override");
    let headers = preview["steps"][1]["headers"].as_array().unwrap();
    let branch = headers
        .iter()
        .find(|h| h["key"] == "X-Branch")
        .expect("覆盖头应出现在预览里");
    assert_eq!(branch["source"], "override");
    let unresolved = preview["steps"][1]["unresolvedPlaceholders"]
        .as_array()
        .unwrap();
    assert!(
        unresolved.iter().any(|v| v == "{{orderId}}"),
        "{unresolved:?}"
    );
    assert_eq!(hits.orders.load(Ordering::SeqCst), 0, "预览不能打上游");
    assert_eq!(hits.pays.load(Ordering::SeqCst), 0);
    assert_eq!(hits.setups.load(Ordering::SeqCst), 0);

    let grouped = client()
        .post(format!("{url}/agent/scenarios/{scenario_id}/preview"))
        .header("Authorization", &auth)
        .json(&serde_json::json!({ "groups": ["other"] }))
        .send()
        .await
        .unwrap()
        .json::<serde_json::Value>()
        .await
        .unwrap();
    assert_eq!(
        grouped["steps"][0]["selected"], true,
        "未分组步骤是共享步骤"
    );
    assert_eq!(grouped["steps"][1]["selected"], false);

    let report = client()
        .get(format!("{url}/agent/scenarios/{scenario_id}/validate"))
        .header("Authorization", &auth)
        .send()
        .await
        .unwrap()
        .json::<serde_json::Value>()
        .await
        .unwrap();
    assert_eq!(report["valid"], true, "{report}");

    let mut nope_url = format!("{upstream}/orders?k=");
    nope_url.push_str("{{$nope}}");
    let bad_dyn = client()
        .post(format!("{url}/agent/scenarios"))
        .header("Authorization", &auth)
        .json(&serde_json::json!({
            "name": "未知动态变量",
            "projectId": project.id,
            "steps": [{
                "name": "坏占位",
                "request": { "method": "GET", "url": nope_url, "spec": {} }
            }]
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(bad_dyn.status(), StatusCode::OK);
    let bad_dyn: serde_json::Value = bad_dyn.json().await.unwrap();
    let bad_id = bad_dyn["id"].as_str().unwrap();
    let unknown = client()
        .get(format!("{url}/agent/scenarios/{bad_id}/validate"))
        .header("Authorization", &auth)
        .send()
        .await
        .unwrap()
        .json::<serde_json::Value>()
        .await
        .unwrap();
    assert_eq!(unknown["valid"], false, "{unknown}");
    assert!(
        unknown["errors"]
            .as_array()
            .unwrap()
            .iter()
            .any(|e| e["code"] == "UNKNOWN_DYNAMIC_VARIABLE"),
        "{unknown}"
    );

    let full = client()
        .post(format!("{url}/agent/scenarios/{scenario_id}/run"))
        .header("Authorization", &auth)
        .json(&serde_json::json!({ "stopOnFailure": true }))
        .send()
        .await
        .unwrap();
    assert_eq!(full.status(), StatusCode::OK);
    let full: serde_json::Value = full.json().await.unwrap();
    assert_eq!(full["passed"], 2, "{full}");
    assert_eq!(full["steps"][0]["stepName"], "创建订单");
    assert_eq!(full["steps"][1]["stepName"], "支付订单");
    assert_eq!(full["steps"][1]["group"], "wallet");
    assert!(full["steps"][1]["bodyPreview"]
        .as_str()
        .unwrap()
        .contains("A1024"));
    assert!(full["setupResults"][0]["stepName"] == "准备库存");
    assert_eq!(hits.orders.load(Ordering::SeqCst), 1);
    assert_eq!(hits.pays.load(Ordering::SeqCst), 1);
    assert_eq!(hits.setups.load(Ordering::SeqCst), 1);
    let run_id = full["runId"].as_str().unwrap();

    let partial = client()
        .post(format!("{url}/agent/scenarios/{scenario_id}/run"))
        .header("Authorization", &auth)
        .json(&serde_json::json!({
            "stepIndices": [1],
            "reuseVariablesFromRunId": run_id,
            "includeBody": false
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(partial.status(), StatusCode::OK);
    let partial: serde_json::Value = partial.json().await.unwrap();
    assert_eq!(partial["passed"], 1, "{partial}");
    assert_eq!(partial["skipped"], 1, "{partial}");
    assert!(partial["steps"][1].get("bodyPreview").is_none());
    assert_eq!(partial["steps"][1]["stepName"], "支付订单");
    assert!(
        partial.get("setupResults").is_none()
            || partial["setupResults"].as_array().unwrap().is_empty()
    );
    assert_eq!(hits.orders.load(Ordering::SeqCst), 1, "续跑不能重放下单");
    assert_eq!(hits.setups.load(Ordering::SeqCst), 1, "续跑默认不跑 setup");
    assert_eq!(hits.pays.load(Ordering::SeqCst), 2);
    assert!(
        hits.last_pay.lock().unwrap().contains("A1024"),
        "应复用上次提取的 orderId：{}",
        hits.last_pay.lock().unwrap()
    );
    assert!(
        !hits.last_pay.lock().unwrap().contains("$timestampMs"),
        "毫秒时间戳应被渲染：{}",
        hits.last_pay.lock().unwrap()
    );

    let history = client()
        .get(format!("{url}/agent/scenarios/{scenario_id}/runs?limit=10"))
        .header("Authorization", &auth)
        .send()
        .await
        .unwrap()
        .json::<serde_json::Value>()
        .await
        .unwrap();
    let runs = history["runs"].as_array().unwrap();
    assert_eq!(runs.len(), 2);
    let passed: Vec<i64> = runs.iter().map(|r| r["passed"].as_i64().unwrap()).collect();
    assert!(passed.contains(&2) && passed.contains(&1), "{history}");
    assert!(runs.iter().all(|r| r["runId"].is_string()));

    let detail = client()
        .get(format!("{url}/agent/runs/{run_id}"))
        .header("Authorization", &auth)
        .send()
        .await
        .unwrap()
        .json::<serde_json::Value>()
        .await
        .unwrap();
    let steps = detail["steps"].as_array().unwrap();
    let pay = steps
        .iter()
        .find(|s| s["stepName"] == "支付订单")
        .expect("历史摘要应能按步骤名找到支付步");
    assert_eq!(pay["group"], "wallet");
    assert!(pay["phase"].is_null());
    let setup = steps
        .iter()
        .find(|s| s["stepName"] == "准备库存")
        .expect("历史摘要应保留 setup 步骤名");
    assert_eq!(setup["phase"], "setup");
    db.close().await;
}

#[tokio::test]
async fn get_environment_masks_unmarked_sensitive_keys() {
    let (url, token, db, _state) = spawn_test_server().await;
    let project = repo::create_project(&db, "环境脱敏", "").await.unwrap();
    let env = miyo_core::model::Environment {
        id: uuid::Uuid::new_v4(),
        project_id: project.id,
        name: "prod".into(),
        base_url: "http://x".into(),
        variables: vec![
            // 未勾选 sensitive，但键名命中敏感词根 → 也必须脱敏
            miyo_core::model::EnvironmentVariable {
                key: "api_key".into(),
                remote_value: "sk-plain-secret".into(),
                local_value: String::new(),
                enabled: true,
                local_override: None,
                sensitive: None,
                description: None,
            },
            // 显式标记 sensitive → 脱敏
            miyo_core::model::EnvironmentVariable {
                key: "pass".into(),
                remote_value: "hunter2".into(),
                local_value: String::new(),
                enabled: true,
                local_override: None,
                sensitive: Some(true),
                description: None,
            },
            // 普通变量 → 原样
            miyo_core::model::EnvironmentVariable {
                key: "region".into(),
                remote_value: "cn-north".into(),
                local_value: String::new(),
                enabled: true,
                local_override: None,
                sensitive: None,
                description: None,
            },
        ],
        created_at: chrono::Utc::now(),
        updated_at: chrono::Utc::now(),
    };
    repo::save_environment(&db, &env).await.unwrap();

    let res = client()
        .get(format!("{url}/agent/environments/{}", env.id))
        .header("Authorization", &format!("Bearer {token}"))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let body: serde_json::Value = res.json().await.unwrap();
    let vars = body["variables"].as_array().unwrap();
    let find = |k: &str| {
        vars.iter()
            .find(|v| v["key"] == k)
            .unwrap_or_else(|| panic!("缺变量 {k}"))
            .clone()
    };
    let api_key = find("api_key");
    assert_eq!(
        api_key["value"],
        miyo_sync::redact::PLACEHOLDER,
        "键名命中敏感词根（未标记）也必须脱敏"
    );
    assert_eq!(api_key["sensitive"], true);
    assert_eq!(find("pass")["value"], miyo_sync::redact::PLACEHOLDER);
    assert_eq!(find("region")["value"], "cn-north", "普通变量保留原值");
    db.close().await;
}

#[tokio::test]
async fn auth_rejects_non_local_host_header() {
    let (url, token, _db, _state) = spawn_test_server().await;
    let client = client();
    let base = |host: String| {
        client
            .get(format!("{url}/agent/health"))
            .header("Authorization", &format!("Bearer {token}"))
            .header("Host", host)
    };
    // 合法 Host：放行
    for ok in [
        "127.0.0.1",
        "localhost",
        "[::1]",
        "127.0.0.1:4010",
        "LOCALHOST",
    ] {
        let res = base(ok.to_string()).send().await.unwrap();
        assert_eq!(res.status(), StatusCode::OK, "Host {ok} 应放行");
    }
    // 攻击者域名（DNS rebinding 特征）：拒绝
    for bad in ["evil.example.com", "internal.corp:80"] {
        let res = base(bad.to_string()).send().await.unwrap();
        assert_eq!(res.status(), StatusCode::FORBIDDEN, "Host {bad} 应拒绝");
        let body: serde_json::Value = res.json().await.unwrap();
        assert_eq!(body["code"], "FORBIDDEN");
    }
    _db.close().await;
}

// ---------- P0 生命周期：并发闸原子性 / 注册表封顶 / cancelling 中间态 ----------

/// 注册表 / 并发闸测试用的最小状态（无 HTTP 服务）。
async fn registry_state() -> (AgentState, SqlitePool) {
    let dir = std::env::temp_dir().join(format!("miyo-agent-reg-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    let db = miyo_storage::db::init_db(&dir.join("t.db")).await.unwrap();
    (AgentState::new(db.clone(), "tok"), db)
}

#[tokio::test]
async fn concurrency_gate_is_atomic_and_rejects_over_limit() {
    let (state, db) = registry_state().await;
    // 直接以运行句柄压满并发闸：第 9 个必须被拒（判定与插入同锁）。
    for i in 0..MAX_CONCURRENT_RUNS {
        assert!(
            state.try_acquire_run_slot(&format!("run-{i}"), running_handle()),
            "前 {MAX_CONCURRENT_RUNS} 个应成功"
        );
    }
    assert!(
        !state.try_acquire_run_slot("run-extra", running_handle()),
        "超限必须被拒绝"
    );
    // 释放一个（置终态）后可再进。
    if let Some(h) = state.runs.lock().unwrap().get("run-0") {
        *h.status.lock().unwrap() = "completed";
    }
    assert!(state.try_acquire_run_slot("run-extra", running_handle()));
    db.close().await;
}

#[tokio::test]
async fn sweep_runs_caps_completed_entries() {
    let (state, db) = registry_state().await;
    for i in 0..(MAX_COMPLETED_RUNS + 10) {
        let h = running_handle();
        *h.status.lock().unwrap() = "completed";
        *h.finished_at.lock().unwrap() = Some(std::time::Instant::now());
        state.runs.lock().unwrap().insert(format!("done-{i}"), h);
    }
    state.sweep_runs();
    let completed = {
        let runs = state.runs.lock().unwrap();
        runs.values()
            .filter(|h| *h.status.lock().unwrap() == "completed")
            .count()
    };
    assert!(
        completed <= MAX_COMPLETED_RUNS,
        "终态条目必须封顶（{completed} > {MAX_COMPLETED_RUNS}）"
    );
    db.close().await;
}

#[tokio::test]
async fn drain_runs_aborts_stragglers_within_grace() {
    let (state, db) = registry_state().await;
    let handle = running_handle();
    // 模拟协作式取消无响应的任务：永挂 JoinHandle。
    let join = tokio::spawn(async {
        // 模拟取消令牌失效的长任务：sleep 一个远超 grace 的时长。
        tokio::time::sleep(std::time::Duration::from_secs(3600)).await;
    });
    *handle.join.lock().unwrap() = Some(join);
    // 引擎侧不响应（status 保持 running）。
    state
        .runs
        .lock()
        .unwrap()
        .insert("stuck-run".into(), handle);
    let started = std::time::Instant::now();
    state.drain_runs().await;
    // 必须在 grace + 余量内返回（不能等 3600s）。
    assert!(
        started.elapsed() < RUNS_SHUTDOWN_GRACE + std::time::Duration::from_secs(3),
        "drain_runs 必须有界返回：{:?}",
        started.elapsed()
    );
    db.close().await;
}

#[test]
fn terminal_status_helper() {
    assert!(run_status_terminal("completed"));
    assert!(run_status_terminal("failed"));
    assert!(!run_status_terminal("running"));
    assert!(!run_status_terminal("cancelling"));
}

// ---------- P0 脱敏：运行结果 / 用例定义 ----------

#[test]
fn redact_endpoint_result_masks_all_sensitive_outputs() {
    use miyo_sync::redact::PLACEHOLDER;
    use miyo_test::runner::{EndpointResult, StepResponse};
    let mut r = EndpointResult {
            endpoint_id: uuid::Uuid::new_v4(),
            endpoint_name: "login".into(),
            method: "POST".into(),
            path: "/login".into(),
            ok: true,
            status: Some(200),
            duration_ms: Some(1.0),
            request_error: Some(
                "error sending request for url (https://a.com/login?access_token=sec)".into(),
            ),
            outcomes: vec![miyo_test::assert::Outcome {
                description: "body.token eq".into(),
                passed: false,
                reason: None,
                expected: Some("eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxMjM0NTY3ODkwIn0.dozjgNryP4J3jVmNHl0w5N_XgL0n3I9PlFUP0THsR8U".into()),
                actual: Some("https://a.com/real?password=pw-1".into()),
            }],
            extracted: std::collections::HashMap::from([(
                "access_token".to_string(),
                "tok-1".to_string(),
            )]),
            url: Some("https://a.com/login?access_token=sec".into()),
            step_index: Some(0),
            cancelled: false,
            response: Some(StepResponse {
                status: 200,
                headers: vec![("Set-Cookie".to_string(), "sid=secret-session".to_string())],
                body: r#"{"token":"bt-1","keep":1}"#.into(),
                content_type: "application/json".into(),
                duration_ms: 1.0,
                size_bytes: 22,
                truncated: false,
                body_omitted: false,
                history_truncated: false,
                request: Some(miyo_http::client::RequestSnapshot {
                    method: "POST".into(),
                    url: "https://a.com/login?access_token=sec".into(),
                    url_template: None,
                    headers: vec![("Authorization".into(), "Bearer t".into())],
                    cookies: Vec::new(),
                    body: "{}".into(),
                    body_omitted: false,
                }),
            }),
            step_status: Some("success".into()),
            blocked_reason: None,
            loop_runs: None,
            phase: None,
            started_at: None,
            retry_log: Vec::new(),
        };
    redact_endpoint_result(&mut r);
    assert!(r.url.as_deref().unwrap().contains(PLACEHOLDER));
    assert_eq!(
        r.extracted.get("access_token").map(String::as_str),
        Some(PLACEHOLDER)
    );
    let resp = r.response.as_ref().unwrap();
    assert_eq!(
        resp.headers
            .iter()
            .find(|(k, _)| k == "Set-Cookie")
            .unwrap()
            .1,
        PLACEHOLDER,
        "Set-Cookie 必须脱敏"
    );
    assert!(
        !resp.body.contains("bt-1") && resp.body.contains(PLACEHOLDER),
        "JSON body 敏感字段必须脱敏：{}",
        resp.body
    );
    assert!(resp.body.contains("\"keep\":1"), "非敏感字段保留");
    let snap = resp.request.as_ref().unwrap();
    assert_eq!(
        snap.headers
            .iter()
            .find(|(k, _)| k == "Authorization")
            .unwrap()
            .1,
        PLACEHOLDER
    );
    assert!(snap.url.contains(PLACEHOLDER));
    // 断言值：JWT 形态 → 占位符；URL 凭据 → query 脱敏。
    let o = &r.outcomes[0];
    assert_eq!(o.expected.as_deref(), Some(PLACEHOLDER));
    assert!(
        !o.actual.as_deref().unwrap().contains("pw-1"),
        "actual 里的 URL 凭据必须脱敏：{:?}",
        o.actual
    );
    // request_error 里的 URL 凭据脱敏由 redact_message_urls 在映射层兜底。
}

#[test]
fn redact_test_case_masks_auth_headers_and_body() {
    use miyo_core::model::{ApiKeyLocation, AuthSpec, KeyValue, TestCase, TestCaseStatus};
    use miyo_sync::redact::PLACEHOLDER;
    let mut case = TestCase {
        id: uuid::Uuid::new_v4(),
        request_id: uuid::Uuid::new_v4(),
        name: "登录".into(),
        category: "正向".into(),
        folder: String::new(),
        method: miyo_core::model::HttpMethod::POST,
        url_path: "https://a.com/login?api_key=sec".into(),
        path_variables: Vec::new(),
        params: vec![KeyValue::new("next", "2")],
        headers: vec![KeyValue::new("Authorization", "Bearer t-1")],
        body_type: "json".into(),
        body_content: r#"{"user":"u","password":"pw-1"}"#.into(),
        assertions: serde_json::json!([]),
        extractors: serde_json::json!([]),
        auth: Some(AuthSpec::ApiKey {
            key: "X-Key".into(),
            value: "kv-1".into(),
            location: ApiKeyLocation::Header,
        }),
        timeout_ms: None,
        disable_cookies: false,
        sort_order: 0,
        last_run_status: TestCaseStatus::Untested,
        last_run_at: None,
        last_run_ok: None,
        last_run_fail: None,
        created_at: chrono::Utc::now(),
    };
    redact_test_case(&mut case);
    assert_eq!(case.headers[0].value, PLACEHOLDER);
    assert_eq!(case.params[0].value, "2", "非敏感参数保留");
    assert!(
        !case.body_content.contains("pw-1"),
        "JSON body 密码必须脱敏：{}",
        case.body_content
    );
    assert!(case.body_content.contains("u"), "非敏感字段保留");
    assert!(
        matches!(&case.auth, Some(AuthSpec::ApiKey { value, .. }) if value == PLACEHOLDER),
        "auth 凭据必须脱敏"
    );
}

#[test]
fn redact_url_masks_sensitive_query() {
    use miyo_sync::redact::PLACEHOLDER;
    assert_eq!(
        redact_url("https://x.com/api?access_token=abc&page=2"),
        format!("https://x.com/api?access_token={PLACEHOLDER}&page=2")
    );
    // 无 query 原样返回；非敏感参数不动
    assert_eq!(redact_url("https://x.com/api"), "https://x.com/api");
    assert_eq!(
        redact_url("https://x.com/api?page=2&size=10"),
        "https://x.com/api?page=2&size=10"
    );
}

/// 手工构造注册表句柄（取消 / 并发上限测试用）。
fn running_handle() -> RunHandle {
    RunHandle {
        status: Arc::new(std::sync::Mutex::new("running")),
        result: Arc::new(std::sync::Mutex::new(None)),
        cancel: Arc::new(tokio_util::sync::CancellationToken::new()),
        finished_at: Arc::new(std::sync::Mutex::new(None)),
        join: Arc::new(std::sync::Mutex::new(None)),
    }
}

#[tokio::test]
async fn cancel_run_endpoint_cancels_and_reports_states() {
    let (url, token, db, state) = spawn_test_server().await;
    // 在途运行：取消受理 + 令牌触发
    let handle = running_handle();
    let run_id = uuid::Uuid::new_v4();
    state
        .runs
        .lock()
        .unwrap()
        .insert(run_id.to_string(), handle.clone());
    let res = client()
        .post(format!("{url}/agent/runs/{run_id}/cancel"))
        .header("Authorization", &format!("Bearer {token}"))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let body: serde_json::Value = res.json().await.unwrap();
    assert_eq!(body["status"], "cancelling");
    assert!(handle.cancel.is_cancelled());

    // 已结束的运行：幂等返回 already-finished（令牌不再触发也无妨）
    *handle.status.lock().unwrap() = "completed";
    let res = client()
        .post(format!("{url}/agent/runs/{run_id}/cancel"))
        .header("Authorization", &format!("Bearer {token}"))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let body: serde_json::Value = res.json().await.unwrap();
    assert_eq!(body["status"], "completed");

    // 未知运行：404
    let res = client()
        .post(format!("{url}/agent/runs/{}/cancel", uuid::Uuid::new_v4()))
        .header("Authorization", &format!("Bearer {token}"))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::NOT_FOUND);
    db.close().await;
}

/// 数据驱动（MCP dataSets）：每组独立执行 / 独立落历史（meta.matrix）/
/// 响应为逐行汇总；行间变量零污染。
#[tokio::test]
async fn run_scenario_data_sets_runs_rows_isolated() {
    let (url, token, db, _state) = spawn_test_server().await;
    let upstream = spawn_upstream().await;
    let project = repo::create_project(&db, "数据驱动", "").await.unwrap();
    let mut with_base = repo::get_project(&db, project.id).await.unwrap();
    with_base
        .variables
        .insert("base_url".into(), upstream.clone());
    repo::save_project(&db, &with_base).await.unwrap();

    let users = make_endpoint(project.id, "用户", "GET", "/users/{{uid}}");
    repo::save_endpoint(&db, &users).await.unwrap();
    let scenario = Scenario {
        setup: Vec::new(),
        teardown: Vec::new(),
        teardown_enabled: true,
        data_sets: Vec::new(),
        variables: Vec::new(),
        id: uuid::Uuid::new_v4(),
        project_id: project.id,
        name: "多组用户查询".into(),
        description: String::new(),
        category: String::new(),
        sort_order: 0,
        steps: vec![miyo_core::model::ScenarioStep {
            endpoint_id: Some(users.id),
            enabled: true,
            extract: serde_json::json!([{ "name": "userId", "from": "body", "path": "$.userId" }]),
            assertions: serde_json::json!([]),
            retry: None,
            ..Default::default()
        }],
        script: None,
        folder_id: None,
        tags: Vec::new(),
        favorite: false,
        created_at: chrono::Utc::now(),
        updated_at: chrono::Utc::now(),
    };
    repo::save_scenario(&db, &scenario).await.unwrap();

    let res = client()
        .post(format!("{url}/agent/scenarios/{}/run", scenario.id))
        .header("Authorization", &format!("Bearer {token}"))
        .json(&serde_json::json!({
            "dataSets": [
                { "name": "组1", "vars": { "uid": "1" } },
                { "name": "组2", "vars": { "uid": "2" } }
            ]
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let result: serde_json::Value = res.json().await.unwrap();
    assert_eq!(result["kind"], "data-driven", "{result}");
    assert_eq!(result["total"], 2);
    assert_eq!(result["okRows"], 2);
    let rows = result["rows"].as_array().unwrap();
    assert_eq!(rows.len(), 2);
    // 行间隔离：每组提取自己的 userId。
    assert_eq!(rows[0]["steps"][0]["extracted"]["userId"], "1");
    assert_eq!(rows[1]["steps"][0]["extracted"]["userId"], "2");
    // 逐行独立落历史（meta.matrix 标注行信息；行 runId 即历史行 id，
    // get_run_result 可按响应 runId 查询该行）。
    let runs = repo::list_scenario_runs(&db, scenario.id, 10)
        .await
        .unwrap();
    assert_eq!(runs.len(), 2, "两组各落一条历史");
    for row in rows {
        let run_id = row["runId"].as_str().unwrap();
        assert!(
            runs.iter().any(|r| r.id.to_string() == run_id),
            "响应 runId {run_id} 应对应历史行；runs={:?}",
            runs.iter()
                .map(|r| (r.id.to_string(), r.meta_json.clone()))
                .collect::<Vec<_>>()
        );
    }
    let meta1: serde_json::Value = serde_json::from_str(
        runs.iter()
            .find(|r| {
                let meta: serde_json::Value =
                    serde_json::from_str(r.meta_json.as_deref().unwrap_or("null")).unwrap();
                meta["matrix"]["label"] == "组1"
            })
            .unwrap()
            .meta_json
            .as_deref()
            .unwrap(),
    )
    .unwrap();
    assert_eq!(meta1["matrix"]["kind"], "data");
    assert_eq!(meta1["matrix"]["label"], "组1");
    assert_eq!(
        meta1["matrix"]["groupId"], result["runId"],
        "groupId 关联同组行"
    );
    db.close().await;
}

/// 生命周期（agent 引擎）：setup 提取 → 主步骤引用 → teardown 清理；
/// 响应带 setupResults / teardownResults（phase 标注），历史行含 phase 行。
#[tokio::test]
async fn run_scenario_lifecycle_setup_teardown_via_agent() {
    let (url, token, db, _state) = spawn_test_server().await;
    let upstream = spawn_upstream().await;
    let project = repo::create_project(&db, "生命周期", "").await.unwrap();
    let mut with_base = repo::get_project(&db, project.id).await.unwrap();
    with_base
        .variables
        .insert("base_url".into(), upstream.clone());
    repo::save_project(&db, &with_base).await.unwrap();

    let login = make_endpoint(project.id, "登录", "POST", "/echo");
    let mut users = make_endpoint(project.id, "用户", "GET", "/users/{{uid}}");
    users.path = "/users/{{uid}}".into();
    let mut del = make_endpoint(project.id, "清理", "DELETE", "/orders/x");
    del.path = "/orders/x".into();
    repo::save_endpoint(&db, &login).await.unwrap();
    repo::save_endpoint(&db, &users).await.unwrap();
    repo::save_endpoint(&db, &del).await.unwrap();

    // setup / teardown 为内联步骤（agent 引擎按内联物化）。
    let scenario = Scenario {
        setup: vec![miyo_core::model::ScenarioStep {
            endpoint_id: None,
            enabled: true,
            request: Some(miyo_core::model::ScenarioInlineRequest {
                method: "POST".into(),
                url: "{{base_url}}/echo".into(),
                spec: miyo_core::model::RequestSpec {
                    body: miyo_core::model::BodySpec::Text { raw: "42".into() },
                    ..Default::default()
                },
            }),
            extract: serde_json::json!([{ "name": "uid", "from": "body", "path": "$.body" }]),
            assertions: serde_json::json!([]),
            retry: None,
            ..Default::default()
        }],
        teardown: vec![miyo_core::model::ScenarioStep {
            endpoint_id: Some(del.id),
            enabled: true,
            extract: serde_json::json!([]),
            assertions: serde_json::json!([]),
            retry: None,
            ..Default::default()
        }],
        teardown_enabled: true,
        data_sets: Vec::new(),
        variables: Vec::new(),
        id: uuid::Uuid::new_v4(),
        project_id: project.id,
        name: "生命周期链路".into(),
        description: String::new(),
        category: String::new(),
        sort_order: 0,
        steps: vec![miyo_core::model::ScenarioStep {
            endpoint_id: Some(users.id),
            enabled: true,
            extract: serde_json::json!([{ "name": "userId", "from": "body", "path": "$.userId" }]),
            assertions: serde_json::json!([]),
            retry: None,
            ..Default::default()
        }],
        script: None,
        folder_id: None,
        tags: Vec::new(),
        favorite: false,
        created_at: chrono::Utc::now(),
        updated_at: chrono::Utc::now(),
    };
    repo::save_scenario(&db, &scenario).await.unwrap();

    let res = client()
        .post(format!("{url}/agent/scenarios/{}/run", scenario.id))
        .header("Authorization", &format!("Bearer {token}"))
        .json(&serde_json::json!({}))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let result: serde_json::Value = res.json().await.unwrap();
    assert_eq!(result["passed"], 1, "{result}");
    // 响应带生命周期摘要（phase 标注）。
    assert_eq!(result["setupResults"][0]["phase"], "setup");
    assert_eq!(result["teardownResults"][0]["phase"], "teardown");
    // setup 的提取（uid）流入主步骤 URL：/users/42 → userId=42。
    assert_eq!(result["steps"][0]["url"], format!("{upstream}/users/42"));
    assert_eq!(result["steps"][0]["extracted"]["userId"], "42");

    // 历史：results_json = setup(phase) + 主步骤 + teardown(phase)。
    let runs = repo::list_scenario_runs(&db, scenario.id, 5).await.unwrap();
    assert_eq!(runs.len(), 1);
    let history: Vec<miyo_test::runner::EndpointResult> =
        serde_json::from_str(&runs[0].results_json).unwrap();
    assert_eq!(history.len(), 3, "setup + 主 + teardown 三行");
    assert_eq!(history[0].phase.as_deref(), Some("setup"));
    assert_eq!(history[1].phase, None);
    assert_eq!(history[2].phase.as_deref(), Some("teardown"));
    // 成败计数只看主步骤。
    assert_eq!(runs[0].ok_count, 1);
    db.close().await;
}

#[tokio::test]
async fn run_scenario_async_rejects_when_concurrent_cap_reached() {
    let (url, token, db, state) = spawn_test_server().await;
    let upstream = spawn_upstream().await;
    let project = repo::create_project(&db, "并发上限", "").await.unwrap();
    let mut with_base = repo::get_project(&db, project.id).await.unwrap();
    with_base
        .variables
        .insert("base_url".into(), upstream.clone());
    repo::save_project(&db, &with_base).await.unwrap();
    let order = make_endpoint(project.id, "下单", "GET", "/orders");
    repo::save_endpoint(&db, &order).await.unwrap();
    let scenario = Scenario {
        setup: Vec::new(),
        teardown: Vec::new(),
        teardown_enabled: true,
        data_sets: Vec::new(),
        variables: Vec::new(),
        id: uuid::Uuid::new_v4(),
        project_id: project.id,
        name: "占位场景".into(),
        description: String::new(),
        category: String::new(),
        sort_order: 0,
        steps: vec![miyo_core::model::ScenarioStep {
            endpoint_id: Some(order.id),
            enabled: true,
            extract: serde_json::json!([]),
            assertions: serde_json::json!([]),
            retry: None,
            ..Default::default()
        }],
        script: None,
        folder_id: None,
        tags: Vec::new(),
        favorite: false,
        created_at: chrono::Utc::now(),
        updated_at: chrono::Utc::now(),
    };
    repo::save_scenario(&db, &scenario).await.unwrap();

    // 占满并发额度
    for i in 0..MAX_CONCURRENT_RUNS {
        state
            .runs
            .lock()
            .unwrap()
            .insert(format!("busy-{i}"), running_handle());
    }
    let res = client()
        .post(format!("{url}/agent/scenarios/{}/run", scenario.id))
        .header("Authorization", &format!("Bearer {token}"))
        .json(&serde_json::json!({ "wait": false }))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::BAD_REQUEST);
    let body: serde_json::Value = res.json().await.unwrap();
    assert_eq!(body["code"], "VALIDATION");
    assert!(body["message"].as_str().unwrap().contains("并发"));
    db.close().await;
}

#[tokio::test]
async fn run_scenario_async_redacts_memory_result_variables() {
    let (url, token, db, _state) = spawn_test_server().await;
    let upstream = spawn_upstream().await;
    let project = repo::create_project(&db, "内存脱敏", "").await.unwrap();
    let mut with_base = repo::get_project(&db, project.id).await.unwrap();
    with_base
        .variables
        .insert("base_url".into(), upstream.clone());
    repo::save_project(&db, &with_base).await.unwrap();
    let order = make_endpoint(project.id, "下单", "GET", "/orders");
    repo::save_endpoint(&db, &order).await.unwrap();
    let scenario = Scenario {
        setup: Vec::new(),
        teardown: Vec::new(),
        teardown_enabled: true,
        data_sets: Vec::new(),
        variables: Vec::new(),
        id: uuid::Uuid::new_v4(),
        project_id: project.id,
        name: "异步脱敏".into(),
        description: String::new(),
        category: String::new(),
        sort_order: 0,
        steps: vec![miyo_core::model::ScenarioStep {
            endpoint_id: Some(order.id),
            enabled: true,
            extract: serde_json::json!([]),
            assertions: serde_json::json!([]),
            retry: None,
            ..Default::default()
        }],
        script: None,
        folder_id: None,
        tags: Vec::new(),
        favorite: false,
        created_at: chrono::Utc::now(),
        updated_at: chrono::Utc::now(),
    };
    repo::save_scenario(&db, &scenario).await.unwrap();

    // wait=false 异步运行：注入敏感变量，完成后内存结果必须脱敏
    let res = client()
        .post(format!("{url}/agent/scenarios/{}/run", scenario.id))
        .header("Authorization", &format!("Bearer {token}"))
        .json(&serde_json::json!({
            "wait": false,
            "variables": { "apiToken": "sk-secret-123", "plainNote": "可读" }
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let started: serde_json::Value = res.json().await.unwrap();
    let run_id = started["runId"].as_str().unwrap().to_string();

    // 轮询到终态（最长 ~10s；回显上游即时响应，通常一两轮内完成）
    let mut final_body: Option<serde_json::Value> = None;
    for _ in 0..100 {
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        let poll = client()
            .get(format!("{url}/agent/runs/{run_id}"))
            .header("Authorization", &format!("Bearer {token}"))
            .send()
            .await
            .unwrap();
        assert_eq!(poll.status(), StatusCode::OK);
        let body: serde_json::Value = poll.json().await.unwrap();
        if body["status"] != "running" {
            final_body = Some(body);
            break;
        }
    }
    let body = final_body.expect("异步运行应在超时前完成");
    assert_eq!(body["status"], "completed", "最终态：{body}");
    assert_eq!(body["passed"], 1);
    assert_eq!(
        body["variables"]["apiToken"],
        miyo_sync::redact::PLACEHOLDER,
        "内存结果的敏感变量必须脱敏"
    );
    assert_eq!(body["variables"]["plainNote"], "可读", "非敏感变量保留");
    db.close().await;
}

/// 验收主链路（电商下单 → 支付预览 → 支付）：DB 场景 → 控制面运行 →
/// 变量链路自动传递 → 断言 → 运行历史落库。
#[tokio::test]
async fn run_scenario_ecommerce_full_chain() {
    use axum::routing::get as axum_get;
    let (url, token, db, _state) = spawn_test_server().await;
    let auth = format!("Bearer {token}");

    // 三步上游：校验链路传参（缺参 400）+ 金额数字类型。
    let app = axum::Router::new()
            .route(
                "/shop/orders",
                axum::routing::post(|| async {
                    Json(serde_json::json!({
                        "orderNo": "SO-1",
                        "payToken": "pt-9"
                    }))
                }),
            )
            .route(
                "/shop/pay-preview",
                axum_get(|Query(q): Query<std::collections::HashMap<String, String>>| async move {
                    let ok = q.get("orderNo").map(|v| v == "SO-1").unwrap_or(false)
                        && q.get("payToken").map(|v| v == "pt-9").unwrap_or(false);
                    if ok {
                        (axum::http::StatusCode::OK, Json(serde_json::json!({"payableAmount": 388.2})))
                    } else {
                        (axum::http::StatusCode::BAD_REQUEST, Json(serde_json::json!({"error": "x"})))
                    }
                }),
            )
            .route(
                "/shop/pay",
                axum::routing::post(|body: String| async move {
                    let v: serde_json::Value = serde_json::from_str(&body).unwrap_or_default();
                    let number_amount = matches!(v.get("amount"), Some(serde_json::Value::Number(_)));
                    if number_amount && v.get("payToken").and_then(|t| t.as_str()) == Some("pt-9") {
                        // 回显金额类型：类型保留渲染的验证信号（数字 ≠ 字符串）。
                        (axum::http::StatusCode::OK, Json(serde_json::json!({"status": "PAID", "tradeNo": "ALI-1", "amountWasNumber": number_amount})))
                    } else {
                        (axum::http::StatusCode::BAD_REQUEST, Json(serde_json::json!({"error": "x"})))
                    }
                }),
            );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let upstream = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });

    // 项目变量 base_url → 上游。
    let project = repo::create_project(&db, "电商验收", "").await.unwrap();
    let mut with_base = repo::get_project(&db, project.id).await.unwrap();
    with_base
        .variables
        .insert("base_url".into(), upstream.clone());
    repo::save_project(&db, &with_base).await.unwrap();

    let order = make_endpoint(project.id, "创建订单", "POST", "/shop/orders");
    // 预览：Query 带第 1 步提取的 orderNo / payToken（种子场景同款）。
    let mut preview = make_endpoint(project.id, "支付预览", "GET", "/shop/pay-preview");
    preview.request.params = vec![
        miyo_core::model::KeyValue::new("orderNo", "{{orderNo}}"),
        miyo_core::model::KeyValue::new("payToken", "{{payToken}}"),
    ];
    let mut pay = make_endpoint(project.id, "确认支付", "POST", "/shop/pay");
    pay.request.body = miyo_core::model::BodySpec::Json {
        raw: r#"{"amount": "{{payableAmount}}", "payToken": "{{payToken}}"}"#.into(),
    };
    for ep in [&order, &preview, &pay] {
        repo::save_endpoint(&db, ep).await.unwrap();
    }
    let scenario = Scenario {
        setup: Vec::new(),
        teardown: Vec::new(),
        teardown_enabled: true,
        data_sets: Vec::new(),
        variables: Vec::new(),
        id: uuid::Uuid::new_v4(),
        project_id: project.id,
        name: "电商主流程".into(),
        description: String::new(),
        category: "电商".into(),
        sort_order: 0,
        steps: vec![
            miyo_core::model::ScenarioStep {
                endpoint_id: Some(order.id),
                enabled: true,
                extract: serde_json::json!([
                    {"name": "orderNo", "from": "body", "path": "$.orderNo"},
                    {"name": "payToken", "from": "body", "path": "$.payToken"}
                ]),
                assertions: serde_json::json!([{"type": "status", "op": "eq", "expected": 200}]),
                retry: None,
                ..Default::default()
            },
            miyo_core::model::ScenarioStep {
                endpoint_id: Some(preview.id),
                enabled: true,
                extract: serde_json::json!([
                    {"name": "payableAmount", "from": "body", "path": "$.payableAmount"}
                ]),
                assertions: serde_json::json!([{"type": "status", "op": "eq", "expected": 200}]),
                retry: None,
                ..Default::default()
            },
            miyo_core::model::ScenarioStep {
                endpoint_id: Some(pay.id),
                enabled: true,
                extract: serde_json::json!([
                    {"name": "tradeNo", "from": "body", "path": "$.tradeNo"}
                ]),
                assertions: serde_json::json!([
                    {"type": "jsonpath", "path": "$.status", "op": "eq", "expected": "PAID"}
                ]),
                retry: None,
                ..Default::default()
            },
        ],
        script: None,
        folder_id: None,
        tags: Vec::new(),
        favorite: false,
        created_at: chrono::Utc::now(),
        updated_at: chrono::Utc::now(),
    };
    repo::save_scenario(&db, &scenario).await.unwrap();

    // 控制面运行。
    let res = client()
        .post(format!("{url}/agent/scenarios/{}/run", scenario.id))
        .header("Authorization", &auth)
        .json(&serde_json::json!({ "stopOnFailure": false }))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let body: serde_json::Value = res.json().await.unwrap();
    assert_eq!(body["passed"], 3, "三步全过：{body}");
    assert_eq!(body["failed"], 0);
    // 变量链路：无需手动复制任何返回值。
    assert_eq!(body["variables"]["orderNo"], "SO-1");
    assert_eq!(body["variables"]["payableAmount"], "388.2");
    assert_eq!(body["variables"]["tradeNo"], "ALI-1");
    // 第三步：金额保持数字（类型保留）——上游校验通过且回显 amountWasNumber=true。
    let steps = body["steps"].as_array().unwrap();
    let pay_body = steps[2]["bodyPreview"].as_str().unwrap_or("");
    let resp: serde_json::Value = serde_json::from_str(pay_body).unwrap_or_default();
    assert_eq!(
        resp["amountWasNumber"],
        serde_json::json!(true),
        "金额应为数字类型：{pay_body}"
    );

    // 运行历史已落库（可回看）。
    let runs = repo::list_scenario_runs(&db, scenario.id, 5).await.unwrap();
    assert_eq!(runs.len(), 1);
    assert_eq!(runs[0].ok_count, 3);
    db.close().await;
}

#[tokio::test]
async fn run_scenario_stop_on_failure_halts() {
    let (url, token, db, _state) = spawn_test_server().await;
    let upstream = spawn_upstream().await;
    let project = repo::create_project(&db, "失败即停", "").await.unwrap();
    let mut with_base = repo::get_project(&db, project.id).await.unwrap();
    with_base
        .variables
        .insert("base_url".into(), upstream.clone());
    repo::save_project(&db, &with_base).await.unwrap();
    let a = make_endpoint(project.id, "会失败", "GET", "/orders");
    let b = make_endpoint(project.id, "不应执行", "GET", "/users/1");
    repo::save_endpoint(&db, &a).await.unwrap();
    repo::save_endpoint(&db, &b).await.unwrap();
    let scenario = Scenario {
        setup: Vec::new(),
        teardown: Vec::new(),
        teardown_enabled: true,
        data_sets: Vec::new(),
        variables: Vec::new(),
        id: uuid::Uuid::new_v4(),
        project_id: project.id,
        name: "停".into(),
        description: String::new(),
        category: String::new(),
        sort_order: 0,
        steps: vec![
            miyo_core::model::ScenarioStep {
                endpoint_id: Some(a.id),
                enabled: true,
                extract: serde_json::json!([]),
                // 断言 500 但上游返回 200 → 失败
                assertions: serde_json::json!([{ "type": "status", "op": "eq", "expected": "500" }]),
                retry: None,
                ..Default::default()
            },
            miyo_core::model::ScenarioStep {
                endpoint_id: Some(b.id),
                enabled: true,
                extract: serde_json::json!([]),
                assertions: serde_json::json!([]),
                retry: None,
                ..Default::default()
            },
        ],
        script: None,
        folder_id: None,
        tags: Vec::new(),
        favorite: false,
        created_at: chrono::Utc::now(),
        updated_at: chrono::Utc::now(),
    };
    repo::save_scenario(&db, &scenario).await.unwrap();

    let res = client()
        .post(format!("{url}/agent/scenarios/{}/run", scenario.id))
        .header("Authorization", &format!("Bearer {token}"))
        .json(&serde_json::json!({ "stopOnFailure": true }))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let result: serde_json::Value = res.json().await.unwrap();
    assert_eq!(result["stoppedOnFailure"], true);
    assert_eq!(result["failed"], 1);
    assert_eq!(result["skipped"], 1, "第二步应被跳过：{result}");
    // 失败步 + skipped 占位行（禁用 / 早停语义对齐 runner）。
    assert_eq!(result["steps"].as_array().unwrap().len(), 2);
    assert_eq!(result["steps"][1]["ok"], false, "skipped 行非成功态");
    assert!(
        !result["steps"][0]["assertionFailures"]
            .as_array()
            .unwrap()
            .is_empty(),
        "失败断言明细应在"
    );
    db.close().await;
}

#[tokio::test]
async fn get_endpoint_detail_and_missing() {
    let (url, token, db, _state) = spawn_test_server().await;
    let project = repo::create_project(&db, "详情", "").await.unwrap();
    let ep = make_endpoint(project.id, "详情接口", "GET", "/detail");
    repo::save_endpoint(&db, &ep).await.unwrap();
    let auth = format!("Bearer {token}");

    let res = client()
        .get(format!("{url}/agent/endpoints/{}/detail", ep.id))
        .header("Authorization", &auth)
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let detail: serde_json::Value = res.json().await.unwrap();
    assert_eq!(detail["name"], "详情接口");
    assert_eq!(detail["path"], "/detail");

    let res = client()
        .get(format!(
            "{url}/agent/endpoints/{}/detail",
            uuid::Uuid::new_v4()
        ))
        .header("Authorization", &auth)
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::NOT_FOUND);
    db.close().await;
}

#[tokio::test]
async fn disabled_execute_tools_are_403() {
    let (url, token, db, _state) = spawn_test_server().await;
    let upstream = spawn_upstream().await;
    let project = repo::create_project(&db, "停用", "").await.unwrap();
    let mut with_base = repo::get_project(&db, project.id).await.unwrap();
    with_base
        .variables
        .insert("base_url".into(), upstream.clone());
    repo::save_project(&db, &with_base).await.unwrap();
    let ep = make_endpoint(project.id, "订单", "GET", "/orders");
    repo::save_endpoint(&db, &ep).await.unwrap();
    let scenario = Scenario {
        setup: Vec::new(),
        teardown: Vec::new(),
        teardown_enabled: true,
        data_sets: Vec::new(),
        variables: Vec::new(),
        id: uuid::Uuid::new_v4(),
        project_id: project.id,
        name: "停用场景".into(),
        description: String::new(),
        category: String::new(),
        sort_order: 0,
        steps: vec![],
        script: None,
        folder_id: None,
        tags: Vec::new(),
        favorite: false,
        created_at: chrono::Utc::now(),
        updated_at: chrono::Utc::now(),
    };
    repo::save_scenario(&db, &scenario).await.unwrap();
    repo::set_setting(
        &db,
        MCP_DISABLED_TOOLS_KEY,
        &serde_json::json!(["send_endpoint", "run_scenario"]).to_string(),
    )
    .await
    .unwrap();
    let auth = format!("Bearer {token}");

    let res = client()
        .post(format!("{url}/agent/endpoints/{}/execute", ep.id))
        .header("Authorization", &auth)
        .json(&serde_json::json!({}))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::FORBIDDEN);
    let res = client()
        .post(format!("{url}/agent/scenarios/{}/run", scenario.id))
        .header("Authorization", &auth)
        .json(&serde_json::json!({}))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::FORBIDDEN);
    db.close().await;
}

#[tokio::test]
async fn disabled_tool_blocks_route_and_reflects_in_tools_endpoint() {
    let (url, token, db, _state) = spawn_test_server().await;
    let auth = format!("Bearer {token}");

    // 停用 list_projects
    repo::set_setting(
        &db,
        MCP_DISABLED_TOOLS_KEY,
        &serde_json::json!(["list_projects"]).to_string(),
    )
    .await
    .unwrap();

    // /agent/tools 如实反映
    let res = client()
        .get(format!("{url}/agent/tools"))
        .header("Authorization", &auth)
        .send()
        .await
        .unwrap();
    let tools: Vec<serde_json::Value> = res.json().await.unwrap();
    let lp = tools.iter().find(|t| t["name"] == "list_projects").unwrap();
    assert_eq!(lp["enabled"], false);
    assert_eq!(lp["kind"], "read");
    let sc = tools.iter().find(|t| t["name"] == "save_curl").unwrap();
    assert_eq!(sc["enabled"], true);

    // 路由 403（TOOL_DISABLED）
    let res = client()
        .get(format!("{url}/agent/projects"))
        .header("Authorization", &auth)
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::FORBIDDEN);
    let body: serde_json::Value = res.json().await.unwrap();
    assert_eq!(body["code"], "TOOL_DISABLED");

    // 其他工具不受影响（health 免检）
    let res = client()
        .get(format!("{url}/agent/health"))
        .header("Authorization", &auth)
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);

    // 重新启用 → 路由恢复
    repo::set_setting(
        &db,
        MCP_DISABLED_TOOLS_KEY,
        &serde_json::json!([]).to_string(),
    )
    .await
    .unwrap();
    let res = client()
        .get(format!("{url}/agent/projects"))
        .header("Authorization", &auth)
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
}

#[tokio::test]
async fn create_scenario_endpoint_semantics() {
    use serde_json::json;

    let (url, token, db, _state) = spawn_test_server().await;
    let project = repo::create_project(&db, "下单项目", "").await.unwrap();
    let other = repo::create_project(&db, "另一个项目", "").await.unwrap();
    let make_ep = |pid: uuid::Uuid, name: &str| miyo_core::model::Endpoint {
        id: uuid::Uuid::new_v4(),
        project_id: pid,
        folder_id: None,
        name: name.into(),
        method: miyo_core::model::HttpMethod::POST,
        path: "/orders".into(),
        description: String::new(),
        status: miyo_core::model::EndpointStatus::Developing,
        sort_order: 0,
        request: miyo_core::model::RequestSpec::default(),
        created_at: chrono::Utc::now(),
        updated_at: chrono::Utc::now(),
    };
    let ep = make_ep(project.id, "下单");
    let foreign = make_ep(other.id, "别家的接口");
    repo::save_endpoint(&db, &ep).await.unwrap();
    repo::save_endpoint(&db, &foreign).await.unwrap();
    let auth = format!("Bearer {token}");

    // 指定命名项目 + 一步 → 201/200 + 落库 + sort_order 追加到尾
    let res = client()
        .post(format!("{url}/agent/scenarios"))
        .header("Authorization", &auth)
        .json(&json!({
            "name": "收单链路",
            "projectId": project.id,
            "endpointIds": [ep.id],
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let body: serde_json::Value = res.json().await.unwrap();
    let new_id: uuid::Uuid = body["id"].as_str().unwrap().parse().unwrap();
    assert_eq!(body["stepCount"], 1);
    let saved = repo::get_scenario(&db, new_id).await.unwrap();
    assert_eq!(saved.steps.len(), 1);
    assert_eq!(saved.steps[0].endpoint_id, Some(ep.id));

    // 空名 → 400（Validation）
    let res = client()
        .post(format!("{url}/agent/scenarios"))
        .header("Authorization", &auth)
        .json(&json!({ "name": "   ", "projectId": project.id }))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::BAD_REQUEST);

    // 引用别的项目的接口 → 400，且不落库
    let res = client()
        .post(format!("{url}/agent/scenarios"))
        .header("Authorization", &auth)
        .json(&json!({
            "name": "跨项目",
            "projectId": project.id,
            "endpointIds": [foreign.id],
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::BAD_REQUEST);
    assert_eq!(
        repo::list_scenarios(&db, project.id).await.unwrap().len(),
        1
    );

    // 工具停用 → 403 TOOL_DISABLED
    repo::set_setting(
        &db,
        MCP_DISABLED_TOOLS_KEY,
        &json!(["create_scenario"]).to_string(),
    )
    .await
    .unwrap();
    let res = client()
        .post(format!("{url}/agent/scenarios"))
        .header("Authorization", &auth)
        .json(&json!({ "name": "停用后", "projectId": project.id }))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn scenario_script_collaboration_flow() {
    use miyo_core::model::{Scenario, ScenarioStep};
    use serde_json::json;

    let (url, token, db, _state) = spawn_test_server().await;
    let project = repo::create_project(&db, "链路", "").await.unwrap();
    let ep = miyo_core::model::Endpoint {
        id: uuid::Uuid::new_v4(),
        project_id: project.id,
        folder_id: None,
        name: "文章详情".into(),
        method: miyo_core::model::HttpMethod::GET,
        path: "/posts/1".into(),
        description: String::new(),
        status: miyo_core::model::EndpointStatus::Developing,
        sort_order: 0,
        request: miyo_core::model::RequestSpec::default(),
        created_at: chrono::Utc::now(),
        updated_at: chrono::Utc::now(),
    };
    repo::save_endpoint(&db, &ep).await.unwrap();
    let scenario = Scenario {
        setup: Vec::new(),
        teardown: Vec::new(),
        teardown_enabled: true,
        data_sets: Vec::new(),
        variables: Vec::new(),
        id: uuid::Uuid::new_v4(),
        project_id: project.id,
        name: "链路演示".into(),
        description: String::new(),
        category: String::new(),
        sort_order: 0,
        steps: vec![ScenarioStep {
            endpoint_id: Some(ep.id),
            enabled: true,
            extract: json!([{ "name": "userId", "from": "body", "path": "$.userId" }]),
            assertions: json!([]),
            retry: None,
            ..Default::default()
        }],
        script: None,
        folder_id: None,
        tags: Vec::new(),
        favorite: false,
        created_at: chrono::Utc::now(),
        updated_at: chrono::Utc::now(),
    };
    repo::save_scenario(&db, &scenario).await.unwrap();

    let auth = format!("Bearer {token}");

    // 列表（projectId 缺省 → 唯一项目自动选中）
    let res = client()
        .get(format!("{url}/agent/scenarios"))
        .header("Authorization", &auth)
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let list: Vec<serde_json::Value> = res.json().await.unwrap();
    assert_eq!(list.len(), 1);
    assert_eq!(list[0]["stepCount"], 1);
    assert_eq!(list[0]["hasCustomScript"], false);

    // 详情：链路变量 + 接口配置内嵌
    let res = client()
        .get(format!("{url}/agent/scenarios/{}", scenario.id))
        .header("Authorization", &auth)
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let detail: serde_json::Value = res.json().await.unwrap();
    assert_eq!(detail["chainVariables"], json!(["userId"]));
    assert_eq!(detail["steps"][0]["endpointName"], "文章详情");
    assert_eq!(detail["steps"][0]["path"], "/posts/1");
    assert!(detail["script"].is_null());

    // 写脚本 → 持久化；再传空串 → 清除
    let res = client()
        .put(format!("{url}/agent/scenarios/{}/script", scenario.id))
        .header("Authorization", &auth)
        .json(&json!({ "script": "const BASE = 'https://x';" }))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let result: serde_json::Value = res.json().await.unwrap();
    assert_eq!(result["scriptSet"], true);
    let reloaded = repo::get_scenario(&db, scenario.id).await.unwrap();
    assert_eq!(
        reloaded.script.as_deref(),
        Some("const BASE = 'https://x';")
    );

    let res = client()
        .put(format!("{url}/agent/scenarios/{}/script", scenario.id))
        .header("Authorization", &auth)
        .json(&json!({ "script": "  " }))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let result: serde_json::Value = res.json().await.unwrap();
    assert_eq!(result["scriptSet"], false);
    let reloaded = repo::get_scenario(&db, scenario.id).await.unwrap();
    assert!(reloaded.script.is_none());

    // 不存在的场景 → 404
    let res = client()
        .get(format!("{url}/agent/scenarios/{}", uuid::Uuid::new_v4()))
        .header("Authorization", &auth)
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn rejects_missing_and_wrong_token() {
    let (url, token, _db, _state) = spawn_test_server().await;
    // 无 token → 401（health 现为公开探针——challenge-proof 见
    // health_challenge_proof_verifies_token 测试；鉴权面用 /agent/projects）
    let res = client()
        .get(format!("{url}/agent/projects"))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::UNAUTHORIZED);
    // 错误 token → 401
    let res = client()
        .get(format!("{url}/agent/projects"))
        .header("Authorization", "Bearer wrong")
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::UNAUTHORIZED);
    // 正确 token → 200
    let res = client()
        .get(format!("{url}/agent/health"))
        .header("Authorization", &format!("Bearer {token}"))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    // X-Agent-Token 头同样可用
    let res = client()
        .get(format!("{url}/agent/health"))
        .header("X-Agent-Token", &token)
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
}

#[tokio::test]
async fn import_curl_creates_project_and_endpoint() {
    let (url, token, db, state) = spawn_test_server().await;
    let mut rx = state.subscribe();

    let command = r#"curl -X POST -H "Content-Type: application/json" -d '{"sku":"A1"}' https://api.example.com/orders?channel=app"#;
    let res: ImportCurlResult = client()
        .post(format!("{url}/agent/curl"))
        .header("Authorization", &format!("Bearer {token}"))
        .json(&serde_json::json!({ "command": command }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();

    assert_eq!(res.method, "POST");
    assert_eq!(res.path, "/orders");
    assert_eq!(res.base_url, "https://api.example.com");
    assert!(res.warning.is_none());

    // 事件已广播
    let event = rx.recv().await.unwrap();
    assert!(matches!(event, AgentEvent::EndpointImported { .. }));

    // 落库可查：自动创建了「Agent 导入」项目 + base_url 变量
    let projects = repo::list_projects(&db).await.unwrap();
    assert_eq!(projects.len(), 1);
    assert_eq!(
        projects[0].variables.get("base_url").map(String::as_str),
        Some("https://api.example.com")
    );
    let endpoints = repo::list_endpoints(&db, projects[0].id).await.unwrap();
    assert_eq!(endpoints.len(), 1);
    assert_eq!(endpoints[0].path, "/orders");
    assert_eq!(endpoints[0].request.params[0].key, "channel");

    // 列表端点可用
    let list: Vec<serde_json::Value> = client()
        .get(format!("{url}/agent/endpoints/{}", projects[0].id))
        .header("X-Agent-Token", &token)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(list.len(), 1);

    db.close().await;
}

#[tokio::test]
async fn list_endpoints_page_redacts_credentials() {
    use miyo_core::model::{AuthSpec, KeyValue};
    use miyo_sync::redact::PLACEHOLDER;

    let (url, token, db, _state) = spawn_test_server().await;
    let project = repo::create_project(&db, "P", "").await.unwrap();
    let created = repo::create_endpoint(&db, project.id, None, "secret-ep")
        .await
        .unwrap();
    let mut ep = created.clone();
    ep.request.auth = AuthSpec::Bearer {
        token: "bearer-secret".into(),
    };
    ep.request.headers = vec![
        KeyValue::new("Authorization", "Bearer header-secret"),
        KeyValue::new("X-Trace", "keep-me"),
    ];
    ep.request.params = vec![
        KeyValue::new("access_token", "query-secret"),
        KeyValue::new("page", "2"),
    ];
    ep.request.body = BodySpec::Json {
        raw: r#"{"password":"body-secret","name":"ok"}"#.into(),
    };
    repo::update_endpoint(&db, &ep).await.unwrap();

    let res = client()
        .get(format!("{url}/agent/endpoints/{}", project.id))
        .header("X-Agent-Token", &token)
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let raw = res.text().await.unwrap();
    for secret in [
        "bearer-secret",
        "header-secret",
        "query-secret",
        "body-secret",
    ] {
        assert!(!raw.contains(secret), "敏感值泄露：{secret} -> {raw}");
    }
    assert!(raw.contains(PLACEHOLDER));
    assert!(raw.contains("keep-me"));
    assert!(raw.contains("\"page\""));
    db.close().await;
}

#[tokio::test]
async fn ambiguous_project_without_id_returns_candidates() {
    let (url, token, db, _state) = spawn_test_server().await;
    for name in ["A", "B"] {
        let now = chrono::Utc::now();
        repo::save_project(
            &db,
            &Project {
                id: uuid::Uuid::new_v4(),
                name: name.into(),
                description: String::new(),
                variables: Default::default(),
                team_id: None,
                mock_port: None,
                created_at: now,
                updated_at: now,
            },
        )
        .await
        .unwrap();
    }
    let res = client()
        .post(format!("{url}/agent/curl"))
        .header("Authorization", &format!("Bearer {token}"))
        .json(&serde_json::json!({ "command": "curl https://x.com/ping" }))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::BAD_REQUEST);
    let body: ApiErrorBody = res.json().await.unwrap();
    assert_eq!(body.code, "VALIDATION");
    assert!(body.message.contains("GET /agent/projects"));
    db.close().await;
}

#[tokio::test]
async fn base_url_conflict_yields_warning_not_overwrite() {
    let (url, token, db, _state) = spawn_test_server().await;
    let now = chrono::Utc::now();
    let project = Project {
        id: uuid::Uuid::new_v4(),
        name: "已有项目".into(),
        description: String::new(),
        variables: [(
            "base_url".to_string(),
            "https://prod.example.com".to_string(),
        )]
        .into_iter()
        .collect(),
        team_id: None,
        mock_port: None,
        created_at: now,
        updated_at: now,
    };
    repo::save_project(&db, &project).await.unwrap();

    let res: ImportCurlResult = client()
        .post(format!("{url}/agent/curl"))
        .header("Authorization", &format!("Bearer {token}"))
        .json(&serde_json::json!({
            "command": "curl https://other.example.com/items",
            "projectId": project.id
        }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();

    assert_eq!(
        res.base_url, "https://prod.example.com",
        "不得覆盖既有 base_url"
    );
    let warn = res.warning.expect("应包含不一致警告");
    assert!(warn.contains("https://other.example.com"));

    // 用户数据未被篡改
    let reloaded = repo::get_project(&db, project.id).await.unwrap();
    assert_eq!(
        reloaded.variables.get("base_url").map(String::as_str),
        Some("https://prod.example.com")
    );
    db.close().await;
}

#[tokio::test]
async fn malformed_command_is_400() {
    let (url, token, _db, _state) = spawn_test_server().await;
    let res = client()
        .post(format!("{url}/agent/curl"))
        .header("Authorization", &format!("Bearer {token}"))
        .json(&serde_json::json!({ "command": "curl -X GET -H 'a: 1'" }))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::BAD_REQUEST);
}

// ---------- P0 MCP 权限模型：服务端权威校验（不依赖 MCP 层隐藏） ----------

/// 把权限等级写入 settings（测试辅助）。
async fn set_permissions(db: &SqlitePool, levels: &[&str]) {
    repo::set_setting(
        db,
        MCP_PERMISSIONS_KEY,
        &serde_json::json!(levels).to_string(),
    )
    .await
    .unwrap();
}

#[tokio::test]
async fn network_execute_is_independent_from_execute_and_read() {
    let (url, token, db, _state) = spawn_test_server().await;
    let http = client();
    // 仅启用 execute：send_endpoint（network_execute）必须被拒，
    // 场景运行（execute）不被权限拦截。
    set_permissions(&db, &["execute"]).await;

    // send_endpoint：权限在参数校验之前（路由第一行），任意参数都 403。
    let resp = http
        .post(format!(
            "{url}/agent/endpoints/{}/execute",
            uuid::Uuid::new_v4()
        ))
        .header("Authorization", format!("Bearer {token}"))
        .json(&serde_json::json!({}))
        .send()
        .await
        .unwrap();
    assert_eq!(
        resp.status(),
        403,
        "network_execute 关闭时 send_endpoint 必须 403"
    );
    let body: serde_json::Value = resp.json().await.unwrap();
    assert_eq!(body["code"], "PERMISSION_DENIED", "{body}");
    assert!(
        body["message"]
            .as_str()
            .unwrap()
            .contains("network_execute"),
        "拒绝消息必须包含等级标识：{body}"
    );

    // run_scenario（execute）：路由可达（403 不会出现；参数错误 / 场景缺失才是预期）。
    let resp = http
        .post(format!(
            "{url}/agent/scenarios/{}/run",
            uuid::Uuid::new_v4()
        ))
        .header("Authorization", format!("Bearer {token}"))
        .json(&serde_json::json!({}))
        .send()
        .await
        .unwrap();
    assert_ne!(
        resp.status(),
        403,
        "execute 启用时 run_scenario 不得被权限拦截"
    );

    // list_projects（read）：read 未启用 → 403。
    let resp = http
        .get(format!("{url}/agent/projects"))
        .header("Authorization", format!("Bearer {token}"))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), 403, "read 关闭时 list_projects 必须 403");

    db.close().await;
}

#[tokio::test]
async fn destructive_permission_gates_delete_endpoints() {
    let (url, token, db, _state) = spawn_test_server().await;
    let http = client();
    // spawn 预置了全开：先复位为默认缺省（删除键）——destructive 默认关闭。
    repo::delete_setting(&db, MCP_PERMISSIONS_KEY)
        .await
        .unwrap();
    // 默认权限（缺省 = read/write/execute）：delete_scenario（destructive）必须 403。
    let resp = http
        .delete(format!("{url}/agent/scenarios/{}", uuid::Uuid::new_v4()))
        .header("Authorization", format!("Bearer {token}"))
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status(), 403, "destructive 默认关闭：删除场景必须 403");
    let body: serde_json::Value = resp.json().await.unwrap();
    assert_eq!(body["code"], "PERMISSION_DENIED");

    // 显式启用 destructive → 路由放行（404 = 场景不存在，不再是权限错误）。
    set_permissions(&db, &["read", "write", "execute", "destructive"]).await;
    let resp = http
        .delete(format!("{url}/agent/scenarios/{}", uuid::Uuid::new_v4()))
        .header("Authorization", format!("Bearer {token}"))
        .send()
        .await
        .unwrap();
    assert_eq!(
        resp.status(),
        404,
        "destructive 启用后应到达业务层（场景不存在 404）"
    );

    db.close().await;
}

#[tokio::test]
async fn default_permissions_exclude_high_risk() {
    // 手工建库（不经 spawn_test_server——它会预置全开权限）。
    let dir = std::env::temp_dir().join(format!("miyo-agent-def-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    let db = miyo_storage::db::init_db(&dir.join("t.db")).await.unwrap();
    let state = AgentState::new(db.clone(), "tok");
    // 全新库（未配置 mcp_permissions）：默认 = read/write/execute。
    let enabled = state.enabled_permissions().await;
    assert!(enabled.contains(&PermissionLevel::Read));
    assert!(enabled.contains(&PermissionLevel::Write));
    assert!(enabled.contains(&PermissionLevel::Execute));
    assert!(!enabled.contains(&PermissionLevel::NetworkExecute));
    assert!(!enabled.contains(&PermissionLevel::Destructive));
    // 空数组 = 用户全关（显式配置优先于默认集）。
    set_permissions(&db, &[]).await;
    assert!(state.enabled_permissions().await.is_empty());
    db.close().await;
}

/// 发现协议：无凭据探针换 challenge 证明——正确 token 的客户端通过，
/// 错误 token 的客户端证明不匹配被拒（恶意监听者无法收割 token）。
#[tokio::test]
async fn health_challenge_proof_verifies_token() {
    use crate::client::ControlClient;
    let (url, token, _db, _state) = spawn_test_server().await;
    // 正确 token：证明匹配。
    let good = ControlClient::new(url.clone(), token);
    assert!(good.health().await.is_ok(), "真控制面证明应通过");
    // 错误 token：无法验证证明（防伪装）。
    let rogue = ControlClient::new(url.clone(), "wrong-token");
    assert!(rogue.health().await.is_err(), "伪装客户端证明必须失败");
    // 无凭据探针确实没有发送 Bearer（握手期零凭据暴露由协议保证，
    // 此处验证公开探针不要求鉴权头）。
    let res = client()
        .get(format!("{url}/agent/health?challenge=abc"))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let body: serde_json::Value = res.json().await.unwrap();
    assert!(body["proof"].as_str().is_some());
}

#[tokio::test]
async fn unknown_tool_returns_tool_not_found_code() {
    // 工具守卫对注册表外的名字返回 TOOL_NOT_FOUND（注册完整性兜底）。
    let dir = std::env::temp_dir().join(format!("miyo-agent-reg-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    let db = miyo_storage::db::init_db(&dir.join("t.db")).await.unwrap();
    let state = AgentState::new(db.clone(), "tok");
    let err = ensure_tool_allowed(&state, "not_a_real_tool").await;
    let (status, body) = err.unwrap_err();
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(body.code, "TOOL_NOT_FOUND");
    db.close().await;
}
