//! 统一执行历史：筛选 / 分页 / 聚合 / 失败修复状态。

use chrono::{Duration, Utc};
use miyo_core::model::{Scenario, ScenarioFolder, ScenarioRun, TestSuite, TestSuiteItem};
use miyo_storage::db::memory_pool;
use miyo_storage::repository as repo;
use sqlx::SqlitePool;
use uuid::Uuid;

async fn pool() -> SqlitePool {
    memory_pool().await.unwrap()
}

fn scenario(project_id: Uuid, folder_id: Option<Uuid>, name: &str) -> Scenario {
    Scenario {
        setup: Vec::new(),
        teardown: Vec::new(),
        teardown_enabled: true,
        data_sets: Vec::new(),
        variables: Vec::new(),
        id: Uuid::new_v4(),
        project_id,
        name: name.into(),
        description: String::new(),
        category: String::new(),
        sort_order: 0,
        steps: vec![],
        script: None,
        folder_id,
        tags: Vec::new(),
        favorite: false,
        created_at: Utc::now(),
        updated_at: Utc::now(),
    }
}

fn folder(project_id: Uuid, parent_id: Option<Uuid>, name: &str) -> ScenarioFolder {
    ScenarioFolder {
        id: Uuid::new_v4(),
        project_id,
        parent_id,
        name: name.into(),
        sort_order: 0,
        created_at: Utc::now(),
        updated_at: Utc::now(),
    }
}

#[allow(clippy::too_many_arguments)]
fn run(
    scenario: &Scenario,
    offset_min: i64,
    environment_id: Option<Uuid>,
    ok: i64,
    fail: i64,
    cancelled: bool,
    trigger: &str,
    batch_id: Option<Uuid>,
) -> ScenarioRun {
    ScenarioRun {
        id: Uuid::new_v4(),
        scenario_id: scenario.id,
        environment_id,
        started_at: Some(Utc::now() + Duration::minutes(offset_min)),
        finished_at: Utc::now() + Duration::minutes(offset_min) + Duration::minutes(offset_min),
        duration_ms: Some(10.0 + offset_min as f64),
        total_steps: 3,
        ok_count: ok,
        fail_count: fail,
        skipped_count: 0,
        cancelled,
        stopped_on_failure: false,
        results_json: "[]".into(),
        variables_json: "{}".into(),
        scenario_name: scenario.name.clone(),
        folder_id: scenario.folder_id,
        trigger: trigger.into(),
        batch_id,
        // 取消行不算失败分类（与批次明细口径一致）。
        failure_kind: (fail > 0 && !cancelled).then(|| "assertion".to_string()),
        failed_step_index: (fail > 0 && !cancelled).then_some(0),
        failed_step_name: (fail > 0 && !cancelled).then(|| "失败步骤".to_string()),
        meta_json: None,
    }
}

