//! 调度总览聚合测试：Mock Server 验证指标来源、有界查询与不支持能力的显式降级。

use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{json, Value};
use tiny_http::{Header, Method, Request, Response, Server};

use miyo_xxl_job_sidecar::api::dashboard::{overview, DashboardQuery};
use miyo_xxl_job_sidecar::manager::InstanceManager;
use miyo_xxl_job_sidecar::protocol::{AdminSaveParams, HttpsConfig};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Profile {
    Legacy,
    V33,
}

#[derive(Clone, Copy)]
struct Scenario {
    profile: Profile,
    empty: bool,
}

#[derive(Clone, Debug)]
struct Recorded {
    path: String,
    query: String,
}

fn json_response(status: u16, value: &Value) -> Response<std::io::Cursor<Vec<u8>>> {
    Response::from_string(serde_json::to_string(value).unwrap())
        .with_status_code(status)
        .with_header(
            Header::from_bytes(
                &b"Content-Type"[..],
                &b"application/json; charset=utf-8"[..],
            )
            .unwrap(),
        )
}

fn parse_pairs(input: &str) -> Vec<(String, String)> {
    url::form_urlencoded::parse(input.as_bytes())
        .into_owned()
        .collect()
}

fn q_value(q: &[(String, String)], key: &str) -> Option<String> {
    q.iter().find(|(k, _)| k == key).map(|(_, v)| v.clone())
}

fn start_mock(scenario: Scenario) -> (String, Arc<Mutex<Vec<Recorded>>>) {
    let server = Server::http("127.0.0.1:0").unwrap();
    let port = server.server_addr().to_ip().unwrap().port();
    let recorded = Arc::new(Mutex::new(Vec::new()));
    let rec_clone = Arc::clone(&recorded);
    let ctx = "/xxl-job-admin";
    let base_url = format!("http://127.0.0.1:{port}{ctx}");
    std::thread::spawn(move || {
        for request in server.incoming_requests() {
            handle_request(request, scenario, ctx, &rec_clone);
        }
    });
    (base_url, recorded)
}

