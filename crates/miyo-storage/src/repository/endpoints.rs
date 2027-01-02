//! Endpoint CRUD。

use crate::db::db_err;
use chrono::Utc;
use sqlx::{QueryBuilder, Sqlite, SqlitePool};
use uuid::Uuid;

use miyo_core::model::{Endpoint, EndpointStatus, EndpointSummary, HttpMethod, RequestSpec};
use miyo_core::{perf::PerfTimer, AppError, Result};

use super::rows::EndpointRow;

/// 接口列表默认页大小，也是单页上限：避免 Agent / MCP 一次拉走全量接口。
pub const ENDPOINT_LIST_DEFAULT_LIMIT: usize = 100;
pub const ENDPOINT_LIST_MAX_LIMIT: usize = 100;

/// 数据库级接口列表筛选与分页参数。所有字段最终都经参数绑定进入 SQL。
#[derive(Debug, Clone, Default)]
pub struct EndpointPageQuery {
    /// 名称或路径子串（大小写不敏感，通配符按字面量匹配）。
    pub name: Option<String>,
    /// 路径子串（大小写不敏感，通配符按字面量匹配）。
    pub path: Option<String>,
    /// HTTP 方法（大小写不敏感）。
    pub method: Option<String>,
    pub folder_id: Option<Uuid>,
    /// 缺省 100，超过 100 钳制到 100，0 按 1 处理。
    pub limit: Option<usize>,
    pub offset: usize,
}

impl EndpointPageQuery {
    fn resolved_limit(&self) -> usize {
        self.limit
            .unwrap_or(ENDPOINT_LIST_DEFAULT_LIMIT)
            .clamp(1, ENDPOINT_LIST_MAX_LIMIT)
    }
}

fn escape_like(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        if matches!(ch, '\\' | '%' | '_') {
            out.push('\\');
        }
        out.push(ch);
    }
    out
}

fn push_like_filter(builder: &mut QueryBuilder<'_, Sqlite>, column: &str, needle: &str) {
    builder.push("lower(");
    builder.push(column);
    builder.push(") LIKE ");
    let pattern = format!("%{}%", escape_like(&needle.to_ascii_lowercase()));
    builder.push_bind(pattern);
    builder.push(" ESCAPE '\\'");
}

/// 触摸父项目更新时间：接口增删改视为项目活跃（仪表板最近活动排序 / 卡片更新时间）。
pub async fn touch_project(db: &SqlitePool, project_id: &Uuid) -> Result<()> {
    sqlx::query("UPDATE projects SET updated_at = ? WHERE id = ?")
        .bind(Utc::now().to_rfc3339())
        .bind(project_id.to_string())
        .execute(db)
        .await
        .map_err(db_err)?;
    Ok(())
}

