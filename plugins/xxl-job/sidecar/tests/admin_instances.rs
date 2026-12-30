//! Admin 实例管理与统一认证适配层的端到端测试（本地 mock Admin）。
//!
//! 覆盖 legacy `/login` 与 xxl-sso `/auth/doLogin`、自定义 Context Path、
//! 错误密码、会话过期、Cookie 隔离、重启恢复与删除清理。

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use miyo_xxl_job_sidecar::error::ErrorCode;
use miyo_xxl_job_sidecar::manager::InstanceManager;
use miyo_xxl_job_sidecar::protocol::{
    AdminDeleteParams, AdminSaveParams, AdminTestParams, AuthKind, HttpsConfig,
};
use tiny_http::{Header, Method, Response, Server};

struct MockAdmin {
    base_url: String,
    valid: Arc<AtomicBool>,
}

enum MockAuth {
    Legacy,
    Sso,
}

struct MockConfig {
    context: &'static str,
    auth: MockAuth,
    token: &'static str,
    expected_user: &'static str,
    expected_password: &'static str,
}

fn start_mock(cfg: MockConfig) -> MockAdmin {
    let server = Server::http("127.0.0.1:0").expect("bind mock admin");
    let addr = server.server_addr().to_ip().unwrap();
    let valid = Arc::new(AtomicBool::new(true));
    let valid_clone = Arc::clone(&valid);
    let base_url = format!("http://127.0.0.1:{}{}", addr.port(), cfg.context);
    std::thread::spawn(move || {
        for request in server.incoming_requests() {
            handle_request(request, &cfg, &valid_clone);
        }
    });
    MockAdmin { base_url, valid }
}

