//! WebDAV 同步引擎公共 API 接缝测试：用内存假 WebDAV 驱动双向同步、冲突副本、
//! 删除传播、错误密码与同步项勾选；另用本地 TCP 假服务验证 HTTP 客户端。

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use pulsemuse_core::cards::{self, CardKind};
use pulsemuse_core::sync::crypto;
use pulsemuse_core::sync::{
    read_sync_settings, sync_with_client, write_sync_settings, HttpWebDavClient, SyncItems,
    SyncReport, SyncSettings, WebDav,
};
use rusqlite::{Connection, OptionalExtension};
use serde_json::{json, Value};

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(tag: &str) -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "pulsemuse-sync-{tag}-{}-{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(&path).unwrap();
        TempDir { path }
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

struct FakeWebDav {
    files: Mutex<BTreeMap<String, Vec<u8>>>,
    dirs: Mutex<BTreeSet<String>>,
}

impl FakeWebDav {
    fn new() -> Self {
        FakeWebDav {
            files: Mutex::new(BTreeMap::new()),
            dirs: Mutex::new(BTreeSet::new()),
        }
    }

    fn snapshot(&self) -> BTreeMap<String, Vec<u8>> {
        self.files.lock().unwrap().clone()
    }

    fn conflict_files(&self) -> Vec<(String, Vec<u8>)> {
        self.files
            .lock()
            .unwrap()
            .iter()
            .filter(|(path, _)| path.starts_with("conflicts/"))
            .map(|(path, bytes)| (path.clone(), bytes.clone()))
            .collect()
    }
}

impl WebDav for FakeWebDav {
    fn test_connection(&self) -> Result<(), String> {
        Ok(())
    }

    fn get(&self, path: &str) -> Result<Option<Vec<u8>>, String> {
        Ok(self.files.lock().unwrap().get(path).cloned())
    }

    fn put(&self, path: &str, bytes: &[u8]) -> Result<(), String> {
        self.files
            .lock()
            .unwrap()
            .insert(path.to_string(), bytes.to_vec());
        Ok(())
    }

    fn mkcol(&self, path: &str) -> Result<(), String> {
        self.dirs.lock().unwrap().insert(path.to_string());
        Ok(())
    }

    fn list(&self, path: &str) -> Result<Vec<String>, String> {
        let prefix = format!("{}/", path.trim_matches('/'));
        let mut names: Vec<String> = self
            .files
            .lock()
            .unwrap()
            .keys()
            .filter_map(|key| key.strip_prefix(&prefix))
            .filter(|rest| !rest.contains('/'))
            .map(|rest| rest.to_string())
            .collect();
        names.sort();
        Ok(names)
    }
}

fn write_config(dir: &Path, value: Value) {
    fs::write(
        dir.join("config.json"),
        serde_json::to_string_pretty(&value).unwrap(),
    )
    .unwrap();
}

fn read_config(dir: &Path) -> Value {
    serde_json::from_str(&fs::read_to_string(dir.join("config.json")).unwrap()).unwrap()
}

fn settings(items: SyncItems) -> SyncSettings {
    SyncSettings {
        url: "https://dav.example/root".to_string(),
        username: "user".to_string(),
        app_password: "app-password".to_string(),
        items,
    }
}

fn sync(dir: &Path, dav: &FakeWebDav, password: &str, settings: &SyncSettings) -> SyncReport {
    sync_with_client(dir, &dir.join("config.json"), password, dav, settings).unwrap()
}

fn open_cards(dir: &Path) -> Connection {
    let conn = Connection::open(dir.join("ai.db")).unwrap();
    cards::ensure_card_schema(&conn).unwrap();
    conn
}

fn card_by_name(conn: &Connection, kind: CardKind, name: &str) -> Option<cards::CardRecord> {
    cards::list_cards_for_sync(conn, kind)
        .unwrap()
        .into_iter()
        .find(|card| card.name == name)
}

fn card_local_id(conn: &Connection, table: &str, sync_id: &str) -> i64 {
    conn.query_row(
        &format!("SELECT id FROM {table} WHERE sync_id = ?1"),
        [sync_id],
        |row| row.get(0),
    )
    .unwrap()
}

fn conflict_copies(dir: &Path) -> Vec<Value> {
    let mut copies = Vec::new();
    let Ok(entries) = fs::read_dir(dir.join("sync_conflicts")) else {
        return copies;
    };
    for entry in entries.flatten() {
        let text = fs::read_to_string(entry.path()).unwrap();
        copies.push(serde_json::from_str(&text).unwrap());
    }
    copies
}

fn seed_initial_sync(a: &TempDir, b: &TempDir, dav: &FakeWebDav, s: &SyncSettings) {
    write_config(
        &a.path,
        json!({
            "ai": {
                "shared_skill": "共享秘密规则",
                "skill": "设备秘密规则",
                "system_prompt": "秘密系统提示",
            }
        }),
    );
    sync(&a.path, dav, "pw", s);
    sync(&b.path, dav, "pw", s);
}

#[test]
fn first_sync_uploads_encrypted_items_and_pulls_to_second_device() {
    let a = TempDir::new("a");
    let b = TempDir::new("b");
    write_config(
        &a.path,
        json!({
            "ai": {
                "shared_skill": "共享秘密规则",
                "skill": "设备秘密规则",
                "system_prompt": "秘密系统提示",
            }
        }),
    );
    let dav = FakeWebDav::new();
    let s = settings(SyncItems::default());

    let report = sync(&a.path, &dav, "pw", &s);
    assert_eq!(report.pushed.len(), 2, "{report:?}");
    let files = dav.snapshot();
    assert!(files.contains_key("skill.enc"));
    assert!(files.contains_key("system_prompt.enc"));
    for bytes in files.values() {
        let text = String::from_utf8_lossy(bytes);
        assert!(!text.contains("共享秘密规则"));
        assert!(!text.contains("设备秘密规则"));
        assert!(!text.contains("秘密系统提示"));
    }

    let report = sync(&b.path, &dav, "pw", &s);
    assert_eq!(report.pulled.len(), 2, "{report:?}");
    let cfg = read_config(&b.path);
    assert_eq!(cfg["ai"]["shared_skill"], "共享秘密规则");
    assert_eq!(cfg["ai"]["skill"], "设备秘密规则");
    assert_eq!(cfg["ai"]["system_prompt"], "秘密系统提示");
}

