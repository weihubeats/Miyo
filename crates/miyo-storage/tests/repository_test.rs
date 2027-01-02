//! miyo-storage 集成测试：Project / Folder / Endpoint / Environment CRUD。

use sqlx::SqlitePool;

use miyo_storage::db::memory_pool;
use miyo_storage::repository as repo;
use uuid::Uuid;

use miyo_core::model::{
    EnvironmentVariable, HttpMethod, KeyValue, MockRule, RequestExample, RequestHistory,
    RequestSpec, ResponseExample, TestCase, TestCaseRun, TestCaseStatus, WsMessageType,
};

async fn pool() -> SqlitePool {
    memory_pool().await.unwrap()
}

#[tokio::test]
async fn project_crud() {
    let db = pool().await;

    let created = repo::create_project(&db, "Demo API", "描述").await.unwrap();
    assert_eq!(created.name, "Demo API");
    assert!(!created.id.to_string().is_empty());

    let listed = repo::list_projects(&db).await.unwrap();
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].id, created.id);
    assert_eq!(listed[0].description, "描述");

    let fetched = repo::get_project(&db, created.id).await.unwrap();
    assert_eq!(fetched.id, created.id);
    assert!(created.variables.is_empty());

    let mut updated = fetched.clone();
    updated.name = "改名".into();
    updated
        .variables
        .insert("base_url".into(), "https://x.com".into());
    repo::update_project(&db, &updated).await.unwrap();
    let refetched = repo::get_project(&db, created.id).await.unwrap();
    assert_eq!(refetched.name, "改名");
    assert_eq!(refetched.variables["base_url"], "https://x.com");

    repo::delete_project(&db, created.id).await.unwrap();
    assert!(repo::list_projects(&db).await.unwrap().is_empty());
    assert!(repo::get_project(&db, created.id).await.is_err());
}

#[tokio::test]
async fn project_mock_port_roundtrip_does_not_touch_updated_at() {
    let db = pool().await;
    let created = repo::create_project(&db, "P", "").await.unwrap();
    assert_eq!(created.mock_port, None);

    repo::set_project_mock_port(&db, created.id, Some(4011))
        .await
        .unwrap();
    let fetched = repo::get_project(&db, created.id).await.unwrap();
    assert_eq!(fetched.mock_port, Some(4011));
    assert_eq!(fetched.updated_at, created.updated_at);

    let mut renamed = fetched.clone();
    renamed.name = "改名".into();
    repo::update_project(&db, &renamed).await.unwrap();
    let after = repo::get_project(&db, created.id).await.unwrap();
    assert_eq!(after.mock_port, Some(4011));
    assert_eq!(after.name, "改名");

    repo::set_project_mock_port(&db, Uuid::new_v4(), Some(4012))
        .await
        .unwrap_err();
}

#[tokio::test]
async fn folder_crud() {
    let db = pool().await;
    let project = repo::create_project(&db, "P", "").await.unwrap();

    let root = repo::create_folder(&db, project.id, None, "根目录")
        .await
        .unwrap();
    assert_eq!(root.name, "根目录");
    assert!(root.parent_id.is_none());

    let child = repo::create_folder(&db, project.id, Some(root.id), "子目录")
        .await
        .unwrap();
    assert_eq!(child.parent_id, Some(root.id));

    let listed = repo::list_folders(&db, project.id).await.unwrap();
    assert_eq!(listed.len(), 2);

    let fetched = repo::get_folder(&db, child.id).await.unwrap();
    assert_eq!(fetched.name, "子目录");

    // 重命名文件夹。
    let mut renamed = fetched.clone();
    renamed.name = "改名字目录".into();
    let updated = repo::update_folder(&db, &renamed).await.unwrap();
    assert_eq!(updated.name, "改名字目录");
    let fetched = repo::get_folder(&db, child.id).await.unwrap();
    assert_eq!(fetched.name, "改名字目录");

    repo::delete_folder(&db, root.id).await.unwrap();
    // 删除父文件夹后，子文件夹（及整个子树）应一并级联删除。
    assert!(repo::get_folder(&db, child.id).await.is_err());
}

#[tokio::test]
async fn delete_folder_cascades_subtree() {
    let db = pool().await;
    let project = repo::create_project(&db, "P", "").await.unwrap();

    let root = repo::create_folder(&db, project.id, None, "根")
        .await
        .unwrap();
    let child = repo::create_folder(&db, project.id, Some(root.id), "子")
        .await
        .unwrap();
    let grand = repo::create_folder(&db, project.id, Some(child.id), "孙")
        .await
        .unwrap();

    let ep_root = repo::create_endpoint(&db, project.id, Some(root.id), "R")
        .await
        .unwrap();
    let ep_child = repo::create_endpoint(&db, project.id, Some(child.id), "C")
        .await
        .unwrap();
    let ep_grand = repo::create_endpoint(&db, project.id, Some(grand.id), "G")
        .await
        .unwrap();
    let ep_free = repo::create_endpoint(&db, project.id, None, "F")
        .await
        .unwrap();

    repo::delete_folder(&db, root.id).await.unwrap();

    // 子孙文件夹全部删除，不再有孤儿记录。
    assert!(repo::get_folder(&db, root.id).await.is_err());
    assert!(repo::get_folder(&db, child.id).await.is_err());
    assert!(repo::get_folder(&db, grand.id).await.is_err());
    // 子树下接口全部删除。
    assert!(repo::get_endpoint(&db, ep_root.id).await.is_err());
    assert!(repo::get_endpoint(&db, ep_child.id).await.is_err());
    assert!(repo::get_endpoint(&db, ep_grand.id).await.is_err());
    // 子树外接口不受影响。
    assert!(repo::get_endpoint(&db, ep_free.id).await.is_ok());
    // 删除不存在的文件夹返回 NotFound。
    assert!(repo::delete_folder(&db, uuid::Uuid::new_v4())
        .await
        .is_err());
}

#[tokio::test]
async fn endpoint_crud() {
    let db = pool().await;
    let project = repo::create_project(&db, "P", "").await.unwrap();
    let folder = repo::create_folder(&db, project.id, None, "F")
        .await
        .unwrap();

    let created = repo::create_endpoint(&db, project.id, Some(folder.id), "查询用户")
        .await
        .unwrap();
    assert_eq!(created.folder_id, Some(folder.id));
    assert_eq!(created.method.to_string(), "GET");
    assert_eq!(created.status.as_str(), "developing");

    let fetched = repo::get_endpoint(&db, created.id).await.unwrap();
    assert_eq!(fetched.name, "查询用户");
    assert_eq!(fetched.request.params.len(), 0);

    let mut updated = fetched.clone();
    updated.method = "POST".parse().unwrap();
    updated.path = "/users".into();
    updated
        .request
        .params
        .push(miyo_core::model::KeyValue::new("page", "1"));
    updated.request.body = miyo_core::model::BodySpec::Json {
        raw: "{\"a\":1}".into(),
    };
    let saved = repo::update_endpoint(&db, &updated).await.unwrap();
    assert_eq!(saved.method.to_string(), "POST");

    let refetched = repo::get_endpoint(&db, created.id).await.unwrap();
    assert_eq!(refetched.path, "/users");
    assert_eq!(refetched.request.params[0].key, "page");
    assert_eq!(refetched.request.body.mode_name(), "json");

    let dup = repo::duplicate_endpoint(&db, created.id).await.unwrap();
    assert_ne!(dup.id, created.id);
    assert_eq!(dup.name, format!("{}（副本）", created.name));
    assert_eq!(dup.path, "/users");

    let listed = repo::list_endpoints(&db, project.id).await.unwrap();
    assert_eq!(listed.len(), 2);

    repo::delete_endpoint(&db, created.id).await.unwrap();
    assert!(repo::get_endpoint(&db, created.id).await.is_err());
    assert_eq!(
        repo::list_endpoints(&db, project.id).await.unwrap().len(),
        1
    );
}

/// 接口增删改触摸父项目更新时间（仪表板最近活动排序 / 卡片更新时间）。
/// 直接 SQL 回拨项目时间到过去，保证断言不受毫秒级同值影响。
/// 回拨哨兵：远古时间（RFC3339 字典序即时间序，可直接字符串比较）。
const ANCIENT: &str = "2000-01-01T00:00:00+00:00";

