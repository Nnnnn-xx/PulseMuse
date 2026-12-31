use rusqlite::{Connection, OptionalExtension};
use serde_json::{json, Value};

use crate::util::{new_sync_id, now_ts, required};

pub struct MessageRow {
    pub id: i64,
    pub role: String,
    pub content: String,
    pub is_opening: bool,
    pub has_control: bool,
    pub control: String,
    pub created_at: i64,
}

impl MessageRow {
    pub fn to_json(&self) -> Value {
        let control: Value = serde_json::from_str(&self.control).unwrap_or_else(|_| json!([]));
        json!({
            "id": self.id,
            "role": self.role,
            "content": self.content,
            "is_opening": self.is_opening,
            "has_control": self.has_control,
            "control": control,
            "created_at": self.created_at,
        })
    }
}

pub struct SessionContext {
    pub persona: String,
    pub worldbook: Option<String>,
    pub user_card_name: Option<String>,
    pub user_card: Option<String>,
}

/// 为旧数据库中的会话补齐同步标识。
pub fn populate_missing_session_sync_ids(conn: &Connection) -> Result<(), String> {
    let rows: Vec<i64> = conn
        .prepare("SELECT id FROM sessions WHERE sync_id = ''")
        .and_then(|mut stmt| {
            stmt.query_map([], |row| row.get(0))?
                .collect::<rusqlite::Result<Vec<_>>>()
        })
        .map_err(|e| format!("读取会话同步标识失败：{e}"))?;
    for id in rows {
        conn.execute(
            "UPDATE sessions SET sync_id = ?1 WHERE id = ?2",
            rusqlite::params![new_sync_id(), id],
        )
        .map_err(|e| format!("写入会话同步标识失败：{e}"))?;
    }
    Ok(())
}

/// 同步引擎在独立打开数据库时确保会话、消息表与同步标识存在。
pub fn ensure_session_schema(conn: &Connection) -> Result<(), String> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS sessions (
             id INTEGER PRIMARY KEY AUTOINCREMENT,
             sync_id TEXT NOT NULL DEFAULT '',
             name TEXT NOT NULL,
             persona_id INTEGER NOT NULL REFERENCES personas(id) ON DELETE RESTRICT,
             worldbook_id INTEGER REFERENCES worldbooks(id) ON DELETE RESTRICT,
             user_card_id INTEGER REFERENCES user_cards(id) ON DELETE RESTRICT,
             created_at INTEGER NOT NULL,
             updated_at INTEGER NOT NULL
         );
         CREATE TABLE IF NOT EXISTS messages (
             id INTEGER PRIMARY KEY AUTOINCREMENT,
             session_id INTEGER NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
             role TEXT NOT NULL CHECK (role IN ('user', 'assistant')),
             content TEXT NOT NULL,
             is_opening INTEGER NOT NULL DEFAULT 0,
             has_control INTEGER NOT NULL DEFAULT 0,
             control TEXT NOT NULL DEFAULT '[]',
             created_at INTEGER NOT NULL,
             updated_at INTEGER NOT NULL
         );
         CREATE INDEX IF NOT EXISTS idx_messages_session ON messages(session_id, id);",
    )
    .map_err(|e| format!("初始化会话同步表失败：{e}"))?;
    crate::ai::ensure_column(
        conn,
        "sessions",
        "sync_id",
        "sync_id TEXT NOT NULL DEFAULT ''",
    )?;
    crate::ai::ensure_column(
        conn,
        "sessions",
        "user_card_id",
        "user_card_id INTEGER REFERENCES user_cards(id) ON DELETE RESTRICT",
    )?;
    crate::ai::ensure_column(
        conn,
        "messages",
        "is_opening",
        "is_opening INTEGER NOT NULL DEFAULT 0",
    )?;
    crate::ai::ensure_column(
        conn,
        "messages",
        "has_control",
        "has_control INTEGER NOT NULL DEFAULT 0",
    )?;
    crate::ai::ensure_column(
        conn,
        "messages",
        "control",
        "control TEXT NOT NULL DEFAULT '[]'",
    )?;
    populate_missing_session_sync_ids(conn)?;
    Ok(())
}

pub fn ensure_session_exists(conn: &Connection, session_id: i64) -> Result<(), String> {
    let exists: Option<i64> = conn
        .query_row("SELECT id FROM sessions WHERE id = ?1", [session_id], |row| {
            row.get(0)
        })
        .optional()
        .map_err(|e| format!("读取会话失败：{e}"))?;
    if exists.is_none() {
        return Err("会话不存在".into());
    }
    Ok(())
}

