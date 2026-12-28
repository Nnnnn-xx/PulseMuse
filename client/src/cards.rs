use rusqlite::Connection;

use crate::util::{now_ts, required};

struct CardTable {
    table: &'static str,
    label: &'static str,
    ref_column: &'static str,
}

const PERSONAS: CardTable = CardTable {
    table: "personas",
    label: "人设",
    ref_column: "persona_id",
};
const WORLDBOOKS: CardTable = CardTable {
    table: "worldbooks",
    label: "世界书",
    ref_column: "worldbook_id",
};
const USER_CARDS: CardTable = CardTable {
    table: "user_cards",
    label: "主角卡",
    ref_column: "user_card_id",
};

fn create_card_with_opening(
    conn: &Connection,
    card: &CardTable,
    name: &str,
    content: &str,
    opening: Option<&str>,
) -> Result<(), String> {
    let name = required(name, &format!("{}名称不能为空", card.label))?;
    let content = required(content, &format!("{}内容不能为空", card.label))?;
    let sql = if opening.is_some() {
        format!(
            "INSERT INTO {} (name, content, opening, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?4)",
            card.table
        )
    } else {
        format!(
            "INSERT INTO {} (name, content, created_at, updated_at) VALUES (?1, ?2, ?3, ?3)",
            card.table
        )
    };
    let result = if let Some(opening) = opening {
        conn.execute(&sql, rusqlite::params![name, content, opening.trim(), now_ts()])
    } else {
        conn.execute(&sql, rusqlite::params![name, content, now_ts()])
    };
    result.map_err(|e| format!("保存{}失败：{e}", card.label))?;
    Ok(())
}

fn create_card(conn: &Connection, card: &CardTable, name: &str, content: &str) -> Result<(), String> {
    create_card_with_opening(conn, card, name, content, None)
}

fn update_card_with_opening(
    conn: &Connection,
    card: &CardTable,
    id: i64,
    name: &str,
    content: &str,
    opening: Option<&str>,
) -> Result<(), String> {
    let name = required(name, &format!("{}名称不能为空", card.label))?;
    let content = required(content, &format!("{}内容不能为空", card.label))?;
    let sql = if opening.is_some() {
        format!(
            "UPDATE {} SET name = ?1, content = ?2, opening = ?3, updated_at = ?4 WHERE id = ?5",
            card.table
        )
    } else {
        format!(
            "UPDATE {} SET name = ?1, content = ?2, updated_at = ?3 WHERE id = ?4",
            card.table
        )
    };
    let changed = if let Some(opening) = opening {
        conn.execute(&sql, rusqlite::params![name, content, opening.trim(), now_ts(), id])
    } else {
        conn.execute(&sql, rusqlite::params![name, content, now_ts(), id])
    }
    .map_err(|e| format!("更新{}失败：{e}", card.label))?;
    if changed == 0 {
        return Err(format!("{}不存在", card.label));
    }
    Ok(())
}

fn update_card(
    conn: &Connection,
    card: &CardTable,
    id: i64,
    name: &str,
    content: &str,
) -> Result<(), String> {
    update_card_with_opening(conn, card, id, name, content, None)
}

fn delete_card(conn: &Connection, card: &CardTable, id: i64) -> Result<(), String> {
    let refs: i64 = conn
        .query_row(
            &format!(
                "SELECT COUNT(*) FROM sessions WHERE {} = ?1",
                card.ref_column
            ),
            [id],
            |row| row.get(0),
        )
        .map_err(|e| format!("检查{}引用失败：{e}", card.label))?;
    if refs > 0 {
        return Err(format!("该{}正被 {refs} 个会话引用，无法删除", card.label));
    }
    let changed = conn
        .execute(&format!("DELETE FROM {} WHERE id = ?1", card.table), [id])
        .map_err(|e| format!("删除{}失败：{e}", card.label))?;
    if changed == 0 {
        return Err(format!("{}不存在", card.label));
    }
    Ok(())
}

pub fn create_persona(
    conn: &Connection,
    name: &str,
    content: &str,
    opening: &str,
) -> Result<(), String> {
    create_card_with_opening(conn, &PERSONAS, name, content, Some(opening))
}

pub fn update_persona(
    conn: &Connection,
    id: i64,
    name: &str,
    content: &str,
    opening: &str,
) -> Result<(), String> {
    update_card_with_opening(conn, &PERSONAS, id, name, content, Some(opening))
}

pub fn delete_persona(conn: &Connection, id: i64) -> Result<(), String> {
    delete_card(conn, &PERSONAS, id)
}

pub fn create_worldbook(conn: &Connection, name: &str, content: &str) -> Result<(), String> {
    create_card(conn, &WORLDBOOKS, name, content)
}

pub fn update_worldbook(conn: &Connection, id: i64, name: &str, content: &str) -> Result<(), String> {
    update_card(conn, &WORLDBOOKS, id, name, content)
}

pub fn delete_worldbook(conn: &Connection, id: i64) -> Result<(), String> {
    delete_card(conn, &WORLDBOOKS, id)
}

pub fn create_user_card(conn: &Connection, name: &str, content: &str) -> Result<(), String> {
    create_card(conn, &USER_CARDS, name, content)
}

pub fn update_user_card(conn: &Connection, id: i64, name: &str, content: &str) -> Result<(), String> {
    update_card(conn, &USER_CARDS, id, name, content)
}

pub fn delete_user_card(conn: &Connection, id: i64) -> Result<(), String> {
    delete_card(conn, &USER_CARDS, id)
}
