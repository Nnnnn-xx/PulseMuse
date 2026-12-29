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

use pulsemuse_core::sync::crypto;
use pulsemuse_core::sync::{
    read_sync_settings, sync_with_client, write_sync_settings, HttpWebDavClient, SyncItems,
    SyncReport, SyncSettings, WebDav,
};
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
        server.files.lock().unwrap().get("skill.enc"),
        Some(&b"ciphertext".to_vec())
    );
}
