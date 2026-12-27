use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::{Connection, OptionalExtension};
use serde_json::{json, Value};

use crate::settings::{load_config, update_config};

#[derive(Clone)]
pub struct AiService {
    inner: Arc<AiInner>,
}

struct AiInner {
    conn: Mutex<Connection>,
    config_path: PathBuf,
}

fn now_ts() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn main_model_from_config(config_path: &Path) -> Value {
    let cfg = load_config(config_path);
    let section = cfg.get("ai").and_then(|ai| ai.get("main_model"));
    let text = |key: &str| {
        section
            .and_then(|s| s.get(key))
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string()
    };
    json!({
        "base_url": text("base_url"),
        "model": text("model"),
        "api_key": text("api_key"),
    })
}

impl AiService {
    pub fn new(db_path: PathBuf, config_path: PathBuf) -> Result<Self, String> {
        if let Some(parent) = db_path.parent() {
            if !parent.as_os_str().is_empty() {
                std::fs::create_dir_all(parent)
                    .map_err(|e| format!("创建 AI 数据目录失败：{e}"))?;
            }
        }
        let conn =
            Connection::open(&db_path).map_err(|e| format!("打开 AI 数据库失败：{e}"))?;
        conn.execute_batch(
            "PRAGMA foreign_keys = ON;
             CREATE TABLE IF NOT EXISTS personas (
                 id INTEGER PRIMARY KEY AUTOINCREMENT,
                 name TEXT NOT NULL,
                 content TEXT NOT NULL,
                 created_at INTEGER NOT NULL,
                 updated_at INTEGER NOT NULL
             );
             CREATE TABLE IF NOT EXISTS worldbooks (
                 id INTEGER PRIMARY KEY AUTOINCREMENT,
                 name TEXT NOT NULL,
                 content TEXT NOT NULL,
                 created_at INTEGER NOT NULL,
                 updated_at INTEGER NOT NULL
             );
             CREATE TABLE IF NOT EXISTS sessions (
                 id INTEGER PRIMARY KEY AUTOINCREMENT,
                 name TEXT NOT NULL,
                 persona_id INTEGER NOT NULL REFERENCES personas(id) ON DELETE RESTRICT,
                 worldbook_id INTEGER REFERENCES worldbooks(id) ON DELETE RESTRICT,
                 created_at INTEGER NOT NULL,
                 updated_at INTEGER NOT NULL
             );",
        )
        .map_err(|e| format!("初始化 AI 数据库失败：{e}"))?;
        Ok(AiService {
            inner: Arc::new(AiInner {
                conn: Mutex::new(conn),
                config_path,
            }),
        })
    }

    pub fn get_state(&self) -> Result<Value, String> {
        let conn = self.inner.conn.lock().unwrap();
        let personas = conn
            .prepare("SELECT id, name, content FROM personas ORDER BY id ASC")
            .and_then(|mut stmt| {
                stmt.query_map([], |row| {
                    Ok(json!({
                        "id": row.get::<_, i64>(0)?,
                        "name": row.get::<_, String>(1)?,
                        "content": row.get::<_, String>(2)?,
                    }))
                })?
                .collect::<rusqlite::Result<Vec<_>>>()
            })
            .map_err(|e| format!("读取人设失败：{e}"))?;
        let worldbooks = conn
            .prepare("SELECT id, name, content FROM worldbooks ORDER BY id ASC")
            .and_then(|mut stmt| {
                stmt.query_map([], |row| {
                    Ok(json!({
                        "id": row.get::<_, i64>(0)?,
                        "name": row.get::<_, String>(1)?,
                        "content": row.get::<_, String>(2)?,
                    }))
                })?
                .collect::<rusqlite::Result<Vec<_>>>()
            })
            .map_err(|e| format!("读取世界书失败：{e}"))?;
        let sessions = conn
            .prepare(
                "SELECT s.id, s.name, s.persona_id, s.worldbook_id, p.name, w.name
                 FROM sessions s
                 JOIN personas p ON p.id = s.persona_id
                 LEFT JOIN worldbooks w ON w.id = s.worldbook_id
                 ORDER BY s.id ASC",
            )
            .and_then(|mut stmt| {
                stmt.query_map([], |row| {
                    Ok(json!({
                        "id": row.get::<_, i64>(0)?,
                        "name": row.get::<_, String>(1)?,
                        "persona_id": row.get::<_, i64>(2)?,
                        "worldbook_id": row.get::<_, Option<i64>>(3)?,
                        "persona_name": row.get::<_, String>(4)?,
                        "worldbook_name": row.get::<_, Option<String>>(5)?,
                    }))
                })?
                .collect::<rusqlite::Result<Vec<_>>>()
            })
            .map_err(|e| format!("读取会话失败：{e}"))?;
        Ok(json!({
            "main_model": main_model_from_config(&self.inner.config_path),
            "personas": personas,
            "worldbooks": worldbooks,
            "sessions": sessions,
        }))
    }

