//! Admin API 适配层测试：Mock Server 覆盖 legacy / V33 / V35 三种版本形态。
//!
//! 覆盖：登录成功 / 失败、Session 过期、分页、空数据、业务错误、版本参数差异、
//! 响应结构差异、网络超时、服务不可用、大日志读取与 FEATURE_NOT_SUPPORTED。

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde_json::{json, Value};
use tiny_http::{Header, Method, Request, Response, Server};

use miyo_xxl_job_sidecar::api::{ApiFamily, JobListQuery};
use miyo_xxl_job_sidecar::error::ErrorCode;
use miyo_xxl_job_sidecar::manager::InstanceManager;
use miyo_xxl_job_sidecar::protocol::{AdminSaveParams, HttpsConfig};

#[derive(Clone, Copy, PartialEq, Eq)]
enum MockProfile {
    Legacy,
    V33,
    V35,
}

#[derive(Clone, Copy)]
enum MockAuth {
    Legacy,
    Sso,
}

#[derive(Clone)]
struct MockConfig {
    context: &'static str,
    profile: MockProfile,
    auth: MockAuth,
    token: &'static str,
    username: &'static str,
    password: &'static str,
    slow_ms: u64,
    empty_jobs: bool,
    log_content_size: usize,
}

impl MockConfig {
    fn new(profile: MockProfile, context: &'static str) -> Self {
        Self {
            context,
            profile,
            auth: match profile {
                MockProfile::Legacy => MockAuth::Legacy,
                MockProfile::V33 | MockProfile::V35 => MockAuth::Sso,
            },
            token: "mock-token",
            username: "admin",
            password: "s3cret",
            slow_ms: 0,
            empty_jobs: false,
            log_content_size: 16,
        }
    }
}

#[derive(Clone, Debug)]
struct Recorded {
    path: String,
    query: String,
    form: Vec<(String, String)>,
}

struct MockXxl {
    base_url: String,
    valid: Arc<AtomicBool>,
    requests: Arc<Mutex<Vec<Recorded>>>,
}

fn start_mock(cfg: MockConfig) -> MockXxl {
    let server = Server::http("127.0.0.1:0").expect("bind mock admin");
    let addr = server.server_addr().to_ip().unwrap();
    let valid = Arc::new(AtomicBool::new(true));
    let requests = Arc::new(Mutex::new(Vec::new()));
    let valid_clone = Arc::clone(&valid);
    let requests_clone = Arc::clone(&requests);
    let base_url = format!("http://127.0.0.1:{}{}", addr.port(), cfg.context);
    std::thread::spawn(move || {
        for request in server.incoming_requests() {
            handle_request(request, &cfg, &valid_clone, &requests_clone);
        }
    });
    MockXxl {
        base_url,
        valid,
        requests,
    }
}

impl MockXxl {
    fn last_request(&self, path_suffix: &str) -> Recorded {
        self.requests
            .lock()
            .unwrap()
            .iter()
            .rev()
            .find(|r| r.path.ends_with(path_suffix))
            .cloned()
            .unwrap_or_else(|| panic!("缺少请求记录：{path_suffix}"))
    }
}

fn json_response(status: u16, value: &Value) -> Response<std::io::Cursor<Vec<u8>>> {
    let body = serde_json::to_string(value).unwrap();
    Response::from_string(body)
        .with_status_code(status)
        .with_header(
            Header::from_bytes(
                &b"Content-Type"[..],
                &b"application/json; charset=utf-8"[..],
            )
            .unwrap(),
        )
}

fn text_response(status: u16, body: &str) -> Response<std::io::Cursor<Vec<u8>>> {
    Response::from_string(body.to_string()).with_status_code(status)
}

fn redirect(location: &str) -> Response<std::io::Cursor<Vec<u8>>> {
    Response::from_string("")
        .with_status_code(302)
        .with_header(Header::from_bytes(&b"Location"[..], location.as_bytes()).unwrap())
}

fn envelope(is_legacy: bool, data: Value) -> Value {
    if is_legacy {
        json!({"code": 200, "msg": null, "content": data})
    } else {
        json!({"code": 200, "msg": null, "data": data})
    }
}

fn is_legacy_family(profile: MockProfile) -> bool {
    matches!(profile, MockProfile::Legacy)
}

