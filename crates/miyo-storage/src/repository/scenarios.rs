//! 集成测试场景 CRUD（项目级接口链路；步骤内嵌 steps_json）。

use crate::db::db_err;
use sqlx::SqlitePool;
use uuid::Uuid;

use miyo_core::model::{Scenario, ScenarioStep};
use miyo_core::{AppError, Result};

#[derive(sqlx::FromRow)]
struct ScenarioRow {
    id: String,
    project_id: String,
    name: String,
    description: String,
    category: String,
    folder_id: Option<String>,
    tags_json: String,
    favorite: bool,
    sort_order: i64,
    steps_json: String,
    script: Option<String>,
    setup_json: String,
    teardown_json: String,
    data_sets_json: String,
    variables_json: String,
    created_at: String,
    updated_at: String,
}

impl ScenarioRow {
    fn into_model(self) -> Result<Scenario> {
        let steps: Vec<ScenarioStep> = serde_json::from_str(&self.steps_json).unwrap_or_default();
        // 生命周期 / 数据驱动字段：解析失败回退默认（旧数据 / 手改库容错）。
        let parse_or_default = |raw: &str, _what: &str| -> serde_json::Value {
            serde_json::from_str(raw).unwrap_or(serde_json::Value::Null)
        };
        // teardown 列存包装对象 {"enabled": bool, "steps": [...]}（防重复
        // 清理 / 自动清理开关随步骤一并落库）；旧形状（裸数组）视为启用。
        let teardown_wrap: serde_json::Value = parse_or_default(&self.teardown_json, "teardown");
        let (teardown, teardown_enabled) = if teardown_wrap.is_array() {
            (
                serde_json::from_value::<Vec<ScenarioStep>>(teardown_wrap).unwrap_or_default(),
                true,
            )
        } else {
            (
                serde_json::from_value::<Vec<ScenarioStep>>(
                    teardown_wrap
                        .get("steps")
                        .cloned()
                        .unwrap_or(serde_json::Value::Null),
                )
                .unwrap_or_default(),
                teardown_wrap
                    .get("enabled")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(true),
            )
        };
        Ok(Scenario {
            id: super::rows::parse_uuid(&self.id)?,
            project_id: super::rows::parse_uuid(&self.project_id)?,
            name: self.name,
            description: self.description,
            category: self.category,
            folder_id: self
                .folder_id
                .as_deref()
                .map(super::rows::parse_uuid)
                .transpose()?,
            // 标签：旧数据 / 手改库容错（非法 JSON 视为空）。
            tags: serde_json::from_str(&self.tags_json).unwrap_or_default(),
            favorite: self.favorite,
            sort_order: self.sort_order,
            steps,
            // 空串归一为未自定义。
            script: self.script.filter(|s| !s.trim().is_empty()),
            setup: serde_json::from_value(parse_or_default(&self.setup_json, "setup"))
                .unwrap_or_default(),
            teardown,
            teardown_enabled,
            data_sets: serde_json::from_value(parse_or_default(&self.data_sets_json, "数据集"))
                .unwrap_or_default(),
            variables: serde_json::from_value(parse_or_default(&self.variables_json, "运行变量"))
                .unwrap_or_default(),
            created_at: super::rows::parse_time(&self.created_at)?,
            updated_at: super::rows::parse_time(&self.updated_at)?,
        })
    }
}

const SCENARIO_COLUMNS: &str =
    "id, project_id, name, description, category, folder_id, tags_json, favorite, sort_order, steps_json, script, setup_json, teardown_json, data_sets_json, variables_json, created_at, updated_at";

/// 列出项目的全部场景（收藏置顶 → 编排序 → 名称序）。
pub async fn list_scenarios(db: &SqlitePool, project_id: Uuid) -> Result<Vec<Scenario>> {
    let rows: Vec<ScenarioRow> = sqlx::query_as(&format!(
        "SELECT {SCENARIO_COLUMNS} FROM scenarios WHERE project_id = ? ORDER BY favorite DESC, sort_order ASC, name ASC"
    ))
    .bind(project_id.to_string())
    .fetch_all(db)
    .await.map_err(db_err)? ;
    rows.into_iter().map(ScenarioRow::into_model).collect()
}