    pub fn set_main_model(
        &self,
        base_url: &str,
        model: &str,
        api_key: &str,
    ) -> Result<Value, String> {
        let patch = json!({
            "ai": {
                "main_model": {
                    "base_url": base_url.trim(),
                    "model": model.trim(),
                    "api_key": api_key.trim(),
                }
            }
        });
        update_config(&self.inner.config_path, &patch)?;
        self.get_state()
    }

    pub fn create_persona(&self, name: &str, content: &str) -> Result<Value, String> {
        let name = required(name, "人设名称不能为空")?;
        let content = required(content, "人设内容不能为空")?;
        {
            let conn = self.inner.conn.lock().unwrap();
            conn.execute(
                "INSERT INTO personas (name, content, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?3)",
                rusqlite::params![name, content, now_ts()],
            )
            .map_err(|e| format!("保存人设失败：{e}"))?;
        }
        self.get_state()
    }

    pub fn update_persona(&self, id: i64, name: &str, content: &str) -> Result<Value, String> {
        let name = required(name, "人设名称不能为空")?;
        let content = required(content, "人设内容不能为空")?;
        {
            let conn = self.inner.conn.lock().unwrap();
            let changed = conn
                .execute(
                    "UPDATE personas SET name = ?1, content = ?2, updated_at = ?3 WHERE id = ?4",
                    rusqlite::params![name, content, now_ts(), id],
                )
                .map_err(|e| format!("更新人设失败：{e}"))?;
            if changed == 0 {
                return Err("人设不存在".into());
            }
        }
        self.get_state()
    }

    pub fn delete_persona(&self, id: i64) -> Result<Value, String> {
        {
            let conn = self.inner.conn.lock().unwrap();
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
        }
        self.get_state()
    }

    pub fn create_worldbook(&self, name: &str, content: &str) -> Result<Value, String> {
        let name = required(name, "世界书名称不能为空")?;
        let content = required(content, "世界书内容不能为空")?;
        {
            let conn = self.inner.conn.lock().unwrap();
            conn.execute(
                "INSERT INTO worldbooks (name, content, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?3)",
                rusqlite::params![name, content, now_ts()],
            )
            .map_err(|e| format!("保存世界书失败：{e}"))?;
        }
        self.get_state()
    }

    pub fn update_worldbook(&self, id: i64, name: &str, content: &str) -> Result<Value, String> {
        let name = required(name, "世界书名称不能为空")?;
        let content = required(content, "世界书内容不能为空")?;
        {
            let conn = self.inner.conn.lock().unwrap();
            let changed = conn
                .execute(
                    "UPDATE worldbooks SET name = ?1, content = ?2, updated_at = ?3 WHERE id = ?4",
                    rusqlite::params![name, content, now_ts(), id],
                )
                .map_err(|e| format!("更新世界书失败：{e}"))?;
            if changed == 0 {
                return Err("世界书不存在".into());
            }
        }
        self.get_state()
    }

    pub fn delete_worldbook(&self, id: i64) -> Result<Value, String> {
        {
            let conn = self.inner.conn.lock().unwrap();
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
        }
        self.get_state()
    }

    pub fn create_session(
        &self,
        name: Option<&str>,
        persona_id: i64,
        worldbook_id: Option<i64>,
    ) -> Result<Value, String> {
        let session_name = name
            .map(str::trim)
            .filter(|n| !n.is_empty())
            .unwrap_or("新会话")
            .to_string();
        {
            let conn = self.inner.conn.lock().unwrap();
            let persona_exists: Option<i64> = conn
                .query_row(
                    "SELECT id FROM personas WHERE id = ?1",
                    [persona_id],
                    |row| row.get(0),
                )
                .optional()
                .map_err(|e| format!("检查人设失败：{e}"))?;
            if persona_exists.is_none() {
                return Err("请选择有效的人设".into());
            }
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
            conn.execute(
                "INSERT INTO sessions (name, persona_id, worldbook_id, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?4)",
                rusqlite::params![session_name, persona_id, worldbook_id, now_ts()],
            )
            .map_err(|e| format!("保存会话失败：{e}"))?;
        }
        self.get_state()
    }