async fn backdate_project(db: &SqlitePool, id: Uuid) {
    sqlx::query("UPDATE projects SET updated_at = ? WHERE id = ?")
        .bind(ANCIENT)
        .bind(id.to_string())
        .execute(db)
        .await
        .unwrap();
}

async fn project_updated_at(db: &SqlitePool, id: Uuid) -> String {
    repo::get_project(db, id)
        .await
        .unwrap()
        .updated_at
        .to_rfc3339()
}

#[tokio::test]
async fn endpoint_mutation_touches_project_updated_at() {
    let db = pool().await;
    let project = repo::create_project(&db, "P", "").await.unwrap();

    backdate_project(&db, project.id).await;
    let created = repo::create_endpoint(&db, project.id, None, "查询用户")
        .await
        .unwrap();
    assert!(
        project_updated_at(&db, project.id).await.as_str() > ANCIENT,
        "新建接口应触摸项目更新时间"
    );

    backdate_project(&db, project.id).await;
    let mut updated = created.clone();
    updated.path = "/users".into();
    repo::update_endpoint(&db, &updated).await.unwrap();
    assert!(
        project_updated_at(&db, project.id).await.as_str() > ANCIENT,
        "更新接口应触摸项目更新时间"
    );

    backdate_project(&db, project.id).await;
    repo::delete_endpoint(&db, created.id).await.unwrap();
    assert!(
        project_updated_at(&db, project.id).await.as_str() > ANCIENT,
        "删除接口应触摸项目更新时间"
    );
}

#[tokio::test]
async fn environment_crud() {
    let db = pool().await;
    let project = repo::create_project(&db, "P", "").await.unwrap();

    let env = repo::create_environment(&db, project.id, "local", "", &[])
        .await
        .unwrap();
    assert_eq!(env.name, "local");
    assert_eq!(env.project_id, project.id);

    let mut updated = env.clone();
    updated.base_url = "https://pay.example.com".into();
    updated.variables.push(EnvironmentVariable {
        key: "token".into(),
        remote_value: "abc".into(),
        local_value: String::new(),
        enabled: true,
        local_override: None,
        sensitive: None,
        description: None,
    });
    repo::update_environment(&db, &updated).await.unwrap();

    let fetched = repo::get_environment(&db, env.id).await.unwrap();
    assert_eq!(fetched.base_url, "https://pay.example.com");
    assert_eq!(fetched.variables.len(), 1);
    assert_eq!(fetched.variables[0].effective_value(), "abc");

    // 环境按项目隔离：仅列出本项目环境
    let other = repo::create_project(&db, "Q", "").await.unwrap();
    repo::create_environment(&db, other.id, "other", "https://other.example.com", &[])
        .await
        .unwrap();
    let listed = repo::list_environments(&db, project.id).await.unwrap();
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].id, env.id);

    // M11：落库应为密文（不包含明文 token），且不含加密格式前缀（明文容错路径）
    let raw: (String,) = sqlx::query_as("SELECT variables_json FROM environments WHERE id = ?")
        .bind(env.id.to_string())
        .fetch_one(&db)
        .await
        .unwrap();
    assert!(
        !raw.0.contains("abc"),
        "变量应加密存储，明文出现在库中： {}",
        raw.0
    );
    assert!(raw.0.contains(':'), "密文应为 base64:base64 格式");
    // 基址非敏感信息，明文落库。
    let base: (String,) = sqlx::query_as("SELECT base_url FROM environments WHERE id = ?")
        .bind(env.id.to_string())
        .fetch_one(&db)
        .await
        .unwrap();
    assert!(base.0.contains("https://pay.example.com"));

    repo::delete_environment(&db, env.id).await.unwrap();
    assert!(repo::list_environments(&db, project.id)
        .await
        .unwrap()
        .is_empty());
}

#[tokio::test]
async fn cascade_delete_project() {
    let db = pool().await;
    let project = repo::create_project(&db, "P", "").await.unwrap();
    let folder = repo::create_folder(&db, project.id, None, "F")
        .await
        .unwrap();
    let ep = repo::create_endpoint(&db, project.id, Some(folder.id), "E")
        .await
        .unwrap();
    let env = repo::create_environment(&db, project.id, "E", "", &[])
        .await
        .unwrap();
    assert_eq!(
        repo::list_endpoints(&db, project.id).await.unwrap().len(),
        1
    );

    let other = repo::create_project(&db, "Q", "").await.unwrap();
    repo::create_endpoint(&db, other.id, None, "X")
        .await
        .unwrap();

    repo::delete_project(&db, project.id).await.unwrap();

    assert!(repo::get_endpoint(&db, ep.id).await.is_err());
    assert!(repo::get_folder(&db, folder.id).await.is_err());
    // 环境随项目级联删除。
    assert!(repo::get_environment(&db, env.id).await.is_err());
    assert_eq!(repo::list_projects(&db).await.unwrap().len(), 1);
}

#[tokio::test]
async fn settings_roundtrip() {
    let db = pool().await;
    assert!(repo::get_setting(&db, "k").await.unwrap().is_none());
    repo::set_setting(&db, "port", "4010").await.unwrap();
    assert_eq!(
        repo::get_setting(&db, "port").await.unwrap(),
        Some("4010".into())
    );
    repo::set_setting(&db, "port", "4011").await.unwrap();
    assert_eq!(
        repo::get_setting(&db, "port").await.unwrap(),
        Some("4011".into())
    );
}

#[tokio::test]
async fn ws_message_enqueue_list_delete() {
    let db = pool().await;

    repo::enqueue_ws_message(&db, "ws://a", WsMessageType::Text, "hello")
        .await
        .unwrap();
    repo::enqueue_ws_message(&db, "ws://a", WsMessageType::Binary, "AQID")
        .await
        .unwrap();
    // 其它目标地址互不影响。
    repo::enqueue_ws_message(&db, "ws://b", WsMessageType::Ping, "p1")
        .await
        .unwrap();

    let list = repo::list_pending_ws_messages(&db, "ws://a", 100)
        .await
        .unwrap();
    assert_eq!(list.len(), 2);
    assert_eq!(list[0].message_type, WsMessageType::Text);
    assert_eq!(list[0].payload, "hello");
    assert_eq!(list[1].message_type, WsMessageType::Binary);
    assert_eq!(list[1].payload, "AQID");

    repo::delete_ws_messages(&db, &[list[0].id]).await.unwrap();
    let after = repo::list_pending_ws_messages(&db, "ws://a", 100)
        .await
        .unwrap();
    assert_eq!(after.len(), 1);
    assert_eq!(after[0].id, list[1].id);
    assert_eq!(
        repo::list_pending_ws_messages(&db, "ws://b", 100)
            .await
            .unwrap()
            .len(),
        1
    );
}

#[tokio::test]
async fn ws_message_purges_expired() {
    let db = pool().await;
    let record = repo::enqueue_ws_message(&db, "ws://a", WsMessageType::Text, "old")
        .await
        .unwrap();
    // 把记录改到 48 小时前，模拟过期消息。
    let old = (chrono::Utc::now() - chrono::Duration::hours(48)).to_rfc3339();
    sqlx::query("UPDATE ws_messages SET created_at = ? WHERE id = ?")
        .bind(old)
        .bind(record.id.to_string())
        .execute(&db)
        .await
        .unwrap();

    // 24 小时内的新消息不受影响。
    repo::enqueue_ws_message(&db, "ws://a", WsMessageType::Text, "fresh")
        .await
        .unwrap();

    let removed = repo::purge_expired_ws_messages(&db, "ws://a", chrono::Duration::hours(24))
        .await
        .unwrap();
    assert_eq!(removed, 1);
    let list = repo::list_pending_ws_messages(&db, "ws://a", 100)
        .await
        .unwrap();
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].payload, "fresh");
}