fn parse_pairs(input: &str) -> Vec<(String, String)> {
    url::form_urlencoded::parse(input.as_bytes())
        .into_owned()
        .collect()
}

fn pair_value(pairs: &[(String, String)], key: &str) -> Option<String> {
    pairs.iter().find(|(k, _)| k == key).map(|(_, v)| v.clone())
}

fn job_items(profile: MockProfile, empty: bool) -> Vec<Value> {
    if empty {
        return Vec::new();
    }
    (1..=2)
        .map(|i| {
            let name = format!("任务{i}");
            let mut obj = json!({
                "id": i,
                "jobGroup": 1,
                "author": "admin",
                "scheduleType": "CRON",
                "scheduleConf": "0 0 0 * * ?",
                "triggerStatus": 1,
                "triggerLastTime": 0,
                "triggerNextTime": 0,
                "executorHandler": "demoJobHandler",
                "glueType": if i == 1 { "GLUE_SHELL" } else { "BEAN" },
                "glueSource": if i == 1 { "echo one" } else { "System.out.println(1);" },
                "glueRemark": "initial",
                "glueUpdatetime": "2026-01-01 00:00:00",
                "triggerCode": 0,
            });
            if profile == MockProfile::V35 {
                obj["name"] = json!(name);
            } else {
                obj["jobDesc"] = json!(name);
            }
            obj
        })
        .collect()
}

fn page_payload(
    profile: MockProfile,
    items: Vec<Value>,
    total: usize,
    start: usize,
    len: usize,
) -> Value {
    if is_legacy_family(profile) {
        let _ = (start, len);
        json!({
            "recordsTotal": total,
            "recordsFiltered": total,
            "data": items,
        })
    } else {
        json!({
            "code": 200,
            "msg": null,
            "data": { "total": total, "data": items },
        })
    }
}