    pub fn rename_session(&self, id: i64, name: &str) -> Result<Value, String> {
        let name = required(name, "会话名称不能为空")?;
        {
            let conn = self.inner.conn.lock().unwrap();
            let changed = conn
                .execute(
                    "UPDATE sessions SET name = ?1, updated_at = ?2 WHERE id = ?3",
                    rusqlite::params![name, now_ts(), id],
                )
                .map_err(|e| format!("重命名会话失败：{e}"))?;
            if changed == 0 {
                return Err("会话不存在".into());
            }
        }
        self.get_state()
    }

    pub fn delete_session(&self, id: i64) -> Result<Value, String> {
        {
            let conn = self.inner.conn.lock().unwrap();
            let changed = conn
                .execute("DELETE FROM sessions WHERE id = ?1", [id])
                .map_err(|e| format!("删除会话失败：{e}"))?;
            if changed == 0 {
                return Err("会话不存在".into());
            }
        }
        self.get_state()
    }
}

fn required(value: &str, message: &str) -> Result<String, String> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        Err(message.into())
    } else {
        Ok(trimmed.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::{Path, PathBuf};
    use std::time::{SystemTime, UNIX_EPOCH};

    struct TempEnv {
        dir: PathBuf,
    }

    impl TempEnv {
        fn new(tag: &str) -> Self {
            let nanos = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos();
            let dir = std::env::temp_dir()
                .join(format!("tfrock-ai-{tag}-{}-{nanos}", std::process::id()));
            std::fs::create_dir_all(&dir).unwrap();
            TempEnv { dir }
        }

        fn db(&self) -> PathBuf {
            self.dir.join("ai.db")
        }

        fn config(&self) -> PathBuf {
            self.dir.join("config.json")
        }
    }

    impl Drop for TempEnv {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    fn service(env: &TempEnv) -> AiService {
        AiService::new(env.db(), env.config()).unwrap()
    }

    fn read_config(path: &Path) -> Value {
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
    }

    #[test]
    fn fresh_state_and_main_model_settings_persist_without_clobbering_service_config() {
        let env = TempEnv::new("settings");
        std::fs::write(
            env.config(),
            r#"{"port": 9001, "api_key": "service-key-123", "extra": "keep"}"#,
        )
        .unwrap();

        let svc = service(&env);
        let state = svc.get_state().unwrap();
        assert_eq!(
            state["main_model"],
            json!({"base_url": "", "model": "", "api_key": ""})
        );
        assert!(state["personas"].as_array().unwrap().is_empty());
        assert!(state["worldbooks"].as_array().unwrap().is_empty());
        assert!(state["sessions"].as_array().unwrap().is_empty());

        let state = svc
            .set_main_model(" https://api.example.com/v1 ", " test-model ", " test-key ")
            .unwrap();
        assert_eq!(
            state["main_model"],
            json!({
                "base_url": "https://api.example.com/v1",
                "model": "test-model",
                "api_key": "test-key"
            })
        );

        let reopened = service(&env);
        assert_eq!(
            reopened.get_state().unwrap()["main_model"],
            json!({
                "base_url": "https://api.example.com/v1",
                "model": "test-model",
                "api_key": "test-key"
            })
        );

        let cfg = read_config(&env.config());
        assert_eq!(cfg["port"], 9001);
        assert_eq!(cfg["api_key"], "service-key-123");
        assert_eq!(cfg["extra"], "keep");
    }

    #[test]
    fn persona_and_worldbook_crud_validates_and_persists() {
        let env = TempEnv::new("crud");
        let svc = service(&env);

        assert!(svc.create_persona("  ", "内容").is_err());
        assert!(svc.create_persona("名字", "  ").is_err());
        let state = svc.create_persona(" 女仆 ", "你是女仆").unwrap();
        assert_eq!(state["personas"][0]["name"], "女仆");
        assert_eq!(state["personas"][0]["content"], "你是女仆");
        let pid = state["personas"][0]["id"].as_i64().unwrap();

        let state = svc.update_persona(pid, " 女仆长 ", "更新后的设定").unwrap();
        assert_eq!(state["personas"][0]["name"], "女仆长");
        assert_eq!(state["personas"][0]["content"], "更新后的设定");
        assert!(svc.update_persona(pid, "", "x").is_err());
        assert!(svc.update_persona(999_999, "x", "y").is_err());

        assert!(svc.create_worldbook(" ", "内容").is_err());
        assert!(svc.create_worldbook("学园", "  ").is_err());
        let state = svc.create_worldbook(" 学园 ", "魔法学园").unwrap();
        assert_eq!(state["worldbooks"][0]["name"], "学园");
        let wid = state["worldbooks"][0]["id"].as_i64().unwrap();
        let state = svc.update_worldbook(wid, "学园都市", "更新世界").unwrap();
        assert_eq!(state["worldbooks"][0]["name"], "学园都市");
        assert_eq!(state["worldbooks"][0]["content"], "更新世界");
        assert!(svc.update_worldbook(wid, "", "x").is_err());
        assert!(svc.update_worldbook(wid, "x", "  ").is_err());
        assert!(svc.update_worldbook(999_999, "x", "y").is_err());

        let reopened = service(&env);
        let state = reopened.get_state().unwrap();
        assert_eq!(state["personas"][0]["content"], "更新后的设定");
        assert_eq!(state["worldbooks"][0]["name"], "学园都市");

        let state = reopened.delete_worldbook(wid).unwrap();
        assert!(state["worldbooks"].as_array().unwrap().is_empty());
        assert!(reopened.delete_worldbook(wid).is_err());
        let state = reopened.delete_persona(pid).unwrap();
        assert!(state["personas"].as_array().unwrap().is_empty());
        assert!(reopened.delete_persona(pid).is_err());
    }

    #[test]
    fn session_lifecycle_live_references_and_reference_protection() {
        let env = TempEnv::new("sessions");
        let svc = service(&env);

        assert!(svc.create_session(None, 1, None).is_err());
        let state = svc.create_persona("爱丽丝", "人设A").unwrap();
        let pid = state["personas"][0]["id"].as_i64().unwrap();
        assert!(svc.create_session(Some("测试"), pid, Some(999)).is_err());

        let state = svc.create_session(None, pid, None).unwrap();
        assert_eq!(state["sessions"][0]["name"], "新会话");
        assert_eq!(state["sessions"][0]["persona_id"], pid);
        assert!(state["sessions"][0]["worldbook_id"].is_null());
        assert_eq!(state["sessions"][0]["persona_name"], "爱丽丝");
        let sid = state["sessions"][0]["id"].as_i64().unwrap();

        let state = svc.create_worldbook("学园", "世界A").unwrap();
        let wid = state["worldbooks"][0]["id"].as_i64().unwrap();
        let state = svc.create_session(Some(" 日常 "), pid, Some(wid)).unwrap();
        assert_eq!(state["sessions"][1]["name"], "日常");
        assert_eq!(state["sessions"][1]["worldbook_name"], "学园");
        let sid2 = state["sessions"][1]["id"].as_i64().unwrap();

        let state = svc.update_persona(pid, "爱丽丝改", "人设B").unwrap();
        assert_eq!(state["personas"][0]["content"], "人设B");
        assert!(state["sessions"]
            .as_array()
            .unwrap()
            .iter()
            .all(|s| s["persona_name"] == "爱丽丝改"));
        let state = svc.update_worldbook(wid, "新学园", "世界B").unwrap();
        assert_eq!(state["worldbooks"][0]["content"], "世界B");
        assert_eq!(state["sessions"][1]["worldbook_name"], "新学园");

        let err = svc.delete_persona(pid).unwrap_err();
        assert!(err.contains("引用"), "unexpected error: {err}");
        let err = svc.delete_worldbook(wid).unwrap_err();
        assert!(err.contains("引用"), "unexpected error: {err}");

        let state = svc.rename_session(sid, " 重命名 ").unwrap();
        assert_eq!(state["sessions"][0]["name"], "重命名");
        assert!(svc.rename_session(sid, " ").is_err());
        assert!(svc.rename_session(999_999, "x").is_err());

        let reopened = service(&env);
        let state = reopened.get_state().unwrap();
        assert_eq!(state["sessions"][0]["name"], "重命名");
        assert_eq!(state["sessions"][1]["persona_name"], "爱丽丝改");

        let state = reopened.delete_session(sid).unwrap();
        assert_eq!(state["sessions"].as_array().unwrap().len(), 1);
        assert!(reopened.delete_session(sid).is_err());
        assert!(reopened.delete_persona(pid).is_err());
        let state = reopened.delete_session(sid2).unwrap();
        assert!(state["sessions"].as_array().unwrap().is_empty());
        let state = reopened.delete_worldbook(wid).unwrap();
        assert!(state["worldbooks"].as_array().unwrap().is_empty());
        let state = reopened.delete_persona(pid).unwrap();
        assert!(state["personas"].as_array().unwrap().is_empty());
    }
}
