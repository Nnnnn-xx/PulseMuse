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

fn create_card(conn: &Connection, card: &CardTable, name: &str, content: &str) -> Result<(), String> {
    let name = required(name, &format!("{}名称不能为空", card.label))?;
    let content = required(content, &format!("{}内容不能为空", card.label))?;
    conn.execute(
        &format!(
            "INSERT INTO {} (name, content, created_at, updated_at) VALUES (?1, ?2, ?3, ?3)",
            card.table
        ),
        rusqlite::params![name, content, now_ts()],
    )
    .map_err(|e| format!("保存{}失败：{e}", card.label))?;
    Ok(())
}

fn update_card(
    conn: &Connection,
    card: &CardTable,
    id: i64,
    name: &str,
    content: &str,
) -> Result<(), String> {
    let name = required(name, &format!("{}名称不能为空", card.label))?;
    let content = required(content, &format!("{}内容不能为空", card.label))?;
    let changed = conn
        .execute(
            &format!(
                "UPDATE {} SET name = ?1, content = ?2, updated_at = ?3 WHERE id = ?4",
                card.table
            ),
            rusqlite::params![name, content, now_ts(), id],
        )
        .map_err(|e| format!("更新{}失败：{e}", card.label))?;
    if changed == 0 {
        return Err(format!("{}不存在", card.label));
    }
    Ok(())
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
    let name = required(name, "人设名称不能为空")?;
    let content = required(content, "人设内容不能为空")?;
    conn.execute(
        "INSERT INTO personas (name, content, opening, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?4)",
        rusqlite::params![name, content, opening.trim(), now_ts()],
    )
    .map_err(|e| format!("保存人设失败：{e}"))?;
    Ok(())
}

pub fn update_persona(
    conn: &Connection,
    id: i64,
    name: &str,
    content: &str,
    opening: &str,
) -> Result<(), String> {
    let name = required(name, "人设名称不能为空")?;
    let content = required(content, "人设内容不能为空")?;
    let changed = conn
        .execute(
            "UPDATE personas SET name = ?1, content = ?2, opening = ?3, updated_at = ?4 WHERE id = ?5",
            rusqlite::params![name, content, opening.trim(), now_ts(), id],
        )
        .map_err(|e| format!("更新人设失败：{e}"))?;
    if changed == 0 {
        return Err("人设不存在".into());
    }
    Ok(())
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
