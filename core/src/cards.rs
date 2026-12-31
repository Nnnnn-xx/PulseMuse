use rusqlite::{Connection, OptionalExtension};

use crate::util::{new_sync_id, now_ts, required};

/// 内置人设的固定同步标识，保证各设备首次生成的内置人设能合并为同一张卡。
pub const BUILTIN_PERSONA_SYNC_ID: &str = "builtin-persona";

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum CardKind {
    Persona,
    Worldbook,
    UserCard,
}

struct CardKindMeta {
    sync_item_name: &'static str,
    sync_dir: &'static str,
    table: &'static str,
    label: &'static str,
    ref_column: &'static str,
    has_opening: bool,
}

impl CardKind {
    fn meta(self) -> CardKindMeta {
        match self {
            Self::Persona => CardKindMeta {
                sync_item_name: "persona",
                sync_dir: "personas",
                table: "personas",
                label: "人设",
                ref_column: "persona_id",
                has_opening: true,
            },
            Self::Worldbook => CardKindMeta {
                sync_item_name: "worldbook",
                sync_dir: "worldbooks",
                table: "worldbooks",
                label: "世界书",
                ref_column: "worldbook_id",
                has_opening: false,
            },
            Self::UserCard => CardKindMeta {
                sync_item_name: "user_card",
                sync_dir: "user_cards",
                table: "user_cards",
                label: "主角卡",
                ref_column: "user_card_id",
                has_opening: false,
            },
        }
    }

    pub fn sync_item_name(self) -> &'static str {
        self.meta().sync_item_name
    }

    pub fn sync_dir(self) -> &'static str {
        self.meta().sync_dir
    }

    fn table(self) -> &'static str {
        self.meta().table
    }

    fn label(self) -> &'static str {
        self.meta().label
    }

    fn ref_column(self) -> &'static str {
        self.meta().ref_column
    }

}

fn insert_card_sql(meta: &CardKindMeta) -> String {
    if meta.has_opening {
        format!(
            "INSERT INTO {} (sync_id, name, content, opening, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5, ?5)",
            meta.table
        )
    } else {
        format!(
            "INSERT INTO {} (sync_id, name, content, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?4)",
            meta.table
        )
    }
}

fn update_card_sql(meta: &CardKindMeta) -> String {
    if meta.has_opening {
        format!(
            "UPDATE {} SET name = ?1, content = ?2, opening = ?3, updated_at = ?4 WHERE id = ?5",
            meta.table
        )
    } else {
        format!(
            "UPDATE {} SET name = ?1, content = ?2, updated_at = ?3 WHERE id = ?4",
            meta.table
        )
    }
}

fn select_cards_sql(meta: &CardKindMeta) -> String {
    if meta.has_opening {
        format!(
            "SELECT sync_id, name, content, opening, created_at, updated_at FROM {} ORDER BY id ASC",
            meta.table
        )
    } else {
        format!(
            "SELECT sync_id, name, content, '', created_at, updated_at FROM {} ORDER BY id ASC",
            meta.table
        )
    }
}

fn upsert_update_sql(meta: &CardKindMeta) -> String {
    if meta.has_opening {
        format!(
            "UPDATE {} SET name = ?1, content = ?2, opening = ?3, created_at = ?4, updated_at = ?5 WHERE id = ?6",
            meta.table
        )
    } else {
        format!(
            "UPDATE {} SET name = ?1, content = ?2, created_at = ?3, updated_at = ?4 WHERE id = ?5",
            meta.table
        )
    }
}

