use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use serde_json::{json, Value};

use pulsemuse_core::control::ControlCore;
use pulsemuse_core::device::{
    Device, DeviceAction, DeviceCapabilities, DeviceKind, DeviceSelection, DiscoveredDevice,
};
use pulsemuse_core::service::{ServiceBackend, ServiceHost};
pub use pulsemuse_core::service::ServiceInfo;
use pulsemuse_core::settings::{default_config_path, load_config, update_config};
use crate::devices::tfrock::TfRockTransport;
use crate::platform::DesktopPlatform;
use crate::sound::SoundMonitor;
use pulsemuse_core::wave::WaveStep;

struct Inner {
    core: ControlCore,
    service: ServiceHost,
    config_path: PathBuf,
    closing: AtomicBool,
}

#[derive(Clone)]
pub struct Controller {
    inner: Arc<Inner>,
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
        let service = ServiceHost::load(config_path.clone());
        let inner = Arc::new(Inner {
            core,
            service,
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
        state["service"] = json!(self.inner.service.info());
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

    pub fn disconnect(&self) -> Value {
        self.inner.core.disconnect();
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
        self.inner.service.info().key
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
        let backend: Arc<dyn ServiceBackend> = Arc::new(ControllerBackend(self.inner.core.clone()));
        self.inner
            .service
            .set_service(backend, enabled, port, api_key, listen);
        self.get_state()
    }

    pub fn shutdown(&self) {
        if self.inner.closing.swap(true, Ordering::SeqCst) {
            return;
        }
        self.inner.service.shutdown();
        self.inner.core.shutdown();
    }
}

/// 只持有设备核心，避免接口服务线程通过 `Arc<Controller>` 反向保持宿主存活。
struct ControllerBackend(ControlCore);

impl ServiceBackend for ControllerBackend {
    fn device(&self) -> &dyn Device {
        &self.0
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
    use std::time::Duration;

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
    fn changing_key_while_running_restarts_listener_with_new_key() {
        let temp = TempDir::new("key-change");
        let config_path = temp.config_path();
        let ctrl = Controller::new_for_test(config_path.clone());
        let port = free_port();
        let first_key = "key-one-1234567890";
        let second_key = "key-two-1234567890";

        ctrl.set_service(true, Some(port as i64), Some(first_key.into()), None);
        assert_eq!(http_status(port, "GET", "/status", Some(first_key), ""), 503);

        let state = ctrl.set_service(true, Some(port as i64), Some(second_key.into()), None);
        assert_eq!(state["service"]["enabled"], true);
        assert_eq!(state["service"]["key"], second_key);
        assert_eq!(http_status(port, "GET", "/status", Some(first_key), ""), 401);
        assert_eq!(http_status(port, "GET", "/status", Some(second_key), ""), 503);
        assert_eq!(http_status(port, "GET", "/status", None, ""), 401);

        ctrl.set_service(false, None, None, None);
        assert!(!can_connect(port));
    }

    #[test]
    fn dropping_controller_stops_running_service() {
        let temp = TempDir::new("drop");
        let config_path = temp.config_path();
        let port = free_port();
        let key = "drop-key-1234567890";
        {
            let ctrl = Controller::new_for_test(config_path);
            ctrl.set_service(true, Some(port as i64), Some(key.into()), None);
            assert!(can_connect(port));
        }
        let deadline = std::time::Instant::now() + Duration::from_secs(2);
        while can_connect(port) && std::time::Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(!can_connect(port), "dropping the controller must stop the listener");
        let rebound = TcpListener::bind(("127.0.0.1", port));
        assert!(rebound.is_ok(), "port {port} should be released: {:?}", rebound.err());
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
