use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use serde::Serialize;
use serde_json::{json, Value};

use pulsemuse_core::control::ControlCore;
use pulsemuse_core::device::{
    Device, DeviceAction, DeviceCapabilities, DeviceKind, DeviceSelection, DiscoveredDevice,
};
use crate::devices::tfrock::TfRockTransport;
use crate::platform::DesktopPlatform;
use crate::service::{self, ServiceBackend, ServiceRuntime};
use pulsemuse_core::secrets;
use pulsemuse_core::settings::{default_config_path, load_config, update_config};
use crate::sound::SoundMonitor;
use pulsemuse_core::wave::WaveStep;

const DEFAULT_API_PORT: u16 = 8765;
const DEFAULT_LISTEN: &str = "127.0.0.1";
const SERVICE_API_KEY_SECRET: &str = "service_api_key";
const MIN_API_KEY_LEN: usize = 16;

#[derive(Clone, Serialize)]
pub struct ServiceInfo {
    pub enabled: bool,
    pub port: u16,
    pub listen: String,
    pub key: String,
    pub error: Option<String>,
    pub urls: Vec<String>,
}

struct Inner {
    core: ControlCore,
    service: Mutex<ServiceInfo>,
    service_runtime: Mutex<ServiceRuntime>,
    service_op: Mutex<()>,
    config_path: PathBuf,
    closing: AtomicBool,
}

#[derive(Clone)]
pub struct Controller {
    inner: Arc<Inner>,
}

fn generate_key() -> String {
    use rand::distributions::Alphanumeric;
    use rand::Rng;
    rand::thread_rng()
        .sample_iter(&Alphanumeric)
        .take(24)
        .map(char::from)
        .collect()
}

fn check_port(value: Option<i64>) -> Result<u16, String> {
    match value {
        Some(p) if (1..=65535).contains(&p) => Ok(p as u16),
        _ => Err("端口必须是 1–65535 的整数".into()),
    }
}

fn check_api_key(value: Option<String>) -> Result<String, String> {
    let Some(key) = value else {
        return Err("鉴权密钥必须是字符串".into());
    };
    let len = key.chars().count();
    if len < MIN_API_KEY_LEN {
        return Err(format!("鉴权密钥至少需要 {MIN_API_KEY_LEN} 个字符"));
    }
    if len > 256 {
        return Err("鉴权密钥不能超过 256 个字符".into());
    }
    if key.chars().any(|c| c.is_whitespace()) {
        return Err("鉴权密钥不能包含空白字符".into());
    }
    Ok(key)
}

fn check_listen(value: Option<&str>) -> Result<String, String> {
    match value.map(str::trim) {
        None | Some("") | Some("127.0.0.1") => Ok(DEFAULT_LISTEN.into()),
        Some("0.0.0.0") => Ok("0.0.0.0".into()),
        Some(_) => Err("监听地址只能是 127.0.0.1 或 0.0.0.0".into()),
    }
}