fn upsert_insert_sql(meta: &CardKindMeta) -> String {
    if meta.has_opening {
        format!(
            "INSERT INTO {} (sync_id, name, content, opening, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            meta.table
        )
    } else {
        format!(
            "INSERT INTO {} (sync_id, name, content, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5)",
            meta.table
        )
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CardRecord {
    pub sync_id: String,
    pub name: String,
    pub content: String,
    pub opening: String,
    pub created_at: i64,
    pub updated_at: i64,
}

fn create_card_with_opening(
    conn: &Connection,
    kind: CardKind,
    name: &str,
    content: &str,
    opening: Option<&str>,
) -> Result<(), String> {
    let name = required(name, &format!("{}名称不能为空", kind.label()))?;
    let content = required(content, &format!("{}内容不能为空", kind.label()))?;
    let sync_id = new_sync_id();
    let meta = kind.meta();
    let sql = insert_card_sql(&meta);
    let result = if meta.has_opening {
        let opening = opening.unwrap_or("").trim();
        conn.execute(&sql, rusqlite::params![sync_id, name, content, opening, now_ts()])
    } else {
        conn.execute(&sql, rusqlite::params![sync_id, name, content, now_ts()])
    };
    result.map_err(|e| format!("保存{}失败：{e}", kind.label()))?;
    Ok(())
}

fn create_card(conn: &Connection, kind: CardKind, name: &str, content: &str) -> Result<(), String> {
    create_card_with_opening(conn, kind, name, content, None)
}

fn update_card_with_opening(
    conn: &Connection,
    kind: CardKind,
    id: i64,
    name: &str,
    content: &str,
    opening: Option<&str>,
) -> Result<(), String> {
    let name = required(name, &format!("{}名称不能为空", kind.label()))?;
    let content = required(content, &format!("{}内容不能为空", kind.label()))?;
    let meta = kind.meta();
    let sql = update_card_sql(&meta);
    let changed = if meta.has_opening {
        let opening = opening.unwrap_or("").trim();
        conn.execute(&sql, rusqlite::params![name, content, opening, now_ts(), id])
    } else {
        conn.execute(&sql, rusqlite::params![name, content, now_ts(), id])
    }
    .map_err(|e| format!("更新{}失败：{e}", kind.label()))?;
    if changed == 0 {
        return Err(format!("{}不存在", kind.label()));
    }
    Ok(())
}

fn update_card(
    conn: &Connection,
    kind: CardKind,
    id: i64,
    name: &str,
    content: &str,
) -> Result<(), String> {
    update_card_with_opening(conn, kind, id, name, content, None)
}

fn delete_card(conn: &Connection, kind: CardKind, id: i64) -> Result<(), String> {
    let refs: i64 = conn
        .query_row(
            &format!(
                "SELECT COUNT(*) FROM sessions WHERE {} = ?1",
                kind.ref_column()
            ),
            [id],
            |row| row.get(0),
        )
        .map_err(|e| format!("检查{}引用失败：{e}", kind.label()))?;
    if refs > 0 {
        return Err(format!("该{}正被 {refs} 个会话引用，无法删除", kind.label()));
    }
    let changed = conn
        .execute(&format!("DELETE FROM {} WHERE id = ?1", kind.table()), [id])
        .map_err(|e| format!("删除{}失败：{e}", kind.label()))?;
    if changed == 0 {
        return Err(format!("{}不存在", kind.label()));
    }
    Ok(())
}

pub fn create_persona(
    conn: &Connection,
    name: &str,
    content: &str,
    opening: &str,
) -> Result<(), String> {
    create_card_with_opening(conn, CardKind::Persona, name, content, Some(opening))
}

pub fn update_persona(
    conn: &Connection,
    id: i64,
    name: &str,
    content: &str,
    opening: &str,
) -> Result<(), String> {
    update_card_with_opening(conn, CardKind::Persona, id, name, content, Some(opening))
}

pub fn delete_persona(conn: &Connection, id: i64) -> Result<(), String> {
    delete_card(conn, CardKind::Persona, id)
}

pub fn create_worldbook(conn: &Connection, name: &str, content: &str) -> Result<(), String> {
    create_card(conn, CardKind::Worldbook, name, content)
}

pub fn update_worldbook(conn: &Connection, id: i64, name: &str, content: &str) -> Result<(), String> {
    update_card(conn, CardKind::Worldbook, id, name, content)
}

pub fn delete_worldbook(conn: &Connection, id: i64) -> Result<(), String> {
    delete_card(conn, CardKind::Worldbook, id)
}

pub fn create_user_card(conn: &Connection, name: &str, content: &str) -> Result<(), String> {
    create_card(conn, CardKind::UserCard, name, content)
}

pub fn update_user_card(conn: &Connection, id: i64, name: &str, content: &str) -> Result<(), String> {
    update_card(conn, CardKind::UserCard, id, name, content)
}

pub fn delete_user_card(conn: &Connection, id: i64) -> Result<(), String> {
    delete_card(conn, CardKind::UserCard, id)
}

/// 为旧数据库中的卡片补齐同步标识；内置人设使用固定标识。
pub fn populate_missing_sync_ids(conn: &Connection) -> Result<(), String> {
    for kind in [CardKind::Persona, CardKind::Worldbook, CardKind::UserCard] {
        let rows: Vec<(i64, String)> = conn
            .prepare(&format!(
                "SELECT id, name FROM {} WHERE sync_id = ''",
                kind.table()
            ))
            .and_then(|mut stmt| {
                stmt.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
                    .collect::<rusqlite::Result<Vec<_>>>()
            })
            .map_err(|e| format!("读取{}同步标识失败：{e}", kind.label()))?;
        for (id, name) in rows {
            let sync_id = if kind == CardKind::Persona && name == crate::ai::BUILTIN_PERSONA_NAME {
                BUILTIN_PERSONA_SYNC_ID.to_string()
            } else {
                new_sync_id()
            };
            conn.execute(
                &format!("UPDATE {} SET sync_id = ?1 WHERE id = ?2", kind.table()),
                rusqlite::params![sync_id, id],
            )
            .map_err(|e| format!("写入{}同步标识失败：{e}", kind.label()))?;
        }
    }
    Ok(())
}

/// 同步引擎在独立打开数据库时确保卡片表与同步标识存在。
pub fn ensure_card_schema(conn: &Connection) -> Result<(), String> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS app_meta (
             key TEXT PRIMARY KEY,
             value TEXT NOT NULL
         );
         CREATE TABLE IF NOT EXISTS personas (
             id INTEGER PRIMARY KEY AUTOINCREMENT,
             sync_id TEXT NOT NULL DEFAULT '',
             name TEXT NOT NULL,
             content TEXT NOT NULL,
             opening TEXT NOT NULL DEFAULT '',
             created_at INTEGER NOT NULL,
             updated_at INTEGER NOT NULL
         );
         CREATE TABLE IF NOT EXISTS worldbooks (
             id INTEGER PRIMARY KEY AUTOINCREMENT,
             sync_id TEXT NOT NULL DEFAULT '',
             name TEXT NOT NULL,
             content TEXT NOT NULL,
             created_at INTEGER NOT NULL,
             updated_at INTEGER NOT NULL
         );
         CREATE TABLE IF NOT EXISTS user_cards (
             id INTEGER PRIMARY KEY AUTOINCREMENT,
             sync_id TEXT NOT NULL DEFAULT '',
             name TEXT NOT NULL,
             content TEXT NOT NULL,
             created_at INTEGER NOT NULL,
             updated_at INTEGER NOT NULL
         );",
    )
    .map_err(|e| format!("初始化卡片同步表失败：{e}"))?;
    crate::ai::ensure_column(
        conn,
        "personas",
        "sync_id",
        "sync_id TEXT NOT NULL DEFAULT ''",
    )?;
    crate::ai::ensure_column(
        conn,
        "worldbooks",
        "sync_id",
        "sync_id TEXT NOT NULL DEFAULT ''",
    )?;
    crate::ai::ensure_column(
        conn,
        "user_cards",
        "sync_id",
        "sync_id TEXT NOT NULL DEFAULT ''",
    )?;
    crate::ai::ensure_column(
        conn,
        "personas",
        "opening",
        "opening TEXT NOT NULL DEFAULT ''",
    )?;
    populate_missing_sync_ids(conn)?;
    crate::ai::seed_builtin_persona(conn)?;
    crate::ai::seed_builtin_persona_opening(conn)?;
    crate::ai::seed_builtin_persona_content(conn)?;
    Ok(())
}