pub async fn get_scenario(db: &SqlitePool, scenario_id: Uuid) -> Result<Scenario> {
    let row: Option<ScenarioRow> = sqlx::query_as(&format!(
        "SELECT {SCENARIO_COLUMNS} FROM scenarios WHERE id = ?"
    ))
    .bind(scenario_id.to_string())
    .fetch_optional(db)
    .await
    .map_err(db_err)?;
    row.map(ScenarioRow::into_model)
        .transpose()?
        .ok_or_else(|| AppError::NotFound(format!("场景（{scenario_id}）")))
}

/// 保存场景（整体覆盖写，upsert；步骤序列化进 steps_json）。
pub async fn save_scenario(db: &SqlitePool, scenario: &Scenario) -> Result<()> {
    let steps_json = serde_json::to_string(&scenario.steps)
        .map_err(|e| AppError::Validation(format!("场景步骤序列化失败：{e}")))?;
    let setup_json = serde_json::to_string(&scenario.setup)
        .map_err(|e| AppError::Validation(format!("setup 步骤序列化失败：{e}")))?;
    let teardown_json = serde_json::to_string(&serde_json::json!({
        "enabled": scenario.teardown_enabled,
        "steps": scenario.teardown,
    }))
    .map_err(|e| AppError::Validation(format!("teardown 步骤序列化失败：{e}")))?;
    let data_sets_json = serde_json::to_string(&scenario.data_sets)
        .map_err(|e| AppError::Validation(format!("数据集序列化失败：{e}")))?;
    let variables_json = serde_json::to_string(&scenario.variables)
        .map_err(|e| AppError::Validation(format!("运行变量序列化失败：{e}")))?;
    let tags_json = serde_json::to_string(&scenario.tags)
        .map_err(|e| AppError::Validation(format!("标签序列化失败：{e}")))?;
    sqlx::query(
        "INSERT INTO scenarios (id, project_id, name, description, category, folder_id, tags_json, favorite, sort_order, steps_json, script, setup_json, teardown_json, data_sets_json, variables_json, created_at, updated_at)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
         ON CONFLICT(id) DO UPDATE SET
           name = excluded.name,
           description = excluded.description,
           category = excluded.category,
           folder_id = excluded.folder_id,
           tags_json = excluded.tags_json,
           favorite = excluded.favorite,
           sort_order = excluded.sort_order,
           steps_json = excluded.steps_json,
           script = excluded.script,
           setup_json = excluded.setup_json,
           teardown_json = excluded.teardown_json,
           data_sets_json = excluded.data_sets_json,
           variables_json = excluded.variables_json,
           updated_at = excluded.updated_at",
    )
    .bind(scenario.id.to_string())
    .bind(scenario.project_id.to_string())
    .bind(&scenario.name)
    .bind(&scenario.description)
    .bind(&scenario.category)
    .bind(scenario.folder_id.map(|f| f.to_string()))
    .bind(&tags_json)
    .bind(scenario.favorite)
    .bind(scenario.sort_order)
    .bind(&steps_json)
    .bind(scenario.script.as_deref().filter(|s| !s.trim().is_empty()))
    .bind(&setup_json)
    .bind(&teardown_json)
    .bind(&data_sets_json)
    .bind(&variables_json)
    .bind(scenario.created_at.to_rfc3339())
    .bind(scenario.updated_at.to_rfc3339())
    .execute(db)
    .await.map_err(db_err)? ;
    Ok(())
}

pub async fn delete_scenario(db: &SqlitePool, scenario_id: Uuid) -> Result<()> {
    // 运行历史一并清理（scenario_runs 有 FK ON DELETE CASCADE，但 sqlite
    // 需 PRAGMA foreign_keys 才生效，显式删除不依赖连接参数）。
    // 两步 DELETE 包进事务：第二步失败不再留下孤儿 runs。
    let mut tx = db.begin().await.map_err(db_err)?;
    sqlx::query("DELETE FROM scenario_runs WHERE scenario_id = ?")
        .bind(scenario_id.to_string())
        .execute(&mut *tx)
        .await
        .map_err(db_err)?;
    let result = sqlx::query("DELETE FROM scenarios WHERE id = ?")
        .bind(scenario_id.to_string())
        .execute(&mut *tx)
        .await
        .map_err(db_err)?;
    tx.commit().await.map_err(db_err)?;
    if result.rows_affected() == 0 {
        return Err(AppError::NotFound(format!("场景（{scenario_id}）")));
    }
    Ok(())
}