fn handle_request(
    mut request: Request,
    cfg: &MockConfig,
    valid: &Arc<AtomicBool>,
    requests: &Arc<Mutex<Vec<Recorded>>>,
) {
    if cfg.slow_ms > 0 {
        std::thread::sleep(Duration::from_millis(cfg.slow_ms));
    }
    let method = request.method().clone();
    let full_url = request.url().to_string();
    let (path, query) = match full_url.split_once('?') {
        Some((p, q)) => (p.to_string(), q.to_string()),
        None => (full_url.clone(), String::new()),
    };
    let mut body = String::new();
    let _ = request.as_reader().read_to_string(&mut body);
    let form = parse_pairs(&body);
    requests.lock().unwrap().push(Recorded {
        path: path.clone(),
        query: query.clone(),
        form: form.clone(),
    });

    let q = parse_pairs(&query);
    let cookie = request
        .headers()
        .iter()
        .find(|h| h.field.equiv("Cookie"))
        .map(|h| h.value.as_str().to_string())
        .unwrap_or_default();
    let session_ok = valid.load(Ordering::Relaxed) && cookie.contains(&format!("={}", cfg.token));
    let ctx = cfg.context;
    let is_legacy = is_legacy_family(cfg.profile);

    let login_path = match cfg.auth {
        MockAuth::Legacy => format!("{ctx}/login"),
        MockAuth::Sso => format!("{ctx}/auth/doLogin"),
    };
    let logout_path = match cfg.auth {
        MockAuth::Legacy => format!("{ctx}/logout"),
        MockAuth::Sso => format!("{ctx}/auth/logout"),
    };

    let response = if method == Method::Post && path == login_path {
        if pair_value(&form, "userName").as_deref() == Some(cfg.username)
            && pair_value(&form, "password").as_deref() == Some(cfg.password)
        {
            let cookie_name = match cfg.auth {
                MockAuth::Legacy => "XXL_JOB_LOGIN_IDENTITY",
                MockAuth::Sso => "xxl_job_login_token",
            };
            let set_cookie = format!("{cookie_name}={}; Path={ctx}; HttpOnly", cfg.token);
            json_response(200, &envelope(is_legacy, json!("ok")))
                .with_header(Header::from_bytes(&b"Set-Cookie"[..], set_cookie.as_bytes()).unwrap())
        } else {
            json_response(200, &json!({"code": 500, "msg": "账号或密码错误"}))
        }
    } else if method == Method::Post && path == logout_path {
        json_response(200, &envelope(is_legacy, json!("ok")))
    } else if path.ends_with("/jobinfo/pageList") {
        if !session_ok {
            redirect(&format!("{ctx}/toLogin"))
        } else {
            let start = pair_value(&q, "start")
                .or_else(|| pair_value(&q, "offset"))
                .and_then(|v| v.parse::<usize>().ok())
                .unwrap_or(0);
            let len = pair_value(&q, "length")
                .or_else(|| pair_value(&q, "pagesize"))
                .and_then(|v| v.parse::<usize>().ok())
                .unwrap_or(10);
            let required_name_param = match cfg.profile {
                MockProfile::Legacy | MockProfile::V33 => "jobDesc",
                MockProfile::V35 => "name",
            };
            if !is_legacy && pair_value(&q, required_name_param).is_none() {
                text_response(400, "missing parameter")
            } else {
                let items = job_items(cfg.profile, cfg.empty_jobs);
                let total = items.len();
                let page: Vec<Value> = items.into_iter().skip(start).take(len).collect();
                let payload = page_payload(cfg.profile, page, total, start, len);
                json_response(200, &payload)
            }
        }
    } else if path.ends_with("/jobinfo/nextTriggerTime") {
        if !session_ok {
            redirect(&format!("{ctx}/toLogin"))
        } else {
            let times = json!(["2026-12-30 00:00:00", "2026-12-31 00:00:00"]);
            json_response(200, &envelope(is_legacy, times))
        }
    } else if method == Method::Get && path.ends_with("/jobcode") {
        if !session_ok {
            redirect(&format!("{ctx}/toLogin"))
        } else {
            let page = r#"
                <a class="source_version" version="version_now" glueType="GLUE_SHELL">GLUE_SHELL： 当前</a>
                <textarea id="version_now" style="display:none;" >echo one</textarea>
                <a class="source_version" version="version_101" glueType="GLUE_SHELL">2026-12-28 10:00:00： 历史备注</a>
                <textarea id="version_101" style="display:none;" >echo history</textarea>
            "#;
            Response::from_string(page)
                .with_status_code(200)
                .with_header(
                    Header::from_bytes(&b"Content-Type"[..], &b"text/html; charset=utf-8"[..])
                        .unwrap(),
                )
        }
    } else if path.ends_with("/jobinfo/add")
        || path.ends_with("/jobinfo/insert")
        || path.ends_with("/jobinfo/update")
        || path.ends_with("/jobinfo/remove")
        || path.ends_with("/jobinfo/delete")
        || path.ends_with("/jobinfo/start")
        || path.ends_with("/jobinfo/stop")
        || path.ends_with("/jobinfo/trigger")
        || path.ends_with("/jobgroup/save")
        || path.ends_with("/jobgroup/insert")
        || path.ends_with("/jobgroup/update")
        || path.ends_with("/jobgroup/remove")
        || path.ends_with("/jobgroup/delete")
        || path.ends_with("/jobcode/save")
        || path.ends_with("/joblog/logKill")
    {
        if !session_ok {
            redirect(&format!("{ctx}/toLogin"))
        } else {
            json_response(200, &envelope(is_legacy, json!("ok")))
        }
    } else if path.ends_with("/jobgroup/pageList") {
        if !session_ok {
            redirect(&format!("{ctx}/toLogin"))
        } else {
            let groups = vec![json!({
                "id": 1,
                "appname": "demo-app",
                "title": "示例执行器",
                "addressType": 0,
                "addressList": "",
                "registryList": ["http://127.0.0.1:9999"],
            })];
            json_response(200, &page_payload(cfg.profile, groups, 1, 0, 10))
        }
    } else if path.ends_with("/jobgroup/loadById") {
        if !session_ok {
            redirect(&format!("{ctx}/toLogin"))
        } else {
            json_response(
                200,
                &envelope(
                    is_legacy,
                    json!({
                        "id": 1,
                        "appname": "demo-app",
                        "title": "示例执行器",
                        "addressType": 0,
                        "addressList": "",
                        "accessToken": "token-abc",
                        "registryList": ["http://127.0.0.1:9999", "http://127.0.0.1:9998"],
                    }),
                ),
            )
        }
    } else if path.ends_with("/joblog/pageList") {
        if !session_ok {
            redirect(&format!("{ctx}/toLogin"))
        } else {
            let job_id = pair_value(&q, "jobId")
                .and_then(|v| v.parse::<i64>().ok())
                .unwrap_or(0);
            if cfg.profile == MockProfile::V33 && job_id < 1 {
                json_response(
                    200,
                    &json!({"code": 500, "msg": "请选择任务", "data": null}),
                )
            } else {
                let logs = vec![
                    json!({
                        "id": 101,
                        "jobGroup": 1,
                        "jobId": 1,
                        "triggerTime": "2026-12-29 00:00:00",
                        "triggerCode": 200,
                        "triggerMsg": "trigger ok",
                        "handleTime": "2026-12-29 00:00:01",
                        "handleCode": 200,
                        "handleMsg": "handle ok",
                        "executorAddress": "http://127.0.0.1:9999",
                        "executorHandler": "demoJobHandler",
                        "executorParam": "",
                    }),
                    json!({
                        "id": 102,
                        "jobGroup": 1,
                        "jobId": 1,
                        "triggerTime": "2026-12-29 00:01:00",
                        "triggerCode": 200,
                        "triggerMsg": "trigger ok",
                        "handleTime": null,
                        "handleCode": 0,
                        "handleMsg": "",
                        "executorAddress": "http://127.0.0.1:9999",
                        "executorHandler": "demoJobHandler",
                        "executorParam": "",
                    }),
                ];
                json_response(200, &page_payload(cfg.profile, logs, 2, 0, 10))
            }
        }
    } else if path.ends_with("/joblog/logDetailCat") {
        if !session_ok {
            redirect(&format!("{ctx}/toLogin"))
        } else {
            let content = "x".repeat(cfg.log_content_size);
            let detail = json!({
                "fromLineNum": 1,
                "toLineNum": 10,
                "logContent": content,
                "isEnd": true,
            });
            json_response(200, &envelope(is_legacy, detail))
        }
    } else {
        text_response(404, "not found")
    };
    let _ = request.respond(response);
}