#[test]
fn two_way_sync_pulls_remote_changes_back_to_first_device() {
    let a = TempDir::new("a");
    let b = TempDir::new("b");
    let dav = FakeWebDav::new();
    let s = settings(SyncItems::default());
    seed_initial_sync(&a, &b, &dav, &s);

    write_config(
        &b.path,
        json!({
            "ai": {
                "shared_skill": "共享秘密规则",
                "skill": "设备秘密规则",
                "system_prompt": "B 的新提示",
            }
        }),
    );
    let report = sync(&b.path, &dav, "pw", &s);
    assert_eq!(report.pushed, vec!["system_prompt".to_string()]);

    let report = sync(&a.path, &dav, "pw", &s);
    assert_eq!(report.pulled, vec!["system_prompt".to_string()]);
    assert_eq!(read_config(&a.path)["ai"]["system_prompt"], "B 的新提示");
}

#[test]
fn both_modified_keeps_local_and_saves_remote_conflict_copy() {
    let a = TempDir::new("a");
    let b = TempDir::new("b");
    let dav = FakeWebDav::new();
    let s = settings(SyncItems::default());
    seed_initial_sync(&a, &b, &dav, &s);

    write_config(
        &a.path,
        json!({
            "ai": {
                "shared_skill": "共享秘密规则",
                "skill": "A 版本",
                "system_prompt": "秘密系统提示",
            }
        }),
    );
    sync(&a.path, &dav, "pw", &s);

    write_config(
        &b.path,
        json!({
            "ai": {
                "shared_skill": "共享秘密规则",
                "skill": "B 版本",
                "system_prompt": "秘密系统提示",
            }
        }),
    );
    let report = sync(&b.path, &dav, "pw", &s);
    assert_eq!(report.conflicts, vec!["skill".to_string()]);
    assert_eq!(read_config(&b.path)["ai"]["skill"], "B 版本");

    let copies = conflict_copies(&b.path);
    assert_eq!(copies.len(), 1);
    assert_eq!(copies[0]["reason"], "both_modified");
    assert_eq!(copies[0]["content"]["skill"], "A 版本");

    let remote_conflicts = dav.conflict_files();
    assert_eq!(remote_conflicts.len(), 1);
    let text = String::from_utf8_lossy(&remote_conflicts[0].1);
    assert!(!text.contains("A 版本"));
    let decrypted = crypto::decrypt_json("pw", &remote_conflicts[0].1).unwrap();
    assert_eq!(decrypted["content"]["content"]["skill"], "A 版本");

    sync(&a.path, &dav, "pw", &s);
    assert_eq!(read_config(&a.path)["ai"]["skill"], "B 版本");
}

#[test]
fn device_skills_reset_propagates_through_sync() {
    let a = TempDir::new("device-skill-a");
    let b = TempDir::new("device-skill-b");
    let dav = FakeWebDav::new();
    let s = settings(SyncItems::default());
    write_config(
        &a.path,
        json!({
            "ai": {
                "shared_skill": "共享秘密规则",
                "skill": "设备秘密规则",
                "device_skills": { "future-device": "未来设备规则" }
            }
        }),
    );
    let report = sync(&a.path, &dav, "pw", &s);
    assert!(report.pushed.iter().any(|item| item == "skill"), "{report:?}");
    let report = sync(&b.path, &dav, "pw", &s);
    assert!(report.pulled.iter().any(|item| item == "skill"), "{report:?}");
    assert_eq!(
        read_config(&b.path)["ai"]["device_skills"]["future-device"],
        "未来设备规则"
    );

    write_config(
        &a.path,
        json!({
            "ai": {
                "shared_skill": "共享秘密规则",
                "skill": "设备秘密规则",
                "device_skills": { "future-device": "" }
            }
        }),
    );
    let report = sync(&a.path, &dav, "pw", &s);
    assert!(report.pushed.iter().any(|item| item == "skill"), "{report:?}");
    let report = sync(&b.path, &dav, "pw", &s);
    assert!(report.pulled.iter().any(|item| item == "skill"), "{report:?}");
    assert_eq!(
        read_config(&b.path)["ai"]["device_skills"]["future-device"],
        ""
    );

    let report = sync(&a.path, &dav, "pw", &s);
    assert!(
        report.pushed.is_empty() && report.pulled.is_empty(),
        "{report:?}"
    );
    let report = sync(&b.path, &dav, "pw", &s);
    assert!(
        report.pushed.is_empty() && report.pulled.is_empty(),
        "{report:?}"
    );
}

#[test]
fn deletion_propagates_when_other_side_unchanged() {
    let a = TempDir::new("a");
    let b = TempDir::new("b");
    let dav = FakeWebDav::new();
    let s = settings(SyncItems::default());
    seed_initial_sync(&a, &b, &dav, &s);

    write_config(
        &a.path,
        json!({
            "ai": {
                "shared_skill": "共享秘密规则",
                "skill": "设备秘密规则",
                "system_prompt": "",
            }
        }),
    );
    let report = sync(&a.path, &dav, "pw", &s);
    assert_eq!(report.deleted_remote, vec!["system_prompt".to_string()]);

    let report = sync(&b.path, &dav, "pw", &s);
    assert_eq!(report.deleted_local, vec!["system_prompt".to_string()]);
    assert_eq!(read_config(&b.path)["ai"]["system_prompt"], "");
}

#[test]
fn delete_vs_modify_keeps_modified_version_and_creates_conflict_copy() {
    let a = TempDir::new("a");
    let b = TempDir::new("b");
    let dav = FakeWebDav::new();
    let s = settings(SyncItems::default());
    seed_initial_sync(&a, &b, &dav, &s);

    write_config(
        &a.path,
        json!({
            "ai": {
                "shared_skill": "",
                "skill": "",
                "system_prompt": "秘密系统提示",
            }
        }),
    );
    let report = sync(&a.path, &dav, "pw", &s);
    assert_eq!(report.deleted_remote, vec!["skill".to_string()]);

    write_config(
        &b.path,
        json!({
            "ai": {
                "shared_skill": "共享秘密规则",
                "skill": "B 修改版",
                "system_prompt": "秘密系统提示",
            }
        }),
    );
    let report = sync(&b.path, &dav, "pw", &s);
    assert_eq!(report.conflicts, vec!["skill".to_string()]);
    assert_eq!(read_config(&b.path)["ai"]["skill"], "B 修改版");
    let copies = conflict_copies(&b.path);
    assert_eq!(copies.len(), 1);
    assert_eq!(copies[0]["reason"], "delete_vs_modify");
    assert_eq!(copies[0]["content"]["skill"], "B 修改版");

    sync(&a.path, &dav, "pw", &s);
    assert_eq!(read_config(&a.path)["ai"]["skill"], "B 修改版");
}