#[tokio::test]
async fn save_folder_repeated_id_updates_not_conflicts() {
    let db = pool().await;
    let project = repo::create_project(&db, "P", "").await.unwrap();

    let created = repo::create_folder(&db, project.id, None, "原名字")
        .await
        .unwrap();
    let mut renamed = created.clone();
    renamed.name = "新名字".into();
    renamed.updated_at = chrono::Utc::now();
    // 重命名走 save_*（带 id 再次保存），此前因主键冲突失败，回归此问题。
    repo::save_folder(&db, &renamed).await.unwrap();

    let fetched = repo::get_folder(&db, created.id).await.unwrap();
    assert_eq!(fetched.name, "新名字");
}

#[tokio::test]
async fn save_project_repeated_id_updates_not_conflicts() {
    let db = pool().await;
    let created = repo::create_project(&db, "原名", "").await.unwrap();
    let mut renamed = created.clone();
    renamed.name = "改名".into();
    renamed.updated_at = chrono::Utc::now();
    repo::save_project(&db, &renamed).await.unwrap();

    let fetched = repo::get_project(&db, created.id).await.unwrap();
    assert_eq!(fetched.name, "改名");
}

#[tokio::test]
async fn save_environment_repeated_id_updates_not_conflicts() {
    let db = pool().await;
    let project = repo::create_project(&db, "P", "").await.unwrap();
    let created = repo::create_environment(&db, project.id, "开发", "", &[])
        .await
        .unwrap();
    let mut edited = created.clone();
    edited.name = "生产".into();
    edited.updated_at = chrono::Utc::now();
    let saved = repo::save_environment(&db, &edited).await.unwrap();
    assert_eq!(saved.name, "生产");

    let fetched = repo::get_environment(&db, created.id).await.unwrap();
    assert_eq!(fetched.name, "生产");
}

/// 用户场景回归：编辑预置环境输入 Base URL（如 http://localhost:8093）后保存——
/// save_environment 走 upsert 路径，base_url 必须持久，读回（单查 + 列表）不丢。
#[tokio::test]
async fn save_environment_upsert_persists_base_url() {
    let db = pool().await;
    let project = repo::create_project(&db, "P", "").await.unwrap();
    let created = repo::create_environment(&db, project.id, "开发环境", "", &[])
        .await
        .unwrap();

    let mut edited = created.clone();
    edited.base_url = "http://localhost:8093".into();
    repo::save_environment(&db, &edited).await.unwrap();

    let fetched = repo::get_environment(&db, created.id).await.unwrap();
    assert_eq!(fetched.base_url, "http://localhost:8093");
    let listed = repo::list_environments(&db, project.id).await.unwrap();
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].base_url, "http://localhost:8093");

    // 重复 upsert 改基址：覆盖更新而非残留旧值
    let mut again = fetched;
    again.base_url = "http://localhost:9094".into();
    repo::save_environment(&db, &again).await.unwrap();
    let refetched = repo::get_environment(&db, created.id).await.unwrap();
    assert_eq!(refetched.base_url, "http://localhost:9094");
}

#[tokio::test]
async fn save_response_example_repeated_id_updates_not_conflicts() {
    let db = pool().await;
    let project = repo::create_project(&db, "P", "").await.unwrap();
    let ep = repo::create_endpoint(&db, project.id, None, "E")
        .await
        .unwrap();

    let now = chrono::Utc::now();
    let ex = ResponseExample {
        id: Uuid::new_v4(),
        endpoint_id: ep.id,
        name: "200 响应".into(),
        status: 200,
        headers: std::collections::HashMap::new(),
        body: "{}".into(),
        content_type: "application/json".into(),
        docs: std::collections::HashMap::new(),
        created_at: now,
        updated_at: now,
    };
    repo::save_response_example(&db, &ex).await.unwrap();

    // 同 id 二次保存 = 覆盖更新（设计页「保存修改」路径），不得主键冲突。
    let mut edited = ex.clone();
    edited.body = "{\"code\":0}".into();
    edited.updated_at = chrono::Utc::now();
    repo::save_response_example(&db, &edited).await.unwrap();

    let list = repo::list_response_examples(&db, ep.id).await.unwrap();
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].body, "{\"code\":0}");
}

/// 备份恢复的批量多值 INSERT：六张表的 SQL（含 ON CONFLICT upsert）在真库上
/// 可执行，且与逐条 save_* 同语义——同 id 重复批量写入是覆盖更新而非冲突。
#[tokio::test]
async fn bulk_save_matches_per_row_save_semantics() {
    let db = pool().await;
    let project = repo::create_project(&db, "P", "").await.unwrap();
    let folder = repo::create_folder(&db, project.id, None, "F")
        .await
        .unwrap();
    let ep = repo::create_endpoint(&db, project.id, Some(folder.id), "E")
        .await
        .unwrap();
    let env = repo::create_environment(&db, project.id, "dev", "", &[])
        .await
        .unwrap();

    let now = chrono::Utc::now();
    let rule = MockRule {
        id: Uuid::new_v4(),
        project_id: project.id,
        endpoint_id: Some(ep.id),
        name: "命中用户列表".into(),
        method: HttpMethod::GET,
        path: "/users".into(),
        match_query: Vec::new(),
        match_headers: Vec::new(),
        response_status: 200,
        response_headers: Default::default(),
        response_body_template: "{}".into(),
        delay_ms: 0,
        fault_rate_pct: 0,
        fault_status: 500,
        enabled: true,
        priority: 1,
        created_at: now,
        updated_at: now,
    };
    repo::create_mock_rule(&db, project.id, &rule)
        .await
        .unwrap();

    let example = ResponseExample {
        id: Uuid::new_v4(),
        endpoint_id: ep.id,
        name: "200".into(),
        status: 200,
        headers: Default::default(),
        body: "{}".into(),
        content_type: "application/json".into(),
        docs: Default::default(),
        created_at: now,
        updated_at: now,
    };
    repo::save_response_example(&db, &example).await.unwrap();

    let snapshot = RequestExample {
        id: Uuid::new_v4(),
        endpoint_id: ep.id,
        name: "下单快照".into(),
        request: RequestSpec::default(),
        created_at: now,
        updated_at: now,
    };
    repo::create_request_example(&db, &snapshot).await.unwrap();

    // 走与备份导出相同的读路径拿模型，再整批回写。
    let folders = repo::list_folders(&db, project.id).await.unwrap();
    let endpoints = repo::list_endpoints(&db, project.id).await.unwrap();
    let environments = repo::list_environments(&db, project.id).await.unwrap();
    let rules = repo::list_mock_rules(&db, project.id).await.unwrap();
    let examples = repo::list_response_examples(&db, ep.id).await.unwrap();

    // request_examples 是普通 INSERT（与逐条 create_* 一致）：批量写入一条新 id。
    let mut fresh = snapshot.clone();
    fresh.id = Uuid::new_v4();

    // 内存库单连接：批量写入持连接期间不得再走 pool 查询（否则自锁）。
    {
        let mut conn = db.acquire().await.unwrap();
        repo::save_folders_bulk(&mut conn, &folders).await.unwrap();
        repo::save_endpoints_bulk(&mut conn, &endpoints)
            .await
            .unwrap();
        repo::save_environments_bulk(&mut conn, &environments)
            .await
            .unwrap();
        repo::save_mock_rules_bulk(&mut conn, &rules).await.unwrap();
        repo::save_response_examples_bulk(&mut conn, &examples)
            .await
            .unwrap();
        repo::save_request_examples_bulk(&mut conn, std::slice::from_ref(&fresh))
            .await
            .unwrap();
    }

    // upsert 类表：同 id 重复批量写入行数不变。
    assert_eq!(repo::list_folders(&db, project.id).await.unwrap().len(), 1);
    assert_eq!(
        repo::list_endpoints(&db, project.id).await.unwrap().len(),
        1
    );
    assert_eq!(
        repo::list_environments(&db, project.id)
            .await
            .unwrap()
            .len(),
        1
    );
    assert_eq!(
        repo::list_mock_rules(&db, project.id).await.unwrap().len(),
        1
    );
    assert_eq!(
        repo::list_response_examples(&db, ep.id)
            .await
            .unwrap()
            .len(),
        1
    );
    // 普通 INSERT 类表：新增一行。
    assert_eq!(
        repo::list_request_examples(&db, ep.id).await.unwrap().len(),
        2
    );

    // 批量回写同样覆盖更新。
    let mut folders = repo::list_folders(&db, project.id).await.unwrap();
    folders[0].name = "改名".into();
    {
        let mut conn = db.acquire().await.unwrap();
        repo::save_folders_bulk(&mut conn, &folders).await.unwrap();
    }
    assert_eq!(
        repo::list_folders(&db, project.id).await.unwrap()[0].name,
        "改名"
    );
    // 环境批量写入后仍可读出（变量解密路径未被破坏）。
    let fetched_env = repo::get_environment(&db, env.id).await.unwrap();
    assert_eq!(fetched_env.name, "dev");
    assert_eq!(fetched_env.project_id, project.id);
}

