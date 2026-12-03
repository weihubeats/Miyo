//! 项目级 Java 方法资产（目录 + 已保存方法）CRUD（0041_java_assets）。

use chrono::Utc;
use sqlx::SqlitePool;
use uuid::Uuid;

use miyo_core::model::{JavaFolder, SavedJavaMethod, SavedJavaParam};
use miyo_core::{AppError, Result};

use super::endpoints::touch_project;
use super::rows::{parse_time, parse_uuid};

#[derive(sqlx::FromRow)]
struct JavaFolderRow {
    id: String,
    project_id: String,
    parent_id: Option<String>,
    name: String,
    sort_order: i64,
    created_at: String,
    updated_at: String,
}

impl JavaFolderRow {
    fn into_model(self) -> Result<JavaFolder> {
        Ok(JavaFolder {
            id: parse_uuid(&self.id)?,
            project_id: parse_uuid(&self.project_id)?,
            parent_id: self.parent_id.as_deref().map(parse_uuid).transpose()?,
            name: self.name,
            sort_order: self.sort_order,
            created_at: parse_time(&self.created_at)?,
            updated_at: parse_time(&self.updated_at)?,
        })
    }
}

pub async fn list_java_folders(db: &SqlitePool, project_id: Uuid) -> Result<Vec<JavaFolder>> {
    let rows: Vec<JavaFolderRow> = sqlx::query_as(
        "SELECT id, project_id, parent_id, name, sort_order, created_at, updated_at
         FROM java_folders WHERE project_id = ? ORDER BY sort_order, created_at",
    )
    .bind(project_id.to_string())
    .fetch_all(db)
    .await
    .map_err(crate::db::db_err)?;
    rows.into_iter().map(JavaFolderRow::into_model).collect()
}

pub async fn get_java_folder(db: &SqlitePool, id: Uuid) -> Result<JavaFolder> {
    let row: Option<JavaFolderRow> = sqlx::query_as(
        "SELECT id, project_id, parent_id, name, sort_order, created_at, updated_at
         FROM java_folders WHERE id = ?",
    )
    .bind(id.to_string())
    .fetch_optional(db)
    .await
    .map_err(crate::db::db_err)?;
    row.map(JavaFolderRow::into_model)
        .transpose()?
        .ok_or_else(|| AppError::NotFound(format!("Java 目录（{id}）")))
}

pub async fn save_java_folder(db: &SqlitePool, folder: &JavaFolder) -> Result<()> {
    let name = folder.name.trim();
    if name.is_empty() {
        return Err(AppError::Validation("目录名称不能为空".into()));
    }
    sqlx::query(
        "INSERT INTO java_folders (id, project_id, parent_id, name, sort_order, created_at, updated_at)
         VALUES (?, ?, ?, ?, ?, ?, ?)
         ON CONFLICT(id) DO UPDATE SET
            project_id = excluded.project_id,
            parent_id = excluded.parent_id,
            name = excluded.name,
            sort_order = excluded.sort_order,
            updated_at = excluded.updated_at",
    )
    .bind(folder.id.to_string())
    .bind(folder.project_id.to_string())
    .bind(folder.parent_id.map(|id| id.to_string()))
    .bind(name)
    .bind(folder.sort_order)
    .bind(folder.created_at.to_rfc3339())
    .bind(folder.updated_at.to_rfc3339())
    .execute(db)
    .await
    .map_err(crate::db::db_err)?;
    touch_project(db, &folder.project_id).await?;
    Ok(())
}

const JAVA_FOLDER_SUBTREE_SQL: &str = "WITH RECURSIVE subtree(id) AS (
    SELECT ?
    UNION ALL
    SELECT f.id FROM java_folders f JOIN subtree s ON f.parent_id = s.id
)";