#[test]
fn wrong_sync_password_fails_without_overwriting_remote() {
    let a = TempDir::new("a");
    let b = TempDir::new("b");
    let dav = FakeWebDav::new();
    let s = settings(SyncItems::default());
    seed_initial_sync(&a, &b, &dav, &s);
    let before = dav.snapshot();

    write_config(
        &b.path,
        json!({
            "ai": {
                "shared_skill": "共享秘密规则",
                "skill": "B 的本地修改",
                "system_prompt": "秘密系统提示",
            }
        }),
    );
    let err = sync_with_client(&b.path, &b.path.join("config.json"), "wrong", &dav, &s)
        .unwrap_err();
    assert!(err.contains("同步密码错误"), "{err}");
    assert_eq!(dav.snapshot(), before);
    assert_eq!(read_config(&b.path)["ai"]["skill"], "B 的本地修改");
}

#[test]
fn sync_requires_password_and_skips_disabled_items() {
    let a = TempDir::new("a");
    let b = TempDir::new("b");
    let dav = FakeWebDav::new();
    write_config(
        &a.path,
        json!({
            "ai": {
                "shared_skill": "共享秘密规则",
                "skill": "设备秘密规则",
                "system_prompt": "秘密系统提示",
            }
        }),
    );
    let s = settings(SyncItems::default());
    let err = sync_with_client(&a.path, &a.path.join("config.json"), "", &dav, &s).unwrap_err();
    assert!(err.contains("同步密码"), "{err}");

    let only_prompt = settings(SyncItems {
        skill: false,
        system_prompt: true,
        ..SyncItems::default()
    });
    let report = sync(&a.path, &dav, "pw", &only_prompt);
    assert_eq!(report.pushed, vec!["system_prompt".to_string()]);
    let files = dav.snapshot();
    assert!(!files.contains_key("skill.enc"));
    assert!(files.contains_key("system_prompt.enc"));

    sync(&b.path, &dav, "pw", &only_prompt);
    let cfg = read_config(&b.path);
    assert_eq!(cfg["ai"]["system_prompt"], "秘密系统提示");
    assert!(cfg["ai"].get("skill").is_none());
}

#[test]
fn sync_settings_round_trip_without_sync_password() {
    let dir = TempDir::new("settings");
    let path = dir.path.join("config.json");
    let defaults = read_sync_settings(&path);
    assert!(defaults.items.skill);
    assert!(defaults.items.system_prompt);
    assert!(!defaults.items.sessions);

    let saved = SyncSettings {
        url: "https://dav.example/root".to_string(),
        username: "user".to_string(),
        app_password: "app-password".to_string(),
        items: SyncItems {
            skill: false,
            system_prompt: true,
            ..SyncItems::default()
        },
    };
    write_sync_settings(&path, &saved).unwrap();
    assert_eq!(read_sync_settings(&path), saved);
    let raw = fs::read_to_string(&path).unwrap();
    assert!(!raw.contains("sync_password"));
    assert!(!raw.contains("app-password"));
}

struct TestWebDavServer {
    addr: SocketAddr,
    files: Arc<Mutex<BTreeMap<String, Vec<u8>>>>,
    requests: Arc<Mutex<Vec<(String, String, String)>>>,
    shutdown: Arc<AtomicBool>,
    handle: Option<thread::JoinHandle<()>>,
}

impl TestWebDavServer {
    fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let addr = listener.local_addr().unwrap();
        let files = Arc::new(Mutex::new(BTreeMap::new()));
        let requests = Arc::new(Mutex::new(Vec::new()));
        let shutdown = Arc::new(AtomicBool::new(false));
        let files_clone = files.clone();
        let requests_clone = requests.clone();
        let shutdown_clone = shutdown.clone();
        let handle = thread::spawn(move || {
            while !shutdown_clone.load(Ordering::SeqCst) {
                let (mut stream, _) = match listener.accept() {
                    Ok(pair) => pair,
                    Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(5));
                        continue;
                    }
                    Err(_) => break,
                };
                let _ = stream.set_nonblocking(false);
                let mut buffer = Vec::new();
                let mut temp = [0u8; 4096];
                let header_end = loop {
                    let n = stream.read(&mut temp).unwrap();
                    if n == 0 {
                        break None;
                    }
                    buffer.extend_from_slice(&temp[..n]);
                    if let Some(pos) = buffer.windows(4).position(|w| w == b"\r\n\r\n") {
                        break Some(pos + 4);
                    }
                };
                let Some(header_end) = header_end else {
                    continue;
                };
                let header_text = String::from_utf8_lossy(&buffer[..header_end]).to_string();
                let mut lines = header_text.lines();
                let request_line = lines.next().unwrap_or("");
                let mut parts = request_line.split_whitespace();
                let method = parts.next().unwrap_or("").to_string();
                let path = parts.next().unwrap_or("").to_string();
                let mut content_length = 0usize;
                let mut auth = String::new();
                for line in lines {
                    if let Some((name, value)) = line.split_once(':') {
                        let name = name.trim().to_ascii_lowercase();
                        if name == "content-length" {
                            content_length = value.trim().parse().unwrap_or(0);
                        } else if name == "authorization" {
                            auth = value.trim().to_string();
                        }
                    }
                }
                while buffer.len() < header_end + content_length {
                    let n = stream.read(&mut temp).unwrap();
                    if n == 0 {
                        break;
                    }
                    buffer.extend_from_slice(&temp[..n]);
                }
                let body = buffer[header_end..header_end + content_length].to_vec();
                requests_clone
                    .lock()
                    .unwrap()
                    .push((method.clone(), path.clone(), auth));
                let mut response = Vec::new();
                match method.as_str() {
                    "PROPFIND" => {
                        response.extend_from_slice(
                            b"HTTP/1.1 207 Multi-Status\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                        );
                    }
                    "MKCOL" => {
                        response.extend_from_slice(
                            b"HTTP/1.1 201 Created\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                        );
                    }
                    "PUT" => {
                        files_clone
                            .lock()
                            .unwrap()
                            .insert(path.trim_start_matches('/').to_string(), body);
                        response.extend_from_slice(
                            b"HTTP/1.1 201 Created\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                        );
                    }
                    "GET" => {
                        let key = path.trim_start_matches('/').to_string();
                        let data = files_clone.lock().unwrap().get(&key).cloned();
                        match data {
                            Some(data) => {
                                response.extend_from_slice(
                                    format!(
                                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                                        data.len()
                                    )
                                    .as_bytes(),
                                );
                                response.extend_from_slice(&data);
                            }
                            None => response.extend_from_slice(
                                b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                            ),
                        }
                    }
                    _ => response.extend_from_slice(
                        b"HTTP/1.1 405 Method Not Allowed\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                    ),
                }
                let _ = stream.write_all(&response);
                let _ = stream.flush();
            }
        });
        Self {
            addr,
            files,
            requests,
            shutdown,
            handle: Some(handle),
        }
    }

    fn url(&self) -> String {
        format!("http://{}", self.addr)
    }
}

impl Drop for TestWebDavServer {
    fn drop(&mut self) {
        self.shutdown.store(true, Ordering::SeqCst);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

#[test]
fn http_webdav_client_tests_connection_and_round_trips_bytes() {
    let server = TestWebDavServer::start();
    let client = HttpWebDavClient::new(&server.url(), "user", "pass").unwrap();
    client.test_connection().unwrap();
    client.put("skill.enc", b"ciphertext").unwrap();
    assert_eq!(
        client.get("skill.enc").unwrap(),
        Some(b"ciphertext".to_vec())
    );
    assert_eq!(client.get("missing.enc").unwrap(), None);

    let requests = server.requests.lock().unwrap().clone();
    assert_eq!(requests.len(), 4);
    assert_eq!(requests[0].0, "PROPFIND");
    assert_eq!(requests[1].0, "PUT");
    assert_eq!(requests[2].0, "GET");
    assert_eq!(requests[3].0, "GET");
    assert_eq!(requests[0].2, "Basic dXNlcjpwYXNz");
    assert_eq!(
        server.files.lock().unwrap().get("PulseMuse/skill.enc"),
        Some(&b"ciphertext".to_vec())
    );
}

#[test]
fn http_webdav_client_lists_enc_files_from_propfind() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let handle = thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut buf = [0u8; 4096];
        let _ = stream.read(&mut buf).unwrap();
        let body = r#"<?xml version="1.0"?><d:multistatus xmlns:d="DAV:"><d:response><d:href>/root/personas/</d:href></d:response><d:response><d:href>/root/personas/abc123.enc</d:href></d:response><d:response><d:href>/root/personas/def456.enc</d:href></d:response><d:response><d:href>/root/personas/ignore.txt</d:href></d:response></d:multistatus>"#;
        let response = format!(
            "HTTP/1.1 207 Multi-Status\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            body.len(),
            body
        );
        let _ = stream.write_all(response.as_bytes());
        let _ = stream.flush();
    });
    let client = HttpWebDavClient::new(&format!("http://{addr}/root"), "user", "pass").unwrap();
    let names = client.list("personas").unwrap();
    assert_eq!(
        names,
        vec!["abc123.enc".to_string(), "def456.enc".to_string()]
    );
    handle.join().unwrap();
}

