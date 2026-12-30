//! 真实 XXL-JOB Admin 执行器管理验收（默认忽略）。
//!
//! 覆盖：执行器分页/详情、新增/更新（自动注册与手动录入）、删除限制、节点注册与下线。
//! 节点场景需要设置 MIYO_XXL_JOB_TEST_MYSQL_CONTAINER 与 MIYO_XXL_JOB_TEST_MYSQL_DB，
//! 测试只用 MySQL CLI 往 xxl_job_registry 写入/过期模拟执行器上报，插件本身只走 Admin API。

use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

use miyo_xxl_job_sidecar::api::{ExecutorListQuery, JobListQuery};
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
    let base = std::env::temp_dir().join(format!(
        "miyo-xxl-real-executor-{}-{stamp}",
        std::process::id()
    ));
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
        "MySQL 模拟失败：{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[tokio::test]
#[ignore]
async fn real_executor_management_acceptance() {
    let base_url = env("MIYO_XXL_JOB_TEST_ADMIN_URL");
    assert!(!base_url.is_empty(), "缺少 MIYO_XXL_JOB_TEST_ADMIN_URL");
    let username = env("MIYO_XXL_JOB_TEST_ADMIN_USER");
    let password = env("MIYO_XXL_JOB_TEST_ADMIN_PASSWORD");
    let mysql_container = env("MIYO_XXL_JOB_TEST_MYSQL_CONTAINER");
    let mysql_db = env("MIYO_XXL_JOB_TEST_MYSQL_DB");
    assert!(
        mysql_container.is_empty() == mysql_db.is_empty(),
        "MIYO_XXL_JOB_TEST_MYSQL_CONTAINER 与 MIYO_XXL_JOB_TEST_MYSQL_DB 必须同时设置"
    );

    let (data, plugin) = temp_dirs();
    let manager = InstanceManager::new(&plugin, Some(&data));
    let saved = manager
        .save(AdminSaveParams {
            instance_id: None,
            name: "真实执行器验收".to_string(),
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

    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis();
    let appname = format!("miyo-e2e-exec-{stamp}");
    let title = format!("e2e-{}", stamp % 1_000_000);

    // 新增自动注册执行器
    client
        .executors()
        .insert(&json!({
            "appname": appname,
            "title": title,
            "addressType": 0,
            "addressList": "",
        }))
        .await
        .expect("新增执行器失败");
    let page = client
        .executors()
        .page_list(&ExecutorListQuery {
            appname: appname.clone(),
            limit: 20,
            ..ExecutorListQuery::default()
        })
        .await
        .unwrap();
    assert!(page.items.len() <= 20, "分页 limit 未生效");
    let found = page
        .items
        .iter()
        .find(|item| item["appname"].as_str() == Some(appname.as_str()))
        .cloned()
        .expect("新增后找不到执行器");
    let group_id = found["id"].as_i64().unwrap();
    assert_eq!(found["addressType"], 0);
    assert!(found["title"]
        .as_str()
        .unwrap_or_default()
        .starts_with("e2e-"));
    println!("执行器已创建：id={group_id}, appname={appname}");

    // 更新名称
    let updated_title = format!("upd-{}", stamp % 1_000_000);
    client
        .executors()
        .update(&json!({
            "id": group_id,
            "appname": appname,
            "title": updated_title,
            "addressType": 0,
            "addressList": "",
        }))
        .await
        .expect("更新自动注册执行器失败");
    let loaded = client.executors().load(group_id).await.unwrap();
    assert_eq!(loaded["title"], updated_title);
    assert_eq!(loaded["appname"], appname);

    // 手动录入模式：地址必须能读回，管理员不提供在线探测
    let manual_addresses = "http://127.0.0.1:19991,http://127.0.0.1:19992";
    client
        .executors()
        .update(&json!({
            "id": group_id,
            "appname": appname,
            "title": updated_title,
            "addressType": 1,
            "addressList": manual_addresses,
        }))
        .await
        .expect("切换手动录入失败");
    let manual = client.executors().registry_nodes(group_id).await.unwrap();
    assert_eq!(manual["address_type"], 1);
    assert_eq!(manual["address_list"], manual_addresses);
    assert_eq!(
        manual["configured_addresses"].as_array().unwrap().len(),
        2,
        "手动录入的配置地址应保留两条"
    );
    assert!(
        manual["registry_nodes"].as_array().unwrap().is_empty(),
        "手动录入模式不得把配置地址当作真实注册节点"
    );
    println!("手动录入配置地址：{:?}", manual["configured_addresses"]);

    // 切回自动注册
    client
        .executors()
        .update(&json!({
            "id": group_id,
            "appname": appname,
            "title": updated_title,
            "addressType": 0,
            "addressList": "",
        }))
        .await
        .expect("切回自动注册失败");

    if !mysql_container.is_empty() && !mysql_db.is_empty() {
        let sql = |statement: &str| mysql(&mysql_container, &mysql_db, statement);
        sql(&format!(
            "DELETE FROM xxl_job_registry WHERE registry_group='EXECUTOR' AND registry_key='{appname}'"
        ));
        sql(&format!(
            "INSERT INTO xxl_job_registry(registry_group, registry_key, registry_value, update_time) VALUES('EXECUTOR', '{appname}', 'http://127.0.0.1:19981', NOW())"
        ));
        client
            .executors()
            .update(&json!({
                "id": group_id,
                "appname": appname,
                "title": updated_title,
                "addressType": 0,
                "addressList": "",
            }))
            .await
            .expect("刷新自动注册地址失败");
        let one = client.executors().registry_nodes(group_id).await.unwrap();
        assert_eq!(one["address_list"], "http://127.0.0.1:19981");
        assert_eq!(one["registry_nodes"].as_array().unwrap().len(), 1);

        sql(&format!(
            "INSERT INTO xxl_job_registry(registry_group, registry_key, registry_value, update_time) VALUES('EXECUTOR', '{appname}', 'http://127.0.0.1:19982', NOW())"
        ));
        client
            .executors()
            .update(&json!({
                "id": group_id,
                "appname": appname,
                "title": updated_title,
                "addressType": 0,
                "addressList": "",
            }))
            .await
            .expect("刷新第二节点失败");
        let two = client.executors().registry_nodes(group_id).await.unwrap();
        assert_eq!(
            two["registry_nodes"].as_array().unwrap().len(),
            2,
            "两个注册节点应同时出现在列表"
        );
        println!("多节点注册：{:?}", two["registry_nodes"]);

        // 模拟第一个节点下线（超过心跳超时），不能靠探测地址判断
        sql(&format!(
            "UPDATE xxl_job_registry SET update_time = DATE_SUB(NOW(), INTERVAL 1 HOUR) WHERE registry_group='EXECUTOR' AND registry_key='{appname}' AND registry_value='http://127.0.0.1:19981'"
        ));
        client
            .executors()
            .update(&json!({
                "id": group_id,
                "appname": appname,
                "title": updated_title,
                "addressType": 0,
                "addressList": "",
            }))
            .await
            .expect("刷新下线节点失败");
        let after_down = client.executors().registry_nodes(group_id).await.unwrap();
        assert_eq!(after_down["address_list"], "http://127.0.0.1:19982");
        assert_eq!(after_down["registry_nodes"].as_array().unwrap().len(), 1);
        println!("节点下线后注册地址：{}", after_down["address_list"]);
    } else {
        println!("未设置 MySQL 模拟参数，跳过节点注册/下线验证");
    }

    // 删除限制：有关联任务时 Admin 拒绝删除
    let job_name = format!("miyo-e2e-exec-job-{stamp}");
    client
        .jobs()
        .insert(&json!({
            "jobGroup": group_id,
            "name": job_name,
            "author": "miyo-e2e",
            "alarmEmail": "",
            "scheduleType": "NONE",
            "scheduleConf": "",
            "misfireStrategy": "DO_NOTHING",
            "executorRouteStrategy": "FIRST",
            "executorHandler": "demoJobHandler",
            "executorParam": "",
            "executorBlockStrategy": "SERIAL_EXECUTION",
            "executorTimeout": 0,
            "executorFailRetryCount": 0,
            "glueType": "BEAN",
            "glueSource": "",
            "glueRemark": "",
            "childJobId": ""
        }))
        .await
        .expect("创建关联任务失败");
    let job_page = client
        .jobs()
        .page_list(&JobListQuery {
            job_group: group_id,
            limit: 20,
            ..JobListQuery::default()
        })
        .await
        .unwrap();
    assert_eq!(job_page.total, 1);
    let job_id = job_page.items[0]["id"].as_i64().unwrap();
    let blocked = client
        .executors()
        .delete(group_id)
        .await
        .expect_err("存在关联任务时删除执行器应被拒绝");
    assert!(
        matches!(blocked.code, ErrorCode::AdminBusinessError),
        "删除限制应返回 Admin 业务错误，实际：{blocked:?}"
    );
    println!("关联任务删除限制生效：{}", blocked.message);

    // 清理任务后删除成功
    client
        .jobs()
        .delete(job_id)
        .await
        .expect("清理关联任务失败");
    client
        .executors()
        .delete(group_id)
        .await
        .expect("清理关联任务后删除执行器失败");
    let gone = client
        .executors()
        .page_list(&ExecutorListQuery {
            appname: appname.clone(),
            limit: 20,
            ..ExecutorListQuery::default()
        })
        .await
        .unwrap();
    assert!(gone.total == 0, "删除后列表仍返回执行器");

    if !mysql_container.is_empty() && !mysql_db.is_empty() {
        mysql(
            &mysql_container,
            &mysql_db,
            &format!(
                "DELETE FROM xxl_job_registry WHERE registry_group='EXECUTOR' AND registry_key='{appname}'"
            ),
        );
    }
}