/// 设置批量读取：一次 IN 查询取回全部命中键，缺失键不进结果。
#[tokio::test]
async fn get_settings_returns_only_requested_keys() {
    let db = pool().await;
    repo::set_setting(&db, "http_proxy", "\"http://127.0.0.1:7890\"")
        .await
        .unwrap();
    repo::set_setting(&db, "http_timeout_ms", "30000")
        .await
        .unwrap();
    repo::set_setting(&db, "log_retention_days", "7")
        .await
        .unwrap();

    let got = repo::get_settings(&db, &["http_proxy", "http_timeout_ms", "missing"])
        .await
        .unwrap();
    assert_eq!(got.len(), 2, "缺失键不返回");
    assert_eq!(got["http_timeout_ms"], "30000");
    assert!(got.contains_key("http_proxy"));
    assert!(!got.contains_key("log_retention_days"), "未请求的键不返回");

    let empty = repo::get_settings(&db, &[]).await.unwrap();
    assert!(empty.is_empty());
}

/// 批量测试用例查询（冒烟文档导出去 N+1）：按 endpoint 分组正确，
/// 组内顺序与单接口查询一致。
#[tokio::test]
async fn list_test_cases_by_endpoints_groups_and_orders() {
    let db = pool().await;
    let project = repo::create_project(&db, "P", "").await.unwrap();
    let ep_a = repo::create_endpoint(&db, project.id, None, "A")
        .await
        .unwrap();
    let ep_b = repo::create_endpoint(&db, project.id, None, "B")
        .await
        .unwrap();

    let mk = |ep: Uuid, name: &str, created: chrono::DateTime<chrono::Utc>| TestCase {
        id: Uuid::new_v4(),
        request_id: ep,
        name: name.into(),
        category: "正向".into(),
        folder: String::new(),
        method: HttpMethod::GET,
        url_path: "/users".into(),
        path_variables: Vec::new(),
        params: Vec::new(),
        headers: Vec::new(),
        body_type: "none".into(),
        body_content: String::new(),
        assertions: serde_json::Value::Array(Vec::new()),
        extractors: serde_json::Value::Array(Vec::new()),
        auth: None,
        timeout_ms: None,
        disable_cookies: false,
        sort_order: 0,
        last_run_status: TestCaseStatus::Untested,
        last_run_at: None,
        last_run_ok: None,
        last_run_fail: None,
        created_at: created,
    };
    let base = chrono::Utc::now();
    let older = base - chrono::Duration::seconds(5);
    // A 组两条（老→新），B 组一条。
    repo::create_test_case(&db, &mk(ep_a.id, "a1", older))
        .await
        .unwrap();
    repo::create_test_case(&db, &mk(ep_a.id, "a2", base))
        .await
        .unwrap();
    repo::create_test_case(&db, &mk(ep_b.id, "b1", base))
        .await
        .unwrap();

    let ids = [ep_a.id, ep_b.id];
    let all = repo::list_test_cases_by_endpoints(&db, &ids).await.unwrap();
    assert_eq!(all.len(), 3);
    let a: Vec<&TestCase> = all.iter().filter(|c| c.request_id == ep_a.id).collect();
    let b: Vec<&TestCase> = all.iter().filter(|c| c.request_id == ep_b.id).collect();
    assert_eq!(a.len(), 2);
    assert_eq!(b.len(), 1);
    assert_eq!(a[0].name, "a1", "组内按 created_at 升序");
    assert_eq!(a[1].name, "a2");

    // 与单接口查询结果一致（顺序 + 内容）。
    let single = repo::list_test_cases(&db, ep_a.id).await.unwrap();
    let names: Vec<&str> = single.iter().map(|c| c.name.as_str()).collect();
    let batch_names: Vec<&str> = a.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(names, batch_names);

    // 空入参不查库。
    assert!(repo::list_test_cases_by_endpoints(&db, &[])
        .await
        .unwrap()
        .is_empty());
}

/// 测试用例路径变量落库与回读（回归）。
///
/// 旧 schema 没有 `path_variables` 列，用例里的 `/users/{id}` 取值无处安放，
/// 单跑只能把字面量 `{id}` 发出去。此测试覆盖 create / list / update 三条链路。
#[tokio::test]
async fn test_case_path_variables_persist_and_update() {
    let db = pool().await;
    let project = repo::create_project(&db, "P", "").await.unwrap();
    let ep = repo::create_endpoint(&db, project.id, None, "A")
        .await
        .unwrap();

    let vars = vec![KeyValue::new("id", "42")];
    let case = TestCase {
        id: Uuid::new_v4(),
        request_id: ep.id,
        name: "详情".into(),
        category: "正向".into(),
        folder: String::new(),
        method: HttpMethod::GET,
        url_path: "/users/{id}".into(),
        path_variables: vars.clone(),
        params: Vec::new(),
        headers: Vec::new(),
        body_type: "none".into(),
        body_content: String::new(),
        assertions: serde_json::Value::Array(Vec::new()),
        extractors: serde_json::Value::Array(Vec::new()),
        auth: None,
        timeout_ms: None,
        disable_cookies: false,
        sort_order: 0,
        last_run_status: TestCaseStatus::Untested,
        last_run_at: None,
        last_run_ok: None,
        last_run_fail: None,
        created_at: chrono::Utc::now(),
    };
    repo::create_test_case(&db, &case).await.unwrap();

    // 单接口查询回读
    let listed = repo::list_test_cases(&db, ep.id).await.unwrap();
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].path_variables, vars, "创建后应能回读到路径变量");

    // 批量查询同样带上
    let batch = repo::list_test_cases_by_endpoints(&db, &[ep.id])
        .await
        .unwrap();
    assert_eq!(batch[0].path_variables, vars);

    // 「保存修改」更新路径变量
    let next = vec![KeyValue::new("id", "99")];
    repo::update_test_case_content(
        &db,
        case.id,
        HttpMethod::GET,
        "/users/{id}",
        &next,
        &[],
        &[],
        "none",
        "",
        &serde_json::json!([{ "type": "status", "op": "eq", "expected": 200 }]),
        &serde_json::json!([{ "name": "uid", "from": "body", "path": "$.id" }]),
        &None,
        Some(8000),
        false,
    )
    .await
    .unwrap();
    let after = repo::list_test_cases(&db, ep.id).await.unwrap();
    assert_eq!(after[0].path_variables, next, "更新后应回读到新取值");
    assert_eq!(after[0].timeout_ms, Some(8000), "超时覆盖应回读");
    assert_eq!(after[0].assertions.as_array().map(Vec::len), Some(1));
    assert_eq!(after[0].extractors.as_array().map(Vec::len), Some(1));
}

fn history_row(project: Uuid, endpoint: Option<Uuid>, i: usize) -> RequestHistory {
    RequestHistory {
        id: Uuid::new_v4(),
        project_id: project,
        endpoint_id: endpoint,
        method: "GET".into(),
        url: format!("https://api.example.com/items/{i}"),
        status: Some(200),
        duration_ms: Some(12),
        request_summary_json: "{}".into(),
        response_summary_json: "{}".into(),
        created_at: chrono::Utc::now(),
    }
}

async fn history_count(db: &SqlitePool, project: Uuid, endpoint: Option<Uuid>) -> i64 {
    let row: (i64,) = match endpoint {
        Some(ep) => sqlx::query_as(
            "SELECT COUNT(*) FROM request_histories WHERE project_id = ? AND endpoint_id = ?",
        )
        .bind(project.to_string())
        .bind(ep.to_string())
        .fetch_one(db)
        .await
        .unwrap(),
        None => sqlx::query_as("SELECT COUNT(*) FROM request_histories WHERE project_id = ?")
            .bind(project.to_string())
            .fetch_one(db)
            .await
            .unwrap(),
    };
    row.0
}