/// 级联删除 Java 目录及其子目录和目录下已保存的方法。
pub async fn delete_java_folder(db: &SqlitePool, folder_id: Uuid) -> Result<()> {
    let id = folder_id.to_string();
    let mut tx = db.begin().await.map_err(crate::db::db_err)?;

    sqlx::query(&format!(
        "{JAVA_FOLDER_SUBTREE_SQL} DELETE FROM java_methods WHERE folder_id IN (SELECT id FROM subtree)"
    ))
    .bind(&id)
    .execute(&mut *tx)
    .await
    .map_err(crate::db::db_err)?;

    let affected = sqlx::query(&format!(
        "{JAVA_FOLDER_SUBTREE_SQL} DELETE FROM java_folders WHERE id IN (SELECT id FROM subtree)"
    ))
    .bind(&id)
    .execute(&mut *tx)
    .await
    .map_err(crate::db::db_err)?;

    tx.commit().await.map_err(crate::db::db_err)?;
    if affected.rows_affected() == 0 {
        return Err(AppError::NotFound(format!("Java 目录（{folder_id}）")));
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// 已保存方法（java_methods）
// ---------------------------------------------------------------------------

#[derive(sqlx::FromRow)]
struct SavedJavaMethodRow {
    id: String,
    project_id: String,
    folder_id: Option<String>,
    name: String,
    description: String,
    sort_order: i64,
    class_name: String,
    method_id: String,
    method_name: String,
    method_signature: String,
    return_type: String,
    return_generic: String,
    static_method: i64,
    params_schema_json: String,
    param_types_json: String,
    instance_kind: String,
    bean_name: Option<String>,
    default_args_json: String,
    timeout_ms: Option<i64>,
    target_mode: String,
    target_hint: String,
    last_run_status: Option<String>,
    last_run_at: Option<String>,
    created_at: String,
    updated_at: String,
}

impl SavedJavaMethodRow {
    fn into_model(self) -> Result<SavedJavaMethod> {
        let params: Vec<SavedJavaParam> =
            serde_json::from_str(&self.params_schema_json).unwrap_or_default();
        let param_types: Vec<String> =
            serde_json::from_str(&self.param_types_json).unwrap_or_default();
        let default_args: serde_json::Value =
            serde_json::from_str(&self.default_args_json).unwrap_or_else(|_| serde_json::json!([]));
        Ok(SavedJavaMethod {
            id: parse_uuid(&self.id)?,
            project_id: parse_uuid(&self.project_id)?,
            folder_id: self.folder_id.as_deref().map(parse_uuid).transpose()?,
            name: self.name,
            description: self.description,
            sort_order: self.sort_order,
            class_name: self.class_name,
            method_id: self.method_id,
            method_name: self.method_name,
            method_signature: self.method_signature,
            return_type: self.return_type,
            return_generic: self.return_generic,
            static_method: self.static_method != 0,
            params,
            param_types,
            instance_kind: self.instance_kind,
            bean_name: self.bean_name,
            default_args,
            timeout_ms: self.timeout_ms.map(|v| v.max(1) as u64),
            target_mode: self.target_mode,
            target_hint: self.target_hint,
            last_run_status: self.last_run_status,
            last_run_at: self.last_run_at.as_deref().map(parse_time).transpose()?,
            created_at: parse_time(&self.created_at)?,
            updated_at: parse_time(&self.updated_at)?,
        })
    }
}

const METHOD_COLUMNS: &str = "id, project_id, folder_id, name, description, sort_order, class_name, method_id, method_name, method_signature, return_type, return_generic, static_method, params_schema_json, param_types_json, instance_kind, bean_name, default_args_json, timeout_ms, target_mode, target_hint, last_run_status, last_run_at, created_at, updated_at";

pub async fn list_saved_java_methods(
    db: &SqlitePool,
    project_id: Uuid,
) -> Result<Vec<SavedJavaMethod>> {
    let rows: Vec<SavedJavaMethodRow> = sqlx::query_as(&format!(
        "SELECT {METHOD_COLUMNS} FROM java_methods WHERE project_id = ? ORDER BY sort_order, created_at"
    ))
    .bind(project_id.to_string())
    .fetch_all(db)
    .await
    .map_err(crate::db::db_err)?;
    rows.into_iter()
        .map(SavedJavaMethodRow::into_model)
        .collect()
}

pub async fn get_saved_java_method(db: &SqlitePool, id: Uuid) -> Result<SavedJavaMethod> {
    let row: Option<SavedJavaMethodRow> = sqlx::query_as(&format!(
        "SELECT {METHOD_COLUMNS} FROM java_methods WHERE id = ?"
    ))
    .bind(id.to_string())
    .fetch_optional(db)
    .await
    .map_err(crate::db::db_err)?;
    row.map(SavedJavaMethodRow::into_model)
        .transpose()?
        .ok_or_else(|| AppError::NotFound(format!("已保存 Java 方法（{id}）")))
}

pub async fn save_saved_java_method(db: &SqlitePool, method: &SavedJavaMethod) -> Result<()> {
    let name = method.name.trim();
    if name.is_empty() {
        return Err(AppError::Validation("方法显示名称不能为空".into()));
    }
    let class_name = method.class_name.trim();
    if class_name.is_empty() {
        return Err(AppError::Validation("类名不能为空".into()));
    }
    let method_id = method.method_id.trim();
    if method_id.is_empty() {
        return Err(AppError::Validation("method_id 不能为空".into()));
    }
    let params_schema_json = serde_json::to_string(&method.params)
        .map_err(|e| AppError::Validation(format!("参数元数据序列化失败：{e}")))?;
    let param_types_json = serde_json::to_string(&method.param_types)
        .map_err(|e| AppError::Validation(format!("参数类型序列化失败：{e}")))?;
    let default_args_json = serde_json::to_string(&method.default_args)
        .map_err(|e| AppError::Validation(format!("默认参数序列化失败：{e}")))?;

    sqlx::query(
        "INSERT INTO java_methods (
            id, project_id, folder_id, name, description, sort_order,
            class_name, method_id, method_name, method_signature,
            return_type, return_generic, static_method,
            params_schema_json, param_types_json, instance_kind, bean_name,
            default_args_json, timeout_ms, target_mode, target_hint,
            last_run_status, last_run_at, created_at, updated_at
         ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
         ON CONFLICT(id) DO UPDATE SET
            project_id = excluded.project_id,
            folder_id = excluded.folder_id,
            name = excluded.name,
            description = excluded.description,
            sort_order = excluded.sort_order,
            class_name = excluded.class_name,
            method_id = excluded.method_id,
            method_name = excluded.method_name,
            method_signature = excluded.method_signature,
            return_type = excluded.return_type,
            return_generic = excluded.return_generic,
            static_method = excluded.static_method,
            params_schema_json = excluded.params_schema_json,
            param_types_json = excluded.param_types_json,
            instance_kind = excluded.instance_kind,
            bean_name = excluded.bean_name,
            default_args_json = excluded.default_args_json,
            timeout_ms = excluded.timeout_ms,
            target_mode = excluded.target_mode,
            target_hint = excluded.target_hint,
            updated_at = excluded.updated_at",
    )
    .bind(method.id.to_string())
    .bind(method.project_id.to_string())
    .bind(method.folder_id.map(|id| id.to_string()))
    .bind(name)
    .bind(method.description.trim())
    .bind(method.sort_order)
    .bind(class_name)
    .bind(method_id)
    .bind(method.method_name.trim())
    .bind(method.method_signature.trim())
    .bind(method.return_type.trim())
    .bind(method.return_generic.trim())
    .bind(method.static_method as i64)
    .bind(params_schema_json)
    .bind(param_types_json)
    .bind(method.instance_kind.trim())
    .bind(
        method
            .bean_name
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty()),
    )
    .bind(default_args_json)
    .bind(method.timeout_ms.map(|v| v as i64))
    .bind(method.target_mode.trim())
    .bind(method.target_hint.trim())
    .bind(method.last_run_status.as_deref())
    .bind(method.last_run_at.map(|t| t.to_rfc3339()))
    .bind(method.created_at.to_rfc3339())
    .bind(method.updated_at.to_rfc3339())
    .execute(db)
    .await
    .map_err(crate::db::db_err)?;
    touch_project(db, &method.project_id).await?;
    Ok(())
}

pub async fn touch_saved_java_method_run(db: &SqlitePool, id: Uuid, status: &str) -> Result<()> {
    let now = Utc::now().to_rfc3339();
    sqlx::query("UPDATE java_methods SET last_run_status = ?, last_run_at = ? WHERE id = ?")
        .bind(status)
        .bind(&now)
        .bind(id.to_string())
        .execute(db)
        .await
        .map_err(crate::db::db_err)?;
    Ok(())
}

pub async fn delete_saved_java_method(db: &SqlitePool, id: Uuid) -> Result<()> {
    let res = sqlx::query("DELETE FROM java_methods WHERE id = ?")
        .bind(id.to_string())
        .execute(db)
        .await
        .map_err(crate::db::db_err)?;
    if res.rows_affected() == 0 {
        return Err(AppError::NotFound(format!("已保存 Java 方法（{id}）")));
    }
    Ok(())
}

#[derive(Debug, Clone, serde::Deserialize)]
pub struct JavaFolderOrderPatch {
    pub id: Uuid,
    pub parent_id: Option<Uuid>,
    pub sort_order: i64,
}

#[derive(Debug, Clone, serde::Deserialize)]
pub struct JavaMethodOrderPatch {
    pub id: Uuid,
    pub folder_id: Option<Uuid>,
    pub sort_order: i64,
}

/// 批量更新项目下 Java 目录与方法的归属及排序（单事务 + 目录成环校验）。
pub async fn apply_java_tree_order(
    db: &SqlitePool,
    project_id: Uuid,
    folder_patches: &[JavaFolderOrderPatch],
    method_patches: &[JavaMethodOrderPatch],
) -> Result<()> {
    if folder_patches.is_empty() && method_patches.is_empty() {
        return Ok(());
    }

    if !folder_patches.is_empty() {
        let existing: Vec<(String, Option<String>)> =
            sqlx::query_as("SELECT id, parent_id FROM java_folders WHERE project_id = ?")
                .bind(project_id.to_string())
                .fetch_all(db)
                .await
                .map_err(crate::db::db_err)?;

        let mut parent_map: std::collections::HashMap<Uuid, Option<Uuid>> = existing
            .into_iter()
            .filter_map(|(id, pid)| {
                let id = parse_uuid(&id).ok()?;
                let pid = pid.as_deref().and_then(|s| parse_uuid(s).ok());
                Some((id, pid))
            })
            .collect();

        for patch in folder_patches {
            if !parent_map.contains_key(&patch.id) {
                return Err(AppError::NotFound(format!("Java 目录（{}）", patch.id)));
            }
            if let Some(pid) = patch.parent_id {
                if !parent_map.contains_key(&pid) {
                    return Err(AppError::NotFound(format!("目标父目录（{pid}）")));
                }
            }
            parent_map.insert(patch.id, patch.parent_id);
        }

        for patch in folder_patches {
            let mut cursor = patch.parent_id;
            let mut steps = 0usize;
            while let Some(curr) = cursor {
                if curr == patch.id || steps > parent_map.len() {
                    return Err(AppError::Validation(
                        "不能将目录移动到自身或其子目录下".into(),
                    ));
                }
                cursor = parent_map.get(&curr).copied().flatten();
                steps += 1;
            }
        }
    }

    let now = Utc::now().to_rfc3339();
    let pid_str = project_id.to_string();
    let mut tx = db.begin().await.map_err(crate::db::db_err)?;

    for patch in folder_patches {
        let res = sqlx::query(
            "UPDATE java_folders SET parent_id = ?, sort_order = ?, updated_at = ? WHERE id = ? AND project_id = ?",
        )
        .bind(patch.parent_id.map(|id| id.to_string()))
        .bind(patch.sort_order)
        .bind(&now)
        .bind(patch.id.to_string())
        .bind(&pid_str)
        .execute(&mut *tx)
        .await
        .map_err(crate::db::db_err)?;
        if res.rows_affected() == 0 {
            return Err(AppError::NotFound(format!("Java 目录（{}）", patch.id)));
        }
    }

    for patch in method_patches {
        let res = sqlx::query(
            "UPDATE java_methods SET folder_id = ?, sort_order = ?, updated_at = ? WHERE id = ? AND project_id = ?",
        )
        .bind(patch.folder_id.map(|id| id.to_string()))
        .bind(patch.sort_order)
        .bind(&now)
        .bind(patch.id.to_string())
        .bind(&pid_str)
        .execute(&mut *tx)
        .await
        .map_err(crate::db::db_err)?;
        if res.rows_affected() == 0 {
            return Err(AppError::NotFound(format!(
                "已保存 Java 方法（{}）",
                patch.id
            )));
        }
    }

    tx.commit().await.map_err(crate::db::db_err)?;
    touch_project(db, &project_id).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::repository::create_project;

    async fn db() -> SqlitePool {
        crate::db::memory_pool().await.unwrap()
    }

    #[tokio::test]
    async fn folder_and_saved_method_crud_and_cascade_delete() {
        let db = db().await;
        let project = create_project(&db, "订单中心", "").await.unwrap();
        let now = Utc::now();

        let root = JavaFolder {
            id: Uuid::new_v4(),
            project_id: project.id,
            parent_id: None,
            name: "订单服务".into(),
            sort_order: 0,
            created_at: now,
            updated_at: now,
        };
        save_java_folder(&db, &root).await.unwrap();

        let child = JavaFolder {
            id: Uuid::new_v4(),
            project_id: project.id,
            parent_id: Some(root.id),
            name: "价格试算".into(),
            sort_order: 1,
            created_at: now,
            updated_at: now,
        };
        save_java_folder(&db, &child).await.unwrap();

        let method = SavedJavaMethod {
            id: Uuid::new_v4(),
            project_id: project.id,
            folder_id: Some(child.id),
            name: "试算报价".into(),
            description: "计算 SKU 折扣价格".into(),
            sort_order: 0,
            class_name: "com.example.PriceService".into(),
            method_id: "com.example.PriceService#quote(String,int)".into(),
            method_name: "quote".into(),
            method_signature: "PriceResult quote(String, int)".into(),
            return_type: "PriceResult".into(),
            return_generic: "".into(),
            static_method: false,
            params: vec![
                SavedJavaParam {
                    name: "sku".into(),
                    type_name: "String".into(),
                    generic_type: "".into(),
                    required: false,
                },
                SavedJavaParam {
                    name: "count".into(),
                    type_name: "int".into(),
                    generic_type: "".into(),
                    required: true,
                },
            ],
            param_types: vec!["String".into(), "int".into()],
            instance_kind: "bean".into(),
            bean_name: Some("priceService".into()),
            default_args: serde_json::json!(["SKU-1", 2]),
            timeout_ms: Some(15_000),
            target_mode: "attach".into(),
            target_hint: "com.example.PayApplication".into(),
            last_run_status: None,
            last_run_at: None,
            created_at: now,
            updated_at: now,
        };
        save_saved_java_method(&db, &method).await.unwrap();

        let listed = list_saved_java_methods(&db, project.id).await.unwrap();
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].name, "试算报价");
        assert_eq!(listed[0].params.len(), 2);
        assert_eq!(listed[0].default_args, serde_json::json!(["SKU-1", 2]));

        touch_saved_java_method_run(&db, method.id, "success")
            .await
            .unwrap();
        let got = get_saved_java_method(&db, method.id).await.unwrap();
        assert_eq!(got.last_run_status.as_deref(), Some("success"));
        assert!(got.last_run_at.is_some());

        // 删除父目录级联清掉子目录和旗下方法
        delete_java_folder(&db, root.id).await.unwrap();
        assert!(list_java_folders(&db, project.id).await.unwrap().is_empty());
        assert!(list_saved_java_methods(&db, project.id)
            .await
            .unwrap()
            .is_empty());
    }

    #[tokio::test]
    async fn apply_java_tree_order_moves_sorts_and_blocks_cycles() {
        let db = db().await;
        let project = create_project(&db, "树排序", "").await.unwrap();
        let now = Utc::now();

        let f1 = JavaFolder {
            id: Uuid::new_v4(),
            project_id: project.id,
            parent_id: None,
            name: "目录A".into(),
            sort_order: 0,
            created_at: now,
            updated_at: now,
        };
        let f2 = JavaFolder {
            id: Uuid::new_v4(),
            project_id: project.id,
            parent_id: None,
            name: "目录B".into(),
            sort_order: 1,
            created_at: now,
            updated_at: now,
        };
        save_java_folder(&db, &f1).await.unwrap();
        save_java_folder(&db, &f2).await.unwrap();

        let m1 = SavedJavaMethod {
            id: Uuid::new_v4(),
            project_id: project.id,
            folder_id: Some(f1.id),
            name: "m1".into(),
            description: "".into(),
            sort_order: 0,
            class_name: "com.example.A".into(),
            method_id: "com.example.A#m1()".into(),
            method_name: "m1".into(),
            method_signature: "void m1()".into(),
            return_type: "void".into(),
            return_generic: "".into(),
            static_method: false,
            params: vec![],
            param_types: vec![],
            instance_kind: "auto".into(),
            bean_name: None,
            default_args: serde_json::json!([]),
            timeout_ms: None,
            target_mode: "attach".into(),
            target_hint: "".into(),
            last_run_status: None,
            last_run_at: None,
            created_at: now,
            updated_at: now,
        };
        let mut m2 = m1.clone();
        m2.id = Uuid::new_v4();
        m2.name = "m2".into();
        m2.folder_id = None;
        save_saved_java_method(&db, &m1).await.unwrap();
        save_saved_java_method(&db, &m2).await.unwrap();

        // 移动 f2 进 f1，同时把 m2 移进 f2 并把 m1 放到根目录
        apply_java_tree_order(
            &db,
            project.id,
            &[JavaFolderOrderPatch {
                id: f2.id,
                parent_id: Some(f1.id),
                sort_order: 0,
            }],
            &[
                JavaMethodOrderPatch {
                    id: m2.id,
                    folder_id: Some(f2.id),
                    sort_order: 0,
                },
                JavaMethodOrderPatch {
                    id: m1.id,
                    folder_id: None,
                    sort_order: 5,
                },
            ],
        )
        .await
        .unwrap();

        let got_f2 = get_java_folder(&db, f2.id).await.unwrap();
        assert_eq!(got_f2.parent_id, Some(f1.id));
        let got_m1 = get_saved_java_method(&db, m1.id).await.unwrap();
        let got_m2 = get_saved_java_method(&db, m2.id).await.unwrap();
        assert_eq!(got_m1.folder_id, None);
        assert_eq!(got_m1.sort_order, 5);
        assert_eq!(got_m2.folder_id, Some(f2.id));

        // 把 f1 移进自己的子目录 f2 应该成环被拦截
        let err = apply_java_tree_order(
            &db,
            project.id,
            &[JavaFolderOrderPatch {
                id: f1.id,
                parent_id: Some(f2.id),
                sort_order: 0,
            }],
            &[],
        )
        .await
        .unwrap_err();
        assert!(matches!(err, AppError::Validation(_)));
    }
}
