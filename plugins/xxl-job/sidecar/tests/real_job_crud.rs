//! 真实 XXL-JOB Admin 任务 CRUD / 启停 / 触发验收（默认忽略）。

use std::time::{SystemTime, UNIX_EPOCH};

use miyo_xxl_job_sidecar::api::job::JobListQuery;
use miyo_xxl_job_sidecar::api::ExecutorListQuery;
use miyo_xxl_job_sidecar::error::ErrorCode;
use miyo_xxl_job_sidecar::manager::InstanceManager;
use miyo_xxl_job_sidecar::protocol::{AdminSaveParams, HttpsConfig};
use serde_json::json;

fn env(name: &str) -> String {
    std::env::var(name).unwrap_or_default().trim().to_string()
}

fn temp_dirs() -> (std::path::PathBuf, std::path::PathBuf) {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let base =
        std::env::temp_dir().join(format!("miyo-xxl-real-job-{}-{stamp}", std::process::id()));
    let data = base.join("data");
    let plugin = base.join("plugin");
    std::fs::create_dir_all(&data).unwrap();
    std::fs::create_dir_all(&plugin).unwrap();
    (data, plugin)
}

#[tokio::test]
#[ignore]
async fn real_job_management_acceptance() {
    let base_url = env("MIYO_XXL_JOB_TEST_ADMIN_URL");
    assert!(!base_url.is_empty(), "缺少 MIYO_XXL_JOB_TEST_ADMIN_URL");
    let username = env("MIYO_XXL_JOB_TEST_ADMIN_USER");
    let password = env("MIYO_XXL_JOB_TEST_ADMIN_PASSWORD");
    let (data, plugin) = temp_dirs();
    let manager = InstanceManager::new(&plugin, Some(&data));
    let saved = manager
        .save(AdminSaveParams {
            instance_id: None,
            name: "真实任务验收".to_string(),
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
    let name = format!("miyo-e2e-cron-{stamp}");
    let updated_name = format!("miyo-e2e-glue-{stamp}");

    let mut payload = json!({
        "jobGroup": group_id,
        "name": name,
        "author": "miyo-e2e",
        "alarmEmail": "",
        "scheduleType": "CRON",
        "scheduleConf": "0 0 2 * * ?",
        "misfireStrategy": "DO_NOTHING",
        "executorRouteStrategy": "FIRST",
        "executorHandler": "demoJobHandler",
        "executorParam": "{\"source\":\"e2e\"}",
        "executorBlockStrategy": "SERIAL_EXECUTION",
        "executorTimeout": 30,
        "executorFailRetryCount": 1,
        "glueType": "BEAN",
        "glueSource": "",
        "glueRemark": "",
        "childJobId": ""
    });
    client.jobs().insert(&payload).await.expect("新增任务失败");

    let page = client
        .jobs()
        .page_list(&JobListQuery {
            keyword: name.clone(),
            limit: 20,
            ..JobListQuery::default()
        })
        .await
        .unwrap();
    let found = page
        .items
        .iter()
        .find(|item| item["name"].as_str() == Some(name.as_str()))
        .cloned()
        .expect("新增后在列表找不到任务");
    let job_id = found["id"].as_i64().unwrap();
    assert_eq!(found["scheduleType"], "CRON");
    assert_eq!(found["executorTimeout"], 30);
    assert_eq!(found["executorFailRetryCount"], 1);

    payload["id"] = json!(job_id);
    payload["name"] = json!(updated_name);
    payload["scheduleType"] = json!("FIX_RATE");
    payload["scheduleConf"] = json!("60");
    payload["executorTimeout"] = json!(45);
    payload["executorFailRetryCount"] = json!(2);
    client.jobs().update(&payload).await.expect("更新任务失败");

    let updated = client.jobs().get(job_id).await.unwrap();
    assert_eq!(updated["name"], updated_name);
    assert_eq!(updated["glueType"], "BEAN");
    assert_eq!(updated["scheduleType"], "FIX_RATE");
    assert_eq!(updated["scheduleConf"], "60");
    assert_eq!(updated["executorTimeout"], 45);
    assert_eq!(updated["executorFailRetryCount"], 2);

    // GLUE 类型在 Admin 更新接口中不可变；源码与备注通过 /jobcode/save 更新。
    let glue_name = format!("miyo-e2e-glue-{stamp}");
    let glue_payload = json!({
        "jobGroup": group_id,
        "name": glue_name,
        "author": "miyo-e2e",
        "scheduleType": "NONE",
        "scheduleConf": "",
        "misfireStrategy": "DO_NOTHING",
        "executorRouteStrategy": "FIRST",
        "executorHandler": "",
        "executorParam": "",
        "executorBlockStrategy": "SERIAL_EXECUTION",
        "executorTimeout": 0,
        "executorFailRetryCount": 0,
        "glueType": "GLUE_SHELL",
        "glueSource": "echo first",
        "glueRemark": "first",
        "childJobId": ""
    });
    client
        .jobs()
        .insert(&glue_payload)
        .await
        .expect("新增 GLUE 任务失败");
    let glue_page = client
        .jobs()
        .page_list(&JobListQuery {
            keyword: glue_name.clone(),
            limit: 20,
            ..JobListQuery::default()
        })
        .await
        .unwrap();
    let glue_found = glue_page
        .items
        .iter()
        .find(|item| item["name"].as_str() == Some(glue_name.as_str()))
        .cloned()
        .expect("新增 GLUE 任务后找不到任务");
    let glue_id = glue_found["id"].as_i64().unwrap();
    assert_eq!(glue_found["glueType"], "GLUE_SHELL");
    client
        .glue()
        .save(glue_id, "echo second", "second")
        .await
        .expect("保存 GLUE 源码失败");
    let glue_updated = client.jobs().get(glue_id).await.unwrap();
    assert_eq!(glue_updated["glueSource"], "echo second");
    assert_eq!(glue_updated["glueRemark"], "second");
    client
        .jobs()
        .delete(glue_id)
        .await
        .expect("删除 GLUE 任务失败");

    let times = client
        .jobs()
        .next_trigger_time("CRON", "0 0/5 * * * ?")
        .await
        .unwrap();
    assert_eq!(times.len(), 5);
    let bad = client
        .jobs()
        .next_trigger_time("CRON", "not a cron")
        .await
        .unwrap_err();
    assert_eq!(bad.code, ErrorCode::AdminBusinessError);

    client.jobs().start(job_id).await.expect("启动任务失败");
    let started = client.jobs().get(job_id).await.unwrap();
    assert_eq!(started["triggerStatus"], 1);
    client.jobs().stop(job_id).await.expect("停止任务失败");
    let stopped = client.jobs().get(job_id).await.unwrap();
    assert_eq!(stopped["triggerStatus"], 0);

    client
        .jobs()
        .trigger(job_id, "param=e2e", "")
        .await
        .expect("触发请求失败");
    tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    let logs = client
        .logs()
        .page_list(&miyo_xxl_job_sidecar::api::log::LogListQuery {
            job_group: group_id,
            job_id,
            ..Default::default()
        })
        .await
        .unwrap();
    assert!(logs.total >= 1, "触发后应产生调度日志");

    client.jobs().delete(job_id).await.expect("删除任务失败");
    let missing = client.jobs().get(job_id).await.unwrap_err();
    assert_eq!(missing.code, ErrorCode::NotFound);

    let _ = manager
        .delete(miyo_xxl_job_sidecar::protocol::AdminDeleteParams {
            instance_id: id,
            confirm: true,
        })
        .await;
    let _ = std::fs::remove_dir_all(plugin.parent().unwrap());
}
