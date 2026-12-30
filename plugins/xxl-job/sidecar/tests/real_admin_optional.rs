//! 真实 XXL-JOB Admin 验收测试（默认忽略；通过环境变量启用）。
//!
//! 运行方式：
//! ```bash
//! MIYO_XXL_JOB_TEST_ADMIN_URL=http://127.0.0.1:18080/xxl-job-admin \
//! MIYO_XXL_JOB_TEST_ADMIN_USER=admin \
//! MIYO_XXL_JOB_TEST_ADMIN_PASSWORD=123456 \
//! cargo test --manifest-path plugins/xxl-job/sidecar/Cargo.toml \
//!   --test real_admin_optional -- --ignored --nocapture
//! ```
//!
//! 验证：新增实例、测试连接、登录、错误密码、Session 失效、重启恢复、删除会话清理。

use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use miyo_xxl_job_sidecar::api::dashboard::{overview, DashboardQuery};
use miyo_xxl_job_sidecar::api::{ExecutorListQuery, JobListQuery};
use miyo_xxl_job_sidecar::error::ErrorCode;
use miyo_xxl_job_sidecar::manager::InstanceManager;
use miyo_xxl_job_sidecar::protocol::{
    AdminDeleteParams, AdminSaveParams, AdminTestParams, HttpsConfig,
};

fn env(name: &str) -> Option<String> {
    std::env::var(name)
        .ok()
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
}

fn temp_dirs() -> (PathBuf, PathBuf) {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let base = std::env::temp_dir().join(format!(
        "miyo-xxl-real-admin-{}-{stamp}",
        std::process::id()
    ));
    let data = base.join("data");
    let plugin = base.join("plugin");
    std::fs::create_dir_all(&data).unwrap();
    std::fs::create_dir_all(&plugin).unwrap();
    (data, plugin)
}

#[tokio::test]
#[ignore]
async fn real_xxl_job_admin_acceptance() {
    let base_url = env("MIYO_XXL_JOB_TEST_ADMIN_URL").expect("缺少 MIYO_XXL_JOB_TEST_ADMIN_URL");
    let username = env("MIYO_XXL_JOB_TEST_ADMIN_USER").unwrap_or_else(|| "admin".to_string());
    let password = env("MIYO_XXL_JOB_TEST_ADMIN_PASSWORD").unwrap_or_else(|| "123456".to_string());
    let (data, plugin) = temp_dirs();
    let manager = InstanceManager::new(&plugin, Some(&data));

    let created = manager
        .save(AdminSaveParams {
            instance_id: None,
            name: "真实 Admin".to_string(),
            base_url: base_url.clone(),
            username: username.clone(),
            password: Some(password.clone()),
            xxl_job_version: Some("auto".to_string()),
            timeout_ms: Some(8_000),
            https: Some(HttpsConfig::default()),
            is_default: None,
            is_production: None,
        
            environment: None,
        })
        .await
        .expect("新增实例失败");
    let id = created.instance.instance_id.clone();
    assert!(created.instance.has_password);
    assert!(!created.instance.authenticated);

    let test = manager
        .test(AdminTestParams {
            instance_id: Some(id.clone()),
            base_url: None,
            username: None,
            password: None,
            xxl_job_version: None,
            timeout_ms: None,
            https: None,
        })
        .await
        .expect("测试连接失败");
    assert!(test.authenticated);
    println!("真实 Admin 认证方式：{:?}", test.auth_type);

    let login = manager.login(&id).await.expect("登录失败");
    assert!(login.authenticated);
    let status = manager.status(&id).await.expect("查询会话状态失败");
    assert!(status.authenticated, "登录后会话应有效：{status:?}");

    // API 适配层只读探测
    let client = manager.client_for(&id).await.expect("获取 API 客户端失败");
    println!("检测到的 API Profile：{}", client.profile().variant_name());
    let jobs = client
        .jobs()
        .page_list(&JobListQuery::default())
        .await
        .expect("任务分页失败");
    println!(
        "真实 Admin 任务数：{}（total={}）",
        jobs.items.len(),
        jobs.total
    );
    let groups = client
        .executors()
        .page_list(&ExecutorListQuery::default())
        .await
        .expect("执行器分页失败");
    println!(
        "真实 Admin 执行器数：{}（total={}）",
        groups.items.len(),
        groups.total
    );
    let dashboard = overview(&client, &DashboardQuery::default())
        .await
        .expect("调度总览聚合失败");
    println!(
        "调度总览：任务 total={} running={:?} stopped={:?} / 执行器 total={} online={:?} nodes={:?} / 日志支持={} 今日={:?} 趋势={} 失败排行={} 最近失败={}",
        dashboard.job_total,
        dashboard.job_running,
        dashboard.job_stopped,
        dashboard.executor_total,
        dashboard.executor_online,
        dashboard.executor_online_nodes,
        dashboard.logs_supported,
        dashboard.today_trigger,
        dashboard.trends.len(),
        dashboard.failure_ranking.len(),
        dashboard.recent_failures.len(),
    );
    assert_eq!(dashboard.job_total, jobs.total);
    assert_eq!(dashboard.executor_total, groups.total);
    if dashboard.logs_supported {
        assert!(dashboard.today_trigger.is_some());
        assert_eq!(dashboard.trends.len(), 7);
    } else {
        assert!(dashboard.today_trigger.is_none());
        assert!(dashboard.logs_unsupported_reason.is_some());
    }
    let times = client
        .jobs()
        .next_trigger_time("CRON", "0 0 0 * * ?")
        .await
        .expect("nextTriggerTime 失败");
    assert_eq!(times.len(), 5);
    // 错误密码
    let bad = manager
        .save(AdminSaveParams {
            instance_id: None,
            name: "错误密码".to_string(),
            base_url: base_url.clone(),
            username,
            password: Some("definitely-wrong-password".to_string()),
            xxl_job_version: Some("auto".to_string()),
            timeout_ms: Some(8_000),
            https: Some(HttpsConfig::default()),
            is_default: None,
            is_production: None,
        
            environment: None,
        })
        .await
        .expect("创建错误密码实例失败");
    let err = manager
        .login(&bad.instance.instance_id)
        .await
        .expect_err("错误密码应失败");
    assert_eq!(err.code, ErrorCode::AuthFailed);

    // 重启恢复：重新打开同一数据目录，配置可读且密码可解密登录
    let reopened = InstanceManager::new(&plugin, Some(&data));
    let list = reopened.list().await.expect("列出实例失败");
    assert!(list.instances.iter().any(|i| i.instance_id == id));
    reopened.login(&id).await.expect("重启后登录失败");
    assert!(reopened.status(&id).await.unwrap().authenticated);

    // 删除清理会话（当前会话处于登录态）
    let deleted = reopened
        .delete(AdminDeleteParams {
            instance_id: id.clone(),
            confirm: true,
        })
        .await
        .expect("删除实例失败");
    assert!(deleted.deleted);
    assert!(deleted.session_released);
    // 再次删除返回 not found
    assert_eq!(
        reopened
            .delete(AdminDeleteParams {
                instance_id: id,
                confirm: true,
            })
            .await
            .unwrap_err()
            .code,
        ErrorCode::InstanceNotFound
    );

    let _ = std::fs::remove_dir_all(plugin.parent().unwrap());
}