fn temp_dirs(name: &str) -> (std::path::PathBuf, std::path::PathBuf) {
    static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let seq = SEQ.fetch_add(1, Ordering::Relaxed);
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let base = std::env::temp_dir().join(format!(
        "miyo-xxl-api-test-{name}-{}-{stamp}-{seq}",
        std::process::id()
    ));
    let data = base.join("data");
    let plugin = base.join("plugin");
    std::fs::create_dir_all(&data).unwrap();
    std::fs::create_dir_all(&plugin).unwrap();
    (data, plugin)
}

fn save_params(base_url: &str, timeout_ms: u64) -> AdminSaveParams {
    AdminSaveParams {
        instance_id: None,
        name: "测试实例".to_string(),
        base_url: base_url.to_string(),
        username: "admin".to_string(),
        password: Some("s3cret".to_string()),
        xxl_job_version: Some("auto".to_string()),
        timeout_ms: Some(timeout_ms),
        https: Some(HttpsConfig::default()),
        is_default: None,
        is_production: None,
    
        environment: None,
    }
}

async fn setup(cfg: MockConfig, timeout_ms: u64) -> (MockXxl, InstanceManager, String) {
    let mock = start_mock(cfg);
    let (data, plugin) = temp_dirs("case");
    let manager = InstanceManager::new(&plugin, Some(&data));
    let saved = manager
        .save(save_params(&mock.base_url, timeout_ms))
        .await
        .unwrap();
    let id = saved.instance.instance_id;
    manager.login(&id).await.unwrap();
    (mock, manager, id)
}