pub fn create_session(
    conn: &Connection,
    name: Option<&str>,
    persona_id: i64,
    worldbook_id: Option<i64>,
    user_card_id: Option<i64>,
) -> Result<i64, String> {
    let session_name = name
        .map(str::trim)
        .filter(|n| !n.is_empty())
        .unwrap_or("新会话")
        .to_string();
    let persona_opening: Option<String> = conn
        .query_row(
            "SELECT opening FROM personas WHERE id = ?1",
            [persona_id],
            |row| row.get(0),
        )
        .optional()
        .map_err(|e| format!("检查人设失败：{e}"))?;
    let Some(persona_opening) = persona_opening else {
        return Err("请选择有效的人设".into());
    };
    if let Some(worldbook_id) = worldbook_id {
        let worldbook_exists: Option<i64> = conn
            .query_row(
                "SELECT id FROM worldbooks WHERE id = ?1",
                [worldbook_id],
                |row| row.get(0),
            )
            .optional()
            .map_err(|e| format!("检查世界书失败：{e}"))?;
        if worldbook_exists.is_none() {
            return Err("所选世界书不存在".into());
        }
    }
    let user_card_id = user_card_id.ok_or_else(|| "请选择有效的主角卡".to_string())?;
    let user_card_exists: Option<i64> = conn
        .query_row(
            "SELECT id FROM user_cards WHERE id = ?1",
            [user_card_id],
            |row| row.get(0),
        )
        .optional()
        .map_err(|e| format!("检查主角卡失败：{e}"))?;
    if user_card_exists.is_none() {
        return Err("所选主角卡不存在".into());
    }
    conn.execute(
        "INSERT INTO sessions (sync_id, name, persona_id, worldbook_id, user_card_id, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?6)",
        rusqlite::params![
            new_sync_id(),
            session_name,
            persona_id,
            worldbook_id,
            user_card_id,
            now_ts()
        ],
    )
    .map_err(|e| format!("保存会话失败：{e}"))?;
    let session_id = conn.last_insert_rowid();
    let opening = persona_opening.trim();
    if !opening.is_empty() {
        insert_opening_message(conn, session_id, opening)?;
    }
    Ok(session_id)
}

pub fn rename_session(conn: &Connection, id: i64, name: &str) -> Result<(), String> {
    let name = required(name, "会话名称不能为空")?;
    let changed = conn
        .execute(
            "UPDATE sessions SET name = ?1, updated_at = ?2 WHERE id = ?3",
            rusqlite::params![name, now_ts(), id],
        )
        .map_err(|e| format!("重命名会话失败：{e}"))?;
    if changed == 0 {
        return Err("会话不存在".into());
    }
    Ok(())
}

pub fn delete_session(conn: &Connection, id: i64) -> Result<(), String> {
    let tx = conn
        .unchecked_transaction()
        .map_err(|e| format!("删除会话失败：{e}"))?;
    // 外键已设 ON DELETE CASCADE；显式清理消息与记忆表，兼容旧库或外键未生效的连接。
    for table in [
        "memory_rows",
        "memory_table_settings",
        "memory_counters",
        "memory_schedule_state",
    ] {
        tx.execute(&format!("DELETE FROM {table} WHERE session_id = ?1"), [id])
            .map_err(|e| format!("删除会话记忆表失败：{e}"))?;
    }
    tx.execute("DELETE FROM messages WHERE session_id = ?1", [id])
        .map_err(|e| format!("删除会话消息失败：{e}"))?;
    let changed = tx
        .execute("DELETE FROM sessions WHERE id = ?1", [id])
        .map_err(|e| format!("删除会话失败：{e}"))?;
    if changed == 0 {
        return Err("会话不存在".into());
    }
    tx.commit().map_err(|e| format!("删除会话失败：{e}"))?;
    Ok(())
}

pub fn messages(conn: &Connection, session_id: i64) -> Result<Value, String> {
    ensure_session_exists(conn, session_id)?;
    let rows = load_messages(conn, session_id)?;
    Ok(json!({
        "session_id": session_id,
        "messages": rows.iter().map(MessageRow::to_json).collect::<Vec<_>>(),
    }))
}