/// 按接口清空历史只删该接口的记录（DELETE 按 endpoint 索引过滤）。
#[tokio::test]
async fn clear_request_histories_filters_by_endpoint() {
    let db = pool().await;
    let project = repo::create_project(&db, "P", "").await.unwrap();
    let ep_a = repo::create_endpoint(&db, project.id, None, "A")
        .await
        .unwrap();
    let ep_b = repo::create_endpoint(&db, project.id, None, "B")
        .await
        .unwrap();
    let project = project.id;
    let ep_a = ep_a.id;
    let ep_b = ep_b.id;
    repo::save_request_history(&db, &history_row(project, Some(ep_a), 1))
        .await
        .unwrap();
    repo::save_request_history(&db, &history_row(project, Some(ep_a), 2))
        .await
        .unwrap();
    repo::save_request_history(&db, &history_row(project, Some(ep_b), 3))
        .await
        .unwrap();
    repo::save_request_history(&db, &history_row(project, None, 4))
        .await
        .unwrap();

    let removed = repo::clear_request_histories(&db, project, Some(ep_a))
        .await
        .unwrap();
    assert_eq!(removed, 2, "只删 ep_a 的两条");
    assert_eq!(history_count(&db, project, Some(ep_a)).await, 0);
    assert_eq!(history_count(&db, project, Some(ep_b)).await, 1);
    assert_eq!(history_count(&db, project, None).await, 2);

    let removed = repo::clear_request_histories(&db, project, None)
        .await
        .unwrap();
    assert_eq!(removed, 2, "无 endpoint 条件清空整个项目");
    assert_eq!(history_count(&db, project, None).await, 0);
}

/// 仪表板最近活动：跨项目时间倒序 + 项目名/接口名联查 + limit 钳制。
#[tokio::test]
async fn list_recent_activities_joins_names_and_limits() {
    let db = pool().await;
    let pa = repo::create_project(&db, "项目A", "").await.unwrap();
    let pb = repo::create_project(&db, "项目B", "").await.unwrap();
    let ep_a = repo::create_endpoint(&db, pa.id, None, "查询订单")
        .await
        .unwrap();
    let pa = pa.id;
    let pb = pb.id;
    let ep_a = ep_a.id;

    repo::save_request_history(&db, &history_row(pa, Some(ep_a), 1))
        .await
        .unwrap();
    // 保证 created_at 严格递增（RFC3339 精度依赖时钟推进）
    tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    repo::save_request_history(&db, &history_row(pb, None, 2))
        .await
        .unwrap();
    tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    let latest = history_row(pa, Some(ep_a), 3);
    repo::save_request_history(&db, &latest).await.unwrap();

    let rows = repo::list_recent_activities(&db, 20).await.unwrap();
    assert_eq!(rows.len(), 3, "跨项目全部返回");
    // 时间倒序：最新在前
    assert_eq!(rows[0].url, latest.url);
    // 联查字段：项目名 / 接口名 / 无接口归属时 endpoint_name=NULL
    assert_eq!(rows[0].project_name, "项目A");
    assert_eq!(rows[0].endpoint_name.as_deref(), Some("查询订单"));
    // 接口 id 随行返回：首页点击活动据此定位到该接口
    assert_eq!(
        rows[0].endpoint_id.as_deref(),
        Some(ep_a.to_string().as_str())
    );
    let scratch = rows.iter().find(|r| r.endpoint_name.is_none()).unwrap();
    assert_eq!(scratch.project_name, "项目B");
    assert_eq!(
        scratch.endpoint_id, None,
        "无归属接口的历史行 endpoint_id 为 NULL"
    );

    let limited = repo::list_recent_activities(&db, 1).await.unwrap();
    assert_eq!(limited.len(), 1);
    assert_eq!(limited[0].url, latest.url, "limit 取最新一条");
}

/// 多项目交替写入时各自的保留上限都生效：裁剪节流按项目计数
///（原全局计数在交替写入时只推进一个项目的裁剪，另一项目无上限增长）。
#[tokio::test]
async fn history_retention_applies_per_project_under_interleaved_writes() {
    let db = pool().await;
    let a = repo::create_project(&db, "A", "").await.unwrap();
    let b = repo::create_project(&db, "B", "").await.unwrap();
    let cap = repo::HISTORY_RETENTION_PER_PROJECT;
    // 超过上限 100 条：旧全局节流下 B 会原样涨到 600。
    let total = cap + 100;
    for i in 0..total as usize {
        for p in [&a, &b] {
            repo::save_request_history(&db, &history_row(p.id, None, i))
                .await
                .unwrap();
        }
    }
    let count_a = history_count(&db, a.id, None).await;
    let count_b = history_count(&db, b.id, None).await;
    // 裁剪节流：超额最多延迟一个节流周期（20 条）被清理。
    assert!(
        count_a <= cap + 20,
        "项目 A 应受保留上限约束，实际 {count_a}"
    );
    assert!(
        count_b <= cap + 20,
        "项目 B 应受保留上限约束，实际 {count_b}"
    );
}

/// 用例文件夹：meta 写入 folder → 整组重命名 → 批量移出分组，全链路往返。
#[tokio::test]
async fn test_case_folder_roundtrip() {
    let db = pool().await;
    let project = repo::create_project(&db, "链路", "").await.unwrap();
    let endpoint = repo::create_endpoint(&db, project.id, None, "汇款")
        .await
        .unwrap();
    let case = TestCase {
        id: Uuid::new_v4(),
        request_id: endpoint.id,
        name: "正向-汇 USD".into(),
        category: "正向".into(),
        folder: "Dlocal 渠道".into(),
        method: HttpMethod::POST,
        url_path: "/remmit".into(),
        path_variables: Vec::new(),
        params: Vec::new(),
        headers: Vec::new(),
        body_type: "json".into(),
        body_content: String::new(),
        assertions: serde_json::Value::Array(Vec::new()),
        extractors: serde_json::Value::Array(Vec::new()),
        auth: None,
        timeout_ms: None,
        disable_cookies: false,
        sort_order: 0,
        last_run_status: TestCaseStatus::Untested,
        last_run_at: None,
        last_run_ok: None,
        last_run_fail: None,
        created_at: chrono::Utc::now(),
    };
    repo::create_test_case(&db, &case).await.unwrap();

    // meta 更新 folder 单项生效
    repo::update_test_case_meta(&db, case.id, "正向-汇 USD", "正向", "Stripe 渠道")
        .await
        .unwrap();
    let reloaded = repo::list_test_cases(&db, endpoint.id).await.unwrap();
    assert_eq!(
        reloaded.iter().find(|c| c.id == case.id).unwrap().folder,
        "Stripe 渠道"
    );

    // 整组重命名（目标组不存在 → 只改本组）
    let moved = repo::rename_test_case_folder(&db, endpoint.id, "Stripe 渠道", "Dlocal 渠道")
        .await
        .unwrap();
    assert_eq!(moved, 1);

    // 批量移出分组（空 = 未分组）
    let moved = repo::set_test_cases_folder(&db, &[case.id], "")
        .await
        .unwrap();
    assert_eq!(moved, 1);
    let reloaded = repo::list_test_cases(&db, endpoint.id).await.unwrap();
    assert_eq!(
        reloaded.iter().find(|c| c.id == case.id).unwrap().folder,
        ""
    );
}

// ---------- 场景运行历史（scenario_runs） ----------

fn scenario_run(scenario_id: Uuid, id: Uuid, offset_min: i64) -> miyo_core::model::ScenarioRun {
    use miyo_core::model::ScenarioRun;
    ScenarioRun {
        id,
        scenario_id,
        environment_id: None,
        started_at: None,
        finished_at: chrono::Utc::now() + chrono::Duration::minutes(offset_min),
        duration_ms: Some(120.5),
        total_steps: 3,
        ok_count: 2,
        fail_count: 1,
        skipped_count: 0,
        cancelled: false,
        stopped_on_failure: true,
        results_json: r#"[{"endpoint_id":"0b3f4a2e-6d1a-4c6e-9a6f-111111111111","endpoint_name":"登录","method":"POST","path":"/login","ok":false,"status":500,"duration_ms":60.0,"request_error":null,"outcomes":[]}]"#.into(),
        variables_json: r#"{"token":"abc"}"#.into(),
        scenario_name: String::new(),
        folder_id: None,
        trigger: "manual".into(),
        batch_id: None,
        failure_kind: None,
        failed_step_index: None,
        failed_step_name: None,
        meta_json: None,
    }
}