/// 批量写入场景（备份恢复 / 同步覆盖用）：事务连接上逐条 upsert，语义与
/// [`save_scenario`] 一致。场景量级小（个位数到几十），逐条执行足够；
/// 空列表为 no-op。
pub async fn save_scenarios_bulk(
    conn: &mut sqlx::SqliteConnection,
    scenarios: &[Scenario],
) -> Result<()> {
    if scenarios.is_empty() {
        return Ok(());
    }
    for scenario in scenarios {
        let steps_json = serde_json::to_string(&scenario.steps)
            .map_err(|e| AppError::Validation(format!("场景步骤序列化失败：{e}")))?;
        let setup_json = serde_json::to_string(&scenario.setup)
            .map_err(|e| AppError::Validation(format!("setup 步骤序列化失败：{e}")))?;
        let teardown_json = serde_json::to_string(&serde_json::json!({
            "enabled": scenario.teardown_enabled,
            "steps": scenario.teardown,
        }))
        .map_err(|e| AppError::Validation(format!("teardown 步骤序列化失败：{e}")))?;
        let data_sets_json = serde_json::to_string(&scenario.data_sets)
            .map_err(|e| AppError::Validation(format!("数据集序列化失败：{e}")))?;
        let variables_json = serde_json::to_string(&scenario.variables)
            .map_err(|e| AppError::Validation(format!("运行变量序列化失败：{e}")))?;
        let tags_json = serde_json::to_string(&scenario.tags)
            .map_err(|e| AppError::Validation(format!("标签序列化失败：{e}")))?;
        sqlx::query(
            "INSERT INTO scenarios (id, project_id, name, description, category, folder_id, tags_json, favorite, sort_order, steps_json, script, setup_json, teardown_json, data_sets_json, variables_json, created_at, updated_at)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
             ON CONFLICT(id) DO UPDATE SET
               name = excluded.name,
               description = excluded.description,
               category = excluded.category,
               folder_id = excluded.folder_id,
               tags_json = excluded.tags_json,
               favorite = excluded.favorite,
               sort_order = excluded.sort_order,
               steps_json = excluded.steps_json,
               script = excluded.script,
               setup_json = excluded.setup_json,
               teardown_json = excluded.teardown_json,
               data_sets_json = excluded.data_sets_json,
               variables_json = excluded.variables_json,
               updated_at = excluded.updated_at",
        )
        .bind(scenario.id.to_string())
        .bind(scenario.project_id.to_string())
        .bind(&scenario.name)
        .bind(&scenario.description)
        .bind(&scenario.category)
        .bind(scenario.folder_id.map(|f| f.to_string()))
        .bind(&tags_json)
        .bind(scenario.favorite)
        .bind(scenario.sort_order)
        .bind(&steps_json)
        .bind(scenario.script.as_deref().filter(|s| !s.trim().is_empty()))
        .bind(&setup_json)
        .bind(&teardown_json)
        .bind(&data_sets_json)
        .bind(&variables_json)
        .bind(scenario.created_at.to_rfc3339())
        .bind(scenario.updated_at.to_rfc3339())
        .execute(&mut *conn)
        .await.map_err(db_err)? ;
    }
    Ok(())
}

/// 场景执行后累计全量计数（运行历史修剪到最近 N 条，计数不能靠聚合）。
///
/// `ok` = 主步骤无失败且未取消；`cancelled` 的取消运行只计「执行次数」，
/// 不计成功也不计失败（与历史行的成败口径一致）。
pub async fn bump_scenario_run_stats(
    db: &SqlitePool,
    scenario_id: Uuid,
    ok: bool,
    cancelled: bool,
) -> Result<()> {
    let ok_inc = i64::from(ok);
    let fail_inc = i64::from(!ok && !cancelled);
    sqlx::query(
        "UPDATE scenarios SET run_count = run_count + 1,
                ok_run_count = ok_run_count + ?, fail_run_count = fail_run_count + ?
         WHERE id = ?",
    )
    .bind(ok_inc)
    .bind(fail_inc)
    .bind(scenario_id.to_string())
    .execute(db)
    .await
    .map_err(db_err)?;
    Ok(())
}

/// 场景全量执行计数（场景库列表一次性取，避免逐场景查询）。
#[derive(Debug, sqlx::FromRow)]
pub struct ScenarioRunStat {
    pub scenario_id: String,
    pub run_count: i64,
    pub ok_run_count: i64,
    pub fail_run_count: i64,
}