fn json_response(status: u16, body: &str) -> Response<std::io::Cursor<Vec<u8>>> {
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

fn redirect_response(location: &str) -> Response<std::io::Cursor<Vec<u8>>> {
    Response::from_string("")
        .with_status_code(302)
        .with_header(Header::from_bytes(&b"Location"[..], location.as_bytes()).unwrap())
}

fn handle_request(mut request: tiny_http::Request, cfg: &MockConfig, valid: &Arc<AtomicBool>) {
    let method = request.method().clone();
    let url = request.url().to_string();
    let path = url.split('?').next().unwrap_or("").to_string();
    let cookie = request
        .headers()
        .iter()
        .find(|h| h.field.equiv("Cookie"))
        .map(|h| h.value.as_str().to_string())
        .unwrap_or_default();

    let mut body = String::new();
    let _ = request.as_reader().read_to_string(&mut body);

    let ctx = cfg.context;
    let login_path = match cfg.auth {
        MockAuth::Legacy => format!("{ctx}/login"),
        MockAuth::Sso => format!("{ctx}/auth/doLogin"),
    };
    let logout_path = match cfg.auth {
        MockAuth::Legacy => format!("{ctx}/logout"),
        MockAuth::Sso => format!("{ctx}/auth/logout"),
    };
    let protected_path = format!("{ctx}/jobinfo/nextTriggerTime");

    let response: Response<std::io::Cursor<Vec<u8>>> = if method == Method::Post
        && path == login_path
    {
        let form: Vec<(String, String)> = url::form_urlencoded::parse(body.as_bytes())
            .into_owned()
            .collect();
        let get = |key: &str| {
            form.iter()
                .find(|(k, _)| k == key)
                .map(|(_, v)| v.as_str())
                .unwrap_or("")
        };
        if get("userName") == cfg.expected_user && get("password") == cfg.expected_password {
            let cookie_name = match cfg.auth {
                MockAuth::Legacy => "XXL_JOB_LOGIN_IDENTITY",
                MockAuth::Sso => "xxl_job_login_token",
            };
            let set_cookie = format!("{cookie_name}={}; Path={ctx}; HttpOnly", cfg.token);
            let resp = match cfg.auth {
                MockAuth::Legacy => json_response(200, r#"{"code":200,"msg":null,"content":"ok"}"#),
                MockAuth::Sso => json_response(200, r#"{"code":200,"msg":null,"data":"ok"}"#),
            };
            resp.with_header(Header::from_bytes(&b"Set-Cookie"[..], set_cookie.as_bytes()).unwrap())
        } else {
            json_response(200, r#"{"code":500,"msg":"账号或密码错误"}"#)
        }
    } else if method == Method::Post && path == logout_path {
        json_response(200, r#"{"code":200,"msg":null}"#)
    } else if method == Method::Get && path == protected_path {
        if valid.load(Ordering::Relaxed) && cookie.contains(&format!("={}", cfg.token)) {
            json_response(200, r#"{"code":200,"msg":null,"content":[]}"#)
        } else {
            let login_page = match cfg.auth {
                MockAuth::Legacy => format!("{ctx}/toLogin"),
                MockAuth::Sso => format!("{ctx}/auth/login"),
            };
            redirect_response(&login_page)
        }
    } else {
        Response::from_string("not found").with_status_code(404)
    };
    let _ = request.respond(response);
}

fn temp_dirs(name: &str) -> (PathBuf, PathBuf) {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let base = std::env::temp_dir().join(format!(
        "miyo-xxl-admin-test-{name}-{}-{stamp}",
        std::process::id()
    ));
    let data = base.join("data");
    let plugin = base.join("plugin");
    std::fs::create_dir_all(&data).unwrap();
    std::fs::create_dir_all(&plugin).unwrap();
    (data, plugin)
}

fn save_params(
    instance_id: Option<&str>,
    name: &str,
    base_url: &str,
    username: &str,
    password: Option<&str>,
) -> AdminSaveParams {
    AdminSaveParams {
        instance_id: instance_id.map(str::to_string),
        name: name.to_string(),
        base_url: base_url.to_string(),
        username: username.to_string(),
        password: password.map(str::to_string),
        xxl_job_version: Some("auto".to_string()),
        timeout_ms: Some(3_000),
        https: Some(HttpsConfig::default()),
        is_default: None,
        is_production: None,
    
        environment: None,
    }
}

#[tokio::test]
async fn legacy_login_status_expiry_isolation_and_delete() {
    let legacy = start_mock(MockConfig {
        context: "/xxl-job-admin",
        auth: MockAuth::Legacy,
        token: "legacy-token-1",
        expected_user: "admin",
        expected_password: "s3cret",
    });
    let sso = start_mock(MockConfig {
        context: "/custom/ctx",
        auth: MockAuth::Sso,
        token: "sso-token-2",
        expected_user: "ops",
        expected_password: "other-pass",
    });

    let (data, plugin) = temp_dirs("legacy");
    let manager = InstanceManager::new(&plugin, Some(&data));

    let created = manager
        .save(save_params(
            None,
            "开发环境",
            &format!("{}/", legacy.base_url),
            "admin",
            Some("s3cret"),
        ))
        .await
        .unwrap();
    let legacy_id = created.instance.instance_id.clone();
    assert!(created.instance.has_password);
    assert!(!created.instance.authenticated);
    assert_eq!(
        created.instance.base_url,
        format!(
            "http://127.0.0.1:{}/xxl-job-admin",
            port_of(&legacy.base_url)
        )
    );
    let raw = std::fs::read_to_string(plugin.join("admins.json")).unwrap();
    assert!(!raw.contains("s3cret"), "配置文件中不得出现明文密码");

    let tested = manager
        .test(AdminTestParams {
            instance_id: Some(legacy_id.clone()),
            base_url: None,
            username: None,
            password: None,
            xxl_job_version: None,
            timeout_ms: None,
            https: None,
        })
        .await
        .unwrap();
    assert_eq!(tested.auth_type, AuthKind::Legacy);
    assert_eq!(tested.detect_order, vec!["sso", "legacy"]);

    let login = manager.login(&legacy_id).await.unwrap();
    assert_eq!(login.auth_type, AuthKind::Legacy);
    let status = manager.status(&legacy_id).await.unwrap();
    assert!(status.authenticated);
    assert_eq!(status.state, "authenticated");

    // 第二个实例使用不同 Context Path 与 xxl-sso；Cookie 不得串用。
    let sso_created = manager
        .save(save_params(
            None,
            "测试环境",
            &sso.base_url,
            "ops",
            Some("other-pass"),
        ))
        .await
        .unwrap();
    let sso_id = sso_created.instance.instance_id.clone();
    let sso_login = manager.login(&sso_id).await.unwrap();
    assert_eq!(sso_login.auth_type, AuthKind::Sso);
    assert!(manager.status(&sso_id).await.unwrap().authenticated);
    assert!(manager.status(&legacy_id).await.unwrap().authenticated);

    // 错误密码
    let bad = manager
        .save(save_params(
            None,
            "错误密码",
            &legacy.base_url,
            "admin",
            Some("wrong"),
        ))
        .await
        .unwrap();
    let err = manager.login(&bad.instance.instance_id).await.unwrap_err();
    assert_eq!(err.code, ErrorCode::AuthFailed);

    // Session 过期识别
    legacy.valid.store(false, Ordering::Relaxed);
    let expired = manager.status(&legacy_id).await.unwrap();
    assert!(!expired.authenticated);
    assert!(expired.session_expired);
    assert_eq!(expired.state, "session_expired");
    // 恢复后重新登录
    legacy.valid.store(true, Ordering::Relaxed);
    manager.login(&legacy_id).await.unwrap();
    assert!(manager.status(&legacy_id).await.unwrap().authenticated);

    // 编辑时留空密码保留旧密码
    let updated = manager
        .save(save_params(
            Some(&legacy_id),
            "开发环境-改",
            &legacy.base_url,
            "admin",
            None,
        ))
        .await
        .unwrap();
    assert_eq!(updated.instance.name, "开发环境-改");
    // 仅改名 / 切换标记不应清理会话；登出后仍可用保留的旧密码重新登录。
    assert!(manager.status(&legacy_id).await.unwrap().authenticated);
    manager.logout(&legacy_id).await.unwrap();
    manager.login(&legacy_id).await.unwrap();
    assert!(manager.status(&legacy_id).await.unwrap().authenticated);

    // 删除需要确认；删除后清理会话
    let no_confirm = manager
        .delete(AdminDeleteParams {
            instance_id: legacy_id.clone(),
            confirm: false,
        })
        .await
        .unwrap_err();
    assert_eq!(no_confirm.code, ErrorCode::ConfirmationRequired);
    let deleted = manager
        .delete(AdminDeleteParams {
            instance_id: legacy_id.clone(),
            confirm: true,
        })
        .await
        .unwrap();
    assert!(deleted.deleted);
    assert!(deleted.session_released);
    assert_eq!(
        manager.get(&legacy_id).await.unwrap_err().code,
        ErrorCode::InstanceNotFound
    );

    // 重启恢复：重新打开同一数据目录，实例仍在且密码可解密登录
    let reopened = InstanceManager::new(&plugin, Some(&data));
    let list = reopened.list().await.unwrap();
    assert!(list.instances.iter().any(|i| i.instance_id == sso_id));
    assert!(!list.instances.iter().any(|i| i.instance_id == legacy_id));
    reopened.login(&sso_id).await.unwrap();
    assert!(reopened.status(&sso_id).await.unwrap().authenticated);
    let _ = std::fs::remove_dir_all(plugin.parent().unwrap());
}

#[tokio::test]
async fn invalid_inputs_and_unreachable_are_distinguished() {
    let (data, plugin) = temp_dirs("errors");
    let manager = InstanceManager::new(&plugin, Some(&data));

    let file_scheme = manager
        .save(save_params(
            None,
            "bad",
            "file:///tmp/xxl-job",
            "admin",
            Some("p"),
        ))
        .await
        .unwrap_err();
    assert_eq!(file_scheme.code, ErrorCode::InvalidRequest);

    let with_userinfo = manager
        .save(save_params(
            None,
            "bad2",
            "http://admin:pass@127.0.0.1:8080/app",
            "admin",
            Some("p"),
        ))
        .await
        .unwrap_err();
    assert_eq!(with_userinfo.code, ErrorCode::InvalidRequest);

    // 找出一个空闲端口并立即释放，后续连接应被拒绝。
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    drop(listener);

    let saved = manager
        .save(save_params(
            None,
            "unreachable",
            &format!("http://127.0.0.1:{}/xxl-job-admin", addr.port()),
            "admin",
            Some("p"),
        ))
        .await
        .unwrap();
    let err = manager
        .login(&saved.instance.instance_id)
        .await
        .unwrap_err();
    assert_eq!(err.code, ErrorCode::AdminUnreachable);
}

fn port_of(url: &str) -> u16 {
    url::Url::parse(url)
        .unwrap()
        .port()
        .expect("mock url has explicit port")
}

// 避免未使用告警：保留测试所需的 time 依赖说明。
#[allow(dead_code)]
fn _unused_duration() -> Duration {
    Duration::from_secs(1)
}