#[test]
fn cards_sync_two_way_with_conflict_copy_and_deletion() {
    let a = TempDir::new("cards-a");
    let b = TempDir::new("cards-b");
    let dav = FakeWebDav::new();
    let s = settings(SyncItems {
        personas: true,
        ..SyncItems::default()
    });
    let conn_a = open_cards(&a.path);
    let conn_b = open_cards(&b.path);
    sync(&a.path, &dav, "pw", &s);
    sync(&b.path, &dav, "pw", &s);

    cards::create_persona(&conn_a, "人设A", "内容A", "开场A").unwrap();
    sync(&a.path, &dav, "pw", &s);
    sync(&b.path, &dav, "pw", &s);
    let b_card = card_by_name(&conn_b, CardKind::Persona, "人设A").unwrap();
    assert_eq!(b_card.content, "内容A");
    assert_eq!(b_card.opening, "开场A");

    let b_id = card_local_id(&conn_b, "personas", &b_card.sync_id);
    cards::update_persona(&conn_b, b_id, "人设A", "B 修改", "开场B").unwrap();
    sync(&b.path, &dav, "pw", &s);
    sync(&a.path, &dav, "pw", &s);
    let a_card = card_by_name(&conn_a, CardKind::Persona, "人设A").unwrap();
    assert_eq!(a_card.content, "B 修改");
    assert_eq!(a_card.opening, "开场B");

    let a_id = card_local_id(&conn_a, "personas", &a_card.sync_id);
    cards::update_persona(&conn_a, a_id, "人设A", "A 版本", "开场A2").unwrap();
    sync(&a.path, &dav, "pw", &s);
    let b_id = card_local_id(&conn_b, "personas", &b_card.sync_id);
    cards::update_persona(&conn_b, b_id, "人设A", "B 版本", "开场B2").unwrap();
    let report = sync(&b.path, &dav, "pw", &s);
    assert!(report.conflicts.iter().any(|item| item == "persona"));
    let b_card = card_by_name(&conn_b, CardKind::Persona, "人设A").unwrap();
    assert_eq!(b_card.content, "B 版本");
    let conflict = cards::list_cards_for_sync(&conn_b, CardKind::Persona)
        .unwrap()
        .into_iter()
        .find(|card| card.name.contains("冲突副本"))
        .unwrap();
    assert_eq!(conflict.content, "A 版本");

    sync(&a.path, &dav, "pw", &s);
    let a_card = card_by_name(&conn_a, CardKind::Persona, "人设A").unwrap();
    assert_eq!(a_card.content, "B 版本");
    assert!(cards::list_cards_for_sync(&conn_a, CardKind::Persona)
        .unwrap()
        .iter()
        .any(|card| card.name.contains("冲突副本")));

    assert!(cards::delete_card_by_sync_id(&conn_a, CardKind::Persona, &a_card.sync_id).unwrap());
    let report = sync(&a.path, &dav, "pw", &s);
    assert!(report.deleted_remote.iter().any(|item| item == "persona"));
    let report = sync(&b.path, &dav, "pw", &s);
    assert!(report.deleted_local.iter().any(|item| item == "persona"));
    assert!(card_by_name(&conn_b, CardKind::Persona, "人设A").is_none());
}

#[test]
fn card_delete_vs_modify_keeps_modified_and_creates_conflict_copy() {
    let a = TempDir::new("card-delmod-a");
    let b = TempDir::new("card-delmod-b");
    let dav = FakeWebDav::new();
    let s = settings(SyncItems {
        personas: true,
        ..SyncItems::default()
    });
    let conn_a = open_cards(&a.path);
    let conn_b = open_cards(&b.path);
    sync(&a.path, &dav, "pw", &s);
    sync(&b.path, &dav, "pw", &s);
    cards::create_persona(&conn_a, "人设D", "原始", "开场").unwrap();
    sync(&a.path, &dav, "pw", &s);
    sync(&b.path, &dav, "pw", &s);

    let card = card_by_name(&conn_a, CardKind::Persona, "人设D").unwrap();
    assert!(cards::delete_card_by_sync_id(&conn_a, CardKind::Persona, &card.sync_id).unwrap());
    sync(&a.path, &dav, "pw", &s);

    let b_card = card_by_name(&conn_b, CardKind::Persona, "人设D").unwrap();
    let b_id = card_local_id(&conn_b, "personas", &b_card.sync_id);
    cards::update_persona(&conn_b, b_id, "人设D", "B 修改版", "开场B").unwrap();
    let report = sync(&b.path, &dav, "pw", &s);
    assert!(report.conflicts.iter().any(|item| item == "persona"));
    let b_card = card_by_name(&conn_b, CardKind::Persona, "人设D").unwrap();
    assert_eq!(b_card.content, "B 修改版");
    assert!(cards::list_cards_for_sync(&conn_b, CardKind::Persona)
        .unwrap()
        .iter()
        .any(|card| card.name.contains("冲突副本") && card.content == "B 修改版"));

    sync(&a.path, &dav, "pw", &s);
    let a_card = card_by_name(&conn_a, CardKind::Persona, "人设D").unwrap();
    assert_eq!(a_card.content, "B 修改版");
}