fn load_device_selection(config_path: &Path) -> DeviceSelection {
    let cfg = load_config(config_path);
    let device = cfg.get("device");
    let address = device
        .and_then(|d| d.get("address"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string);
    let name = device
        .and_then(|d| d.get("name"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or("TF-ROCK")
        .to_string();
    let kind = device
        .and_then(|d| d.get("kind"))
        .and_then(Value::as_str)
        .and_then(|raw| DeviceKind::parse(raw).ok())
        .unwrap_or(DeviceKind::TfRock);
    DeviceSelection { address, name, kind }
}

pub async fn scan_devices(
    kind: &str,
    timeout_secs: u64,
) -> Result<Vec<DiscoveredDevice>, String> {
    match DeviceKind::parse(kind)? {
        DeviceKind::TfRock => crate::devices::tfrock::ble::scan_devices(timeout_secs).await,
    }
}

fn local_urls(port: u16, listen: &str) -> Vec<String> {
    if listen == DEFAULT_LISTEN {
        return vec![format!("http://127.0.0.1:{port}")];
    }
    let mut ips = Vec::new();
    if let Ok(sock) = std::net::UdpSocket::bind("0.0.0.0:0") {
        if sock.connect("8.8.8.8:80").is_ok() {
            if let Ok(addr) = sock.local_addr() {
                let ip = addr.ip().to_string();
                if !ip.starts_with("127.") {
                    ips.push(ip);
                }
            }
        }
    }
    if ips.is_empty() {
        ips.push("127.0.0.1".into());
    }
    ips.into_iter().map(|ip| format!("http://{ip}:{port}")).collect()
}

impl Controller {
    pub fn new(address: Option<String>, name: Option<String>) -> Self {
        Self::new_with_config(default_config_path(), address, name, true)
    }

    fn new_with_config(
        config_path: PathBuf,
        address: Option<String>,
        name: Option<String>,
        spawn_worker: bool,
    ) -> Self {
        let cfg = load_config(&config_path);
        let port = cfg
            .get("port")
            .and_then(Value::as_i64)
            .and_then(|p| check_port(Some(p)).ok())
            .unwrap_or(DEFAULT_API_PORT);
        let listen = check_listen(cfg.pointer("/service/listen").and_then(Value::as_str))
            .unwrap_or_else(|_| DEFAULT_LISTEN.into());
        let legacy_key = cfg
            .get("api_key")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|k| !k.is_empty())
            .map(str::to_string);
        if let Some(legacy) = legacy_key {
            if secrets::get(&config_path, SERVICE_API_KEY_SECRET).is_none() {
                let _ = secrets::set(&config_path, SERVICE_API_KEY_SECRET, Some(&legacy));
            }
            // 只有安全存储确实拿到密钥后才清掉旧明文，避免写入失败时丢 key。
            if secrets::get(&config_path, SERVICE_API_KEY_SECRET).is_some() {
                let _ = update_config(&config_path, &json!({ "api_key": "" }));
            }
        }
        let key = secrets::get(&config_path, SERVICE_API_KEY_SECRET)
            .and_then(|k| check_api_key(Some(k)).ok())
            .unwrap_or_else(generate_key);

        let mut selection = load_device_selection(&config_path);
        if let Some(address) = address {
            selection.address = Some(address);
        }
        if let Some(name) = name {
            selection.name = name;
        }
        let monitor = Arc::new(SoundMonitor::new());
        let transport = Arc::new(TfRockTransport);
        let platform = Arc::new(DesktopPlatform);
        let core = if spawn_worker {
            ControlCore::new(transport, monitor, platform, selection)
        } else {
            ControlCore::new_detached(transport, monitor, platform, selection)
        };
        let inner = Arc::new(Inner {
            core,
            service: Mutex::new(ServiceInfo {
                enabled: false,
                port,
                listen,
                key,
                error: None,
                urls: Vec::new(),
            }),
            service_runtime: Mutex::new(ServiceRuntime::default()),
            service_op: Mutex::new(()),
            config_path,
            closing: AtomicBool::new(false),
        });
        Controller { inner }
    }

    /// 测试用构造：指定配置路径且不启动 BLE 扫描线程。
    #[cfg(test)]
    pub(crate) fn new_for_test(config_path: PathBuf) -> Self {
        Self::new_with_config(config_path, None, Some("TF-ROCK".into()), false)
    }

    // ------------------------------------------------------------ 状态与 API

    pub fn get_state(&self) -> Value {
        let mut state = self.inner.core.get_state();
        state["service"] = json!(self.inner.service.lock().unwrap().clone());
        state
    }

    pub fn is_connected(&self) -> bool {
        self.inner.core.is_connected()
    }

    pub fn vibrate(&self, level: i64) -> Result<Value, String> {
        self.inner.core.vibrate(level)?;
        Ok(self.get_state())
    }

    pub fn stop(&self) -> Result<Value, String> {
        self.inner.core.stop()?;
        Ok(self.get_state())
    }

    pub fn set_mode(&self, mode: i64) -> Result<Value, String> {
        self.inner.core.set_mode(mode)?;
        Ok(self.get_state())
    }

    pub fn set_heat(&self, on: bool) -> Result<Value, String> {
        self.inner.core.set_heat(on)?;
        Ok(self.get_state())
    }

    pub fn connect_device(
        &self,
        address: Option<String>,
        name: String,
        kind: String,
    ) -> Result<Value, String> {
        self.inner.core.connect_device(address, name, kind)?;
        let selection = self.inner.core.selected_device();
        let _ = update_config(
            &self.inner.config_path,
            &json!({
                "device": {
                    "address": selection.address,
                    "name": selection.name,
                    "kind": selection.kind.as_str(),
                }
            }),
        );
        Ok(self.get_state())
    }

    pub fn reconnect(&self) -> Value {
        self.inner.core.reconnect();
        self.get_state()
    }

    pub fn set_sound(&self, on: bool) -> Value {
        self.inner.core.set_sound(on);
        self.get_state()
    }

    pub fn set_sensitivity(&self, value: f64) -> f64 {
        self.inner.core.set_sensitivity(value)
    }

    pub fn start_wave(&self, steps: Value, loop_flag: bool) -> Result<Value, String> {
        self.inner.core.start_wave(steps, loop_flag)?;
        Ok(self.get_state())
    }

    pub fn start_wave_steps(&self, steps: Vec<WaveStep>, loop_flag: bool) -> Result<Value, String> {
        self.inner.core.start_wave_steps(steps, loop_flag)?;
        Ok(self.get_state())
    }

    pub fn stop_wave(&self) -> Value {
        self.inner.core.stop_wave();
        self.get_state()
    }

    pub fn api_status(&self) -> Result<Value, String> {
        self.inner.core.api_status()
    }

    pub fn service_key(&self) -> String {
        self.inner.service.lock().unwrap().key.clone()
    }

    /// 接口服务开关：开启后同一端口同时提供普通接口与 MCP 接口；关闭即停止监听并释放端口。
    /// 开关状态不持久化。
    pub fn set_service(
        &self,
        enabled: bool,
        port: Option<i64>,
        api_key: Option<String>,
        listen: Option<String>,
    ) -> Value {
        let _guard = self.inner.service_op.lock().unwrap();
        if !enabled {
            self.stop_service();
            return self.get_state();
        }

        let port_val = match check_port(port) {
            Ok(p) => p,
            Err(e) => {
                self.set_service_error(&e);
                return self.get_state();
            }
        };
        let key_val = match check_api_key(api_key) {
            Ok(k) => k,
            Err(e) => {
                self.set_service_error(&e);
                return self.get_state();
            }
        };
        let listen_val = match check_listen(listen.as_deref()) {
            Ok(value) => value,
            Err(e) => {
                self.set_service_error(&e);
                return self.get_state();
            }
        };

        let current_listen = self.inner.service.lock().unwrap().listen.clone();
        let running = self
            .inner
            .service_runtime
            .lock()
            .unwrap()
            .port
            .map(|running_port| running_port == port_val && current_listen == listen_val)
            .unwrap_or(false);
        if !running {
            self.stop_service();
            let server = match tiny_http::Server::http((listen_val.as_str(), port_val)) {
                Ok(server) => server,
                Err(e) => {
                    self.set_service_error(&format!("无法监听端口 {port_val}：{e}"));
                    return self.get_state();
                }
            };
            if let Err(e) = self.save_config(port_val, &listen_val, &key_val) {
                self.set_service_error(&format!("保存接口服务配置失败：{e}"));
                return self.get_state();
            }
            let stop = Arc::new(AtomicBool::new(false));
            let backend: Arc<dyn ServiceBackend> = Arc::new(self.clone());
            let stop_flag = stop.clone();
            let thread = thread::Builder::new()
                .name("tfrock-http".into())
                .spawn(move || service::run(server, backend, stop_flag))
                .ok();
            let mut rt = self.inner.service_runtime.lock().unwrap();
            rt.stop = Some(stop);
            rt.thread = thread;
            rt.port = Some(port_val);
        } else if let Err(e) = self.save_config(port_val, &listen_val, &key_val) {
            self.set_service_error(&format!("保存接口服务配置失败：{e}"));
            return self.get_state();
        }
        let urls = local_urls(port_val, &listen_val);
        self.update_service(|st| {
            st.enabled = true;
            st.port = port_val;
            st.listen = listen_val.clone();
            st.key = key_val.clone();
            st.error = None;
            st.urls = urls;
        });
        self.get_state()
    }

    pub fn shutdown(&self) {
        if self.inner.closing.swap(true, Ordering::SeqCst) {
            return;
        }
        {
            let _guard = self.inner.service_op.lock().unwrap();
            self.stop_service();
        }
        self.inner.core.shutdown();
    }

    // ------------------------------------------------------------ 内部

    fn update_service<F: FnOnce(&mut ServiceInfo)>(&self, f: F) {
        let mut st = self.inner.service.lock().unwrap();
        f(&mut st);
    }

    fn set_service_error(&self, msg: &str) {
        self.update_service(|st| {
            st.error = Some(msg.to_string());
            st.urls.clear();
        });
    }

    fn stop_service(&self) {
        let (stop, thread, port) = {
            let mut rt = self.inner.service_runtime.lock().unwrap();
            let port = rt.port.take();
            (rt.stop.take(), rt.thread.take(), port)
        };
        if let Some(stop) = stop {
            stop.store(true, Ordering::SeqCst);
        }
        if let Some(thread) = thread {
            let _ = thread.join();
        }
        if let Some(port) = port {
            // tiny_http 在 0.0.0.0 上监听时，Server drop 内部用 0.0.0.0 自连唤醒 accept 线程在 Windows 上不生效；
            // 这里主动连 127.0.0.1 唤醒 accept 线程，并等待监听套接字真正释放。
            let addr = std::net::SocketAddr::from(([127, 0, 0, 1], port));
            let _ = std::net::TcpStream::connect_timeout(&addr, Duration::from_millis(100));
            let deadline = Instant::now() + Duration::from_millis(1000);
            while Instant::now() < deadline {
                match std::net::TcpListener::bind(("0.0.0.0", port)) {
                    Ok(listener) => {
                        drop(listener);
                        break;
                    }
                    Err(_) => thread::sleep(Duration::from_millis(5)),
                }
            }
        }
        self.update_service(|st| {
            st.enabled = false;
            st.error = None;
            st.urls.clear();
        });
    }

    fn save_config(&self, port: u16, listen: &str, key: &str) -> Result<(), String> {
        secrets::set(
            &self.inner.config_path,
            SERVICE_API_KEY_SECRET,
            Some(key),
        )?;
        update_config(
            &self.inner.config_path,
            &json!({"port": port, "api_key": "", "service": {"listen": listen}}),
        )
    }
}

impl Device for Controller {
    fn capabilities(&self) -> DeviceCapabilities {
        DeviceCapabilities::tfrock()
    }

    fn is_connected(&self) -> bool {
        Controller::is_connected(self)
    }

    fn execute(&self, action: DeviceAction) -> Result<(), String> {
        match action {
            DeviceAction::Vibrate { level } => {
                Controller::vibrate(self, level as i64).map(|_| ())
            }
            DeviceAction::Wave { steps, loop_ } => {
                Controller::start_wave_steps(self, steps, loop_).map(|_| ())
            }
            DeviceAction::Stop => Controller::stop(self).map(|_| ()),
            DeviceAction::SetPreset { mode } => {
                Controller::set_mode(self, mode as i64).map(|_| ())
            }
            DeviceAction::SetHeat { on } => Controller::set_heat(self, on).map(|_| ()),
        }
    }

    fn status(&self) -> Result<Value, String> {
        self.api_status()
    }
}

#[cfg(test)]
mod service_tests {
    use super::*;
    use std::io::{BufRead, BufReader, Write};
    use std::net::{SocketAddr, TcpListener, TcpStream};
    use std::path::PathBuf;

    struct TempDir(PathBuf);

    impl TempDir {
        fn new(tag: &str) -> Self {
            let dir = std::env::temp_dir().join(format!(
                "tfrock-controller-{tag}-{}-{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
            ));
            std::fs::create_dir_all(&dir).unwrap();
            TempDir(dir)
        }

        fn config_path(&self) -> PathBuf {
            self.0.join("config.json")
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn free_port() -> u16 {
        let listener = TcpListener::bind(("0.0.0.0", 0)).unwrap();
        listener.local_addr().unwrap().port()
    }

    fn can_connect(port: u16) -> bool {
        let addr = SocketAddr::from(([127, 0, 0, 1], port));
        TcpStream::connect_timeout(&addr, Duration::from_millis(300)).is_ok()
    }

    /// 只读取状态码的最小原始 HTTP 请求，用于验证监听线程上的路由开关。
    fn http_status(port: u16, method: &str, path: &str, key: Option<&str>, body: &str) -> u16 {
        let mut stream = TcpStream::connect(("127.0.0.1", port)).expect("connect controller server");
        stream
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        let mut request = format!(
            "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n"
        );
        if let Some(key) = key {
            request.push_str(&format!("X-API-Key: {key}\r\n"));
        }
        if method == "POST" {
            request.push_str(&format!(
                "Content-Type: application/json\r\nContent-Length: {}\r\n",
                body.len()
            ));
        }
        request.push_str("\r\n");
        request.push_str(body);
        stream.write_all(request.as_bytes()).unwrap();
        let mut reader = BufReader::new(stream);
        let mut status_line = String::new();
        reader.read_line(&mut status_line).unwrap();
        status_line
            .split_whitespace()
            .nth(1)
            .and_then(|code| code.parse().ok())
            .unwrap_or(0)
    }

    #[test]
    fn single_switch_serves_both_endpoints_and_persists_port_key_only() {
        let temp = TempDir::new("switch");
        let config_path = temp.config_path();
        let ctrl = Controller::new_for_test(config_path.clone());
        let state = ctrl.get_state();
        assert_eq!(state["service"]["enabled"], false);
        assert_eq!(state["service"]["port"], 8765);
        assert_eq!(state["service"]["listen"], "127.0.0.1");
        assert!(state["service"]["key"].as_str().unwrap().chars().count() >= 16);

        let port = free_port();
        let key = "{{SECRET_2k66jjbn}}";

        let state = ctrl.set_service(true, Some(port as i64), Some(key.into()), None);
        assert_eq!(state["service"]["enabled"], true);
        assert_eq!(state["service"]["port"], port);
        assert_eq!(state["service"]["listen"], "127.0.0.1");
        assert_eq!(state["service"]["key"], key);
        assert!(state["service"]["error"].is_null());
        assert_eq!(
            state["service"]["urls"].as_array().unwrap(),
            &vec![json!(format!("http://127.0.0.1:{port}"))]
        );
        assert!(can_connect(port));
        let cfg = load_config(&config_path);
        assert_eq!(cfg["port"], port);
        assert_eq!(cfg["api_key"], "");
        assert_eq!(cfg["service"]["listen"], "127.0.0.1");
        assert!(cfg.get("enabled").is_none());

        let init = r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}"#;
        assert_eq!(http_status(port, "GET", "/status", Some(key), ""), 503);
        assert_eq!(http_status(port, "GET", "/status", None, ""), 401);
        assert_eq!(http_status(port, "POST", "/mcp", Some(key), init), 200);
        assert_eq!(http_status(port, "POST", "/mcp", None, init), 401);

        let state = ctrl.set_service(false, Some(port as i64), Some(key.into()), None);
        assert_eq!(state["service"]["enabled"], false);
        assert!(state["service"]["urls"].as_array().unwrap().is_empty());
        assert!(state["service"]["error"].is_null());
        assert!(!can_connect(port), "listener should stop when service is off");
        let rebound = TcpListener::bind(("0.0.0.0", port));
        assert!(rebound.is_ok(), "port {port} should be released: {:?}", rebound.err());
        drop(rebound);
        let cfg = load_config(&config_path);
        assert_eq!(cfg["port"], port);
        assert_eq!(cfg["api_key"], "");
        assert!(cfg.get("enabled").is_none());

        let restarted = Controller::new_for_test(config_path.clone());
        let state = restarted.get_state();
        assert_eq!(state["service"]["enabled"], false);
        assert_eq!(state["service"]["port"], port);
        assert_eq!(state["service"]["listen"], "127.0.0.1");
        assert_eq!(state["service"]["key"], key);
        assert!(!can_connect(port));
    }

    #[test]
    fn invalid_port_key_or_bind_failure_keeps_service_off_and_listener_stopped() {
        let temp = TempDir::new("errors");
        let config_path = temp.config_path();
        let ctrl = Controller::new_for_test(config_path.clone());
        let port = free_port();
        let key = "{{SECRET_3n0d0n54}}";

        let state = ctrl.set_service(true, Some(0), Some(key.into()), None);
        assert_eq!(state["service"]["enabled"], false);
        assert!(state["service"]["error"]
            .as_str()
            .unwrap()
            .contains("端口"));
        assert!(!config_path.exists());

        let state = ctrl.set_service(true, Some(port as i64), Some("short".into()), None);
        assert_eq!(state["service"]["enabled"], false);
        assert!(state["service"]["error"]
            .as_str()
            .unwrap()
            .contains("至少需要 16"));
        assert!(!config_path.exists());

        let busy = TcpListener::bind(("127.0.0.1", port)).unwrap();
        let state = ctrl.set_service(true, Some(port as i64), Some(key.into()), None);
        assert_eq!(state["service"]["enabled"], false);
        assert!(state["service"]["error"]
            .as_str()
            .unwrap()
            .contains("无法监听端口"));
        assert!(!config_path.exists());
        drop(busy);

        let state = ctrl.set_service(true, Some(port as i64), Some(key.into()), None);
        assert_eq!(state["service"]["enabled"], true);
        assert!(can_connect(port));
        let state = ctrl.set_service(true, Some(port as i64), Some("short".into()), None);
        assert_eq!(state["service"]["enabled"], true);
        assert!(!state["service"]["error"].is_null());
        assert!(can_connect(port));
        ctrl.set_service(false, None, None, None);
        assert!(!can_connect(port));
    }
}
