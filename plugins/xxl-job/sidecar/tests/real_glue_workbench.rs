//! 真实 XXL-JOB Admin GLUE 工作台验收（默认忽略）。
//!
//! 覆盖：创建真实 GLUE 任务、读取源码、两次保存、历史版本解析、版本回滚、
//! 回滚后的新版本记录、手动触发请求与执行日志查询。
//! 所有插件数据访问均走 Admin HTTP API，直接查询数据库不在本测试中使用。

use std::time::{SystemTime, UNIX_EPOCH};

use miyo_xxl_job_sidecar::api::log::LogListQuery;
use miyo_xxl_job_sidecar::api::{ExecutorListQuery, JobListQuery};
use miyo_xxl_job_sidecar::error::ErrorCode;
use miyo_xxl_job_sidecar::manager::InstanceManager;
use miyo_xxl_job_sidecar::protocol::{AdminSaveParams, HttpsConfig};
use serde_json::{json, Value};

fn env(name: &str) -> String {
    std::env::var(name).unwrap_or_default().trim().to_string()
}

fn temp_dirs() -> (std::path::PathBuf, std::path::PathBuf) {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let base =
        std::env::temp_dir().join(format!("miyo-xxl-real-glue-{}-{stamp}", std::process::id()));
    let data = base.join("data");
    let plugin = base.join("plugin");
    std::fs::create_dir_all(&data).unwrap();
    std::fs::create_dir_all(&plugin).unwrap();
    (data, plugin)
}

fn version_with_source<'a>(versions: &'a [Value], source: &str) -> Option<&'a Value> {
    versions
        .iter()
        .find(|version| version["glue_source"].as_str() == Some(source))
}

#[tokio::test]
#[ignore]
async fn real_glue_workbench_acceptance() {
    let base_url = env("MIYO_XXL_JOB_TEST_ADMIN_URL");
    assert!(!base_url.is_empty(), "缺少 MIYO_XXL_JOB_TEST_ADMIN_URL");
    let username = env("MIYO_XXL_JOB_TEST_ADMIN_USER");
    let password = env("MIYO_XXL_JOB_TEST_ADMIN_PASSWORD");
    let (data, plugin) = temp_dirs();
    let manager = InstanceManager::new(&plugin, Some(&data));
    let saved = manager
        .save(AdminSaveParams {
            instance_id: None,
            name: "真实 GLUE 验收".to_string(),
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
    assert!(!groups.items.is_empty(), "真实 Admin 没有可用的执行器分组");
    let group_id = groups.items[0]["id"].as_i64().unwrap();

    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis();
    let job_name = format!("miyo-e2e-glue-workbench-{stamp}");
    let payload = json!({
        "jobGroup": group_id,
        "name": job_name,
        "author": "miyo-e2e",
        "alarmEmail": "",
        "scheduleType": "CRON",
        "scheduleConf": "0 0 2 * * ?",
        "misfireStrategy": "DO_NOTHING",
        "executorRouteStrategy": "FIRST",
        "executorHandler": "demoJobHandler",
        "executorParam": "",
        "executorBlockStrategy": "SERIAL_EXECUTION",
        "executorTimeout": 0,
        "executorFailRetryCount": 0,
        "glueType": "GLUE_SHELL",
        "glueSource": "echo initial",
        "glueRemark": "初始代码",
        "childJobId": ""
    });
    client
        .jobs()
        .insert(&payload)
        .await
        .expect("新增 GLUE 任务失败");
    let page = client
        .jobs()
        .page_list(&JobListQuery {
            keyword: job_name.clone(),
            limit: 20,
            ..JobListQuery::default()
        })
        .await
        .unwrap();
    let found = page
        .items
        .iter()
        .find(|item| item["name"].as_str() == Some(job_name.as_str()))
        .cloned()
        .expect("新增后找不到 GLUE 任务");
    let job_id = found["id"].as_i64().unwrap();

    let read = client.glue().get(job_id).await.expect("读取 GLUE 源码失败");
    assert_eq!(read["glue_type"], "GLUE_SHELL");
    assert_eq!(read["glue_source"], "echo initial");

    let first_source = "echo version-one\nexit 0";
    let second_source = "echo version-two\nexit 0";
    client
        .glue()
        .save(job_id, first_source, "第一版源码")
        .await
        .expect("保存第一版失败");
    client
        .glue()
        .save(job_id, second_source, "第二版源码")
        .await
        .expect("保存第二版失败");
    let current = client.jobs().get(job_id).await.unwrap();
    assert_eq!(current["glueSource"], second_source);

    let history = client
        .glue()
        .history(job_id)
        .await
        .expect("读取 GLUE 历史失败");
    assert_eq!(history["operator_supported"], false);
    let versions = history["versions"].as_array().expect("versions 必须是数组");
    let first = version_with_source(versions, first_source).expect("历史中缺少第一版");
    let second = version_with_source(versions, second_source).expect("历史中缺少第二版");
    assert_eq!(first["glue_remark"], "第一版源码");
    assert_eq!(second["glue_remark"], "第二版源码");
    assert!(first["operator"].is_null());
    if !first["add_time"].is_null() {
        assert!(first["add_time"].as_str().unwrap().contains('-'));
    }
    let first_id = first["id"].as_i64().unwrap();

    let rollback = client
        .glue()
        .rollback(job_id, first_id)
        .await
        .expect("回滚历史版本失败");
    assert_eq!(rollback["restored_from"], first_id);
    assert_eq!(rollback["glue_source"], first_source);
    let after_rollback = client.jobs().get(job_id).await.unwrap();
    assert_eq!(after_rollback["glueSource"], first_source);

    let history_after = client
        .glue()
        .history(job_id)
        .await
        .expect("回滚后读取历史失败");
    let rollback_versions = history_after["versions"]
        .as_array()
        .expect("versions 必须是数组");
    assert!(
        rollback_versions.iter().any(|version| {
            version["glue_remark"]
                .as_str()
                .is_some_and(|remark| remark.contains(&format!("回滚至历史版本 #{first_id}")))
        }),
        "回滚后应生成新的历史记录"
    );

    let missing = client
        .glue()
        .rollback(job_id, 99_999_999)
        .await
        .unwrap_err();
    assert_eq!(missing.code, ErrorCode::InvalidRequest);

    let trigger_result = client
        .jobs()
        .trigger(job_id, "{\"source\":\"miyo-e2e\"}", "")
        .await;
    match &trigger_result {
        Ok(value) => println!("手动触发请求已提交：{value}"),
        Err(err) => println!(
            "手动触发请求被 Admin 拒绝（测试环境可能没有在线执行器）：{:?} {}",
            err.code, err.message
        ),
    }
    let logs = client
        .logs()
        .page_list(&LogListQuery {
            job_group: group_id,
            job_id,
            ..LogListQuery::default()
        })
        .await
        .unwrap();
    println!("GLUE 任务当前执行日志条数：{}", logs.total);

    client
        .jobs()
        .delete(job_id)
        .await
        .expect("删除 GLUE 任务失败");
}
