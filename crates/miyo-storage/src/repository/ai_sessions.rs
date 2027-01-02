//! AI 聊天会话（应用内 AI 测试中心的持久化对话）。
//!
//! 会话按项目归属；消息按 `seq` 有序追加（模型消息 / 工具调用 / 工具结果
//! / 产物快照统一走一张表，role 区分）。会话删除级联清消息（迁移 0028）。

use crate::db::db_err;
use chrono::{DateTime, Utc};
use sqlx::SqlitePool;
use uuid::Uuid;

use miyo_core::{perf::PerfTimer, AppError, Result};

/// ai_messages 行元组（sqlx query_as 解包用）。
type AiMessageTuple = (
    String,
    i64,
    String,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
    String,
);

/// 聊天会话。
#[derive(Debug, Clone, PartialEq)]
pub struct AiSession {
    pub id: Uuid,
    pub project_id: Uuid,
    pub title: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

/// 单条消息（role: system / user / assistant / tool / artifact）。
#[derive(Debug, Clone, PartialEq)]
pub struct AiMessageRow {
    pub id: Uuid,
    pub session_id: Uuid,
    pub seq: i64,
    pub role: String,
    pub content: Option<String>,
    /// assistant 工具调用（miyo-ai ToolCall 数组 JSON）。
    pub tool_calls_json: Option<String>,
    /// tool 消息对应的调用 id。
    pub tool_call_id: Option<String>,
    /// 结构化产物快照（场景草稿 / 用例草稿 / 修复 diff / 覆盖率报告）。
    pub artifact_json: Option<String>,
    pub created_at: DateTime<Utc>,
}

/// 新建会话。
pub async fn create_ai_session(db: &SqlitePool, session: &AiSession) -> Result<()> {
    sqlx::query("INSERT INTO ai_sessions (id, project_id, title, created_at, updated_at) VALUES (?, ?, ?, ?, ?)")
        .bind(session.id.to_string())
        .bind(session.project_id.to_string())
        .bind(&session.title)
        .bind(session.created_at.to_rfc3339())
        .bind(session.updated_at.to_rfc3339())
        .execute(db)
        .await
        .map_err(db_err)?;
    Ok(())
}

/// 项目会话列表（新→旧）。
pub async fn list_ai_sessions(db: &SqlitePool, project_id: Uuid) -> Result<Vec<AiSession>> {
    let rows: Vec<(String, String, String, String, String)> = sqlx::query_as(
        "SELECT id, project_id, title, created_at, updated_at
         FROM ai_sessions WHERE project_id = ? ORDER BY updated_at DESC",
    )
    .bind(project_id.to_string())
    .fetch_all(db)
    .await
    .map_err(db_err)?;
    rows.into_iter()
        .map(|(id, pid, title, created, updated)| {
            Ok(AiSession {
                id: Uuid::parse_str(&id).map_err(uuid_err)?,
                project_id: Uuid::parse_str(&pid).map_err(uuid_err)?,
                title,
                created_at: DateTime::parse_from_rfc3339(&created)
                    .map_err(ts_err)?
                    .with_timezone(&Utc),
                updated_at: DateTime::parse_from_rfc3339(&updated)
                    .map_err(ts_err)?
                    .with_timezone(&Utc),
            })
        })
        .collect()
}

/// 按 id 读取会话（用于命令层归属校验；不存在返回 None）。
pub async fn get_ai_session(db: &SqlitePool, session_id: Uuid) -> Result<Option<AiSession>> {
    let row: Option<(String, String, String, String, String)> = sqlx::query_as(
        "SELECT id, project_id, title, created_at, updated_at
         FROM ai_sessions WHERE id = ?",
    )
    .bind(session_id.to_string())
    .fetch_optional(db)
    .await
    .map_err(db_err)?;
    row.map(|(id, pid, title, created, updated)| {
        Ok(AiSession {
            id: Uuid::parse_str(&id).map_err(uuid_err)?,
            project_id: Uuid::parse_str(&pid).map_err(uuid_err)?,
            title,
            created_at: DateTime::parse_from_rfc3339(&created)
                .map_err(ts_err)?
                .with_timezone(&Utc),
            updated_at: DateTime::parse_from_rfc3339(&updated)
                .map_err(ts_err)?
                .with_timezone(&Utc),
        })
    })
    .transpose()
}

/// 触碰会话（更新 updated_at；可选改标题——首条用户消息生成标题时用）。
pub async fn touch_ai_session(
    db: &SqlitePool,
    session_id: Uuid,
    title: Option<&str>,
) -> Result<()> {
    match title {
        Some(t) => sqlx::query("UPDATE ai_sessions SET updated_at = ?, title = ? WHERE id = ?")
            .bind(Utc::now().to_rfc3339())
            .bind(t)
            .bind(session_id.to_string()),
        None => sqlx::query("UPDATE ai_sessions SET updated_at = ? WHERE id = ?")
            .bind(Utc::now().to_rfc3339())
            .bind(session_id.to_string()),
    }
    .execute(db)
    .await
    .map_err(db_err)?;
    Ok(())
}

/// 删除会话（消息级联）。
pub async fn delete_ai_session(db: &SqlitePool, session_id: Uuid) -> Result<()> {
    sqlx::query("DELETE FROM ai_sessions WHERE id = ?")
        .bind(session_id.to_string())
        .execute(db)
        .await
        .map_err(db_err)?;
    Ok(())
}

/// 追加消息（seq = 当前最大 +1，调用方无需传）。
///
/// MAX(seq)+INSERT 在同一事务内：两条 AI 循环任务并发追加同一会话时，
/// 事务保证「取最大 → 插入」不被交错（SQLite 写串行 + 事务原子性），
/// 避免 seq 撞号。
pub async fn append_ai_message(db: &SqlitePool, msg: &AiMessageRow) -> Result<i64> {
    let mut tx = db.begin().await.map_err(db_err)?;
    let seq = insert_messages_tx(&mut tx, std::slice::from_ref(msg)).await?;
    tx.commit().await.map_err(db_err)?;
    Ok(seq)
}

/// 批量追加消息：单事务内一次分配 seq 连号插入（N+1 治理——AI 循环每轮
/// 落多条 assistant/tool/artifact 消息，逐条 INSERT 会产生等量事务往返）。
/// 返回首条消息的 seq。
pub(crate) async fn insert_messages_tx(
    tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
    msgs: &[AiMessageRow],
) -> Result<i64> {
    let Some(first) = msgs.first() else {
        return Ok(0);
    };
    let (max,): (Option<i64>,) =
        sqlx::query_as("SELECT MAX(seq) FROM ai_messages WHERE session_id = ?")
            .bind(first.session_id.to_string())
            .fetch_one(&mut **tx)
            .await
            .map_err(db_err)?;
    let mut seq = max.unwrap_or(0);
    for msg in msgs {
        seq += 1;
        sqlx::query(
            "INSERT INTO ai_messages (id, session_id, seq, role, content, tool_calls_json, tool_call_id, artifact_json, created_at)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(msg.id.to_string())
        .bind(msg.session_id.to_string())
        .bind(seq)
        .bind(&msg.role)
        .bind(&msg.content)
        .bind(&msg.tool_calls_json)
        .bind(&msg.tool_call_id)
        .bind(&msg.artifact_json)
        .bind(msg.created_at.to_rfc3339())
        .execute(&mut **tx)
        .await
        .map_err(db_err)?;
    }
    Ok(max.unwrap_or(0) + 1)
}

/// 批量追加（单事务；调用方组装行后一次提交，失败整体回滚）。
pub async fn append_ai_messages_bulk(db: &SqlitePool, msgs: &[AiMessageRow]) -> Result<i64> {
    let mut tx = db.begin().await.map_err(db_err)?;
    let first_seq = insert_messages_tx(&mut tx, msgs).await?;
    tx.commit().await.map_err(db_err)?;
    Ok(first_seq)
}

/// 会话消息默认页大小（首次打开 / 上滑加载历史 / 增量拉取共用）。
pub const AI_MESSAGE_PAGE_DEFAULT_LIMIT: i64 = 50;
/// 单页上限，避免异常 limit 一次拉回整段历史。
pub const AI_MESSAGE_PAGE_MAX_LIMIT: i64 = 200;

/// 会话消息 seq 游标分页（长会话治理：`after_seq` 之后最多 limit 条，升序）。
/// `after_seq = 0` 等价于从头取。全量 [`list_ai_messages`] 保留（LLM 上下文
/// 组装语义需要全量），前端历史渲染走本接口。
pub async fn list_ai_messages_after(
    db: &SqlitePool,
    session_id: Uuid,
    after_seq: i64,
    limit: i64,
) -> Result<Vec<AiMessageRow>> {
    let rows: Vec<AiMessageTuple> = sqlx::query_as(
        "SELECT id, seq, role, content, tool_calls_json, tool_call_id, artifact_json, created_at
         FROM ai_messages WHERE session_id = ? AND seq > ? ORDER BY seq ASC LIMIT ?",
    )
    .bind(session_id.to_string())
    .bind(after_seq)
    .bind(limit)
    .fetch_all(db)
    .await
    .map_err(db_err)?;
    rows.into_iter()
        .map(
            |(id, seq, role, content, calls, call_id, artifact, created)| {
                Ok(AiMessageRow {
                    id: Uuid::parse_str(&id).map_err(uuid_err)?,
                    session_id,
                    seq,
                    role,
                    content,
                    tool_calls_json: calls,
                    tool_call_id: call_id,
                    artifact_json: artifact,
                    created_at: DateTime::parse_from_rfc3339(&created)
                        .map_err(ts_err)?
                        .with_timezone(&Utc),
                })
            },
        )
        .collect()
}

/// 历史分页：取 `before_seq` 之前（不含）的最近 limit 条，最终按 seq 升序返回。
///
/// 走 `(session_id, seq)` 复合索引倒序扫描 + LIMIT，避免 OFFSET 在超长会话里
/// 先跳过大量行。
pub async fn list_ai_messages_before(
    db: &SqlitePool,
    session_id: Uuid,
    before_seq: i64,
    limit: i64,
) -> Result<Vec<AiMessageRow>> {
    let timer = PerfTimer::start("sqlite.ai_messages.page_before");
    let rows: Vec<AiMessageTuple> = sqlx::query_as(
        "SELECT id, seq, role, content, tool_calls_json, tool_call_id, artifact_json, created_at
         FROM ai_messages WHERE session_id = ? AND seq < ? ORDER BY seq DESC LIMIT ?",
    )
    .bind(session_id.to_string())
    .bind(before_seq)
    .bind(limit.max(1))
    .fetch_all(db)
    .await
    .map_err(db_err)?;
    let mut out: Vec<AiMessageRow> = rows
        .into_iter()
        .map(
            |(id, seq, role, content, calls, call_id, artifact, created)| {
                Ok(AiMessageRow {
                    id: Uuid::parse_str(&id).map_err(uuid_err)?,
                    session_id,
                    seq,
                    role,
                    content,
                    tool_calls_json: calls,
                    tool_call_id: call_id,
                    artifact_json: artifact,
                    created_at: DateTime::parse_from_rfc3339(&created)
                        .map_err(ts_err)?
                        .with_timezone(&Utc),
                })
            },
        )
        .collect::<Result<Vec<_>>>()?;
    out.reverse();
    timer.with_rows(out.len()).finish();
    Ok(out)
}

/// 最新一页消息（缺省首次加载），内部等价于 `before_seq = i64::MAX`。
pub async fn list_ai_messages_latest(
    db: &SqlitePool,
    session_id: Uuid,
    limit: i64,
) -> Result<Vec<AiMessageRow>> {
    list_ai_messages_before(db, session_id, i64::MAX, limit).await
}

/// 会话消息（seq 升序）。
pub async fn list_ai_messages(db: &SqlitePool, session_id: Uuid) -> Result<Vec<AiMessageRow>> {
    let rows: Vec<AiMessageTuple> = sqlx::query_as(
        "SELECT id, seq, role, content, tool_calls_json, tool_call_id, artifact_json, created_at
             FROM ai_messages WHERE session_id = ? ORDER BY seq",
    )
    .bind(session_id.to_string())
    .fetch_all(db)
    .await
    .map_err(db_err)?;
    rows.into_iter()
        .map(
            |(id, seq, role, content, calls, call_id, artifact, created)| {
                Ok(AiMessageRow {
                    id: Uuid::parse_str(&id).map_err(uuid_err)?,
                    session_id,
                    seq,
                    role,
                    content,
                    tool_calls_json: calls,
                    tool_call_id: call_id,
                    artifact_json: artifact,
                    created_at: DateTime::parse_from_rfc3339(&created)
                        .map_err(ts_err)?
                        .with_timezone(&Utc),
                })
            },
        )
        .collect()
}

fn uuid_err(e: uuid::Error) -> AppError {
    AppError::Database(format!("UUID 解析失败：{e}"))
}

fn ts_err(e: chrono::ParseError) -> AppError {
    AppError::Database(format!("时间戳解析失败：{e}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::memory_pool;

    async fn session(db: &SqlitePool) -> AiSession {
        let s = AiSession {
            id: Uuid::new_v4(),
            project_id: Uuid::new_v4(),
            title: "测试会话".into(),
            created_at: Utc::now(),
            updated_at: Utc::now(),
        };
        create_ai_session(db, &s).await.unwrap();
        s
    }

    #[tokio::test]
    async fn session_and_messages_roundtrip() {
        let db = memory_pool().await.unwrap();
        let s = session(&db).await;
        let list = list_ai_sessions(&db, s.project_id).await.unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].title, "测试会话");

        let m1 = AiMessageRow {
            id: Uuid::new_v4(),
            session_id: s.id,
            seq: 0,
            role: "user".into(),
            content: Some("帮我测下单链路".into()),
            tool_calls_json: None,
            tool_call_id: None,
            artifact_json: None,
            created_at: Utc::now(),
        };
        let seq1 = append_ai_message(&db, &m1).await.unwrap();
        assert_eq!(seq1, 1);
        let m2 = AiMessageRow {
            id: Uuid::new_v4(),
            role: "tool".into(),
            tool_call_id: Some("call_1".into()),
            content: Some("{\"ok\":true}".into()),
            ..m1.clone()
        };
        let seq2 = append_ai_message(&db, &m2).await.unwrap();
        assert_eq!(seq2, 2);

        let msgs = list_ai_messages(&db, s.id).await.unwrap();
        assert_eq!(msgs.len(), 2);
        assert_eq!(msgs[0].content.as_deref(), Some("帮我测下单链路"));
        assert_eq!(msgs[1].tool_call_id.as_deref(), Some("call_1"));

        // 删除会话级联清消息。
        delete_ai_session(&db, s.id).await.unwrap();
        assert!(list_ai_messages(&db, s.id).await.unwrap().is_empty());
        assert!(list_ai_sessions(&db, s.project_id)
            .await
            .unwrap()
            .is_empty());
    }

    #[tokio::test]
    async fn touch_updates_title() {
        let db = memory_pool().await.unwrap();
        let s = session(&db).await;
        touch_ai_session(&db, s.id, Some("新标题")).await.unwrap();
        let list = list_ai_sessions(&db, s.project_id).await.unwrap();
        assert_eq!(list[0].title, "新标题");
    }

    #[tokio::test]
    async fn long_session_pages_latest_before_and_after_without_offset() {
        let db = memory_pool().await.unwrap();
        let s = session(&db).await;
        let rows: Vec<AiMessageRow> = (1..=5000)
            .map(|i| AiMessageRow {
                id: Uuid::new_v4(),
                session_id: s.id,
                seq: 0,
                role: if i % 2 == 0 { "assistant" } else { "user" }.into(),
                content: Some(format!("message {i}")),
                tool_calls_json: None,
                tool_call_id: None,
                artifact_json: None,
                created_at: Utc::now(),
            })
            .collect();
        append_ai_messages_bulk(&db, &rows).await.unwrap();

        let latest = list_ai_messages_latest(&db, s.id, AI_MESSAGE_PAGE_DEFAULT_LIMIT)
            .await
            .unwrap();
        assert_eq!(latest.len(), 50);
        assert_eq!(latest.first().unwrap().seq, 4951);
        assert_eq!(latest.last().unwrap().seq, 5000);
        assert!(latest.windows(2).all(|w| w[0].seq < w[1].seq));

        let older = list_ai_messages_before(&db, s.id, latest[0].seq, 50)
            .await
            .unwrap();
        assert_eq!(older.len(), 50);
        assert_eq!(older.first().unwrap().seq, 4901);
        assert_eq!(older.last().unwrap().seq, 4950);
        assert!(older.windows(2).all(|w| w[0].seq < w[1].seq));

        let after = list_ai_messages_after(&db, s.id, older.last().unwrap().seq, 50)
            .await
            .unwrap();
        assert_eq!(after.len(), 50);
        assert_eq!(after.first().unwrap().seq, 4951);
        assert_eq!(after.last().unwrap().seq, 5000);

        let beyond_oldest = list_ai_messages_before(&db, s.id, 1, 50).await.unwrap();
        assert!(beyond_oldest.is_empty());
    }
}