pub fn list_cards_for_sync(
    conn: &Connection,
    kind: CardKind,
) -> Result<Vec<CardRecord>, String> {
    let sql = select_cards_sql(&kind.meta());
    conn.prepare(&sql)
        .and_then(|mut stmt| {
            stmt.query_map([], |row| {
                Ok(CardRecord {
                    sync_id: row.get(0)?,
                    name: row.get(1)?,
                    content: row.get(2)?,
                    opening: row.get(3)?,
                    created_at: row.get(4)?,
                    updated_at: row.get(5)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()
        })
        .map_err(|e| format!("读取{}同步数据失败：{e}", kind.label()))
}

pub fn upsert_card_from_sync(
    conn: &Connection,
    kind: CardKind,
    record: &CardRecord,
) -> Result<(), String> {
    let name = required(&record.name, &format!("{}名称不能为空", kind.label()))?;
    let content = required(&record.content, &format!("{}内容不能为空", kind.label()))?;
    let existing: Option<i64> = conn
        .query_row(
            &format!("SELECT id FROM {} WHERE sync_id = ?1", kind.table()),
            [&record.sync_id],
            |row| row.get(0),
        )
        .optional()
        .map_err(|e| format!("查找{}同步数据失败：{e}", kind.label()))?;
    let meta = kind.meta();
    let result = if let Some(id) = existing {
        let sql = upsert_update_sql(&meta);
        if meta.has_opening {
            conn.execute(
                &sql,
                rusqlite::params![
                    name,
                    content,
                    record.opening.trim(),
                    record.created_at,
                    record.updated_at,
                    id
                ],
            )
        } else {
            conn.execute(
                &sql,
                rusqlite::params![name, content, record.created_at, record.updated_at, id],
            )
        }
    } else {
        let sql = upsert_insert_sql(&meta);
        if meta.has_opening {
            conn.execute(
                &sql,
                rusqlite::params![
                    record.sync_id,
                    name,
                    content,
                    record.opening.trim(),
                    record.created_at,
                    record.updated_at
                ],
            )
        } else {
            conn.execute(
                &sql,
                rusqlite::params![
                    record.sync_id,
                    name,
                    content,
                    record.created_at,
                    record.updated_at
                ],
            )
        }
    };
    result.map_err(|e| format!("保存{}同步数据失败：{e}", kind.label()))?;
    Ok(())
}

/// 按同步标识删除本地卡片；被会话引用时保留并返回 `false`。
pub fn delete_card_by_sync_id(
    conn: &Connection,
    kind: CardKind,
    sync_id: &str,
) -> Result<bool, String> {
    let existing: Option<i64> = conn
        .query_row(
            &format!("SELECT id FROM {} WHERE sync_id = ?1", kind.table()),
            [sync_id],
            |row| row.get(0),
        )
        .optional()
        .map_err(|e| format!("查找{}同步数据失败：{e}", kind.label()))?;
    let Some(id) = existing else {
        return Ok(true);
    };
    let has_sessions: bool = conn
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'sessions')",
            [],
            |row| row.get(0),
        )
        .unwrap_or(false);
    if has_sessions {
        let refs: i64 = conn
            .query_row(
                &format!(
                    "SELECT COUNT(*) FROM sessions WHERE {} = ?1",
                    kind.ref_column()
                ),
                [id],
                |row| row.get(0),
            )
            .map_err(|e| format!("检查{}引用失败：{e}", kind.label()))?;
        if refs > 0 {
            return Ok(false);
        }
    }
    conn.execute(&format!("DELETE FROM {} WHERE id = ?1", kind.table()), [id])
        .map_err(|e| format!("删除{}同步数据失败：{e}", kind.label()))?;
    Ok(true)
}

/// 为冲突内容创建一张新的本地卡片副本，返回新卡片记录。
pub fn create_conflict_copy(
    conn: &Connection,
    kind: CardKind,
    record: &CardRecord,
) -> Result<CardRecord, String> {
    let sync_id = new_sync_id();
    let now = now_ts();
    let name = format!("{}（冲突副本 {}）", record.name.trim(), now);
    let meta = kind.meta();
    let sql = insert_card_sql(&meta);
    let result = if meta.has_opening {
        conn.execute(
            &sql,
            rusqlite::params![sync_id, name, record.content, record.opening.trim(), now],
        )
    } else {
        conn.execute(&sql, rusqlite::params![sync_id, name, record.content, now])
    };
    result.map_err(|e| format!("创建{}冲突副本失败：{e}", kind.label()))?;
    Ok(CardRecord {
        sync_id,
        name,
        content: record.content.clone(),
        opening: record.opening.clone(),
        created_at: now,
        updated_at: now,
    })
}