pub fn session_context(conn: &Connection, session_id: i64) -> Result<SessionContext, String> {
    let row = conn
        .query_row(
            "SELECT p.content, w.content, uc.name, uc.content
             FROM sessions s
             JOIN personas p ON p.id = s.persona_id
             LEFT JOIN worldbooks w ON w.id = s.worldbook_id
             LEFT JOIN user_cards uc ON uc.id = s.user_card_id
             WHERE s.id = ?1",
            [session_id],
            |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, Option<String>>(1)?,
                    row.get::<_, Option<String>>(2)?,
                    row.get::<_, Option<String>>(3)?,
                ))
            },
        )
        .optional()
        .map_err(|e| format!("读取会话失败：{e}"))?;
    let Some((persona, worldbook, user_card_name, user_card)) = row else {
        return Err("会话不存在".into());
    };
    let persona = persona.trim().to_string();
    if persona.is_empty() {
        return Err("会话的人设内容为空，请先在设置中填写人设".into());
    }
    Ok(SessionContext {
        persona,
        worldbook: worldbook
            .map(|content| content.trim().to_string())
            .filter(|content| !content.is_empty()),
        user_card_name: user_card_name
            .map(|name| name.trim().to_string())
            .filter(|name| !name.is_empty()),
        user_card: user_card
            .map(|content| content.trim().to_string())
            .filter(|content| !content.is_empty()),
    })
}

pub fn load_messages(conn: &Connection, session_id: i64) -> Result<Vec<MessageRow>, String> {
    conn.prepare(
        "SELECT id, role, content, is_opening, has_control, control, created_at
         FROM messages WHERE session_id = ?1 ORDER BY id ASC",
    )
    .and_then(|mut stmt| {
        stmt.query_map([session_id], |row| {
            Ok(MessageRow {
                id: row.get(0)?,
                role: row.get(1)?,
                content: row.get(2)?,
                is_opening: row.get::<_, i64>(3)? != 0,
                has_control: row.get::<_, i64>(4)? != 0,
                control: row.get(5)?,
                created_at: row.get(6)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()
    })
    .map_err(|e| format!("读取消息失败：{e}"))
}

pub fn insert_message(
    conn: &Connection,
    session_id: i64,
    role: &str,
    content: &str,
) -> Result<i64, String> {
    insert_message_with_kind(conn, session_id, role, content, false, false, &[])
}

pub fn insert_message_with_control(
    conn: &Connection,
    session_id: i64,
    role: &str,
    content: &str,
    has_control: bool,
    controls: &[Value],
) -> Result<i64, String> {
    insert_message_with_kind(conn, session_id, role, content, false, has_control, controls)
}

pub fn insert_opening_message(
    conn: &Connection,
    session_id: i64,
    content: &str,
) -> Result<i64, String> {
    insert_message_with_kind(conn, session_id, "assistant", content, true, false, &[])
}

fn insert_message_with_kind(
    conn: &Connection,
    session_id: i64,
    role: &str,
    content: &str,
    is_opening: bool,
    has_control: bool,
    controls: &[Value],
) -> Result<i64, String> {
    let ts = now_ts();
    let control = serde_json::to_string(controls).unwrap_or_else(|_| "[]".into());
    conn.execute(
        "INSERT INTO messages (session_id, role, content, is_opening, has_control, control, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?7)",
        rusqlite::params![
            session_id,
            role,
            content,
            if is_opening { 1 } else { 0 },
            if has_control { 1 } else { 0 },
            control,
            ts
        ],
    )
    .map_err(|e| format!("保存消息失败：{e}"))?;
    Ok(conn.last_insert_rowid())
}

pub fn delete_message(conn: &Connection, message_id: i64) -> Result<(), String> {
    conn.execute("DELETE FROM messages WHERE id = ?1", [message_id])
        .map_err(|e| format!("回滚消息失败：{e}"))?;
    Ok(())
}

pub fn update_message_content(
    conn: &Connection,
    message_id: i64,
    content: &str,
) -> Result<(), String> {
    let changed = conn
        .execute(
            "UPDATE messages SET content = ?1, updated_at = ?2 WHERE id = ?3",
            rusqlite::params![content, now_ts(), message_id],
        )
        .map_err(|e| format!("更新消息失败：{e}"))?;
    if changed == 0 {
        return Err("消息不存在".into());
    }
    Ok(())
}

pub fn update_message_control(
    conn: &Connection,
    message_id: i64,
    has_control: bool,
    controls: &[Value],
) -> Result<(), String> {
    let control = serde_json::to_string(controls).unwrap_or_else(|_| "[]".into());
    let changed = conn
        .execute(
            "UPDATE messages SET has_control = ?1, control = ?2, updated_at = ?3 WHERE id = ?4",
            rusqlite::params![if has_control { 1 } else { 0 }, control, now_ts(), message_id],
        )
        .map_err(|e| format!("更新消息失败：{e}"))?;
    if changed == 0 {
        return Err("消息不存在".into());
    }
    Ok(())
}