#[tokio::test]
async fn run_history_filters_paginates_and_tracks_recovery() {
    let db = pool().await;
    let project = repo::create_project(&db, "历史", "").await.unwrap();
    let root = folder(project.id, None, "电商");
    let child = folder(project.id, Some(root.id), "订单");
    repo::save_scenario_folder(&db, &root).await.unwrap();
    repo::save_scenario_folder(&db, &child).await.unwrap();

    let s_root = scenario(project.id, Some(root.id), "根目录场景");
    let s_child = scenario(project.id, Some(child.id), "订单场景");
    let s_plain = scenario(project.id, None, "未分类场景");
    for s in [&s_root, &s_child, &s_plain] {
        repo::save_scenario(&db, s).await.unwrap();
    }

    let env = Uuid::new_v4();
    let batch = Uuid::new_v4();
    // 订单场景：先失败后成功（已修复）；再一条取消。
    repo::save_scenario_run(
        &db,
        &run(&s_child, 0, Some(env), 1, 2, false, "batch", Some(batch)),
    )
    .await
    .unwrap();
    repo::save_scenario_run(
        &db,
        &run(&s_child, 10, Some(env), 3, 0, false, "batch", Some(batch)),
    )
    .await
    .unwrap();
    // 取消行即使有失败步骤也归入 cancelled（聚合三类互斥）。
    repo::save_scenario_run(&db, &run(&s_child, 20, None, 0, 1, true, "manual", None))
        .await
        .unwrap();
    // 其他场景。
    repo::save_scenario_run(
        &db,
        &run(&s_root, 30, Some(env), 0, 1, false, "manual", None),
    )
    .await
    .unwrap();
    repo::save_scenario_run(&db, &run(&s_plain, 40, None, 3, 0, false, "manual", None))
        .await
        .unwrap();

    // 全量分页：page_size=2 两页，total=5。
    let page1 = repo::list_run_history(
        &db,
        &repo::RunHistoryFilter {
            project_id: project.id,
            scenario_id: None,
            folder_ids: None,
            uncategorized: false,
            suite_id: None,
            batch_id: None,
            environment_id: None,
            status: None,
            failure_kind: None,
            recovery: None,
            from: None,
            to: None,
            page: 1,
            page_size: 2,
        },
    )
    .await
    .unwrap();
    assert_eq!(page1.total, 5);
    assert_eq!(page1.rows.len(), 2);
    // 聚合统计与筛选无关（全量）：ok=2 fail=2 cancelled=1。
    assert_eq!(page1.ok_count, 2);
    assert_eq!(page1.fail_count, 2);
    assert_eq!(page1.cancelled_count, 1);

    let page3 = repo::list_run_history(
        &db,
        &repo::RunHistoryFilter {
            project_id: project.id,
            scenario_id: None,
            folder_ids: None,
            uncategorized: false,
            suite_id: None,
            batch_id: None,
            environment_id: None,
            status: None,
            failure_kind: None,
            recovery: None,
            from: None,
            to: None,
            page: 3,
            page_size: 2,
        },
    )
    .await
    .unwrap();
    assert_eq!(page3.rows.len(), 1);

    // 目录子树：根目录包含「订单」子目录 → 4 条（3 + 1）。
    let subtree = repo::list_run_history(
        &db,
        &repo::RunHistoryFilter {
            project_id: project.id,
            scenario_id: None,
            folder_ids: Some(vec![root.id, child.id]),
            uncategorized: false,
            suite_id: None,
            batch_id: None,
            environment_id: None,
            status: None,
            failure_kind: None,
            recovery: None,
            from: None,
            to: None,
            page: 1,
            page_size: 20,
        },
    )
    .await
    .unwrap();
    assert_eq!(subtree.total, 4);

    // 场景 + 状态 + 环境：订单场景成功 1 条。
    let filtered = repo::list_run_history(
        &db,
        &repo::RunHistoryFilter {
            project_id: project.id,
            scenario_id: Some(s_child.id),
            folder_ids: None,
            uncategorized: false,
            suite_id: None,
            batch_id: None,
            environment_id: Some(env),
            status: Some("ok".into()),
            failure_kind: None,
            recovery: None,
            from: None,
            to: None,
            page: 1,
            page_size: 20,
        },
    )
    .await
    .unwrap();
    assert_eq!(filtered.total, 1);
    assert_eq!(filtered.rows[0].status, "ok");

    // 批次筛选：订单批次 2 条。
    let by_batch = repo::list_run_history(
        &db,
        &repo::RunHistoryFilter {
            project_id: project.id,
            scenario_id: None,
            folder_ids: None,
            uncategorized: false,
            suite_id: None,
            batch_id: Some(batch),
            environment_id: None,
            status: None,
            failure_kind: None,
            recovery: None,
            from: None,
            to: None,
            page: 1,
            page_size: 20,
        },
    )
    .await
    .unwrap();
    assert_eq!(by_batch.total, 2);
    assert!(by_batch.rows.iter().all(|r| r.batch_id == Some(batch)));
    assert!(by_batch.rows.iter().all(|r| r.trigger == "batch"));

    // 失败行「已修复」：订单场景的失败早于成功运行。
    let fails = repo::list_run_history(
        &db,
        &repo::RunHistoryFilter {
            project_id: project.id,
            scenario_id: Some(s_child.id),
            folder_ids: None,
            uncategorized: false,
            suite_id: None,
            batch_id: None,
            environment_id: None,
            status: Some("fail".into()),
            failure_kind: None,
            recovery: None,
            from: None,
            to: None,
            page: 1,
            page_size: 20,
        },
    )
    .await
    .unwrap();
    assert_eq!(fails.rows.len(), 1);
    assert!(fails.rows[0].recovered, "失败后已有成功运行应标记已修复");
    assert_eq!(fails.rows[0].failure_kind.as_deref(), Some("assertion"));
    assert_eq!(fails.rows[0].failed_step_index, Some(0));
    assert_eq!(fails.rows[0].failed_step_name.as_deref(), Some("失败步骤"));

    // 失败分类筛选：非取消的失败行 2 条（订单 + 根目录场景），含失败步骤定位。
    let by_kind = repo::list_run_history(
        &db,
        &repo::RunHistoryFilter {
            project_id: project.id,
            scenario_id: None,
            folder_ids: None,
            uncategorized: false,
            suite_id: None,
            batch_id: None,
            environment_id: None,
            status: None,
            failure_kind: Some("assertion".into()),
            recovery: None,
            from: None,
            to: None,
            page: 1,
            page_size: 20,
        },
    )
    .await
    .unwrap();
    assert_eq!(by_kind.total, 2);
    assert!(by_kind
        .rows
        .iter()
        .all(|r| r.failure_kind.as_deref() == Some("assertion")));
    // 未知分类：空页。
    let no_kind = repo::list_run_history(
        &db,
        &repo::RunHistoryFilter {
            project_id: project.id,
            scenario_id: None,
            folder_ids: None,
            uncategorized: false,
            suite_id: None,
            batch_id: None,
            environment_id: None,
            status: None,
            failure_kind: Some("script".into()),
            recovery: None,
            from: None,
            to: None,
            page: 1,
            page_size: 20,
        },
    )
    .await
    .unwrap();
    assert_eq!(no_kind.total, 0);

    // 修复状态筛选：已修复 = 订单场景失败行；仍失败 = 根目录场景失败行。
    let recovered = repo::list_run_history(
        &db,
        &repo::RunHistoryFilter {
            project_id: project.id,
            scenario_id: None,
            folder_ids: None,
            uncategorized: false,
            suite_id: None,
            batch_id: None,
            environment_id: None,
            status: None,
            failure_kind: None,
            recovery: Some("recovered".into()),
            from: None,
            to: None,
            page: 1,
            page_size: 20,
        },
    )
    .await
    .unwrap();
    assert_eq!(recovered.total, 1);
    assert!(recovered.rows[0].recovered);
    let unrecovered = repo::list_run_history(
        &db,
        &repo::RunHistoryFilter {
            project_id: project.id,
            scenario_id: None,
            folder_ids: None,
            uncategorized: false,
            suite_id: None,
            batch_id: None,
            environment_id: None,
            status: None,
            failure_kind: None,
            recovery: Some("unrecovered".into()),
            from: None,
            to: None,
            page: 1,
            page_size: 20,
        },
    )
    .await
    .unwrap();
    assert_eq!(unrecovered.total, 1);
    assert_eq!(unrecovered.rows[0].scenario_id, s_root.id);

    // 套件筛选：当前仍属于该套件的场景运行。
    let suite = TestSuite {
        id: Uuid::new_v4(),
        project_id: project.id,
        name: "冒烟".into(),
        description: String::new(),
        folder_id: None,
        created_at: Utc::now(),
        updated_at: Utc::now(),
    };
    repo::save_test_suite(
        &db,
        &suite,
        &[TestSuiteItem {
            id: Uuid::new_v4(),
            suite_id: suite.id,
            scenario_id: s_plain.id,
            sort_order: 0,
            enabled: true,
        }],
    )
    .await
    .unwrap();
    let by_suite = repo::list_run_history(
        &db,
        &repo::RunHistoryFilter {
            project_id: project.id,
            scenario_id: None,
            folder_ids: None,
            uncategorized: false,
            suite_id: Some(suite.id),
            batch_id: None,
            environment_id: None,
            status: None,
            failure_kind: None,
            recovery: None,
            from: None,
            to: None,
            page: 1,
            page_size: 20,
        },
    )
    .await
    .unwrap();
    assert_eq!(by_suite.total, 1);
    assert_eq!(by_suite.rows[0].scenario_id, s_plain.id);

    // 时间范围：只取 5 分钟之后的运行（offset 10/20/30/40）→ 4 条。
    let recent = repo::list_run_history(
        &db,
        &repo::RunHistoryFilter {
            project_id: project.id,
            scenario_id: None,
            folder_ids: None,
            uncategorized: false,
            suite_id: None,
            batch_id: None,
            environment_id: None,
            status: None,
            failure_kind: None,
            recovery: None,
            from: Some(Utc::now() + Duration::minutes(5)),
            to: None,
            page: 1,
            page_size: 20,
        },
    )
    .await
    .unwrap();
    assert_eq!(recent.total, 4);
}

