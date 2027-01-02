//! 后端 SQLite 性能基线测试（数据独立落在临时目录，不触碰用户数据库）。
//!
//! 默认轻量规模（100 / 1000）；设置 `MIYO_PERF_STRESS=1` 扩展到 5000 / 10000。
//! 输出通过 `MIYO_PERF_OUT` 指定（由 perf 脚本注入），不记录任何业务内容。

use std::path::PathBuf;
use std::time::Instant;

use miyo_core::model::RequestSpec;
use miyo_core::perf;
use miyo_storage::db::init_db;
use miyo_storage::repository as repo;
use sqlx::SqlitePool;
use uuid::Uuid;

async fn setup_db() -> SqlitePool {
    let dir = std::env::temp_dir().join("miyo-perf-tests");
    let _ = std::fs::create_dir_all(&dir);
    let path = dir.join(format!(
        "sqlite-{}-{}.db",
        std::process::id(),
        Uuid::new_v4()
    ));
    let _ = std::fs::remove_file(&path);
    init_db(&path).await.expect("init perf db")
}

async fn seed_endpoints(db: &SqlitePool, project_id: Uuid, count: usize) {
    let request_json = serde_json::to_string(&RequestSpec::default()).unwrap_or_default();
    let mut tx = db.begin().await.expect("begin seed");
    for i in 0..count {
        sqlx::query(
            "INSERT INTO endpoints
             (id, project_id, folder_id, name, method, path, description, status, sort_order, request_json, created_at, updated_at)
             VALUES (?, ?, NULL, ?, ?, ?, '', 'developing', ?, ?, ?, ?)",
        )
        .bind(Uuid::new_v4().to_string())
        .bind(project_id.to_string())
        .bind(format!("Perf Endpoint {i}"))
        .bind(["GET", "POST", "PUT", "DELETE"][i % 4])
        .bind(format!("/perf/{}/item/{i}", i / 100))
        .bind(i as i64)
        .bind(&request_json)
        .bind("2026-01-01T00:00:00Z")
        .bind("2026-01-01T00:00:00Z")
        .execute(&mut *tx)
        .await
        .expect("insert endpoint");
    }
    tx.commit().await.expect("commit endpoints");
}

async fn seed_histories(db: &SqlitePool, project_id: Uuid, count: usize) {
    let mut tx = db.begin().await.expect("begin histories");
    for i in 0..count {
        sqlx::query(
            "INSERT INTO request_histories
             (id, project_id, endpoint_id, method, url, status, duration_ms, request_summary_json, response_summary_json, created_at)
             VALUES (?, ?, NULL, 'GET', ?, 200, 12, '{}', '{}', ?)",
        )
        .bind(Uuid::new_v4().to_string())
        .bind(project_id.to_string())
        .bind(format!("/history/{i}"))
        .bind(format!("2026-01-01T00:{:02}:{:02}Z", (i / 60) % 60, i % 60))
        .execute(&mut *tx)
        .await
        .expect("insert history");
    }
    tx.commit().await.expect("commit histories");
}

async fn seed_ai_messages(db: &SqlitePool, project_id: Uuid, count: usize) -> Uuid {
    let session_id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ai_sessions (id, project_id, title, created_at, updated_at) VALUES (?, ?, ?, ?, ?)",
    )
    .bind(session_id.to_string())
    .bind(project_id.to_string())
    .bind("Perf Session")
    .bind("2026-01-01T00:00:00Z")
    .bind("2026-01-01T00:00:00Z")
    .execute(db)
    .await
    .expect("insert ai session");
    let mut tx = db.begin().await.expect("begin ai messages");
    for i in 0..count {
        sqlx::query(
            "INSERT INTO ai_messages (id, session_id, seq, role, content, created_at)
             VALUES (?, ?, ?, ?, ?, ?)",
        )
        .bind(Uuid::new_v4().to_string())
        .bind(session_id.to_string())
        .bind((i + 1) as i64)
        .bind(if i % 2 == 0 { "user" } else { "assistant" })
        .bind(format!("Synthetic performance message {i}"))
        .bind("2026-01-01T00:00:00Z")
        .execute(&mut *tx)
        .await
        .expect("insert ai message");
    }
    tx.commit().await.expect("commit ai messages");
    session_id
}

fn scales(default: &[usize], stress: &[usize]) -> Vec<usize> {
    let stress_on = std::env::var("MIYO_PERF_STRESS")
        .map(|v| matches!(v.as_str(), "1" | "true" | "TRUE"))
        .unwrap_or(false);
    if stress_on {
        stress.to_vec()
    } else {
        default.to_vec()
    }
}

#[tokio::test]
async fn perf_sqlite_queries() {
    let db = setup_db().await;
    let project = repo::create_project(&db, "Perf Project", "")
        .await
        .expect("create project");

    for size in scales(&[100, 1000], &[100, 1000, 5000, 10000]) {
        seed_endpoints(&db, project.id, size).await;
        for _ in 0..5 {
            let started = Instant::now();
            let summaries = repo::list_endpoint_summaries(&db, project.id)
                .await
                .expect("list summaries");
            perf::record(
                "sqlite.endpoints.list_summaries",
                started.elapsed().as_secs_f64() * 1000.0,
                Some(summaries.len()),
                None,
            );

            let started = Instant::now();
            let paged = repo::list_endpoints_paged(
                &db,
                project.id,
                &repo::EndpointPageQuery {
                    limit: Some(100),
                    ..Default::default()
                },
            )
            .await
            .expect("list paged");
            perf::record(
                "sqlite.endpoints.list_paged",
                started.elapsed().as_secs_f64() * 1000.0,
                Some(paged.len()),
                None,
            );

            let started = Instant::now();
            let full = repo::list_endpoints(&db, project.id)
                .await
                .expect("list full");
            perf::record(
                "sqlite.endpoints.list_full",
                started.elapsed().as_secs_f64() * 1000.0,
                Some(full.len()),
                None,
            );
        }
        // 清理本次规模，避免下一轮累计影响查询口径。
        sqlx::query("DELETE FROM endpoints WHERE project_id = ?")
            .bind(project.id.to_string())
            .execute(&db)
            .await
            .expect("cleanup endpoints");
    }

    for size in scales(&[1000], &[1000, 10000]) {
        seed_histories(&db, project.id, size).await;
        for _ in 0..5 {
            let started = Instant::now();
            let rows = repo::list_request_histories(&db, project.id, None, 200)
                .await
                .expect("list histories");
            perf::record(
                "sqlite.history.list",
                started.elapsed().as_secs_f64() * 1000.0,
                Some(rows.len()),
                None,
            );
        }
        sqlx::query("DELETE FROM request_histories WHERE project_id = ?")
            .bind(project.id.to_string())
            .execute(&db)
            .await
            .expect("cleanup histories");
    }

    for size in scales(&[100, 1000], &[100, 1000, 5000]) {
        let session_id = seed_ai_messages(&db, project.id, size).await;
        for _ in 0..5 {
            let started = Instant::now();
            let rows = repo::list_ai_messages_before(&db, session_id, i64::MAX, 50)
                .await
                .expect("list ai page");
            perf::record(
                "sqlite.ai_messages.page_before",
                started.elapsed().as_secs_f64() * 1000.0,
                Some(rows.len()),
                None,
            );
        }
        sqlx::query("DELETE FROM ai_sessions WHERE id = ?")
            .bind(session_id.to_string())
            .execute(&db)
            .await
            .expect("cleanup ai session");
    }

    if let Ok(out) = std::env::var("MIYO_PERF_OUT") {
        perf::write_snapshot(PathBuf::from(out).as_path());
    }
}
