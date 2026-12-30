//! 真实 XXL-JOB Admin 日志查询验收（默认忽略）。
//!
//! 需要设置 `MIYO_XXL_JOB_TEST_MYSQL_CONTAINER` 与 `MIYO_XXL_JOB_TEST_MYSQL_DB`，
//! 测试只往日志表写入测试记录并清理；插件本身全部通过 Admin API 读取。

use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

use miyo_xxl_job_sidecar::api::log::LogListQuery;
use miyo_xxl_job_sidecar::api::{ApiFamily, ExecutorListQuery, JobListQuery};
use miyo_xxl_job_sidecar::manager::InstanceManager;
use miyo_xxl_job_sidecar::protocol::{AdminSaveParams, HttpsConfig};
use serde_json::Value;

fn env(name: &str) -> String {
    std::env::var(name).unwrap_or_default().trim().to_string()
}

fn temp_dirs() -> (std::path::PathBuf, std::path::PathBuf) {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let base =
        std::env::temp_dir().join(format!("miyo-xxl-real-log-{}-{stamp}", std::process::id()));
    let data = base.join("data");
    let plugin = base.join("plugin");
    std::fs::create_dir_all(&data).unwrap();
    std::fs::create_dir_all(&plugin).unwrap();
    (data, plugin)
}

fn mysql(container: &str, db: &str, sql: &str) {
    let statement = format!("SET time_zone = '+08:00'; {sql}");
    let output = Command::new("docker")
        .args([
            "exec", container, "mysql", "-uroot", "-p123456", db, "-e", &statement,
        ])
        .output()
        .expect("执行 docker exec mysql 失败");
    assert!(
        output.status.success(),
        "MySQL 操作失败：{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

fn has_marker<'a>(items: &'a [Value], marker: &str) -> Vec<&'a Value> {
    items
        .iter()
        .filter(|item| {
            item.get("triggerMsg")
                .and_then(Value::as_str)
                .is_some_and(|msg| msg.contains(marker))
        })
        .collect()
}

#[tokio::test]
#[ignore]
async fn real_log_queries_acceptance() {
    let base_url = env("MIYO_XXL_JOB_TEST_ADMIN_URL");
    assert!(!base_url.is_empty(), "缺少 MIYO_XXL_JOB_TEST_ADMIN_URL");
    let username = env("MIYO_XXL_JOB_TEST_ADMIN_USER");
    let password = env("MIYO_XXL_JOB_TEST_ADMIN_PASSWORD");
    let mysql_container = env("MIYO_XXL_JOB_TEST_MYSQL_CONTAINER");
    let mysql_db = env("MIYO_XXL_JOB_TEST_MYSQL_DB");
    assert!(
        !mysql_container.is_empty(),
        "缺少 MIYO_XXL_JOB_TEST_MYSQL_CONTAINER"
    );
    assert!(!mysql_db.is_empty(), "缺少 MIYO_XXL_JOB_TEST_MYSQL_DB");

    let (data, plugin) = temp_dirs();
    let manager = InstanceManager::new(&plugin, Some(&data));
    let saved = manager
        .save(AdminSaveParams {
            instance_id: None,
            name: "真实日志验收".to_string(),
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

    let groups = client
        .executors()
        .page_list(&ExecutorListQuery::default())
        .await
        .unwrap();
    assert!(!groups.items.is_empty(), "真实 Admin 没有执行器");
    let group_id = groups.items[0]["id"].as_i64().unwrap();
    let jobs = client
        .jobs()
        .page_list(&JobListQuery {
            job_group: group_id,
            limit: 20,
            ..JobListQuery::default()
        })
        .await
        .unwrap();
    assert!(!jobs.items.is_empty(), "真实 Admin 执行器下没有任务");
    let job_id = jobs.items[0]["id"].as_i64().unwrap();

    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis();
    let marker = format!("miyo-logtest-{stamp}");
    let sql = |statement: &str| mysql(&mysql_container, &mysql_db, statement);
    sql(&format!(
        "INSERT INTO xxl_job_log(job_group, job_id, trigger_time, trigger_code, trigger_msg, handle_time, handle_code, handle_msg, executor_address, executor_handler) VALUES
        ({group_id}, {job_id}, NOW() - INTERVAL 5 MINUTE, 200, '{marker}-success', NOW() - INTERVAL 4 MINUTE, 200, 'ok', 'http://127.0.0.1:19999', 'demoJobHandler'),
        ({group_id}, {job_id}, NOW() - INTERVAL 4 MINUTE, 200, '{marker}-failed', NOW() - INTERVAL 3 MINUTE, 500, 'java.lang.IllegalStateException: boom', 'http://127.0.0.1:19999', 'demoJobHandler'),
        ({group_id}, {job_id}, NOW() - INTERVAL 3 MINUTE, 200, '{marker}-running', NULL, 0, '', 'http://127.0.0.1:19999', 'demoJobHandler'),
        ({group_id}, {job_id}, NOW() - INTERVAL 2 MINUTE, 500, '{marker}-trigger-failed', NULL, 0, '', '', 'demoJobHandler')"
    ));

    let query = LogListQuery {
        job_group: group_id,
        job_id,
        limit: 100,
        ..LogListQuery::default()
    };
    let page = client.logs().page_list(&query).await.unwrap();
    let marked = has_marker(&page.items, &marker);
    assert_eq!(marked.len(), 4, "应能读到 4 条测试日志");
    let expected_failed = format!("{marker}-failed");
    let failure = marked
        .iter()
        .find(|item| item["triggerMsg"].as_str() == Some(expected_failed.as_str()))
        .unwrap();
    let failure_id = failure["id"].as_i64().unwrap();
    let got = client
        .logs()
        .get(group_id, job_id, failure_id)
        .await
        .unwrap();
    assert_eq!(got["id"], failure_id);
    assert_eq!(got["handleCode"], 500);

    let failed_status = client
        .logs()
        .page_list(&LogListQuery {
            log_status: 2,
            ..query.clone()
        })
        .await
        .unwrap();
    let failed_marked = has_marker(&failed_status.items, &marker);
    assert_eq!(failed_marked.len(), 2, "失败筛选应包含执行失败与调度失败");
    let running_status = client
        .logs()
        .page_list(&LogListQuery {
            log_status: 3,
            ..query.clone()
        })
        .await
        .unwrap();
    assert_eq!(has_marker(&running_status.items, &marker).len(), 1);

    let trigger_ok = client.logs().page_list_by_trigger(&query, 1).await.unwrap();
    let ok_marked = has_marker(&trigger_ok.items, &marker);
    assert_eq!(ok_marked.len(), 3, "调度成功（triggerCode=200）应有 3 条");
    assert!(ok_marked.iter().all(|item| item["triggerCode"] == 200));
    let trigger_failed = client.logs().page_list_by_trigger(&query, 2).await.unwrap();
    let failed_trigger_marked = has_marker(&trigger_failed.items, &marker);
    assert_eq!(failed_trigger_marked.len(), 1);
    assert_ne!(failed_trigger_marked[0]["triggerCode"], 200);

    let meta = client.logs().meta();
    assert_eq!(
        meta["logs_require_job_id"],
        matches!(client.profile().family, ApiFamily::V33)
    );

    sql(&format!(
        "DELETE FROM xxl_job_log WHERE trigger_msg LIKE '{marker}%'"
    ));
}