#[tokio::test]
async fn run_history_is_immutable_across_reruns() {
    let db = pool().await;
    let project = repo::create_project(&db, "不可变", "").await.unwrap();
    let s = scenario(project.id, None, "场景");
    repo::save_scenario(&db, &s).await.unwrap();

    let first = run(&s, 0, None, 3, 0, false, "manual", None);
    repo::save_scenario_run(&db, &first).await.unwrap();
    // 重新执行 = 新 run_id（旧记录不被覆盖，历史可回看）。
    let second = run(&s, 1, None, 2, 1, false, "manual", None);
    repo::save_scenario_run(&db, &second).await.unwrap();

    let page = repo::list_run_history(
        &db,
        &repo::RunHistoryFilter {
            project_id: project.id,
            scenario_id: Some(s.id),
            folder_ids: None,
            uncategorized: false,
            suite_id: None,
            batch_id: None,
            environment_id: None,
            status: None,
            failure_kind: None,
            recovery: None,
            from: None,
            to: None,
            page: 1,
            page_size: 20,
        },
    )
    .await
    .unwrap();
    assert_eq!(page.total, 2);
    let old = repo::get_scenario_run(&db, first.id)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(old.fail_count, 0);
    assert_eq!(old.scenario_name, "场景");
    // 失败步骤定位随历史行落库并回读（新旧行互不覆盖）。
    let rerun = repo::get_scenario_run(&db, second.id)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(rerun.failed_step_name.as_deref(), Some("失败步骤"));
    assert_eq!(rerun.failed_step_index, Some(0));
}