#[test]
fn worldbooks_and_user_cards_sync() {
    let a = TempDir::new("cards2-a");
    let b = TempDir::new("cards2-b");
    let dav = FakeWebDav::new();
    let s = settings(SyncItems {
        skill: false,
        system_prompt: false,
        personas: false,
        worldbooks: true,
        user_cards: true,
        sessions: false,
        model_config: false,
    });
    let conn_a = open_cards(&a.path);
    let conn_b = open_cards(&b.path);
    cards::create_worldbook(&conn_a, "世界A", "世界内容").unwrap();
    cards::create_user_card(&conn_a, "主角A", "主角内容").unwrap();
    sync(&a.path, &dav, "pw", &s);
    sync(&b.path, &dav, "pw", &s);
    assert!(card_by_name(&conn_b, CardKind::Worldbook, "世界A").is_some());
    assert!(card_by_name(&conn_b, CardKind::UserCard, "主角A").is_some());
}

#[test]
fn model_config_syncs_providers_models_roles_and_conflicts() {
    let a = TempDir::new("model-a");
    let b = TempDir::new("model-b");
    let dav = FakeWebDav::new();
    let s = settings(SyncItems {
        model_config: true,
        ..SyncItems::default()
    });
    write_config(
        &a.path,
        json!({
            "ai": {
                "providers": [{
                    "id": 1,
                    "name": "供应商A",
                    "base_url": "https://api.example/v1",
                    "api_key": "sk-secret"
                }],
                "models": [{"id": 1, "provider_id": 1, "model": "model-x"}],
                "roles": {
                    "chat": {"model_id": 1, "reasoning_effort": "high"},
                    "memory": {"model_id": null, "reasoning_effort": "none"},
                    "assist": {"model_id": 1, "reasoning_effort": "low"}
                }
            }
        }),
    );
    write_config(&b.path, json!({"ai": {"skill": "保留的规则"}}));

    let report = sync(&a.path, &dav, "pw", &s);
    assert!(report.pushed.iter().any(|item| item == "model_config"));
    let files = dav.snapshot();
    assert!(files.contains_key("model_config.enc"));
    let text = String::from_utf8_lossy(&files["model_config.enc"]);
    assert!(!text.contains("sk-secret"));
    assert!(!text.contains("供应商A"));

    let report = sync(&b.path, &dav, "pw", &s);
    assert!(report.pulled.iter().any(|item| item == "model_config"));
    let cfg_b = read_config(&b.path);
    assert_eq!(cfg_b["ai"]["providers"][0]["api_key"], "");
    let registry_b =
        pulsemuse_core::config::model_registry_value(&b.path.join("config.json")).unwrap();
    // API Key 只保存在本机安全存储，不随 WebDAV 同步。
    assert_eq!(registry_b["providers"][0]["api_key"], "");
    assert_eq!(cfg_b["ai"]["models"][0]["model"], "model-x");
    assert_eq!(cfg_b["ai"]["roles"]["chat"]["reasoning_effort"], "high");
    assert_eq!(cfg_b["ai"]["skill"], "保留的规则");

    let mut a_cfg = read_config(&a.path);
    a_cfg["ai"]["providers"][0]["name"] = json!("A 供应商");
    write_config(&a.path, a_cfg);
    sync(&a.path, &dav, "pw", &s);
    let mut b_cfg = read_config(&b.path);
    b_cfg["ai"]["providers"][0]["name"] = json!("B 供应商");
    write_config(&b.path, b_cfg);
    let report = sync(&b.path, &dav, "pw", &s);
    assert!(report.conflicts.iter().any(|item| item == "model_config"));
    assert_eq!(
        read_config(&b.path)["ai"]["providers"][0]["name"],
        "B 供应商"
    );
    let copies = conflict_copies(&b.path);
    assert!(copies.iter().any(|copy| {
        copy["item"] == "model_config" && copy["content"]["providers"][0]["name"] == "A 供应商"
    }));
    sync(&a.path, &dav, "pw", &s);
    assert_eq!(
        read_config(&a.path)["ai"]["providers"][0]["name"],
        "B 供应商"
    );

    write_config(
        &b.path,
        json!({
            "ai": {
                "providers": [],
                "models": [],
                "roles": {
                    "chat": {"model_id": null, "reasoning_effort": "low"},
                    "memory": {"model_id": null, "reasoning_effort": "none"},
                    "assist": {"model_id": null, "reasoning_effort": "low"}
                }
            }
        }),
    );
    let report = sync(&b.path, &dav, "pw", &s);
    assert!(report.deleted_remote.iter().any(|item| item == "model_config"));
    let report = sync(&a.path, &dav, "pw", &s);
    assert!(report.deleted_local.iter().any(|item| item == "model_config"));
    let cfg_a = read_config(&a.path);
    assert_eq!(cfg_a["ai"]["providers"].as_array().unwrap().len(), 0);
    assert_eq!(cfg_a["ai"]["models"].as_array().unwrap().len(), 0);
}

#[test]
fn wrong_password_does_not_overwrite_card_or_model_remote() {
    let a = TempDir::new("wrong-card-a");
    let b = TempDir::new("wrong-card-b");
    let dav = FakeWebDav::new();
    let s = settings(SyncItems {
        personas: true,
        model_config: true,
        ..SyncItems::default()
    });
    let conn_a = open_cards(&a.path);
    cards::create_persona(&conn_a, "人设W", "内容W", "开场W").unwrap();
    write_config(
        &a.path,
        json!({
            "ai": {
                "providers": [{
                    "id": 1,
                    "name": "P",
                    "base_url": "https://x/v1",
                    "api_key": "k"
                }],
                "models": [{"id": 1, "provider_id": 1, "model": "m"}],
                "roles": {
                    "chat": {"model_id": 1, "reasoning_effort": "low"},
                    "memory": {"model_id": null, "reasoning_effort": "none"},
                    "assist": {"model_id": null, "reasoning_effort": "low"}
                }
            }
        }),
    );
    sync(&a.path, &dav, "pw", &s);
    let before = dav.snapshot();

    let conn_b = open_cards(&b.path);
    cards::create_persona(&conn_b, "人设W", "B 修改", "开场B").unwrap();
    write_config(
        &b.path,
        json!({
            "ai": {
                "providers": [{
                    "id": 1,
                    "name": "B",
                    "base_url": "https://x/v1",
                    "api_key": "k"
                }],
                "models": [{"id": 1, "provider_id": 1, "model": "m"}],
                "roles": {
                    "chat": {"model_id": 1, "reasoning_effort": "low"},
                    "memory": {"model_id": null, "reasoning_effort": "none"},
                    "assist": {"model_id": null, "reasoning_effort": "low"}
                }
            }
        }),
    );
    let err = sync_with_client(&b.path, &b.path.join("config.json"), "wrong", &dav, &s)
        .unwrap_err();
    assert!(err.contains("同步密码错误"), "{err}");
    assert_eq!(dav.snapshot(), before);
}