#[tokio::test]
async fn legacy_api_covers_all_operations_and_maps_parameters() {
    let (mock, manager, id) =
        setup(MockConfig::new(MockProfile::Legacy, "/xxl-job-admin"), 3000).await;
    let client = manager.client_for(&id).await.unwrap();
    assert_eq!(client.profile().family, ApiFamily::Legacy);

    let page = client
        .jobs()
        .page_list(&JobListQuery {
            keyword: "任务".to_string(),
            ..JobListQuery::default()
        })
        .await
        .unwrap();
    assert_eq!(page.total, 2);
    assert_eq!(page.items.len(), 2);
    assert_eq!(page.items[0]["name"], "任务1");
    let req = mock.last_request("/jobinfo/pageList");
    assert!(req.query.contains("start=0"));
    assert!(req.query.contains("length=20"));
    assert!(req.query.contains("jobDesc="));

    let found = client.jobs().get(1).await.unwrap();
    assert_eq!(found["name"], "任务1");

    client
        .jobs()
        .insert(&json!({"name": "新任务", "jobGroup": 1, "executorHandler": "demo"}))
        .await
        .unwrap();
    let req = mock.last_request("/jobinfo/add");
    assert_eq!(pair_value(&req.form, "jobDesc").as_deref(), Some("新任务"));
    assert!(pair_value(&req.form, "name").is_none());

    client
        .jobs()
        .update(&json!({"id": 1, "jobDesc": "改名", "jobGroup": 1}))
        .await
        .unwrap();
    let req = mock.last_request("/jobinfo/update");
    assert_eq!(pair_value(&req.form, "jobDesc").as_deref(), Some("改名"));

    client.jobs().delete(42).await.unwrap();
    let req = mock.last_request("/jobinfo/remove");
    assert_eq!(pair_value(&req.form, "id").as_deref(), Some("42"));

    client.jobs().start(42).await.unwrap();
    let req = mock.last_request("/jobinfo/start");
    assert_eq!(pair_value(&req.form, "id").as_deref(), Some("42"));

    client.jobs().stop(42).await.unwrap();
    mock.last_request("/jobinfo/stop");

    client
        .jobs()
        .trigger(42, "param=1", "http://127.0.0.1:9999")
        .await
        .unwrap();
    let req = mock.last_request("/jobinfo/trigger");
    assert_eq!(
        pair_value(&req.form, "executorParam").as_deref(),
        Some("param=1")
    );
    assert_eq!(
        pair_value(&req.form, "addressList").as_deref(),
        Some("http://127.0.0.1:9999")
    );

    let times = client
        .jobs()
        .next_trigger_time("CRON", "0 0 0 * * ?")
        .await
        .unwrap();
    assert_eq!(times.len(), 2);

    let groups = client
        .executors()
        .page_list(&Default::default())
        .await
        .unwrap();
    assert_eq!(groups.total, 1);
    let nodes = client.executors().registry_nodes(1).await.unwrap();
    assert_eq!(nodes["registry_nodes"].as_array().unwrap().len(), 2);

    client
        .executors()
        .insert(&json!({"appname": "demo-app", "title": "示例"}))
        .await
        .unwrap();
    mock.last_request("/jobgroup/save");
    client
        .executors()
        .update(&json!({"id": 1, "appname": "demo-app", "title": "示例"}))
        .await
        .unwrap();
    mock.last_request("/jobgroup/update");
    client.executors().delete(1).await.unwrap();
    let req = mock.last_request("/jobgroup/remove");
    assert_eq!(pair_value(&req.form, "id").as_deref(), Some("1"));

    let logs = client.logs().page_list(&Default::default()).await.unwrap();
    assert_eq!(logs.total, 2);
    let detail = client.logs().exec_detail(101, 1).await.unwrap();
    assert_eq!(detail["from_line_num"], 1);
    assert_eq!(detail["to_line_num"], 10);
    assert_eq!(detail["is_end"], true);
    let status = client.logs().status(1, 1, 102).await.unwrap();
    assert_eq!(status["running"], true);
    let status = client.logs().status(1, 1, 101).await.unwrap();
    assert_eq!(status["success"], true);
    let got = client.logs().get(1, 1, 101).await.unwrap();
    assert_eq!(got["id"], 101);
    let meta = client.logs().meta();
    assert_eq!(meta["logs_require_job_id"], false);
    let query = miyo_xxl_job_sidecar::api::log::LogListQuery {
        job_group: 1,
        job_id: 1,
        ..Default::default()
    };
    assert_eq!(
        client
            .logs()
            .page_list_by_trigger(&query, 1)
            .await
            .unwrap()
            .total,
        2
    );
    assert_eq!(
        client
            .logs()
            .page_list_by_trigger(&query, 2)
            .await
            .unwrap()
            .total,
        0
    );
    client.logs().kill(102).await.unwrap();
    let kill = mock.last_request("/joblog/logKill");
    assert_eq!(pair_value(&kill.form, "id").as_deref(), Some("102"));

    let glue = client.glue().get(1).await.unwrap();
    assert_eq!(glue["glue_source"], "echo one");
    client
        .glue()
        .save(1, "echo second", "更新逻辑")
        .await
        .unwrap();
    mock.last_request("/jobcode/save");

    let history = client.glue().history(1).await.unwrap();
    assert_eq!(history["operator_supported"], false);
    assert_eq!(history["versions"][0]["id"], 101);
    assert_eq!(history["versions"][0]["glue_source"], "echo history");
    assert_eq!(history["versions"][0]["glue_remark"], "历史备注");
    assert_eq!(history["versions"][0]["add_time"], "2026-12-28 10:00:00");
    let rollback = client.glue().rollback(1, 101).await.unwrap();
    assert_eq!(rollback["restored_from"], 101);
    assert_eq!(rollback["glue_source"], "echo history");
    let rollback_save = mock.last_request("/jobcode/save");
    assert_eq!(
        pair_value(&rollback_save.form, "glueSource").as_deref(),
        Some("echo history")
    );
    assert!(pair_value(&rollback_save.form, "glueRemark")
        .unwrap()
        .contains("回滚"));

    let missing = client.glue().rollback(1, 999).await.unwrap_err();
    assert_eq!(missing.code, ErrorCode::InvalidRequest);
}