#[tokio::test]
async fn run_history_trend_buckets_by_day_and_hour() {
    let db = pool().await;
    let project = repo::create_project(&db, "趋势", "").await.unwrap();
    let s = scenario(project.id, None, "趋势场景");
    repo::save_scenario(&db, &s).await.unwrap();

    // helper 的 finished_at = now + 2 * offset 分钟：两天前一条成功、当天一条失败。
    repo::save_scenario_run(&db, &run(&s, -1440, None, 3, 0, false, "manual", None))
        .await
        .unwrap();
    repo::save_scenario_run(&db, &run(&s, 0, None, 1, 1, false, "manual", None))
        .await
        .unwrap();

    let filter = repo::RunHistoryFilter {
        project_id: project.id,
        scenario_id: None,
        folder_ids: None,
        uncategorized: false,
        suite_id: None,
        batch_id: None,
        environment_id: None,
        status: None,
        failure_kind: None,
        recovery: None,
        from: None,
        to: None,
        page: 1,
        page_size: 20,
    };

    let day = repo::run_history_trend(&db, &filter, "day").await.unwrap();
    assert_eq!(day.len(), 2, "两个不同的 UTC 日桶");
    assert_eq!(day[0].bucket.len(), 10, "day 桶键 = YYYY-MM-DD");
    assert!(day[0].bucket < day[1].bucket, "桶键升序（旧→新）");
    assert_eq!(day[0].total, 1);
    assert_eq!(day[0].ok_count, 1);
    assert_eq!(day[1].total, 1);
    assert_eq!(day[1].fail_count, 1);

    let hour = repo::run_history_trend(&db, &filter, "hour").await.unwrap();
    let total: i64 = hour.iter().map(|b| b.total).sum();
    assert_eq!(total, 2, "hour 桶总数守恒");
    assert!(hour.iter().all(|b| b.bucket.contains(":00")));

    // 筛选透传：只看成功 → 失败桶消失。
    let mut ok_filter = filter.clone();
    ok_filter.status = Some("ok".into());
    let day_ok = repo::run_history_trend(&db, &ok_filter, "day")
        .await
        .unwrap();
    assert_eq!(day_ok.len(), 1);
    assert_eq!(day_ok[0].ok_count, 1);
}