fn handle_request(
    mut request: Request,
    scenario: Scenario,
    ctx: &str,
    recorded: &Arc<Mutex<Vec<Recorded>>>,
) {
    let method = request.method().clone();
    let full_url = request.url().to_string();
    let (path, query) = match full_url.split_once('?') {
        Some((p, q)) => (p.to_string(), q.to_string()),
        None => (full_url.clone(), String::new()),
    };
    let mut body = String::new();
    let _ = request.as_reader().read_to_string(&mut body);
    let _form = parse_pairs(&body);
    recorded.lock().unwrap().push(Recorded {
        path: path.clone(),
        query: query.clone(),
    });
    let q = parse_pairs(&query);
    let legacy = scenario.profile == Profile::Legacy;
    let envelope = |data: Value| {
        if legacy {
            json!({"code": 200, "msg": null, "content": data})
        } else {
            json!({"code": 200, "msg": null, "data": data})
        }
    };
    let page = |items: Value, total: u64| {
        if legacy {
            json!({"recordsTotal": total, "recordsFiltered": total, "data": items})
        } else {
            json!({"code": 200, "msg": null, "data": {"total": total, "data": items}})
        }
    };

    let response = if method == Method::Post && path == format!("{ctx}/login") {
        json_response(200, &json!({"code": 200, "msg": null, "content": "ok"})).with_header(
            Header::from_bytes(
                &b"Set-Cookie"[..],
                format!("XXL_JOB_LOGIN_IDENTITY=token; Path={ctx}; HttpOnly").as_bytes(),
            )
            .unwrap(),
        )
    } else if path.ends_with("/jobinfo/pageList") {
        let status = q_value(&q, "triggerStatus")
            .and_then(|v| v.parse::<i64>().ok())
            .unwrap_or(-1);
        let limit = q_value(&q, "length")
            .or_else(|| q_value(&q, "pagesize"))
            .and_then(|v| v.parse::<usize>().ok())
            .unwrap_or(20);
        if scenario.empty {
            json_response(200, &page(json!([]), 0))
        } else if limit <= 1 && (status == 1 || status == 0) {
            json_response(200, &page(json!([]), 1))
        } else {
            let items = json!([
                {"id": 1, "jobGroup": 1, "jobDesc": "任务一", "name": "任务一", "triggerStatus": 1},
                {"id": 2, "jobGroup": 1, "jobDesc": "任务二", "name": "任务二", "triggerStatus": 0}
            ]);
            json_response(200, &page(items, 2))
        }
    } else if path.ends_with("/jobinfo/nextTriggerTime") {
        json_response(200, &envelope(json!(["2026-12-30 00:00:00"])))
    } else if path.ends_with("/jobgroup/pageList") {
        if scenario.empty {
            json_response(200, &page(json!([]), 0))
        } else {
            let items = json!([
                {"id": 1, "appname": "demo-app", "title": "示例执行器", "addressList": "", "registryList": []}
            ]);
            json_response(200, &page(items, 1))
        }
    } else if path.ends_with("/jobgroup/loadById") {
        json_response(
            200,
            &envelope(json!({
                "id": 1,
                "appname": "demo-app",
                "title": "示例执行器",
                "registryList": ["http://127.0.0.1:9999", "http://127.0.0.1:9998"],
                "addressList": ""
            })),
        )
    } else if path.ends_with("/joblog/pageList") {
        let job_id = q_value(&q, "jobId")
            .and_then(|v| v.parse::<i64>().ok())
            .unwrap_or(0);
        let log_status = q_value(&q, "logStatus")
            .and_then(|v| v.parse::<i64>().ok())
            .unwrap_or(-1);
        let limit = q_value(&q, "length")
            .or_else(|| q_value(&q, "pagesize"))
            .and_then(|v| v.parse::<usize>().ok())
            .unwrap_or(20);
        if scenario.profile == Profile::V33 && job_id < 1 {
            json_response(
                200,
                &json!({"code": 500, "msg": "请选择任务", "data": null}),
            )
        } else if scenario.empty {
            json_response(200, &page(json!([]), 0))
        } else if limit <= 1 {
            let total = match log_status {
                1 => 30,
                2 => 10,
                _ => 40,
            };
            json_response(200, &page(json!([]), total))
        } else {
            let items = if log_status == 2 {
                json!([
                    {"id": 201, "jobGroup": 1, "jobId": 1, "triggerTime": "2026-12-29 09:00:00", "triggerCode": 500, "triggerMsg": "trigger failed", "handleTime": null, "handleCode": 0, "handleMsg": ""},
                    {"id": 202, "jobGroup": 1, "jobId": 2, "triggerTime": "2026-12-29 08:00:00", "triggerCode": 200, "triggerMsg": "ok", "handleTime": "2026-12-29 08:00:01", "handleCode": 500, "handleMsg": "handle failed"}
                ])
            } else {
                json!([
                    {"id": 101, "jobGroup": 1, "jobId": 1, "triggerTime": "2026-12-29 10:00:00", "triggerCode": 200, "triggerMsg": "ok", "handleTime": "2026-12-29 10:00:01", "handleCode": 200, "handleMsg": "ok"},
                    {"id": 102, "jobGroup": 1, "jobId": 2, "triggerTime": "2026-12-29 10:01:00", "triggerCode": 200, "triggerMsg": "ok", "handleTime": null, "handleCode": 0, "handleMsg": ""}
                ])
            };
            json_response(200, &page(items, 2))
        }
    } else {
        Response::from_string("not found").with_status_code(404)
    };
    let _ = request.respond(response);
}

fn temp_dirs(name: &str) -> (std::path::PathBuf, std::path::PathBuf) {
    static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let seq = SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let base = std::env::temp_dir().join(format!(
        "miyo-xxl-dashboard-test-{name}-{}-{stamp}-{seq}",
        std::process::id()
    ));
    let data = base.join("data");
    let plugin = base.join("plugin");
    std::fs::create_dir_all(&data).unwrap();
    std::fs::create_dir_all(&plugin).unwrap();
    (data, plugin)
}