#[test]
fn disabled_card_and_model_items_are_not_synced() {
    let a = TempDir::new("toggle-a");
    let b = TempDir::new("toggle-b");
    let dav = FakeWebDav::new();
    let conn_a = open_cards(&a.path);
    cards::create_persona(&conn_a, "不勾选人设", "内容", "开场").unwrap();
    write_config(
        &a.path,
        json!({
            "ai": {
                "providers": [{
                    "id": 1,
                    "name": "P",
                    "base_url": "https://x/v1",
                    "api_key": "k"
                }],
                "models": [{"id": 1, "provider_id": 1, "model": "m"}],
                "roles": {
                    "chat": {"model_id": 1, "reasoning_effort": "low"},
                    "memory": {"model_id": null, "reasoning_effort": "none"},
                    "assist": {"model_id": null, "reasoning_effort": "low"}
                }
            }
        }),
    );
    let none = settings(SyncItems {
        skill: false,
        system_prompt: false,
        personas: false,
        worldbooks: false,
        user_cards: false,
        sessions: false,
        model_config: false,
    });
    let report = sync(&a.path, &dav, "pw", &none);
    assert!(report.note.is_some());
    assert!(dav.snapshot().is_empty());

    let enabled = settings(SyncItems {
        skill: false,
        system_prompt: false,
        personas: true,
        worldbooks: false,
        user_cards: false,
        sessions: false,
        model_config: true,
    });
    sync(&a.path, &dav, "pw", &enabled);
    let files = dav.snapshot();
    assert!(files.keys().any(|key| key.starts_with("personas/")));
    assert!(files.contains_key("model_config.enc"));

    let conn_b = open_cards(&b.path);
    sync(&b.path, &dav, "pw", &enabled);
    assert!(card_by_name(&conn_b, CardKind::Persona, "不勾选人设").is_some());
    assert_eq!(read_config(&b.path)["ai"]["providers"][0]["name"], "P");
}

#[test]
fn fresh_device_merges_builtin_persona_without_conflict_copy() {
    let a = TempDir::new("builtin-a");
    let b = TempDir::new("builtin-b");
    let dav = FakeWebDav::new();
    let s = settings(SyncItems {
        personas: true,
        ..SyncItems::default()
    });
    let conn_a = open_cards(&a.path);
    let conn_b = open_cards(&b.path);
    sync(&a.path, &dav, "pw", &s);
    let report = sync(&b.path, &dav, "pw", &s);
    assert!(report.conflicts.is_empty(), "{:?}", report.conflicts);
    let cards_a = cards::list_cards_for_sync(&conn_a, CardKind::Persona).unwrap();
    let cards_b = cards::list_cards_for_sync(&conn_b, CardKind::Persona).unwrap();
    assert_eq!(cards_a.len(), 1);
    assert_eq!(cards_b.len(), 1);
    assert_eq!(cards_b[0].sync_id, cards::BUILTIN_PERSONA_SYNC_ID);
}

fn open_sessions(dir: &Path) -> Connection {
    let conn = Connection::open(dir.join("ai.db")).unwrap();
    cards::ensure_card_schema(&conn).unwrap();
    pulsemuse_core::sessions::ensure_session_schema(&conn).unwrap();
    pulsemuse_core::memory::init_schema(&conn).unwrap();
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS memory_schedule_state (
             session_id INTEGER PRIMARY KEY REFERENCES sessions(id) ON DELETE CASCADE,
             state TEXT NOT NULL DEFAULT 'idle',
             processed_layers INTEGER NOT NULL DEFAULT 0,
             last_error TEXT,
             last_request_id TEXT,
             last_summary TEXT,
             last_updated_at INTEGER,
             retry_count INTEGER NOT NULL DEFAULT 0,
             skipped_count INTEGER NOT NULL DEFAULT 0
         );",
    )
    .unwrap();
    conn
}

fn session_only_settings() -> SyncSettings {
    settings(SyncItems {
        skill: false,
        system_prompt: false,
        personas: false,
        worldbooks: false,
        user_cards: false,
        sessions: true,
        model_config: false,
    })
}

