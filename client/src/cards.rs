use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::Connection;

fn now_ts() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn required<'a>(value: &'a str, message: &str) -> Result<&'a str, String> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        Err(message.into())
    } else {
        Ok(trimmed)
    }
}

pub fn create_persona(conn: &Connection, name: &str, content: &str) -> Result<(), String> {
    let name = required(name, "人设名称不能为空")?;
    let content = required(content, "人设内容不能为空")?;
    conn.execute(
        "INSERT INTO personas (name, content, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?3)",
        rusqlite::params![name, content, now_ts()],
    )
    .map_err(|e| format!("保存人设失败：{e}"))?;
    Ok(())
}

pub fn update_persona(conn: &Connection, id: i64, name: &str, content: &str) -> Result<(), String> {
    let name = required(name, "人设名称不能为空")?;
    let content = required(content, "人设内容不能为空")?;
    let changed = conn
        .execute(
            "UPDATE personas SET name = ?1, content = ?2, updated_at = ?3 WHERE id = ?4",
            rusqlite::params![name, content, now_ts(), id],
        )
        .map_err(|e| format!("更新人设失败：{e}"))?;
    if changed == 0 {
        return Err("人设不存在".into());
    }
    Ok(())
}

pub fn delete_persona(conn: &Connection, id: i64) -> Result<(), String> {
    let refs: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM sessions WHERE persona_id = ?1",
            [id],
            |row| row.get(0),
        )
        .map_err(|e| format!("检查人设引用失败：{e}"))?;
    if refs > 0 {
        return Err(format!("该人设正被 {refs} 个会话引用，无法删除"));
    }
    let changed = conn
        .execute("DELETE FROM personas WHERE id = ?1", [id])
        .map_err(|e| format!("删除人设失败：{e}"))?;
    if changed == 0 {
        return Err("人设不存在".into());
    }
    Ok(())
}

pub fn create_worldbook(conn: &Connection, name: &str, content: &str) -> Result<(), String> {
    let name = required(name, "世界书名称不能为空")?;
    let content = required(content, "世界书内容不能为空")?;
    conn.execute(
        "INSERT INTO worldbooks (name, content, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?3)",
        rusqlite::params![name, content, now_ts()],
    )
    .map_err(|e| format!("保存世界书失败：{e}"))?;
    Ok(())
}

pub fn update_worldbook(conn: &Connection, id: i64, name: &str, content: &str) -> Result<(), String> {
    let name = required(name, "世界书名称不能为空")?;
    let content = required(content, "世界书内容不能为空")?;
    let changed = conn
        .execute(
            "UPDATE worldbooks SET name = ?1, content = ?2, updated_at = ?3 WHERE id = ?4",
            rusqlite::params![name, content, now_ts(), id],
        )
        .map_err(|e| format!("更新世界书失败：{e}"))?;
    if changed == 0 {
        return Err("世界书不存在".into());
    }
    Ok(())
}

pub fn delete_worldbook(conn: &Connection, id: i64) -> Result<(), String> {
    let refs: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM sessions WHERE worldbook_id = ?1",
            [id],
            |row| row.get(0),
        )
        .map_err(|e| format!("检查世界书引用失败：{e}"))?;
    if refs > 0 {
        return Err(format!("该世界书正被 {refs} 个会话引用，无法删除"));
    }
    let changed = conn
        .execute("DELETE FROM worldbooks WHERE id = ?1", [id])
        .map_err(|e| format!("删除世界书失败：{e}"))?;
    if changed == 0 {
        return Err("世界书不存在".into());
    }
    Ok(())
}

pub fn create_user_card(conn: &Connection, name: &str, content: &str) -> Result<(), String> {
    let name = required(name, "主角卡名称不能为空")?;
    let content = required(content, "主角卡内容不能为空")?;
    conn.execute(
        "INSERT INTO user_cards (name, content, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?3)",
        rusqlite::params![name, content, now_ts()],
    )
    .map_err(|e| format!("保存主角卡失败：{e}"))?;
    Ok(())
}

pub fn update_user_card(conn: &Connection, id: i64, name: &str, content: &str) -> Result<(), String> {
    let name = required(name, "主角卡名称不能为空")?;
    let content = required(content, "主角卡内容不能为空")?;
    let changed = conn
        .execute(
            "UPDATE user_cards SET name = ?1, content = ?2, updated_at = ?3 WHERE id = ?4",
            rusqlite::params![name, content, now_ts(), id],
        )
        .map_err(|e| format!("更新主角卡失败：{e}"))?;
    if changed == 0 {
        return Err("主角卡不存在".into());
    }
    Ok(())
}

pub fn delete_user_card(conn: &Connection, id: i64) -> Result<(), String> {
    let refs: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM sessions WHERE user_card_id = ?1",
            [id],
            |row| row.get(0),
        )
        .map_err(|e| format!("检查主角卡引用失败：{e}"))?;
    if refs > 0 {
        return Err(format!("该主角卡正被 {refs} 个会话引用，无法删除"));
    }
    let changed = conn
        .execute("DELETE FROM user_cards WHERE id = ?1", [id])
        .map_err(|e| format!("删除主角卡失败：{e}"))?;
    if changed == 0 {
        return Err("主角卡不存在".into());
    }
    Ok(())
}