pub async fn create_endpoint(
    db: &SqlitePool,
    project_id: Uuid,
    folder_id: Option<Uuid>,
    name: &str,
) -> Result<Endpoint> {
    let now = Utc::now();
    let model = Endpoint {
        id: Uuid::new_v4(),
        project_id,
        folder_id,
        name: name.to_string(),
        method: HttpMethod::GET,
        path: "/".to_string(),
        description: String::new(),
        status: EndpointStatus::Developing,
        sort_order: 0,
        request: RequestSpec::default(),
        created_at: now,
        updated_at: now,
    };
    let row = EndpointRow::from_model(&model)?;
    sqlx::query(
        "INSERT INTO endpoints
         (id, project_id, folder_id, name, method, path, description, status, sort_order, request_json, created_at, updated_at)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(&row.id)
    .bind(&row.project_id)
    .bind(&row.folder_id)
    .bind(&row.name)
    .bind(&row.method)
    .bind(&row.path)
    .bind(&row.description)
    .bind(&row.status)
    .bind(row.sort_order)
    .bind(&row.request_json)
    .bind(row.created_at.clone())
    .bind(row.updated_at.clone())
    .execute(db)
    .await.map_err(db_err)? ;
    touch_project(db, &model.project_id).await?;
    Ok(model)
}

pub async fn get_endpoint(db: &SqlitePool, endpoint_id: Uuid) -> Result<Endpoint> {
    let row: Option<EndpointRow> = sqlx::query_as(
        "SELECT id, project_id, folder_id, name, method, path, description, status,
                sort_order, request_json, created_at, updated_at
         FROM endpoints WHERE id = ?",
    )
    .bind(endpoint_id.to_string())
    .fetch_optional(db)
    .await
    .map_err(db_err)?;
    row.map(EndpointRow::into_model)
        .transpose()?
        .ok_or_else(|| AppError::NotFound(format!("接口（{endpoint_id}）")))
}

pub async fn update_endpoint(db: &SqlitePool, endpoint: &Endpoint) -> Result<Endpoint> {
    let mut updated = endpoint.clone();
    updated.updated_at = Utc::now();
    let row = EndpointRow::from_model(&updated)?;
    let result = sqlx::query(
        "UPDATE endpoints SET folder_id = ?, name = ?, method = ?, path = ?, description = ?,
                status = ?, sort_order = ?, request_json = ?, updated_at = ?
         WHERE id = ?",
    )
    .bind(&row.folder_id)
    .bind(&row.name)
    .bind(&row.method)
    .bind(&row.path)
    .bind(&row.description)
    .bind(&row.status)
    .bind(row.sort_order)
    .bind(&row.request_json)
    .bind(row.updated_at.clone())
    .bind(&row.id)
    .execute(db)
    .await
    .map_err(db_err)?;
    if result.rows_affected() == 0 {
        return Err(AppError::NotFound(format!("接口（{}）", endpoint.id)));
    }
    touch_project(db, &updated.project_id).await?;
    Ok(updated)
}

pub async fn delete_endpoint(db: &SqlitePool, endpoint_id: Uuid) -> Result<()> {
    // 先触摸（删除后即查不到归属项目）
    sqlx::query(
        "UPDATE projects SET updated_at = ? WHERE id = (SELECT project_id FROM endpoints WHERE id = ?)",
    )
    .bind(Utc::now().to_rfc3339())
    .bind(endpoint_id.to_string())
    .execute(db)
    .await.map_err(db_err)? ;
    sqlx::query("DELETE FROM endpoints WHERE id = ?")
        .bind(endpoint_id.to_string())
        .execute(db)
        .await
        .map_err(db_err)?;
    Ok(())
}

pub async fn duplicate_endpoint(db: &SqlitePool, endpoint_id: Uuid) -> Result<Endpoint> {
    let source = get_endpoint(db, endpoint_id).await?;
    let now = Utc::now();
    let duplicate = Endpoint {
        id: Uuid::new_v4(),
        project_id: source.project_id,
        folder_id: source.folder_id,
        name: format!("{}（副本）", source.name),
        method: source.method,
        path: source.path,
        description: source.description,
        status: source.status,
        sort_order: source.sort_order + 1,
        request: source.request,
        created_at: now,
        updated_at: now,
    };
    let row = EndpointRow::from_model(&duplicate)?;
    sqlx::query(
        "INSERT INTO endpoints
         (id, project_id, folder_id, name, method, path, description, status, sort_order, request_json, created_at, updated_at)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(&row.id)
    .bind(&row.project_id)
    .bind(&row.folder_id)
    .bind(&row.name)
    .bind(&row.method)
    .bind(&row.path)
    .bind(&row.description)
    .bind(&row.status)
    .bind(row.sort_order)
    .bind(&row.request_json)
    .bind(row.created_at.clone())
    .bind(row.updated_at.clone())
    .execute(db)
    .await.map_err(db_err)? ;
    touch_project(db, &duplicate.project_id).await?;
    Ok(duplicate)
}

/// 接口摘要列表：只读树形列表所需列，避免把 request_json 全量反序列化进内存。
pub async fn list_endpoint_summaries(
    db: &SqlitePool,
    project_id: Uuid,
) -> Result<Vec<EndpointSummary>> {
    let timer = PerfTimer::start("sqlite.endpoints.list_summaries");
    #[derive(sqlx::FromRow)]
    struct SummaryRow {
        id: String,
        project_id: String,
        folder_id: Option<String>,
        name: String,
        method: String,
        path: String,
        description: String,
        status: String,
        sort_order: i64,
    }
    let rows: Vec<SummaryRow> = sqlx::query_as(
        "SELECT id, project_id, folder_id, name, method, path, description, status, sort_order
         FROM endpoints WHERE project_id = ? ORDER BY sort_order, created_at, id",
    )
    .bind(project_id.to_string())
    .fetch_all(db)
    .await
    .map_err(db_err)?;
    let out: Result<Vec<EndpointSummary>> = rows
        .into_iter()
        .map(|row| {
            let status = match row.status.as_str() {
                "designing" => EndpointStatus::Designing,
                "developing" => EndpointStatus::Developing,
                "testing" => EndpointStatus::Testing,
                "released" => EndpointStatus::Released,
                "deprecated" => EndpointStatus::Deprecated,
                _ => EndpointStatus::Developing,
            };
            Ok(EndpointSummary {
                id: row
                    .id
                    .parse()
                    .map_err(|_| AppError::Validation(format!("无效接口 id：{}", row.id)))?,
                project_id: row.project_id.parse().map_err(|_| {
                    AppError::Validation(format!("无效项目 id：{}", row.project_id))
                })?,
                folder_id: row
                    .folder_id
                    .map(|v| {
                        v.parse()
                            .map_err(|_| AppError::Validation(format!("无效文件夹 id：{v}")))
                    })
                    .transpose()?,
                name: row.name,
                method: row.method.parse()?,
                path: row.path,
                description: row.description,
                status,
                sort_order: row.sort_order,
            })
        })
        .collect();
    if let Ok(ref list) = out {
        timer.with_rows(list.len()).finish();
    }
    out
}

pub async fn list_endpoints(db: &SqlitePool, project_id: Uuid) -> Result<Vec<Endpoint>> {
    let timer = PerfTimer::start("sqlite.endpoints.list_full");
    let rows: Vec<EndpointRow> = sqlx::query_as(
        "SELECT id, project_id, folder_id, name, method, path, description, status,
                sort_order, request_json, created_at, updated_at
         FROM endpoints WHERE project_id = ? ORDER BY sort_order, created_at",
    )
    .bind(project_id.to_string())
    .fetch_all(db)
    .await
    .map_err(db_err)?;
    let out: Result<Vec<Endpoint>> = rows.into_iter().map(EndpointRow::into_model).collect();
    if let Ok(ref list) = out {
        timer.with_rows(list.len()).finish();
    }
    out
}

/// 数据库级筛选 + 分页查询。保留完整 Endpoint 返回结构以兼容既有调用方，
/// 但过滤、稳定排序和 LIMIT/OFFSET 全部在 SQLite 内完成。
pub async fn list_endpoints_paged(
    db: &SqlitePool,
    project_id: Uuid,
    query: &EndpointPageQuery,
) -> Result<Vec<Endpoint>> {
    let mut builder = QueryBuilder::<Sqlite>::new(
        "SELECT id, project_id, folder_id, name, method, path, description, status,
                sort_order, request_json, created_at, updated_at
         FROM endpoints WHERE project_id = ",
    );
    builder.push_bind(project_id.to_string());
    if let Some(name) = query.name.as_deref() {
        builder.push(" AND (");
        push_like_filter(&mut builder, "name", name);
        builder.push(" OR ");
        push_like_filter(&mut builder, "path", name);
        builder.push(")");
    }
    if let Some(path) = query.path.as_deref() {
        builder.push(" AND ");
        push_like_filter(&mut builder, "path", path);
    }
    if let Some(method) = query.method.as_deref() {
        builder.push(" AND method = ");
        builder.push_bind(method.to_ascii_uppercase());
    }
    if let Some(folder_id) = query.folder_id {
        builder.push(" AND folder_id = ");
        builder.push_bind(folder_id.to_string());
    }
    builder.push(" ORDER BY sort_order, created_at, id LIMIT ");
    builder.push_bind(query.resolved_limit() as i64);
    builder.push(" OFFSET ");
    builder.push_bind(query.offset.min(i64::MAX as usize) as i64);
    let timer = PerfTimer::start("sqlite.endpoints.list_paged");
    let rows: Vec<EndpointRow> = builder
        .build_query_as()
        .fetch_all(db)
        .await
        .map_err(db_err)?;
    let out: Result<Vec<Endpoint>> = rows.into_iter().map(EndpointRow::into_model).collect();
    if let Ok(ref list) = out {
        timer.with_rows(list.len()).finish();
    }
    out
}

/// 带 id：原样写入接口（upsert，同一 id 重复保存时更新而非报主键冲突）。
pub async fn save_endpoint<'e>(
    executor: impl sqlx::Executor<'e, Database = sqlx::Sqlite>,
    endpoint: &Endpoint,
) -> Result<()> {
    let row = EndpointRow::from_model(endpoint)?;
    sqlx::query(
        "INSERT INTO endpoints (id, project_id, folder_id, name, method, path, description, status, sort_order, request_json, created_at, updated_at)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
         ON CONFLICT(id) DO UPDATE SET
            project_id = excluded.project_id,
            folder_id = excluded.folder_id,
            name = excluded.name,
            method = excluded.method,
            path = excluded.path,
            description = excluded.description,
            status = excluded.status,
            sort_order = excluded.sort_order,
            request_json = excluded.request_json,
            updated_at = excluded.updated_at",
    )
    .bind(&row.id)
    .bind(&row.project_id)
    .bind(&row.folder_id)
    .bind(&row.name)
    .bind(&row.method)
    .bind(&row.path)
    .bind(&row.description)
    .bind(&row.status)
    .bind(row.sort_order)
    .bind(&row.request_json)
    .bind(row.created_at.clone())
    .bind(row.updated_at.clone())
    .execute(executor)
    .await.map_err(db_err)? ;
    Ok(())
}

/// 批量写入接口（备份恢复用）：事务内每 200 行一条多值 INSERT，
/// 语义与逐条 [`save_endpoint`] 的 upsert 一致（同 id 覆盖更新，
/// 含 `app_secret` 加密，见 [`EndpointRow::from_model`]）。
pub async fn save_endpoints_bulk(
    conn: &mut sqlx::SqliteConnection,
    endpoints: &[Endpoint],
) -> Result<()> {
    if endpoints.is_empty() {
        return Ok(());
    }
    // 逐条加密（auth 密钥字段），任一失败整体失败（不静默降级明文）。
    let rows: Vec<EndpointRow> = endpoints
        .iter()
        .map(EndpointRow::from_model)
        .collect::<std::result::Result<Vec<_>, _>>()?;
    for chunk in rows.chunks(200) {
        let mut qb = sqlx::QueryBuilder::new(
            "INSERT INTO endpoints (id, project_id, folder_id, name, method, path, description, status, sort_order, request_json, created_at, updated_at) ",
        );
        qb.push_values(chunk, |mut b, row| {
            b.push_bind(&row.id)
                .push_bind(&row.project_id)
                .push_bind(&row.folder_id)
                .push_bind(&row.name)
                .push_bind(&row.method)
                .push_bind(&row.path)
                .push_bind(&row.description)
                .push_bind(&row.status)
                .push_bind(row.sort_order)
                .push_bind(&row.request_json)
                .push_bind(&row.created_at)
                .push_bind(&row.updated_at);
        });
        qb.push(
            " ON CONFLICT(id) DO UPDATE SET
                project_id = excluded.project_id,
                folder_id = excluded.folder_id,
                name = excluded.name,
                method = excluded.method,
                path = excluded.path,
                description = excluded.description,
                status = excluded.status,
                sort_order = excluded.sort_order,
                request_json = excluded.request_json,
                updated_at = excluded.updated_at",
        );
        qb.build().execute(&mut *conn).await.map_err(db_err)?;
    }
    Ok(())
}