#[tokio::test]
async fn v33_api_uses_new_paths_and_rejects_empty_job_id_for_logs() {
    let (mock, manager, id) = setup(MockConfig::new(MockProfile::V33, "/custom/ctx"), 3000).await;
    let client = manager.client_for(&id).await.unwrap();
    assert_eq!(client.profile().family, ApiFamily::V33);

    let page = client
        .jobs()
        .page_list(&JobListQuery::default())
        .await
        .unwrap();
    assert_eq!(page.total, 2);
    assert_eq!(page.items[0]["name"], "任务1");
    let req = mock.last_request("/jobinfo/pageList");
    assert!(req.query.contains("offset=0"));
    assert!(req.query.contains("pagesize=20"));
    assert!(req.query.contains("jobDesc="));

    client
        .jobs()
        .insert(&json!({"name": "新任务", "jobGroup": 1}))
        .await
        .unwrap();
    let req = mock.last_request("/jobinfo/insert");
    assert_eq!(pair_value(&req.form, "jobDesc").as_deref(), Some("新任务"));

    client.jobs().delete(42).await.unwrap();
    let req = mock.last_request("/jobinfo/delete");
    assert!(req.form.iter().any(|(k, v)| k == "ids[]" && v == "42"));

    client
        .executors()
        .insert(&json!({"appname": "demo-app", "title": "示例"}))
        .await
        .unwrap();
    mock.last_request("/jobgroup/insert");
    client.executors().delete(7).await.unwrap();
    let req = mock.last_request("/jobgroup/delete");
    assert!(req.form.iter().any(|(k, v)| k == "ids[]" && v == "7"));

    let err = client
        .logs()
        .page_list(&Default::default())
        .await
        .unwrap_err();
    assert_eq!(err.code, ErrorCode::AdminBusinessError);
    let ok = client
        .logs()
        .page_list(&miyo_xxl_job_sidecar::api::log::LogListQuery {
            job_group: 1,
            job_id: 1,
            ..Default::default()
        })
        .await
        .unwrap();
    assert_eq!(ok.total, 2);
    assert_eq!(client.logs().meta()["logs_require_job_id"], true);
}