pub async fn list_scenario_run_stats(
    db: &SqlitePool,
    project_id: Uuid,
) -> Result<Vec<ScenarioRunStat>> {
    let rows: Vec<ScenarioRunStat> = sqlx::query_as(
        "SELECT id AS scenario_id, run_count, ok_run_count, fail_run_count
         FROM scenarios WHERE project_id = ?",
    )
    .bind(project_id.to_string())
    .fetch_all(db)
    .await
    .map_err(db_err)?;
    Ok(rows)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::memory_pool;
    use crate::repository::projects::create_project;
    use chrono::Utc;
    use serde_json::json;

    fn make_scenario(project_id: Uuid) -> Scenario {
        Scenario {
            setup: Vec::new(),
            teardown: Vec::new(),
            teardown_enabled: true,
            data_sets: Vec::new(),
            variables: vec![miyo_core::model::ScenarioVariable {
                name: "merchantOrderNo".into(),
                value: "ORD_{{$timestampMs}}".into(),
            }],
            id: Uuid::new_v4(),
            project_id,
            name: "登录后查订单".into(),
            description: "拿 token 查列表".into(),
            category: "回归".into(),
            sort_order: 0,
            steps: vec![ScenarioStep {
                endpoint_id: Some(Uuid::new_v4()),
                extract: json!([{ "name": "token", "from": "body", "path": "$.token" }]),
                assertions: json!([]),
                ..Default::default()
            }],
            script: None,
            folder_id: None,
            tags: Vec::new(),
            favorite: false,
            created_at: Utc::now(),
            updated_at: Utc::now(),
        }
    }

    #[tokio::test]
    async fn scenario_crud_roundtrip() {
        let db = memory_pool().await.expect("建库");
        let project = create_project(&db, "链路", "").await.unwrap();
        let scenario = make_scenario(project.id);

        save_scenario(&db, &scenario).await.unwrap();
        let listed = list_scenarios(&db, project.id).await.unwrap();
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].name, "登录后查订单");
        assert_eq!(listed[0].category, "回归");
        assert_eq!(listed[0].steps.len(), 1);
        assert_eq!(
            listed[0].steps[0].endpoint_id,
            scenario.steps[0].endpoint_id
        );
        assert_eq!(
            listed[0].steps[0].extract,
            json!([{ "name": "token", "from": "body", "path": "$.token" }])
        );
        assert_eq!(listed[0].variables, scenario.variables);

        // 更新（upsert 覆盖分类、步骤与自定义脚本）。
        let mut updated = scenario.clone();
        updated.name = "改名的场景".into();
        updated.category = "冒烟".into();
        updated.steps.clear();
        updated.script = Some("const BASE = 'x';".into());
        save_scenario(&db, &updated).await.unwrap();
        let reloaded = get_scenario(&db, scenario.id).await.unwrap();
        assert_eq!(reloaded.name, "改名的场景");
        assert_eq!(reloaded.category, "冒烟");
        assert!(reloaded.steps.is_empty());
        assert_eq!(reloaded.script.as_deref(), Some("const BASE = 'x';"));

        delete_scenario(&db, scenario.id).await.unwrap();
        assert!(get_scenario(&db, scenario.id).await.is_err());
    }

    #[tokio::test]
    async fn inline_step_roundtrip() {
        let db = memory_pool().await.expect("建库");
        let project = create_project(&db, "内联", "").await.unwrap();
        let mut scenario = make_scenario(project.id);
        scenario.steps.push(ScenarioStep {
            endpoint_id: None,
            extract: json!([]),
            assertions: json!([{ "type": "status", "op": "eq", "expected": 200 }]),
            name: Some("创建订单".into()),
            request: Some(miyo_core::model::ScenarioInlineRequest {
                method: "POST".into(),
                url: "{{base_url}}/shop/orders".into(),
                spec: miyo_core::model::RequestSpec::default(),
            }),
            ..Default::default()
        });
        save_scenario(&db, &scenario).await.unwrap();
        let reloaded = get_scenario(&db, scenario.id).await.unwrap();
        let inline = reloaded.steps[1].request.as_ref().expect("内联请求应保留");
        assert_eq!(inline.method, "POST");
        assert_eq!(inline.url, "{{base_url}}/shop/orders");
        assert!(reloaded.steps[1].endpoint_id.is_none());
        assert_eq!(reloaded.steps[1].display_name(), Some("创建订单"));
    }
}