fn seed_session(conn: &Connection, name: &str) -> (i64, String) {
    cards::create_persona(conn, "人设S", "人设内容S", "开场白S").unwrap();
    cards::create_worldbook(conn, "世界S", "世界内容S").unwrap();
    cards::create_user_card(conn, "主角S", "主角内容S").unwrap();
    let persona = card_by_name(conn, CardKind::Persona, "人设S").unwrap();
    let worldbook = card_by_name(conn, CardKind::Worldbook, "世界S").unwrap();
    let user_card = card_by_name(conn, CardKind::UserCard, "主角S").unwrap();
    let persona_id = card_local_id(conn, "personas", &persona.sync_id);
    let worldbook_id = card_local_id(conn, "worldbooks", &worldbook.sync_id);
    let user_card_id = card_local_id(conn, "user_cards", &user_card.sync_id);
    let session_id = pulsemuse_core::sessions::create_session(
        conn,
        Some(name),
        persona_id,
        Some(worldbook_id),
        Some(user_card_id),
    )
    .unwrap();
    pulsemuse_core::sessions::insert_message(conn, session_id, "user", "你好").unwrap();
    pulsemuse_core::sessions::insert_message_with_control(
        conn,
        session_id,
        "assistant",
        "回应",
        true,
        &[serde_json::json!({"ok": true, "action": "vibrate", "level": 30})],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO memory_rows (session_id, table_id, row_id, data, updated_at)
         VALUES (?1, 'global_data', 1, ?2, 100)",
        rusqlite::params![session_id, r#"{"time":"黄昏","location":"港口"}"#],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO memory_table_settings (session_id, table_id, injection_mode)
         VALUES (?1, 'global_data', 'full')",
        [session_id],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO memory_counters (session_id, table_id, last_row_id, last_code)
         VALUES (?1, 'global_data', 1, 0)",
        [session_id],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO memory_schedule_state (session_id, state, processed_layers)
         VALUES (?1, 'idle', 2)",
        [session_id],
    )
    .unwrap();
    let sync_id: String = conn
        .query_row(
            "SELECT sync_id FROM sessions WHERE id = ?1",
            [session_id],
            |row| row.get(0),
        )
        .unwrap();
    (session_id, sync_id)
}

fn session_id_by_sync_id(conn: &Connection, sync_id: &str) -> Option<i64> {
    conn.query_row(
        "SELECT id FROM sessions WHERE sync_id = ?1",
        [sync_id],
        |row| row.get(0),
    )
    .optional()
    .unwrap()
}

fn session_names(conn: &Connection) -> Vec<String> {
    conn.prepare("SELECT name FROM sessions ORDER BY id ASC")
        .unwrap()
        .query_map([], |row| row.get(0))
        .unwrap()
        .collect::<rusqlite::Result<Vec<_>>>()
        .unwrap()
}

#[test]
fn session_records_sync_metadata_messages_memory_and_embedded_snapshots() {
    let a = TempDir::new("session-a");
    let b = TempDir::new("session-b");
    let dav = FakeWebDav::new();
    let s = session_only_settings();
    let conn_a = open_sessions(&a.path);
    let (_, sync_id) = seed_session(&conn_a, "冒险");

    let report = sync(&a.path, &dav, "pw", &s);
    assert!(report.pushed.iter().any(|item| item == "session"), "{report:?}");
    let files = dav.snapshot();
    let bytes = files
        .get(&format!("sessions/{sync_id}.enc"))
        .expect("session file uploaded");
    let text = String::from_utf8_lossy(bytes);
    assert!(!text.contains("冒险"));
    assert!(!text.contains("人设内容S"));
    let decrypted = crypto::decrypt_json("pw", bytes).unwrap();
    assert_eq!(decrypted["item"], "session");
    let content = &decrypted["content"];
    assert_eq!(content["name"], "冒险");
    assert_eq!(content["persona"]["content"], "人设内容S");
    assert_eq!(content["worldbook"]["content"], "世界内容S");
    assert_eq!(content["user_card"]["content"], "主角内容S");
    assert_eq!(content["messages"].as_array().unwrap().len(), 3);
    assert_eq!(content["messages"][2]["control"][0]["action"], "vibrate");
    assert_eq!(content["memory"]["rows"][0]["data"]["location"], "港口");

    let report = sync(&b.path, &dav, "pw", &s);
    assert!(report.pulled.iter().any(|item| item == "session"), "{report:?}");
    let conn_b = open_sessions(&b.path);
    let session_id = session_id_by_sync_id(&conn_b, &sync_id).unwrap();
    let ctx = pulsemuse_core::sessions::session_context(&conn_b, session_id).unwrap();
    assert_eq!(ctx.persona, "人设内容S");
    assert_eq!(ctx.worldbook.as_deref(), Some("世界内容S"));
    assert_eq!(ctx.user_card.as_deref(), Some("主角内容S"));
    let messages = pulsemuse_core::sessions::load_messages(&conn_b, session_id).unwrap();
    assert_eq!(messages.len(), 3);
    assert!(messages[0].is_opening);
    assert!(messages[2].has_control);
    let control: serde_json::Value =
        serde_json::from_str(&messages[2].control).unwrap();
    assert_eq!(control[0]["action"], "vibrate");
    assert_eq!(control[0]["level"], 30);
    let rows = pulsemuse_core::memory::rows_value(&conn_b, session_id, "global_data").unwrap();
    assert_eq!(rows["rows"][0]["location"], "港口");
    let def = pulsemuse_core::memory::table_def("global_data").unwrap();
    let mode = pulsemuse_core::memory::effective_injection_mode(&conn_b, session_id, def).unwrap();
    assert_eq!(mode.as_str(), "full");
    let processed_layers: i64 = conn_b
        .query_row(
            "SELECT processed_layers FROM memory_schedule_state WHERE session_id = ?1",
            [session_id],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(processed_layers, 2);
    pulsemuse_core::sessions::insert_message(&conn_b, session_id, "user", "继续").unwrap();
    assert_eq!(
        pulsemuse_core::sessions::load_messages(&conn_b, session_id)
            .unwrap()
            .len(),
        4
    );
}

#[test]
fn session_sync_two_way_conflict_keeps_both_versions() {
    let a = TempDir::new("session-conflict-a");
    let b = TempDir::new("session-conflict-b");
    let dav = FakeWebDav::new();
    let s = session_only_settings();
    let conn_a = open_sessions(&a.path);
    let (_, sync_id) = seed_session(&conn_a, "原始会话");
    sync(&a.path, &dav, "pw", &s);
    sync(&b.path, &dav, "pw", &s);

    let conn_b = open_sessions(&b.path);
    let b_session = session_id_by_sync_id(&conn_b, &sync_id).unwrap();
    pulsemuse_core::sessions::insert_message(&conn_b, b_session, "user", "B 新消息").unwrap();
    let report = sync(&b.path, &dav, "pw", &s);
    assert!(report.pushed.iter().any(|item| item == "session"), "{report:?}");
    let report = sync(&a.path, &dav, "pw", &s);
    assert!(report.pulled.iter().any(|item| item == "session"), "{report:?}");
    let a_session = session_id_by_sync_id(&conn_a, &sync_id).unwrap();
    assert_eq!(
        pulsemuse_core::sessions::load_messages(&conn_a, a_session)
            .unwrap()
            .len(),
        4
    );

    pulsemuse_core::sessions::rename_session(&conn_a, a_session, "A 版本").unwrap();
    sync(&a.path, &dav, "pw", &s);
    pulsemuse_core::sessions::rename_session(&conn_b, b_session, "B 版本").unwrap();
    let report = sync(&b.path, &dav, "pw", &s);
    assert!(report.conflicts.iter().any(|item| item == "session"), "{report:?}");
    let names = session_names(&conn_b);
    assert!(names.iter().any(|name| name == "B 版本"), "{names:?}");
    assert!(
        names
            .iter()
            .any(|name| name.starts_with("A 版本（冲突副本")),
        "{names:?}"
    );
    let conflict_count = dav
        .snapshot()
        .keys()
        .filter(|path| path.starts_with("sessions/") && path.ends_with(".enc"))
        .count();
    assert_eq!(conflict_count, 2);

    sync(&a.path, &dav, "pw", &s);
    let names = session_names(&conn_a);
    assert!(names.iter().any(|name| name == "B 版本"), "{names:?}");
    assert!(
        names
            .iter()
            .any(|name| name.starts_with("A 版本（冲突副本")),
        "{names:?}"
    );
}

#[test]
fn session_deletion_propagates_and_delete_vs_modify_keeps_modified() {
    let a = TempDir::new("session-delete-a");
    let b = TempDir::new("session-delete-b");
    let dav = FakeWebDav::new();
    let s = session_only_settings();
    let conn_a = open_sessions(&a.path);
    let (a_session, sync_id) = seed_session(&conn_a, "待删除会话");
    sync(&a.path, &dav, "pw", &s);
    sync(&b.path, &dav, "pw", &s);

    pulsemuse_core::sessions::delete_session(&conn_a, a_session).unwrap();
    let report = sync(&a.path, &dav, "pw", &s);
    assert!(report.deleted_remote.iter().any(|item| item == "session"), "{report:?}");
    let report = sync(&b.path, &dav, "pw", &s);
    assert!(report.deleted_local.iter().any(|item| item == "session"), "{report:?}");
    let conn_b = open_sessions(&b.path);
    assert!(session_id_by_sync_id(&conn_b, &sync_id).is_none());

    let (a_session, sync_id) = seed_session(&conn_a, "删除与修改");
    sync(&a.path, &dav, "pw", &s);
    sync(&b.path, &dav, "pw", &s);
    pulsemuse_core::sessions::delete_session(&conn_a, a_session).unwrap();
    sync(&a.path, &dav, "pw", &s);
    let conn_b = open_sessions(&b.path);
    let b_session = session_id_by_sync_id(&conn_b, &sync_id).unwrap();
    pulsemuse_core::sessions::rename_session(&conn_b, b_session, "B 修改版").unwrap();
    let report = sync(&b.path, &dav, "pw", &s);
    assert!(report.conflicts.iter().any(|item| item == "session"), "{report:?}");
    let names = session_names(&conn_b);
    assert!(names.iter().any(|name| name == "B 修改版"), "{names:?}");
    assert!(
        names
            .iter()
            .any(|name| name.starts_with("B 修改版（冲突副本")),
        "{names:?}"
    );
    sync(&a.path, &dav, "pw", &s);
    let names = session_names(&conn_a);
    assert!(names.iter().any(|name| name == "B 修改版"), "{names:?}");
}

#[test]
fn session_sync_item_toggle_skips_session_records() {
    let a = TempDir::new("session-toggle-a");
    let b = TempDir::new("session-toggle-b");
    let dav = FakeWebDav::new();
    let conn_a = open_sessions(&a.path);
    let (_, sync_id) = seed_session(&conn_a, "不勾选会话");
    let disabled = settings(SyncItems {
        skill: false,
        system_prompt: false,
        personas: false,
        worldbooks: false,
        user_cards: false,
        sessions: false,
        model_config: false,
    });
    let report = sync(&a.path, &dav, "pw", &disabled);
    assert!(report.note.is_some());
    assert!(dav.snapshot().is_empty());

    let enabled = session_only_settings();
    sync(&a.path, &dav, "pw", &enabled);
    assert!(dav.snapshot().contains_key(&format!("sessions/{sync_id}.enc")));
    sync(&b.path, &dav, "pw", &enabled);
    let conn_b = open_sessions(&b.path);
    assert!(session_id_by_sync_id(&conn_b, &sync_id).is_some());
}

#[test]
fn wrong_password_does_not_overwrite_session_remote() {
    let a = TempDir::new("session-wrong-a");
    let b = TempDir::new("session-wrong-b");
    let dav = FakeWebDav::new();
    let s = session_only_settings();
    let conn_a = open_sessions(&a.path);
    let (_, sync_id) = seed_session(&conn_a, "原始会话");
    sync(&a.path, &dav, "pw", &s);
    let before = dav.snapshot();

    let conn_b = open_sessions(&b.path);
    sync(&b.path, &dav, "pw", &s);
    let b_session = session_id_by_sync_id(&conn_b, &sync_id).unwrap();
    pulsemuse_core::sessions::rename_session(&conn_b, b_session, "B 本地修改").unwrap();
    let err = sync_with_client(&b.path, &b.path.join("config.json"), "wrong", &dav, &s)
        .unwrap_err();
    assert!(err.contains("同步密码错误"), "{err}");
    assert_eq!(dav.snapshot(), before);
    let name: String = conn_b
        .query_row(
            "SELECT name FROM sessions WHERE id = ?1",
            [b_session],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(name, "B 本地修改");
}

#[test]
fn missing_remote_files_do_not_delete_local_data() {
    let a = TempDir::new("missing-remote-a");
    let dav = FakeWebDav::new();
    let s = settings(SyncItems {
        personas: true,
        sessions: true,
        ..SyncItems::default()
    });
    write_config(
        &a.path,
        json!({
            "ai": {
                "shared_skill": "共享秘密规则",
                "skill": "设备秘密规则",
                "system_prompt": "秘密系统提示",
            }
        }),
    );
    let conn = open_sessions(&a.path);
    cards::create_persona(&conn, "人设M", "内容M", "开场M").unwrap();
    let (_, sync_id) = seed_session(&conn, "会话M");
    sync(&a.path, &dav, "pw", &s);
    assert!(!dav.snapshot().is_empty());

    // 同一 URL 下远端文件全部缺失（例如新目录），不能当作删除传播。
    let empty = FakeWebDav::new();
    let report = sync(&a.path, &empty, "pw", &s);
    assert!(report.deleted_local.is_empty(), "{report:?}");
    assert_eq!(read_config(&a.path)["ai"]["skill"], "设备秘密规则");
    assert!(card_by_name(&conn, CardKind::Persona, "人设M").is_some());
    assert!(session_id_by_sync_id(&conn, &sync_id).is_some());
    assert!(empty.snapshot().contains_key("skill.enc"));
    assert!(empty.snapshot().keys().any(|key| key.starts_with("personas/")));
    assert!(empty
        .snapshot()
        .contains_key(&format!("sessions/{sync_id}.enc")));
}

#[test]
fn sync_state_is_scoped_to_webdav_url() {
    let a = TempDir::new("scope-a");
    let dav1 = FakeWebDav::new();
    let s1 = settings(SyncItems::default());
    write_config(
        &a.path,
        json!({
            "ai": {
                "shared_skill": "共享秘密规则",
                "skill": "设备秘密规则",
                "system_prompt": "秘密系统提示",
            }
        }),
    );
    sync(&a.path, &dav1, "pw", &s1);

    let dav2 = FakeWebDav::new();
    let mut s2 = s1.clone();
    s2.url = "https://dav.example/other".into();
    let report = sync(&a.path, &dav2, "pw", &s2);
    assert!(report.deleted_local.is_empty(), "{report:?}");
    assert_eq!(read_config(&a.path)["ai"]["skill"], "设备秘密规则");
    assert!(dav2.snapshot().contains_key("skill.enc"));
}