#[tokio::test]
async fn scenario_run_history_roundtrip_and_prune() {
    let db = pool().await;

    let project = repo::create_project(&db, "场景历史", "").await.unwrap();
    let scenario = miyo_core::model::Scenario {
        setup: Vec::new(),
        teardown: Vec::new(),
        teardown_enabled: true,
        data_sets: Vec::new(),
        variables: Vec::new(),
        id: Uuid::new_v4(),
        project_id: project.id,
        name: "登录链路".into(),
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

    // 保存 25 条 → 列表按时间倒序，修剪后仅剩最近 20 条。
    for i in 0..25 {
        let run = scenario_run(scenario.id, Uuid::new_v4(), i);
        repo::save_scenario_run(&db, &run).await.unwrap();
    }
    repo::prune_scenario_runs(&db, scenario.id, repo::SCENARIO_RUN_KEEP)
        .await
        .unwrap();

    let listed = repo::list_scenario_runs(&db, scenario.id, 50)
        .await
        .unwrap();
    assert_eq!(listed.len(), repo::SCENARIO_RUN_KEEP as usize);
    // 新→旧：第一条是 offset 最大的（最新）。
    assert_eq!(listed[0].ok_count, 2);
    assert!(listed[0].finished_at >= listed[1].finished_at);
    assert!(listed[0].stopped_on_failure);

    // 按 id 取回：JSON 透传字段一致。
    let got = repo::get_scenario_run(&db, listed[0].id)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(got.id, listed[0].id);
    assert_eq!(got.total_steps, 3);
    assert!(got.results_json.contains("登录"));
    assert_eq!(got.variables_json, r#"{"token":"abc"}"#);

    // 场景删除级联清理历史。
    repo::delete_scenario(&db, scenario.id).await.unwrap();
    let after = repo::list_scenario_runs(&db, scenario.id, 50)
        .await
        .unwrap();
    assert!(after.is_empty());
}

/// 场景历史摘要列表：与明细行一致、不含大 JSON 列、新→旧排序。
#[tokio::test]
async fn list_scenario_run_summaries_matches_details() {
    let db = pool().await;
    let project = repo::create_project(&db, "摘要列表", "").await.unwrap();
    let scenario = miyo_core::model::Scenario {
        setup: Vec::new(),
        teardown: Vec::new(),
        teardown_enabled: true,
        data_sets: Vec::new(),
        variables: Vec::new(),
        id: Uuid::new_v4(),
        project_id: project.id,
        name: "摘要列表场景".into(),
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
    for i in 0..3 {
        let mut run = scenario_run(scenario.id, Uuid::new_v4(), i);
        run.ok_count = i;
        repo::save_scenario_run(&db, &run).await.unwrap();
    }
    let summaries = repo::list_scenario_run_summaries(&db, scenario.id, 10)
        .await
        .unwrap();
    assert_eq!(summaries.len(), 3);
    // 新→旧：第一条是 offset 最大（最新）的。
    assert!(summaries[0].finished_at >= summaries[1].finished_at);
    // 与明细（get_scenario_run）逐列一致。
    let detail = repo::get_scenario_run(&db, Uuid::parse_str(&summaries[0].id).unwrap())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(detail.finished_at, summaries[0].finished_at);
    assert_eq!(detail.ok_count, summaries[0].ok_count);
    assert_eq!(detail.duration_ms, summaries[0].duration_ms);
}

/// 项目级「每场景最近一次运行」批量摘要查询：
/// 多场景多历史 → 每场景恰一条（最新）；跨项目隔离；摘要列与明细一致。
#[tokio::test]
async fn latest_run_summaries_for_project_one_row_per_scenario() {
    let db = pool().await;

    let project = repo::create_project(&db, "摘要项目", "").await.unwrap();
    let other = repo::create_project(&db, "其他项目", "").await.unwrap();
    let mut scenarios = Vec::new();
    for name in ["场景A", "场景B", "场景C"] {
        let s = miyo_core::model::Scenario {
            setup: Vec::new(),
            teardown: Vec::new(),
            teardown_enabled: true,
            data_sets: Vec::new(),
            variables: Vec::new(),
            id: Uuid::new_v4(),
            project_id: project.id,
            name: name.into(),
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
        repo::save_scenario(&db, &s).await.unwrap();
        scenarios.push(s);
    }
    // 其他项目的场景（隔离校验）
    let foreign = miyo_core::model::Scenario {
        setup: Vec::new(),
        teardown: Vec::new(),
        teardown_enabled: true,
        data_sets: Vec::new(),
        variables: Vec::new(),
        id: Uuid::new_v4(),
        project_id: other.id,
        name: "别家的".into(),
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
    repo::save_scenario(&db, &foreign).await.unwrap();

    // 场景A 三条历史（新旧可辨），场景B 一条，场景C 无历史；foreign 一条。
    let run_of = |sid: Uuid, offset: i64, ok: i64| miyo_core::model::ScenarioRun {
        id: Uuid::new_v4(),
        scenario_id: sid,
        environment_id: None,
        started_at: None,
        finished_at: chrono::Utc::now() + chrono::Duration::minutes(offset),
        duration_ms: Some(10.0),
        total_steps: 1,
        ok_count: ok,
        fail_count: 0,
        skipped_count: 0,
        cancelled: false,
        stopped_on_failure: false,
        results_json: "[]".into(),
        variables_json: "{}".into(),
        scenario_name: String::new(),
        folder_id: None,
        trigger: "manual".into(),
        batch_id: None,
        failure_kind: None,
        failed_step_index: None,
        failed_step_name: None,
        meta_json: None,
    };
    let a = scenarios[0].id;
    let b = scenarios[1].id;
    repo::save_scenario_run(&db, &run_of(a, 1, 1))
        .await
        .unwrap();
    repo::save_scenario_run(&db, &run_of(a, 2, 2))
        .await
        .unwrap();
    let a_latest = run_of(a, 3, 3);
    repo::save_scenario_run(&db, &a_latest).await.unwrap();
    let b_latest = run_of(b, 1, 9);
    repo::save_scenario_run(&db, &b_latest).await.unwrap();
    let foreign_run = run_of(foreign.id, 1, 7);
    repo::save_scenario_run(&db, &foreign_run).await.unwrap();

    let rows = repo::latest_run_summaries_for_project(&db, project.id)
        .await
        .unwrap();
    assert_eq!(
        rows.len(),
        2,
        "只有有历史的场景返回行（场景C 无历史不出现）"
    );
    let by_scenario: std::collections::HashMap<Uuid, &repo::ScenarioRunSummaryRow> = rows
        .iter()
        .map(|r| (Uuid::parse_str(&r.scenario_id).unwrap(), r))
        .collect();
    let a_row = by_scenario.get(&a).unwrap();
    assert_eq!(a_row.id, a_latest.id.to_string(), "取的是最新一条");
    assert_eq!(a_row.ok_count, 3);
    let b_row = by_scenario.get(&b).unwrap();
    assert_eq!(b_row.ok_count, 9);
    assert!(
        !rows.iter().any(|r| r.scenario_id == foreign.id.to_string()),
        "其他项目的运行不得混入"
    );

    // 明细（get_scenario_run）与摘要行一致（同一来源同一列）。
    let detail = repo::get_scenario_run(&db, Uuid::parse_str(&a_row.id).unwrap())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(detail.finished_at, a_row.finished_at);
}

/// 项目级最近运行流 + 聚合统计（执行历史面板的数据源）：
/// - list_recent_run_summaries_for_project：跨场景新→旧全量流、limit 生效、
///   环境列透传（列表环境徽章）、跨项目隔离；
/// - project_run_stats：成功（无失败且未取消）/ 失败 / 取消 / 总数口径正确。
#[tokio::test]
async fn project_recent_runs_and_stats() {
    let db = pool().await;

    let project = repo::create_project(&db, "项目级历史", "").await.unwrap();
    let other = repo::create_project(&db, "别的项目", "").await.unwrap();
    let mk_scenario = |pid: Uuid, name: &str| miyo_core::model::Scenario {
        setup: Vec::new(),
        teardown: Vec::new(),
        teardown_enabled: true,
        data_sets: Vec::new(),
        variables: Vec::new(),
        id: Uuid::new_v4(),
        project_id: pid,
        name: name.into(),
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
    let s1 = mk_scenario(project.id, "场景一");
    let s2 = mk_scenario(project.id, "场景二");
    let foreign = mk_scenario(other.id, "别家的");
    for s in [&s1, &s2, &foreign] {
        repo::save_scenario(&db, s).await.unwrap();
    }

    let env_id = Uuid::new_v4();
    let run_of = |sid: Uuid, offset: i64, ok: i64, fail: i64, cancelled: bool| {
        miyo_core::model::ScenarioRun {
            id: Uuid::new_v4(),
            scenario_id: sid,
            environment_id: Some(env_id),
            started_at: None,
            finished_at: chrono::Utc::now() + chrono::Duration::minutes(offset),
            duration_ms: Some(10.0),
            total_steps: 2,
            ok_count: ok,
            fail_count: fail,
            skipped_count: 0,
            cancelled,
            stopped_on_failure: false,
            results_json: "[]".into(),
            variables_json: "{}".into(),
            scenario_name: String::new(),
            folder_id: None,
            trigger: "manual".into(),
            batch_id: None,
            failure_kind: None,
            failed_step_index: None,
            failed_step_name: None,
            meta_json: None,
        }
    };

    // s1：一条成功（ok，最新）、一条取消（旧）；s2：一条失败；foreign 一条成功。
    let s1_ok = run_of(s1.id, 5, 2, 0, false);
    repo::save_scenario_run(&db, &s1_ok).await.unwrap();
    repo::save_scenario_run(&db, &run_of(s1.id, 1, 0, 0, true))
        .await
        .unwrap();
    repo::save_scenario_run(&db, &run_of(s2.id, 2, 1, 1, false))
        .await
        .unwrap();
    repo::save_scenario_run(&db, &run_of(foreign.id, 1, 2, 0, false))
        .await
        .unwrap();

    // 项目级流：3 条（foreign 隔离）、新→旧、环境列透传。
    let recent = repo::list_recent_run_summaries_for_project(&db, project.id, 50)
        .await
        .unwrap();
    assert_eq!(recent.len(), 3);
    assert!(recent[0].finished_at >= recent[1].finished_at);
    assert_eq!(recent[0].id, s1_ok.id.to_string());
    assert_eq!(
        recent[0].environment_id.as_deref(),
        Some(env_id.to_string().as_str())
    );

    // limit 生效。
    let limited = repo::list_recent_run_summaries_for_project(&db, project.id, 1)
        .await
        .unwrap();
    assert_eq!(limited.len(), 1);

    // 聚合统计：成功=1（仅 s1_ok：无失败且未取消）、失败=1、取消=1、总数=3。
    let stats = repo::project_run_stats(&db, project.id).await.unwrap();
    assert_eq!(stats.total_runs, 3);
    assert_eq!(stats.ok_runs, 1);
    assert_eq!(stats.fail_runs, 1);
    assert_eq!(stats.cancelled_runs, 1);

    // 空项目统计：全 0（COUNT 行仍在，COALESCE 兜底）。
    let empty = repo::create_project(&db, "空项目", "").await.unwrap();
    let zero = repo::project_run_stats(&db, empty.id).await.unwrap();
    assert_eq!(zero.total_runs, 0);
    assert_eq!(zero.ok_runs, 0);
}

/// 用例执行历史：save → list（新→旧）→ get → 摘要回写 → prune 保留上限 → 级联删除。
#[tokio::test]
async fn test_case_run_history_roundtrip() {
    let db = pool().await;
    let project = repo::create_project(&db, "历史", "").await.unwrap();
    let endpoint = repo::create_endpoint(&db, project.id, None, "下单")
        .await
        .unwrap();
    let case = TestCase {
        id: Uuid::new_v4(),
        request_id: endpoint.id,
        name: "正向-下单".into(),
        category: "正向".into(),
        folder: String::new(),
        method: HttpMethod::POST,
        url_path: "/orders".into(),
        path_variables: Vec::new(),
        params: Vec::new(),
        headers: Vec::new(),
        body_type: "json".into(),
        body_content: String::new(),
        assertions: serde_json::Value::Array(Vec::new()),
        extractors: serde_json::Value::Array(Vec::new()),
        auth: None,
        timeout_ms: None,
        disable_cookies: false,
        sort_order: 0,
        last_run_status: TestCaseStatus::Untested,
        last_run_at: None,
        last_run_ok: None,
        last_run_fail: None,
        created_at: chrono::Utc::now(),
    };
    repo::create_test_case(&db, &case).await.unwrap();

    let mk_run = |i: u32, ok: bool| TestCaseRun {
        id: Uuid::new_v4(),
        case_id: case.id,
        endpoint_id: Some(endpoint.id),
        environment_id: None,
        started_at: chrono::Utc::now() - chrono::Duration::seconds(i as i64),
        finished_at: chrono::Utc::now(),
        duration_ms: Some(100.0 + f64::from(i)),
        status: if ok {
            TestCaseStatus::Success
        } else {
            TestCaseStatus::Failed
        },
        status_code: Some(200),
        ok_count: if ok { 3 } else { 2 },
        fail_count: if ok { 0 } else { 1 },
        error: (!ok).then(|| "断言失败：code 不等于 0".to_string()),
        results_json: "{}".into(),
    };
    // 25 条（> KEEP=20）：i 越小越新（started_at = now - i 秒），最新一条成功。
    for i in 0..25 {
        let run = mk_run(i, i == 0);
        repo::save_test_case_run(&db, &run).await.unwrap();
        repo::prune_test_case_runs(&db, case.id, repo::TEST_CASE_RUN_KEEP)
            .await
            .unwrap();
    }
    let runs = repo::list_test_case_runs(&db, case.id, 50).await.unwrap();
    assert_eq!(runs.len(), 20, "应只保留最近 20 条");
    // 新→旧：最新一条（i=0，成功）排最前。
    assert_eq!(runs[0].status, TestCaseStatus::Success);
    assert_eq!(runs[0].ok_count, 3);
    assert_eq!(runs[1].status, TestCaseStatus::Failed);

    let got = repo::get_test_case_run(&db, runs[0].id).await.unwrap();
    assert_eq!(got.map(|r| r.case_id), Some(case.id));

    // 摘要回写：last_run_status/at/ok/fail。
    repo::update_test_case_run_summary(
        &db,
        case.id,
        TestCaseStatus::Success,
        chrono::Utc::now(),
        Some(3),
        Some(0),
    )
    .await
    .unwrap();
    let cases = repo::list_test_cases(&db, endpoint.id).await.unwrap();
    assert_eq!(cases[0].last_run_status, TestCaseStatus::Success);
    assert!(cases[0].last_run_at.is_some());
    assert_eq!(cases[0].last_run_ok, Some(3));
    assert_eq!(cases[0].last_run_fail, Some(0));

    // 删除单条。
    assert!(repo::delete_test_case_run(&db, runs[0].id).await.unwrap());
    assert_eq!(
        repo::list_test_case_runs(&db, case.id, 50)
            .await
            .unwrap()
            .len(),
        19
    );

    // 用例删除 → 历史级联删除。
    repo::delete_test_case(&db, case.id).await.unwrap();
    assert!(repo::list_test_case_runs(&db, case.id, 50)
        .await
        .unwrap()
        .is_empty());
}

async fn make_endpoint(
    db: &SqlitePool,
    project_id: Uuid,
    folder_id: Option<Uuid>,
    name: &str,
    method: HttpMethod,
    path: &str,
    sort_order: i64,
) -> miyo_core::model::Endpoint {
    let created = repo::create_endpoint(db, project_id, folder_id, name)
        .await
        .unwrap();
    let mut ep = created.clone();
    ep.method = method;
    ep.path = path.to_string();
    ep.sort_order = sort_order;
    repo::update_endpoint(db, &ep).await.unwrap()
}

#[tokio::test]
async fn list_endpoints_paged_filters_and_sorts_in_sql() {
    let db = pool().await;
    let project = repo::create_project(&db, "P1", "").await.unwrap();
    let other = repo::create_project(&db, "P2", "").await.unwrap();
    let folder = repo::create_folder(&db, project.id, None, "F")
        .await
        .unwrap();

    let alpha = make_endpoint(
        &db,
        project.id,
        Some(folder.id),
        "Order Alpha",
        HttpMethod::GET,
        "/orders",
        2,
    )
    .await;
    let beta = make_endpoint(
        &db,
        project.id,
        None,
        "Beta",
        HttpMethod::POST,
        "/beta/items",
        1,
    )
    .await;
    let chinese = make_endpoint(
        &db,
        project.id,
        Some(folder.id),
        "订单查询",
        HttpMethod::GET,
        "/orders/{id}",
        1,
    )
    .await;
    let literal = make_endpoint(
        &db,
        project.id,
        None,
        "100% done",
        HttpMethod::DELETE,
        "/x_y",
        1,
    )
    .await;
    make_endpoint(
        &db,
        other.id,
        None,
        "Other project",
        HttpMethod::GET,
        "/orders",
        0,
    )
    .await;

    // 固定同 sort_order 的 created_at，验证 id 作为最终稳定排序键。
    let fixed = "2026-01-01T00:00:00+00:00";
    for id in [beta.id, chinese.id, literal.id] {
        sqlx::query("UPDATE endpoints SET created_at = ? WHERE id = ?")
            .bind(fixed)
            .bind(id.to_string())
            .execute(&db)
            .await
            .unwrap();
    }
    let mut tied = [beta.id, chinese.id, literal.id];
    tied.sort();
    let expected_tied: Vec<Uuid> = tied.to_vec();

    let all = repo::list_endpoints_paged(&db, project.id, &repo::EndpointPageQuery::default())
        .await
        .unwrap();
    assert_eq!(all.len(), 4, "项目隔离：其他项目接口不可见");
    assert_eq!(
        all.iter().map(|e| e.id).collect::<Vec<_>>(),
        vec![
            expected_tied[0],
            expected_tied[1],
            expected_tied[2],
            alpha.id
        ],
        "sort_order → created_at → id 稳定排序"
    );
    assert!(all.iter().all(|e| e.project_id == project.id));

    let by_method = repo::list_endpoints_paged(
        &db,
        project.id,
        &repo::EndpointPageQuery {
            method: Some("post".into()),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    assert_eq!(
        by_method.iter().map(|e| e.id).collect::<Vec<_>>(),
        vec![beta.id]
    );

    let by_folder = repo::list_endpoints_paged(
        &db,
        project.id,
        &repo::EndpointPageQuery {
            folder_id: Some(folder.id),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    assert_eq!(by_folder.len(), 2);
    assert!(by_folder.iter().all(|e| e.folder_id == Some(folder.id)));

    let by_name = repo::list_endpoints_paged(
        &db,
        project.id,
        &repo::EndpointPageQuery {
            name: Some("ORDER".into()),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    assert_eq!(
        by_name.iter().map(|e| e.id).collect::<Vec<_>>(),
        vec![chinese.id, alpha.id],
        "name 同时匹配名称或路径，大小写不敏感"
    );

    let by_path = repo::list_endpoints_paged(
        &db,
        project.id,
        &repo::EndpointPageQuery {
            path: Some("/orders".into()),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    assert_eq!(by_path.len(), 2);

    let literal_percent = repo::list_endpoints_paged(
        &db,
        project.id,
        &repo::EndpointPageQuery {
            name: Some("%".into()),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    assert_eq!(
        literal_percent.iter().map(|e| e.id).collect::<Vec<_>>(),
        vec![literal.id],
        "% 按字面量匹配，不作通配符"
    );

    let page = repo::list_endpoints_paged(
        &db,
        project.id,
        &repo::EndpointPageQuery {
            limit: Some(2),
            offset: 1,
            ..Default::default()
        },
    )
    .await
    .unwrap();
    assert_eq!(page.len(), 2);
    assert_eq!(page[0].id, expected_tied[1]);
    assert_eq!(page[1].id, expected_tied[2]);

    let beyond = repo::list_endpoints_paged(
        &db,
        project.id,
        &repo::EndpointPageQuery {
            offset: 99,
            ..Default::default()
        },
    )
    .await
    .unwrap();
    assert!(beyond.is_empty(), "offset 越界返回空结果");

    let none = repo::list_endpoints_paged(
        &db,
        project.id,
        &repo::EndpointPageQuery {
            name: Some("no-such-endpoint".into()),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    assert!(none.is_empty(), "无匹配筛选返回空结果");

    let empty_project = repo::create_project(&db, "Empty", "").await.unwrap();
    let empty =
        repo::list_endpoints_paged(&db, empty_project.id, &repo::EndpointPageQuery::default())
            .await
            .unwrap();
    assert!(empty.is_empty());
}

#[tokio::test]
async fn list_endpoints_paged_clamps_limit_and_keeps_pages_stable() {
    let db = pool().await;
    let project = repo::create_project(&db, "Large", "").await.unwrap();
    for i in 0..105 {
        make_endpoint(
            &db,
            project.id,
            None,
            &format!("E{i:03}"),
            HttpMethod::GET,
            &format!("/e/{i}"),
            i,
        )
        .await;
    }

    let default_page =
        repo::list_endpoints_paged(&db, project.id, &repo::EndpointPageQuery::default())
            .await
            .unwrap();
    assert_eq!(
        default_page.len(),
        repo::ENDPOINT_LIST_DEFAULT_LIMIT,
        "缺省 limit 为 100"
    );

    let huge = repo::list_endpoints_paged(
        &db,
        project.id,
        &repo::EndpointPageQuery {
            limit: Some(usize::MAX),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    assert_eq!(
        huge.len(),
        repo::ENDPOINT_LIST_MAX_LIMIT,
        "超大 limit 钳制到上限"
    );

    let zero = repo::list_endpoints_paged(
        &db,
        project.id,
        &repo::EndpointPageQuery {
            limit: Some(0),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    assert_eq!(zero.len(), 1, "limit=0 按 1 处理");

    let mut paged = Vec::new();
    let mut offset = 0usize;
    loop {
        let page = repo::list_endpoints_paged(
            &db,
            project.id,
            &repo::EndpointPageQuery {
                limit: Some(30),
                offset,
                ..Default::default()
            },
        )
        .await
        .unwrap();
        let count = page.len();
        paged.extend(page.into_iter().map(|e| e.id));
        if count < 30 {
            break;
        }
        offset += count;
    }
    assert_eq!(paged.len(), 105);
    let unique: std::collections::HashSet<_> = paged.iter().copied().collect();
    assert_eq!(unique.len(), 105, "连续翻页无重复、无遗漏");
}

#[tokio::test]
async fn list_endpoint_summaries_returns_lightweight_fields_in_order() {
    let db = pool().await;
    let project = repo::create_project(&db, "Summary", "").await.unwrap();
    let other = repo::create_project(&db, "Other", "").await.unwrap();
    let folder = repo::create_folder(&db, project.id, None, "F")
        .await
        .unwrap();
    let second = make_endpoint(
        &db,
        project.id,
        Some(folder.id),
        "B",
        HttpMethod::POST,
        "/b",
        2,
    )
    .await;
    let first = make_endpoint(&db, project.id, None, "A", HttpMethod::GET, "/a", 1).await;
    make_endpoint(&db, other.id, None, "Other", HttpMethod::GET, "/o", 0).await;

    let summaries = repo::list_endpoint_summaries(&db, project.id)
        .await
        .unwrap();
    assert_eq!(summaries.len(), 2);
    assert_eq!(summaries[0].id, first.id);
    assert_eq!(summaries[1].id, second.id);
    assert_eq!(summaries[1].folder_id, Some(folder.id));
    assert_eq!(summaries[1].method, HttpMethod::POST);
    assert_eq!(summaries[1].path, "/b");
}
