//! 真实 XXL-JOB Admin Cron 调试验收（默认忽略）。
//!
//! 验证 Admin `nextTriggerTime` 对常见表达式、Quartz 扩展语法（L / MON-FRI）
//! 与非法表达式的真实行为，供 Cron 调试页面与本地引擎交叉验证。

use std::time::{SystemTime, UNIX_EPOCH};

use miyo_xxl_job_sidecar::manager::InstanceManager;
use miyo_xxl_job_sidecar::protocol::{AdminSaveParams, HttpsConfig};

fn env(name: &str) -> String {
    std::env::var(name).unwrap_or_default().trim().to_string()
}

fn temp_dirs() -> (std::path::PathBuf, std::path::PathBuf) {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let base =
        std::env::temp_dir().join(format!("miyo-xxl-real-cron-{}-{stamp}", std::process::id()));
    let data = base.join("data");
    let plugin = base.join("plugin");
    std::fs::create_dir_all(&data).unwrap();
    std::fs::create_dir_all(&plugin).unwrap();
    (data, plugin)
}

#[tokio::test]
#[ignore]
async fn real_cron_debug_acceptance() {
    let base_url = env("MIYO_XXL_JOB_TEST_ADMIN_URL");
    assert!(!base_url.is_empty(), "缺少 MIYO_XXL_JOB_TEST_ADMIN_URL");
    let username = env("MIYO_XXL_JOB_TEST_ADMIN_USER");
    let password = env("MIYO_XXL_JOB_TEST_ADMIN_PASSWORD");
    let (data, plugin) = temp_dirs();
    let manager = InstanceManager::new(&plugin, Some(&data));
    let saved = manager
        .save(AdminSaveParams {
            instance_id: None,
            name: "真实 Cron 验收".to_string(),
            base_url,
            username,
            password: Some(password),
            xxl_job_version: Some("auto".to_string()),
            timeout_ms: Some(8000),
            https: Some(HttpsConfig::default()),
            is_default: None,
            is_production: None,
        
            environment: None,
        })
        .await
        .unwrap();
    let id = saved.instance.instance_id;
    manager.login(&id).await.unwrap();
    let client = manager.client_for(&id).await.unwrap();

    for expression in [
        "0 0/5 * * * ?",
        "0 0 9 ? * MON-FRI",
        "0 0 2 L * ?",
        "0 0 0 29 2 ?",
    ] {
        let times = client
            .jobs()
            .next_trigger_time("CRON", expression)
            .await
            .unwrap_or_else(|err| panic!("Admin 应支持表达式 {expression}：{err:?}"));
        assert_eq!(times.len(), 5, "表达式 {expression} 应返回 5 个时间");
        println!("{expression} -> {times:?}");
    }

    let invalid = client
        .jobs()
        .next_trigger_time("CRON", "0 61 2 * * ?")
        .await
        .expect_err("非法分钟应被 Admin 拒绝");
    println!("非法表达式错误：{:?}", invalid.message);
    assert!(
        invalid.message.contains("Cron")
            || invalid.message.contains("表达式")
            || !invalid.message.is_empty()
    );
}