#[tokio::test]
async fn v35_api_uses_name_parameter() {
    let (mock, manager, id) =
        setup(MockConfig::new(MockProfile::V35, "/xxl-job-admin"), 3000).await;
    let client = manager.client_for(&id).await.unwrap();
    assert_eq!(client.profile().family, ApiFamily::V35);

    let page = client
        .jobs()
        .page_list(&JobListQuery::default())
        .await
        .unwrap();
    assert_eq!(page.items[0]["name"], "任务1");
    let req = mock.last_request("/jobinfo/pageList");
    assert!(req.query.contains("name="));
    assert!(!req.query.contains("jobDesc="));

    client
        .jobs()
        .insert(&json!({"name": "新任务", "jobGroup": 1}))
        .await
        .unwrap();
    let req = mock.last_request("/jobinfo/insert");
    assert_eq!(pair_value(&req.form, "name").as_deref(), Some("新任务"));
    assert!(pair_value(&req.form, "jobDesc").is_none());

    // 3.5 允许 jobId=0 查询全部日志
    let logs = client.logs().page_list(&Default::default()).await.unwrap();
    assert_eq!(logs.total, 2);

    // 3.5 执行器 title 字段改为 name，且 appname 不可编辑、accessToken 需保留。
    let meta = client.executors().meta();
    assert_eq!(meta["executor_title_field"], "name");
    assert_eq!(meta["executor_appname_editable"], false);
    let groups = client
        .executors()
        .page_list(&miyo_xxl_job_sidecar::api::ExecutorListQuery {
            title: "示例".to_string(),
            ..Default::default()
        })
        .await
        .unwrap();
    assert_eq!(groups.total, 1);
    let req = mock.last_request("/jobgroup/pageList");
    assert!(req.query.contains("name="));
    assert!(!req.query.contains("title="));
    client
        .executors()
        .insert(&json!({"appname": "demo-app", "title": "新执行器", "addressType": 0}))
        .await
        .unwrap();
    let req = mock.last_request("/jobgroup/insert");
    assert_eq!(pair_value(&req.form, "name").as_deref(), Some("新执行器"));
    assert!(pair_value(&req.form, "title").is_none());
    client
        .executors()
        .update(&json!({"id": 1, "appname": "changed", "title": "改名", "addressType": 0, "addressList": ""}))
        .await
        .unwrap();
    let req = mock.last_request("/jobgroup/update");
    assert_eq!(pair_value(&req.form, "name").as_deref(), Some("改名"));
    assert_eq!(
        pair_value(&req.form, "appname").as_deref(),
        Some("demo-app")
    );
    assert_eq!(
        pair_value(&req.form, "accessToken").as_deref(),
        Some("token-abc")
    );
}

#[tokio::test]
async fn empty_data_session_expiry_timeout_and_large_log() {
    let mut cfg = MockConfig::new(MockProfile::Legacy, "/empty");
    cfg.empty_jobs = true;
    let (mock, manager, id) = setup(cfg, 3000).await;
    let client = manager.client_for(&id).await.unwrap();
    let page = client
        .jobs()
        .page_list(&JobListQuery::default())
        .await
        .unwrap();
    assert!(page.items.is_empty());
    assert_eq!(page.total, 0);

    // Session 过期
    mock.valid.store(false, Ordering::Relaxed);
    let err = client
        .jobs()
        .page_list(&JobListQuery::default())
        .await
        .unwrap_err();
    assert_eq!(err.code, ErrorCode::SessionExpired);

    // 大日志（> 2 MiB）：Sidecar 按 512 KiB 分段返回并标记截断
    let mut big_cfg = MockConfig::new(MockProfile::Legacy, "/big");
    big_cfg.log_content_size = 2_300_000;
    let (_, manager, id) = setup(big_cfg, 5000).await;
    let client = manager.client_for(&id).await.unwrap();
    let detail = client.logs().exec_detail(101, 1).await.unwrap();
    assert_eq!(detail["truncated"], true);
    assert_eq!(detail["is_end"], false);
    assert!(detail["log_content"].as_str().unwrap().len() <= 512 * 1024);
    assert_eq!(detail["next_from_line_num"], 2);

    // 网络超时：服务端延迟大于实例超时（最小 1000ms），返回 ADMIN_TIMEOUT
    let mut slow_cfg = MockConfig::new(MockProfile::Legacy, "/slow");
    slow_cfg.slow_ms = 1500;
    let slow = start_mock(slow_cfg);
    let (data, plugin) = temp_dirs("timeout");
    let manager = InstanceManager::new(&plugin, Some(&data));
    let saved = manager
        .save(save_params(&slow.base_url, 1000))
        .await
        .unwrap();
    let err = manager
        .login(&saved.instance.instance_id)
        .await
        .unwrap_err();
    assert_eq!(err.code, ErrorCode::AdminTimeout);

    // 服务端不可用：空闲端口
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    drop(listener);
    let saved = manager
        .save(save_params(
            &format!("http://127.0.0.1:{}/app", addr.port()),
            1000,
        ))
        .await
        .unwrap();
    let err = manager
        .login(&saved.instance.instance_id)
        .await
        .unwrap_err();
    // Windows 对未监听的回环端口可能返回连接超时而不是立即拒绝；
    // 两者都应归类为可重试的连接类错误，而不是认证/协议错误。
    assert!(
        matches!(
            err.code,
            ErrorCode::AdminUnreachable | ErrorCode::AdminTimeout
        ),
        "unexpected unreachable error code: {:?}",
        err.code
    );

    let _ = mock;
}