async fn setup(scenario: Scenario) -> (InstanceManager, String, Arc<Mutex<Vec<Recorded>>>) {
    let (base_url, recorded) = start_mock(scenario);
    let (data, plugin) = temp_dirs("case");
    let manager = InstanceManager::new(&plugin, Some(&data));
    let saved = manager
        .save(AdminSaveParams {
            instance_id: None,
            name: "测试实例".to_string(),
            base_url,
            username: "admin".to_string(),
            password: Some("s3cret".to_string()),
            xxl_job_version: Some("auto".to_string()),
            timeout_ms: Some(3000),
            https: Some(HttpsConfig::default()),
            is_default: None,
            is_production: None,
        
            environment: None,
        })
        .await
        .unwrap();
    let id = saved.instance.instance_id;
    manager.login(&id).await.unwrap();
    (manager, id, recorded)
}

#[tokio::test]
async fn dashboard_aggregates_from_bounded_admin_queries() {
    let (manager, id, recorded) = setup(Scenario {
        profile: Profile::Legacy,
        empty: false,
    })
    .await;
    let client = manager.client_for(&id).await.unwrap();
    let data = overview(&client, &DashboardQuery::default()).await.unwrap();

    assert_eq!(data.job_total, 2);
    assert_eq!(data.job_running, Some(1));
    assert_eq!(data.job_stopped, Some(1));
    assert_eq!(data.executor_total, 1);
    assert_eq!(data.executor_online, Some(1));
    assert_eq!(data.executor_online_nodes, Some(2));
    assert!(data.logs_supported);
    assert_eq!(data.today_trigger, Some(40));
    assert_eq!(data.today_success, Some(30));
    assert_eq!(data.today_failure, Some(10));
    assert_eq!(data.trends.len(), 7);
    assert_eq!(data.trends[6].total, Some(40));
    assert_eq!(data.failure_ranking.len(), 2);
    assert_eq!(data.failure_ranking[0].job_name.as_deref(), Some("任务一"));
    assert_eq!(data.recent_failures.len(), 2);
    assert_eq!(data.recent_records[0].job_name.as_deref(), Some("任务一"));
    assert_eq!(data.recent_executions.len(), 1);

    // 所有日志查询都必须有界：计数用 limit=1，排行 / 最近记录不超过 100。
    let requests = recorded.lock().unwrap();
    for req in requests
        .iter()
        .filter(|r| r.path.ends_with("/joblog/pageList"))
    {
        let q = parse_pairs(&req.query);
        let limit = q_value(&q, "length")
            .or_else(|| q_value(&q, "pagesize"))
            .and_then(|v| v.parse::<u64>().ok())
            .unwrap();
        assert!(limit <= 100, "日志查询未限制数据量：{limit}");
    }
}

#[tokio::test]
async fn dashboard_marks_log_metrics_unsupported_when_all_jobs_scope_is_rejected() {
    let (manager, id, _) = setup(Scenario {
        profile: Profile::V33,
        empty: false,
    })
    .await;
    let client = manager.client_for(&id).await.unwrap();
    let data = overview(&client, &DashboardQuery::default()).await.unwrap();
    assert_eq!(data.job_total, 2);
    assert_eq!(data.job_running, Some(1));
    assert_eq!(data.executor_total, 1);
    assert!(!data.logs_supported);
    assert!(data.today_trigger.is_none());
    assert!(data.today_success.is_none());
    assert!(data.today_failure.is_none());
    assert!(data.trends.is_empty());
    assert!(data.failure_ranking.is_empty());
    assert!(data.recent_failures.is_empty());
    assert!(data.logs_unsupported_reason.is_some());
}

#[tokio::test]
async fn dashboard_returns_zero_counts_and_empty_lists_for_empty_admin() {
    let (manager, id, _) = setup(Scenario {
        profile: Profile::Legacy,
        empty: true,
    })
    .await;
    let client = manager.client_for(&id).await.unwrap();
    let data = overview(&client, &DashboardQuery::default()).await.unwrap();
    assert_eq!(data.job_total, 0);
    assert_eq!(data.job_running, Some(0));
    assert_eq!(data.job_stopped, Some(0));
    assert_eq!(data.executor_total, 0);
    assert_eq!(data.executor_online, Some(0));
    assert_eq!(data.today_trigger, Some(0));
    assert_eq!(data.today_success, Some(0));
    assert_eq!(data.today_failure, Some(0));
    assert_eq!(data.trends.len(), 7);
    assert!(data.trends.iter().all(|t| t.total == Some(0)));
    assert!(data.recent_records.is_empty());
    assert!(data.recent_failures.is_empty());
}
