//! 会话记录（Session Record）的序列化、落库与冲突副本。
//! 一条会话记录包含会话元数据、消息、记忆表，以及内嵌的人设卡/主角卡/世界书快照。

use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::cards::{self, CardKind, CardRecord};
use crate::sessions;
use crate::util::{new_sync_id, now_ts};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CardSnapshot {
    pub sync_id: String,
    pub name: String,
    pub content: String,
    #[serde(default)]
    pub opening: String,
    #[serde(default)]
    pub updated_at: i64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MessageSnapshot {
    pub role: String,
    pub content: String,
    #[serde(default)]
    pub is_opening: bool,
    #[serde(default)]
    pub has_control: bool,
    #[serde(default)]
    pub control: Vec<Value>,
    pub created_at: i64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MemoryRowSnapshot {
    pub table_id: String,
    pub row_id: i64,
    pub data: Value,
    pub updated_at: i64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MemorySettingSnapshot {
    pub table_id: String,
    pub injection_mode: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MemoryCounterSnapshot {
    pub table_id: String,
    pub last_row_id: i64,
    pub last_code: i64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ScheduleSnapshot {
    pub state: String,
    pub processed_layers: i64,
    pub last_error: Option<String>,
    pub last_request_id: Option<String>,
    pub last_summary: Option<Value>,
    pub last_updated_at: Option<i64>,
    pub retry_count: i64,
    pub skipped_count: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct MemorySnapshot {
    #[serde(default)]
    pub rows: Vec<MemoryRowSnapshot>,
    #[serde(default)]
    pub settings: Vec<MemorySettingSnapshot>,
    #[serde(default)]
    pub counters: Vec<MemoryCounterSnapshot>,
    #[serde(default)]
    pub schedule: Option<ScheduleSnapshot>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SessionRecord {
    pub sync_id: String,
    pub name: String,
    pub created_at: i64,
    pub updated_at: i64,
    pub persona: CardSnapshot,
    #[serde(default)]
    pub worldbook: Option<CardSnapshot>,
    #[serde(default)]
    pub user_card: Option<CardSnapshot>,
    #[serde(default)]
    pub messages: Vec<MessageSnapshot>,
    #[serde(default)]
    pub memory: MemorySnapshot,
}

/// 同步引擎在独立打开数据库时确保会话、卡片、记忆表与调度表存在。
pub fn ensure_sync_schema(conn: &Connection) -> Result<(), String> {
    cards::ensure_card_schema(conn)?;
    sessions::ensure_session_schema(conn)?;
    crate::memory::init_schema(conn)?;
    crate::ai::memory_schedule::init_schedule_schema(conn)?;
    Ok(())
}

fn card_table(kind: CardKind) -> &'static str {
    match kind {
        CardKind::Persona => "personas",
        CardKind::Worldbook => "worldbooks",
        CardKind::UserCard => "user_cards",
    }
}

fn ensure_card_snapshot(
    conn: &Connection,
    kind: CardKind,
    snapshot: &CardSnapshot,
) -> Result<(), String> {
    let table = card_table(kind);
    let existing: Option<i64> = conn
        .query_row(
            &format!("SELECT updated_at FROM {table} WHERE sync_id = ?1"),
            [&snapshot.sync_id],
            |row| row.get(0),
        )
        .optional()
        .map_err(|e| format!("查找同步卡片失败：{e}"))?;
    if let Some(local_updated_at) = existing {
        if local_updated_at >= snapshot.updated_at {
            return Ok(());
        }
    }
    let now = now_ts();
    let updated_at = if snapshot.updated_at > 0 {
        snapshot.updated_at
    } else {
        now
    };
    let record = CardRecord {
        sync_id: snapshot.sync_id.clone(),
        name: snapshot.name.clone(),
        content: snapshot.content.clone(),
        opening: snapshot.opening.clone(),
        created_at: updated_at,
        updated_at,
    };
    cards::upsert_card_from_sync(conn, kind, &record)
}

fn load_messages(conn: &Connection, session_id: i64) -> Result<Vec<MessageSnapshot>, String> {
    conn.prepare(
        "SELECT role, content, is_opening, has_control, control, created_at
         FROM messages WHERE session_id = ?1 ORDER BY id ASC",
    )
    .and_then(|mut stmt| {
        stmt.query_map([session_id], |row| {
            let control_text: String = row.get(4)?;
            let control =
                serde_json::from_str::<Vec<Value>>(&control_text).unwrap_or_default();
            Ok(MessageSnapshot {
                role: row.get(0)?,
                content: row.get(1)?,
                is_opening: row.get::<_, i64>(2)? != 0,
                has_control: row.get::<_, i64>(3)? != 0,
                control,
                created_at: row.get(5)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()
    })
    .map_err(|e| format!("读取会话消息失败：{e}"))
}

fn load_memory(conn: &Connection, session_id: i64) -> Result<MemorySnapshot, String> {
    let rows = conn
        .prepare(
            "SELECT table_id, row_id, data, updated_at FROM memory_rows
             WHERE session_id = ?1 ORDER BY table_id ASC, row_id ASC",
        )
        .and_then(|mut stmt| {
            stmt.query_map([session_id], |row| {
                let table_id: String = row.get(0)?;
                let row_id: i64 = row.get(1)?;
                let data_text: String = row.get(2)?;
                let updated_at: i64 = row.get(3)?;
                Ok((table_id, row_id, data_text, updated_at))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()
        })
        .map_err(|e| format!("读取会话记忆表失败：{e}"))?
        .into_iter()
        .map(|(table_id, row_id, data_text, updated_at)| {
            let data = serde_json::from_str(&data_text).unwrap_or(Value::String(data_text));
            Ok(MemoryRowSnapshot {
                table_id,
                row_id,
                data,
                updated_at,
            })
        })
        .collect::<Result<Vec<_>, String>>()?;

    let settings = conn
        .prepare(
            "SELECT table_id, injection_mode FROM memory_table_settings
             WHERE session_id = ?1 ORDER BY table_id ASC",
        )
        .and_then(|mut stmt| {
            stmt.query_map([session_id], |row| {
                Ok(MemorySettingSnapshot {
                    table_id: row.get(0)?,
                    injection_mode: row.get(1)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()
        })
        .map_err(|e| format!("读取会话记忆表设置失败：{e}"))?;

    let counters = conn
        .prepare(
            "SELECT table_id, last_row_id, last_code FROM memory_counters
             WHERE session_id = ?1 ORDER BY table_id ASC",
        )
        .and_then(|mut stmt| {
            stmt.query_map([session_id], |row| {
                Ok(MemoryCounterSnapshot {
                    table_id: row.get(0)?,
                    last_row_id: row.get(1)?,
                    last_code: row.get(2)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()
        })
        .map_err(|e| format!("读取会话记忆表计数器失败：{e}"))?;

    let schedule = conn
        .query_row(
            "SELECT state, processed_layers, last_error, last_request_id, last_summary,
                    last_updated_at, retry_count, skipped_count
             FROM memory_schedule_state WHERE session_id = ?1",
            [session_id],
            |row| {
                let summary_text: Option<String> = row.get(4)?;
                Ok(ScheduleSnapshot {
                    state: row.get(0)?,
                    processed_layers: row.get(1)?,
                    last_error: row.get(2)?,
                    last_request_id: row.get(3)?,
                    last_summary: summary_text.and_then(|text| serde_json::from_str(&text).ok()),
                    last_updated_at: row.get(5)?,
                    retry_count: row.get(6)?,
                    skipped_count: row.get(7)?,
                })
            },
        )
        .optional()
        .map_err(|e| format!("读取会话记忆调度状态失败：{e}"))?;

    Ok(MemorySnapshot {
        rows,
        settings,
        counters,
        schedule,
    })
}

pub fn list_sessions_for_sync(conn: &Connection) -> Result<Vec<SessionRecord>, String> {
    let base_rows = conn
        .prepare(
            "SELECT s.id, s.sync_id, s.name, s.created_at, s.updated_at,
                    p.sync_id, p.name, p.content, p.opening, p.updated_at,
                    w.sync_id, w.name, w.content, w.updated_at,
                    uc.sync_id, uc.name, uc.content, uc.updated_at
             FROM sessions s
             JOIN personas p ON p.id = s.persona_id
             LEFT JOIN worldbooks w ON w.id = s.worldbook_id
             LEFT JOIN user_cards uc ON uc.id = s.user_card_id
             ORDER BY s.id ASC",
        )
        .and_then(|mut stmt| {
            stmt.query_map([], |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, i64>(3)?,
                    row.get::<_, i64>(4)?,
                    CardSnapshot {
                        sync_id: row.get(5)?,
                        name: row.get(6)?,
                        content: row.get(7)?,
                        opening: row.get(8)?,
                        updated_at: row.get(9)?,
                    },
                    row.get::<_, Option<String>>(10)?,
                    row.get::<_, Option<String>>(11)?,
                    row.get::<_, Option<String>>(12)?,
                    row.get::<_, Option<i64>>(13)?,
                    row.get::<_, Option<String>>(14)?,
                    row.get::<_, Option<String>>(15)?,
                    row.get::<_, Option<String>>(16)?,
                    row.get::<_, Option<i64>>(17)?,
                ))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()
        })
        .map_err(|e| format!("读取会话同步数据失败：{e}"))?;

    let mut records = Vec::with_capacity(base_rows.len());
    for (
        session_id,
        sync_id,
        name,
        created_at,
        updated_at,
        persona,
        worldbook_sync_id,
        worldbook_name,
        worldbook_content,
        worldbook_updated_at,
        user_card_sync_id,
        user_card_name,
        user_card_content,
        user_card_updated_at,
    ) in base_rows
    {
        let worldbook = match (worldbook_sync_id, worldbook_name, worldbook_content) {
            (Some(sync_id), Some(name), Some(content)) => Some(CardSnapshot {
                sync_id,
                name,
                content,
                opening: String::new(),
                updated_at: worldbook_updated_at.unwrap_or(0),
            }),
            _ => None,
        };
        let user_card = match (user_card_sync_id, user_card_name, user_card_content) {
            (Some(sync_id), Some(name), Some(content)) => Some(CardSnapshot {
                sync_id,
                name,
                content,
                opening: String::new(),
                updated_at: user_card_updated_at.unwrap_or(0),
            }),
            _ => None,
        };
        records.push(SessionRecord {
            sync_id,
            name,
            created_at,
            updated_at,
            persona,
            worldbook,
            user_card,
            messages: load_messages(conn, session_id)?,
            memory: load_memory(conn, session_id)?,
        });
    }
    Ok(records)
}

pub fn session_to_value(record: &SessionRecord) -> Result<Value, String> {
    serde_json::to_value(record).map_err(|e| format!("序列化会话记录失败：{e}"))
}

fn validate_card_snapshot(snapshot: &CardSnapshot, label: &str) -> Result<(), String> {
    if snapshot.sync_id.trim().is_empty() {
        return Err(format!("会话记录内嵌{label}缺少 sync_id"));
    }
    if snapshot.name.trim().is_empty() || snapshot.content.trim().is_empty() {
        return Err(format!("会话记录内嵌{label}名称或内容为空"));
    }
    Ok(())
}

pub fn value_to_session(value: &Value) -> Result<SessionRecord, String> {
    let record: SessionRecord = serde_json::from_value(value.clone())
        .map_err(|_| "同步会话记录内容无效".to_string())?;
    if record.sync_id.trim().is_empty() {
        return Err("同步会话记录缺少 sync_id".into());
    }
    if record.name.trim().is_empty() {
        return Err("同步会话记录名称不能为空".into());
    }
    validate_card_snapshot(&record.persona, "人设")?;
    if let Some(worldbook) = &record.worldbook {
        validate_card_snapshot(worldbook, "世界书")?;
    }
    if let Some(user_card) = &record.user_card {
        validate_card_snapshot(user_card, "主角卡")?;
    }
    for message in &record.messages {
        if message.role != "user" && message.role != "assistant" {
            return Err("同步会话记录包含无效消息角色".into());
        }
    }
    Ok(record)
}

/// 合并比较只关注会话内容，忽略各端写入时间戳。
pub fn session_content_key(value: &Value) -> Value {
    let Ok(record) = serde_json::from_value::<SessionRecord>(value.clone()) else {
        return value.clone();
    };
    let card_key = |card: &CardSnapshot| {
        json!({
            "sync_id": card.sync_id,
            "name": card.name,
            "content": card.content,
            "opening": card.opening,
        })
    };
    let rows: Vec<Value> = record
        .memory
        .rows
        .iter()
        .map(|row| {
            json!({
                "table_id": row.table_id,
                "row_id": row.row_id,
                "data": row.data,
            })
        })
        .collect();
    let schedule = record.memory.schedule.as_ref().map(|schedule| {
        json!({
            "state": schedule.state,
            "processed_layers": schedule.processed_layers,
            "last_error": schedule.last_error,
            "last_request_id": schedule.last_request_id,
            "last_summary": schedule.last_summary,
            "retry_count": schedule.retry_count,
            "skipped_count": schedule.skipped_count,
        })
    });
    json!({
        "sync_id": record.sync_id,
        "name": record.name,
        "created_at": record.created_at,
        "persona": card_key(&record.persona),
        "worldbook": record.worldbook.as_ref().map(card_key),
        "user_card": record.user_card.as_ref().map(card_key),
        "messages": record.messages,
        "memory": {
            "rows": rows,
            "settings": record.memory.settings,
            "counters": record.memory.counters,
            "schedule": schedule,
        },
    })
}

pub fn apply_session_record(conn: &Connection, record: &SessionRecord) -> Result<(), String> {
    ensure_card_snapshot(conn, CardKind::Persona, &record.persona)?;
    if let Some(worldbook) = &record.worldbook {
        ensure_card_snapshot(conn, CardKind::Worldbook, worldbook)?;
    }
    if let Some(user_card) = &record.user_card {
        ensure_card_snapshot(conn, CardKind::UserCard, user_card)?;
    }

    let persona_id: i64 = conn
        .query_row(
            "SELECT id FROM personas WHERE sync_id = ?1",
            [&record.persona.sync_id],
            |row| row.get(0),
        )
        .map_err(|e| format!("查找会话人设失败：{e}"))?;
    let worldbook_id: Option<i64> = match &record.worldbook {
        Some(worldbook) => Some(
            conn.query_row(
                "SELECT id FROM worldbooks WHERE sync_id = ?1",
                [&worldbook.sync_id],
                |row| row.get(0),
            )
            .map_err(|e| format!("查找会话世界书失败：{e}"))?,
        ),
        None => None,
    };
    let user_card_id: Option<i64> = match &record.user_card {
        Some(user_card) => Some(
            conn.query_row(
                "SELECT id FROM user_cards WHERE sync_id = ?1",
                [&user_card.sync_id],
                |row| row.get(0),
            )
            .map_err(|e| format!("查找会话主角卡失败：{e}"))?,
        ),
        None => None,
    };

    let tx = conn
        .unchecked_transaction()
        .map_err(|e| format!("写入会话记录失败：{e}"))?;
    let existing: Option<i64> = tx
        .query_row(
            "SELECT id FROM sessions WHERE sync_id = ?1",
            [&record.sync_id],
            |row| row.get(0),
        )
        .optional()
        .map_err(|e| format!("查找会话同步数据失败：{e}"))?;
    let session_id = if let Some(id) = existing {
        tx.execute(
            "UPDATE sessions SET name = ?1, persona_id = ?2, worldbook_id = ?3,
                    user_card_id = ?4, created_at = ?5, updated_at = ?6
             WHERE id = ?7",
            params![
                record.name.trim(),
                persona_id,
                worldbook_id,
                user_card_id,
                record.created_at,
                record.updated_at,
                id
            ],
        )
        .map_err(|e| format!("更新会话同步数据失败：{e}"))?;
        id
    } else {
        tx.execute(
            "INSERT INTO sessions (sync_id, name, persona_id, worldbook_id, user_card_id, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                record.sync_id,
                record.name.trim(),
                persona_id,
                worldbook_id,
                user_card_id,
                record.created_at,
                record.updated_at
            ],
        )
        .map_err(|e| format!("保存会话同步数据失败：{e}"))?;
        tx.last_insert_rowid()
    };

    for table in [
        "messages",
        "memory_rows",
        "memory_table_settings",
        "memory_counters",
        "memory_schedule_state",
    ] {
        tx.execute(&format!("DELETE FROM {table} WHERE session_id = ?1"), [session_id])
            .map_err(|e| format!("清理会话同步数据失败：{e}"))?;
    }

    for message in &record.messages {
        let control = serde_json::to_string(&message.control).unwrap_or_else(|_| "[]".into());
        tx.execute(
            "INSERT INTO messages (session_id, role, content, is_opening, has_control, control, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?7)",
            params![
                session_id,
                message.role,
                message.content,
                if message.is_opening { 1 } else { 0 },
                if message.has_control { 1 } else { 0 },
                control,
                message.created_at
            ],
        )
        .map_err(|e| format!("保存会话消息失败：{e}"))?;
    }

    for row in &record.memory.rows {
        let data = serde_json::to_string(&row.data)
            .map_err(|e| format!("序列化记忆表行失败：{e}"))?;
        tx.execute(
            "INSERT INTO memory_rows (session_id, table_id, row_id, data, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![session_id, row.table_id, row.row_id, data, row.updated_at],
        )
        .map_err(|e| format!("保存会话记忆表行失败：{e}"))?;
    }
    for setting in &record.memory.settings {
        tx.execute(
            "INSERT INTO memory_table_settings (session_id, table_id, injection_mode)
             VALUES (?1, ?2, ?3)",
            params![session_id, setting.table_id, setting.injection_mode],
        )
        .map_err(|e| format!("保存会话记忆表设置失败：{e}"))?;
    }
    for counter in &record.memory.counters {
        tx.execute(
            "INSERT INTO memory_counters (session_id, table_id, last_row_id, last_code)
             VALUES (?1, ?2, ?3, ?4)",
            params![
                session_id,
                counter.table_id,
                counter.last_row_id,
                counter.last_code
            ],
        )
        .map_err(|e| format!("保存会话记忆表计数器失败：{e}"))?;
    }
    match &record.memory.schedule {
        Some(schedule) => {
            let summary = match &schedule.last_summary {
                Some(value) => Some(
                    serde_json::to_string(value)
                        .map_err(|e| format!("序列化记忆调度摘要失败：{e}"))?,
                ),
                None => None,
            };
            tx.execute(
                "INSERT INTO memory_schedule_state
                     (session_id, state, processed_layers, last_error, last_request_id,
                      last_summary, last_updated_at, retry_count, skipped_count)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                params![
                    session_id,
                    schedule.state,
                    schedule.processed_layers,
                    schedule.last_error,
                    schedule.last_request_id,
                    summary,
                    schedule.last_updated_at,
                    schedule.retry_count,
                    schedule.skipped_count
                ],
            )
            .map_err(|e| format!("保存会话记忆调度状态失败：{e}"))?;
        }
        None => {
            tx.execute(
                "INSERT INTO memory_schedule_state (session_id, state, processed_layers)
                 VALUES (?1, 'idle', 0)",
                [session_id],
            )
            .map_err(|e| format!("初始化会话记忆调度状态失败：{e}"))?;
        }
    }

    tx.commit()
        .map_err(|e| format!("写入会话记录失败：{e}"))
}

/// 按同步标识删除本地会话；不存在时视为已删除。
pub fn delete_session_by_sync_id(conn: &Connection, sync_id: &str) -> Result<bool, String> {
    let existing: Option<i64> = conn
        .query_row(
            "SELECT id FROM sessions WHERE sync_id = ?1",
            [sync_id],
            |row| row.get(0),
        )
        .optional()
        .map_err(|e| format!("查找会话同步数据失败：{e}"))?;
    if let Some(id) = existing {
        sessions::delete_session(conn, id)?;
    }
    Ok(true)
}

/// 为冲突内容创建一条新的本地会话副本，返回副本记录。
pub fn create_conflict_copy(
    conn: &Connection,
    record: &SessionRecord,
) -> Result<SessionRecord, String> {
    let now = now_ts();
    let copy = SessionRecord {
        sync_id: new_sync_id(),
        name: format!("{}（冲突副本 {}）", record.name.trim(), now),
        created_at: now,
        updated_at: now,
        persona: record.persona.clone(),
        worldbook: record.worldbook.clone(),
        user_card: record.user_card.clone(),
        messages: record.messages.clone(),
        memory: record.memory.clone(),
    };
    apply_session_record(conn, &copy)?;
    Ok(copy)
}
