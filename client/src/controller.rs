use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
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
use crate::share::{ShareControl, ShareState};
use crate::tunnel::{open_url, RealTunnel, Tunnel};
use pulsemuse_core::secrets;
use pulsemuse_core::settings::{data_dir, default_config_path, load_config, update_config};
use crate::sound::SoundMonitor;
use pulsemuse_core::wave::WaveStep;

const DEFAULT_API_PORT: u16 = 8765;
const DEFAULT_LISTEN: &str = "127.0.0.1";
const SERVICE_API_KEY_SECRET: &str = "service_api_key";
const MIN_API_KEY_LEN: usize = 16;
const SHARE_STATE_DIR_NAME: &str = "pulsemuse-share";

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
    share: Arc<ShareState>,
    share_control: ShareControl,
    share_gate: Mutex<Option<crate::share_gate::ShareGate>>,
    service_epoch: AtomicU64,
    config_path: PathBuf,
    closing: AtomicBool,
}

pub struct Controller {
    inner: Arc<Inner>,
    refs: Arc<AtomicUsize>,
    counted: bool,
}

impl Clone for Controller {
    fn clone(&self) -> Self {
        if self.counted {
            self.refs.fetch_add(1, Ordering::SeqCst);
        }
        Self {
            inner: self.inner.clone(),
            refs: self.refs.clone(),
            counted: self.counted,
        }
    }
}

impl Drop for Controller {
    fn drop(&mut self) {
        if self.counted && self.refs.fetch_sub(1, Ordering::SeqCst) == 1 {
            self.shutdown();
        }
    }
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
        // 目录名不能叫 "tailscale"：Tailscale 在 Windows 上会对名为 tailscale 的状态目录重置 ACL，
        // 非管理员进程会因 Access is denied 退回内存状态库并导致登录失败。
        let tunnel: Arc<dyn Tunnel> =
            Arc::new(RealTunnel::new(data_dir().join(SHARE_STATE_DIR_NAME)));
        Self::new_with_config(
            default_config_path(),
            address,
            name,
            true,
            tunnel,
            Duration::from_millis(250),
        )
    }

    fn new_with_config(
        config_path: PathBuf,
        address: Option<String>,
        name: Option<String>,
        spawn_worker: bool,
        tunnel: Arc<dyn Tunnel>,
        poll_interval: Duration,
    ) -> Self {
        let cfg = load_config(&config_path);
        let port = cfg
            .get("port")
            .and_then(Value::as_i64)
            .and_then(|p| check_port(Some(p)).ok())
            .unwrap_or(DEFAULT_API_PORT);
        let listen = check_listen(cfg.pointer("/service/listen").and_then(Value::as_str))
            .unwrap_or_else(|_| DEFAULT_LISTEN.into());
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
        let share = Arc::new(ShareState::new());
        let share_control = ShareControl::new(share.clone(), tunnel, poll_interval);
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
            share,
            share_control,
            share_gate: Mutex::new(None),
            service_epoch: AtomicU64::new(0),
            config_path,
            closing: AtomicBool::new(false),
        });
        Controller {
            inner,
            refs: Arc::new(AtomicUsize::new(1)),
            counted: true,
        }
    }

    /// 供 HTTP 线程持有的非计数引用，避免与 `Inner` 形成 Arc 环导致 Controller 永不释放。
    fn uncounted_clone(&self) -> Self {
        Self {
            inner: self.inner.clone(),
            refs: self.refs.clone(),
            counted: false,
        }
    }

    /// 测试用构造：指定配置路径且不启动 BLE 扫描线程。
    #[cfg(test)]
    pub(crate) fn new_for_test(config_path: PathBuf) -> Self {
        Self::new_for_test_with_tunnel(
            config_path,
            Arc::new(crate::tunnel::FakeTunnel::default()),
        )
    }

    #[cfg(test)]
    pub(crate) fn new_for_test_with_tunnel(
        config_path: PathBuf,
        tunnel: Arc<dyn Tunnel>,
    ) -> Self {
        Self::new_with_config(
            config_path,
            None,
            Some("TF-ROCK".into()),
            false,
            tunnel,
            Duration::from_millis(10),
        )
    }

    // ------------------------------------------------------------ 状态与 API

    pub fn get_state(&self) -> Value {
        let mut state = self.inner.core.get_state();
        state["service"] = json!(self.inner.service.lock().unwrap().clone());
        state["share"] = self.share_info();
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
            let backend: Arc<dyn ServiceBackend> = Arc::new(self.uncounted_clone());
            let stop_flag = stop.clone();
            let share = self.inner.share.clone();
            let thread = match thread::Builder::new()
                .name("tfrock-http".into())
                .spawn(move || service::run(server, backend, stop_flag, share))
            {
                Ok(thread) => thread,
                Err(e) => {
                    self.set_service_error(&format!("启动接口服务线程失败：{e}"));
                    return self.get_state();
                }
            };
            let mut rt = self.inner.service_runtime.lock().unwrap();
            rt.stop = Some(stop);
            rt.thread = Some(thread);
            rt.port = Some(port_val);
            drop(rt);
            match crate::share_gate::ShareGate::start(port_val) {
                Ok(gate) => {
                    *self.inner.share_gate.lock().unwrap() = Some(gate);
                }
                Err(e) => {
                    self.stop_service();
                    self.set_service_error(&e);
                    return self.get_state();
                }
            }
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

    /// 开启或结束远程分享。分享状态不持久化，关闭接口服务或退出应用都会一并结束。
    pub fn set_share(&self, enabled: bool) -> Value {
        if enabled {
            self.enable_share_detached();
        } else {
            self.inner.share_control.disable();
        }
        self.get_state()
    }

    /// 从错误态或等待登录态重试远程分享（重新启动隧道或重新发起登录）。
    pub fn retry_share(&self) -> Value {
        self.enable_share_detached();
        self.get_state()
    }

    /// 只在锁内读取网关端口，隧道启动不持有 service_op，避免长时间阻塞服务开关；启动后校验服务代次。
    fn enable_share_detached(&self) {
        let (port, generation) = {
            let _guard = self.inner.service_op.lock().unwrap();
            let generation = self.inner.service_epoch.load(Ordering::SeqCst);
            let enabled = self.inner.service.lock().unwrap().enabled;
            let port = if enabled {
                self.inner
                    .share_gate
                    .lock()
                    .unwrap()
                    .as_ref()
                    .map(|gate| gate.port())
            } else {
                None
            };
            (port, generation)
        };
        let Some(port) = port else {
            return;
        };
        self.inner.share_control.enable(port);
        if self.inner.service_epoch.load(Ordering::SeqCst) != generation {
            self.inner.share_control.disable();
        }
    }

    /// 用系统默认浏览器打开当前等待登录的 Tailscale 登录链接。
    pub fn open_share_login(&self) -> Result<(), String> {
        self.open_share_status_url(
            |status| status.login_url.clone(),
            "当前没有待完成的 Tailscale 登录",
        )
    }

    /// 用系统默认浏览器打开远程分享错误提示中的 Tailscale 管理后台链接。
    pub fn open_share_help(&self) -> Result<(), String> {
        self.open_share_status_url(
            |status| status.help_url.clone(),
            "当前没有需要打开的 Tailscale 管理后台链接",
        )
    }

    fn open_share_status_url(
        &self,
        pick: impl FnOnce(&crate::share::ShareStatus) -> Option<String>,
        missing: &str,
    ) -> Result<(), String> {
        let status = self.inner.share_control.status();
        let url = pick(&status).ok_or_else(|| missing.to_string())?;
        open_url(&url)
    }

    /// 断开当前访客并释放名额，分享票据仍保持有效，访客需重新打开分享链接。
    pub fn disconnect_guest(&self) -> Value {
        self.inner.share.disconnect_guest();
        self.get_state()
    }

    // ------------------------------------------------------------ 内部

    fn share_info(&self) -> Value {
        self.inner.share_control.info().to_json()
    }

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
        self.inner.service_epoch.fetch_add(1, Ordering::SeqCst);
        self.inner.share_control.disable();
        let _ = self.inner.share_gate.lock().unwrap().take();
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
    fn kind(&self) -> DeviceKind {
        self.inner.core.selected_device().kind
    }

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

    fn execute_ai(&self, action: DeviceAction) -> Result<(), String> {
        self.inner.core.execute_ai(action)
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

    #[test]
    fn share_state_dir_name_avoids_tailscale_acl_trigger() {
        // Tailscale 在 Windows 上会重置名为 "tailscale" 的状态目录 ACL，非管理员会失败。
        assert_ne!(SHARE_STATE_DIR_NAME.to_ascii_lowercase(), "tailscale");
    }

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

    fn http_exchange(port: u16, ticket: &str) -> (u16, Option<String>) {
        let body = json!({"ticket": ticket}).to_string();
        let mut stream = TcpStream::connect(("127.0.0.1", port)).expect("connect controller server");
        stream
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        let request = format!(
            "POST /share/session HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
            body.len()
        );
        stream.write_all(request.as_bytes()).unwrap();
        let mut reader = BufReader::new(stream);
        let mut status_line = String::new();
        reader.read_line(&mut status_line).unwrap();
        let status = status_line
            .split_whitespace()
            .nth(1)
            .and_then(|code| code.parse().ok())
            .unwrap_or(0);
        let mut set_cookie = None;
        loop {
            let mut line = String::new();
            if reader.read_line(&mut line).unwrap() == 0 || line.trim().is_empty() {
                break;
            }
            if let Some((name, value)) = line.split_once(':') {
                if name.trim().eq_ignore_ascii_case("set-cookie") {
                    set_cookie = Some(value.trim().split(';').next().unwrap().to_string());
                }
            }
        }
        (status, set_cookie)
    }

    #[test]
    fn share_info_projects_running_link_and_turns_off_again() {
        let fake = crate::tunnel::FakeTunnel::default();
        let (_temp, ctrl) = test_controller_with_fake("share-info", &fake);
        let port = free_port();
        let key = "share-info-test-key";
        ctrl.set_service(true, Some(port as i64), Some(key.into()), None);

        let off = ctrl.get_state()["share"].clone();
        assert_eq!(off["active"], false);
        assert_eq!(off["state"], "off");
        assert!(off["link"].is_null());

        let on = ctrl.set_share(true)["share"].clone();
        assert_eq!(on["active"], true);
        assert_eq!(on["state"], "running");
        let link = on["link"].as_str().unwrap();
        assert!(link.starts_with("https://node.tailnet.ts.net/share#t="));
        assert_eq!(on["guest_online"], false);
        ctrl.set_share(false);
    }

    #[test]
    fn share_requires_service_is_volatile_and_ends_with_service_or_shutdown() {
        let temp = TempDir::new("share");
        let config_path = temp.config_path();
        let fake = crate::tunnel::FakeTunnel::default();
        let ctrl =
            Controller::new_for_test_with_tunnel(config_path.clone(), Arc::new(fake.clone()));
        let port = free_port();
        let key = "{{SECRET_4f1v8h2c}}";

        let state = ctrl.set_share(true);
        assert_eq!(state["share"]["active"], false);
        assert!(state["share"]["link"].is_null());

        let state = ctrl.set_service(true, Some(port as i64), Some(key.into()), None);
        assert_eq!(state["service"]["enabled"], true);
        assert_eq!(state["share"]["active"], false);

        let state = ctrl.set_share(true);
        assert_eq!(state["share"]["active"], true);
        assert_eq!(state["share"]["guest_online"], false);
        let funnel_port = fake.funnel_ports()[0];
        assert_eq!(fake.started_ports(), vec![funnel_port]);
        assert_ne!(funnel_port, port);
        assert!(fake.funnel_enabled());
        assert_eq!(fake.funnel_ports(), vec![funnel_port]);
        assert_eq!(fake.funnel_paths(), vec!["/share"]);
        let link = state["share"]["link"].as_str().unwrap().to_string();
        let prefix = "https://node.tailnet.ts.net/share#t=";
        assert!(link.starts_with(prefix), "unexpected link {link}");
        let ticket = link.strip_prefix(prefix).unwrap().to_string();
        assert!(ticket.len() >= 32);

        let (status, cookie) = http_exchange(port, &ticket);
        assert_eq!(status, 200);
        assert!(cookie.is_some());
        assert_eq!(ctrl.get_state()["share"]["guest_online"], true);

        let state = ctrl.disconnect_guest();
        assert_eq!(state["share"]["guest_online"], false);
        assert_eq!(state["share"]["active"], true);
        assert_eq!(state["share"]["link"], link);

        let (status, _) = http_exchange(port, &ticket);
        assert_eq!(status, 200);
        assert_eq!(ctrl.get_state()["share"]["guest_online"], true);

        let state = ctrl.set_share(false);
        assert_eq!(state["share"]["active"], false);
        assert!(state["share"]["link"].is_null());
        assert_eq!(state["share"]["guest_online"], false);
        assert!(!fake.funnel_enabled(), "closing share must turn Funnel off");
        let (status, _) = http_exchange(port, &ticket);
        assert_eq!(
            status, 401,
            "closed share ticket must be invalid immediately"
        );

        let state = ctrl.set_share(true);
        let new_link = state["share"]["link"].as_str().unwrap().to_string();
        assert_ne!(new_link, link);

        // 关闭接口服务同时结束分享。
        let state = ctrl.set_service(false, Some(port as i64), Some(key.into()), None);
        assert_eq!(state["share"]["active"], false);
        assert!(state["share"]["link"].is_null());
        assert!(
            !fake.funnel_enabled(),
            "closing service must turn Funnel off"
        );
        assert!(!can_connect(port));

        // 重新开启接口服务不恢复分享；应用重启也不恢复。
        let state = ctrl.set_service(true, Some(port as i64), Some(key.into()), None);
        assert_eq!(state["service"]["enabled"], true);
        assert_eq!(state["share"]["active"], false);
        let state = ctrl.set_share(true);
        assert_eq!(state["share"]["active"], true);
        ctrl.shutdown();
        let state = ctrl.get_state();
        assert_eq!(state["share"]["active"], false);
        assert!(!fake.funnel_enabled(), "app exit must turn Funnel off");
        assert!(!can_connect(port));

        let restarted = Controller::new_for_test(config_path);
        assert_eq!(restarted.get_state()["share"]["active"], false);
    }

    fn wait_for(mut check: impl FnMut() -> bool) -> bool {
        let deadline = Instant::now() + Duration::from_secs(3);
        loop {
            if check() {
                return true;
            }
            if Instant::now() >= deadline {
                return false;
            }
            thread::sleep(Duration::from_millis(5));
        }
    }

    fn test_controller_with_fake(
        tag: &str,
        fake: &crate::tunnel::FakeTunnel,
    ) -> (TempDir, Controller) {
        let temp = TempDir::new(tag);
        let ctrl = Controller::new_for_test_with_tunnel(
            temp.config_path(),
            Arc::new(fake.clone()),
        );
        (temp, ctrl)
    }

    #[test]
    fn first_share_waits_for_login_then_continues_running() {
        let fake = crate::tunnel::FakeTunnel::default();
        fake.set_logged_in(false);
        let (_temp, ctrl) = test_controller_with_fake("share-login", &fake);
        let port = free_port();
        let key = "pulsemuse-share-login-key-123456";
        ctrl.set_service(true, Some(port as i64), Some(key.into()), None);

        let state = ctrl.set_share(true);
        assert_eq!(state["share"]["state"], "waiting_login");
        assert_eq!(state["share"]["active"], false);
        assert!(state["share"]["link"].is_null());
        assert_eq!(
            state["share"]["login_url"],
            "https://login.tailscale.com/a/fake-login"
        );
        assert!(state["share"]["error"].is_null());
        assert_eq!(fake.login_started(), 1);
        assert_eq!(fake.start_calls(), 0);

        fake.complete_login();
        assert!(wait_for(|| ctrl.get_state()["share"]["state"] == "running"));
        let state = ctrl.get_state();
        assert_eq!(state["share"]["active"], true);
        let link = state["share"]["link"].as_str().unwrap();
        assert!(link.starts_with("https://node.tailnet.ts.net/share#t="));
        let funnel_port = fake.funnel_ports()[0];
        assert_eq!(fake.start_calls(), 1);
        assert_eq!(fake.started_ports(), vec![funnel_port]);
        assert_ne!(funnel_port, port);
        assert!(fake.funnel_enabled());
        assert_eq!(fake.funnel_ports(), vec![funnel_port]);
        assert!(state["share"]["login_url"].is_null());
        ctrl.shutdown();
    }

    #[test]
    fn login_state_persists_and_second_share_skips_login() {
        let fake = crate::tunnel::FakeTunnel::default();
        fake.set_logged_in(false);
        let (_temp, ctrl) = test_controller_with_fake("share-persist", &fake);
        let port = free_port();
        let key = "{{SECRET_j1m8cs3p}}";
        ctrl.set_service(true, Some(port as i64), Some(key.into()), None);

        assert_eq!(ctrl.set_share(true)["share"]["state"], "waiting_login");
        fake.complete_login();
        assert!(wait_for(|| ctrl.get_state()["share"]["state"] == "running"));

        let state = ctrl.set_share(false);
        assert_eq!(state["share"]["state"], "off");
        let state = ctrl.set_share(true);
        assert_eq!(state["share"]["state"], "running");
        assert_eq!(state["share"]["active"], true);
        assert_eq!(fake.login_started(), 1, "second share must reuse saved login");
        assert_eq!(fake.start_calls(), 2);
        ctrl.shutdown();
    }

    #[test]
    fn tunnel_start_failure_enters_error_and_retry_recovers_then_close_cleans_up() {
        let fake = crate::tunnel::FakeTunnel::default();
        fake.fail_start("Funnel 未开启，请在 Tailscale 管理后台启用");
        let (_temp, ctrl) = test_controller_with_fake("share-retry", &fake);
        let port = free_port();
        let key = "{{SECRET_q4w7nx2a}}";
        ctrl.set_service(true, Some(port as i64), Some(key.into()), None);

        let state = ctrl.set_share(true);
        assert_eq!(state["share"]["state"], "error");
        assert_eq!(state["share"]["active"], false);
        assert!(state["share"]["link"].is_null());
        assert!(state["share"]["error"]
            .as_str()
            .unwrap()
            .contains("Funnel"));

        fake.clear_start_failure();
        let state = ctrl.retry_share();
        assert_eq!(state["share"]["state"], "running");
        assert_eq!(state["share"]["active"], true);
        assert!(state["share"]["error"].is_null());
        assert!(fake.funnel_enabled());

        let before = fake.stop_calls();
        let before_funnel = fake.funnel_disable_calls();
        let state = ctrl.set_share(false);
        assert_eq!(state["share"]["state"], "off");
        assert_eq!(state["share"]["active"], false);
        assert!(fake.stop_calls() > before, "closing share must stop tunnel");
        assert!(fake.funnel_disable_calls() > before_funnel);
        assert!(!fake.funnel_enabled(), "closing share must turn Funnel off");

        // 关闭接口服务同样清理隧道实例与 Funnel。
        ctrl.set_share(true);
        let before = fake.stop_calls();
        let state = ctrl.set_service(false, Some(port as i64), Some(key.into()), None);
        assert_eq!(state["share"]["state"], "off");
        assert!(fake.stop_calls() > before);
        assert!(!fake.funnel_enabled());

        // 退出应用同样终止隧道实例并关闭 Funnel。
        ctrl.set_service(true, Some(port as i64), Some(key.into()), None);
        ctrl.set_share(true);
        let before = fake.stop_calls();
        ctrl.shutdown();
        assert_eq!(ctrl.get_state()["share"]["state"], "off");
        assert!(fake.stop_calls() > before, "app exit must terminate tunnel");
        assert!(!fake.funnel_enabled(), "app exit must turn Funnel off");
    }

    #[test]
    fn login_start_failure_enters_error_with_sidecar_guidance() {
        let fake = crate::tunnel::FakeTunnel::default();
        fake.set_logged_in(false);
        fake.fail_login("未找到内置 Tailscale 程序（tailscale / tailscaled）");
        let (_temp, ctrl) = test_controller_with_fake("share-sidecar", &fake);
        let port = free_port();
        let key = "{{SECRET_9b0r6ye1}}";
        ctrl.set_service(true, Some(port as i64), Some(key.into()), None);

        let state = ctrl.set_share(true);
        assert_eq!(state["share"]["state"], "error");
        assert!(state["share"]["login_url"].is_null());
        assert!(state["share"]["error"]
            .as_str()
            .unwrap()
            .contains("未找到内置 Tailscale 程序"));
        assert!(ctrl.open_share_login().is_err());

        fake.clear_login_failure();
        let state = ctrl.retry_share();
        assert_eq!(state["share"]["state"], "waiting_login");
        assert_eq!(
            state["share"]["login_url"],
            "https://login.tailscale.com/a/fake-login"
        );
        ctrl.set_share(false);
        ctrl.shutdown();
    }

    #[test]
    fn login_poll_failure_enters_error_and_closing_while_waiting_cancels_polling() {
        let fake = crate::tunnel::FakeTunnel::default();
        fake.set_logged_in(false);
        fake.fail_poll("Tailscale 守护进程已退出");
        let (_temp, ctrl) = test_controller_with_fake("share-poll", &fake);
        let port = free_port();
        let key = "{{SECRET_h5k2za8d}}";
        ctrl.set_service(true, Some(port as i64), Some(key.into()), None);

        assert_eq!(ctrl.set_share(true)["share"]["state"], "waiting_login");
        assert!(wait_for(|| ctrl.get_state()["share"]["state"] == "error"));
        assert!(ctrl.get_state()["share"]["error"]
            .as_str()
            .unwrap()
            .contains("守护进程已退出"));

        // 等待登录时关闭分享必须取消轮询；之后登录完成也不能再拉起隧道。
        let fake2 = crate::tunnel::FakeTunnel::default();
        fake2.set_logged_in(false);
        let (_temp2, ctrl2) = test_controller_with_fake("share-cancel", &fake2);
        let port2 = free_port();
        ctrl2.set_service(true, Some(port2 as i64), Some(key.into()), None);
        assert_eq!(ctrl2.set_share(true)["share"]["state"], "waiting_login");
        let state = ctrl2.set_share(false);
        assert_eq!(state["share"]["state"], "off");
        fake2.complete_login();
        thread::sleep(Duration::from_millis(60));
        let state = ctrl2.get_state();
        assert_eq!(state["share"]["state"], "off");
        assert_eq!(state["share"]["active"], false);
        assert_eq!(fake2.start_calls(), 0);
        ctrl.shutdown();
        ctrl2.shutdown();
    }

    #[test]
    fn funnel_precondition_failure_shows_reason_help_url_and_retry_recovers() {
        let fake = crate::tunnel::FakeTunnel::default();
        fake.fail_funnel(
            "Tailscale 未开启 HTTPS 证书，请先在管理后台启用 HTTPS",
            Some("https://login.tailscale.com/admin/dns"),
        );
        let (_temp, ctrl) = test_controller_with_fake("share-funnel-precondition", &fake);
        let port = free_port();
        let key = "funnel-precondition-test-key";
        ctrl.set_service(true, Some(port as i64), Some(key.into()), None);

        let state = ctrl.set_share(true);
        assert_eq!(state["share"]["state"], "error");
        assert_eq!(state["share"]["active"], false);
        assert!(state["share"]["link"].is_null());
        assert!(state["share"].get("link").is_some());
        assert!(state["share"]["error"].as_str().unwrap().contains("HTTPS"));
        assert_eq!(
            state["share"]["help_url"],
            "https://login.tailscale.com/admin/dns"
        );
        assert!(!fake.funnel_enabled());
        assert_eq!(fake.funnel_enable_calls(), 1);
        assert!(fake.funnel_disable_calls() >= 1);
        assert_eq!(fake.funnel_ports(), Vec::<u16>::new());
        assert!(state["share"]["login_url"].is_null());

        fake.clear_funnel_failure();
        let state = ctrl.retry_share();
        assert_eq!(state["share"]["state"], "running");
        assert_eq!(state["share"]["active"], true);
        assert!(state["share"]["error"].is_null());
        assert!(state["share"]["help_url"].is_null());
        let link = state["share"]["link"].as_str().unwrap();
        assert!(link.starts_with("https://node.tailnet.ts.net/share#t="));
        assert!(fake.funnel_enabled());
        let funnel_port = fake.funnel_ports()[0];
        assert_eq!(fake.funnel_enable_calls(), 2);
        assert_eq!(fake.funnel_ports(), vec![funnel_port]);
        assert_ne!(funnel_port, port);

        let state = ctrl.set_share(false);
        assert_eq!(state["share"]["state"], "off");
        assert!(state["share"]["link"].is_null());
        assert!(!fake.funnel_enabled());
    }

    #[test]
    fn funnel_origin_resolution_failure_clears_funnel_and_does_not_expose_link() {
        let fake = crate::tunnel::FakeTunnel::default();
        fake.fail_funnel_origin("无法从内置 Tailscale 输出解析公网地址");
        let (_temp, ctrl) = test_controller_with_fake("share-funnel-origin", &fake);
        let port = free_port();
        let key = "funnel-origin-test-key";
        ctrl.set_service(true, Some(port as i64), Some(key.into()), None);

        let state = ctrl.set_share(true);
        assert_eq!(state["share"]["state"], "error");
        assert_eq!(state["share"]["active"], false);
        assert!(state["share"]["link"].is_null());
        assert!(state["share"]["error"].as_str().unwrap().contains("解析"));
        assert!(
            !fake.funnel_enabled(),
            "failed origin resolution must disable Funnel"
        );
        ctrl.shutdown();
    }

    #[test]
    fn startup_cleans_orphan_tunnel_instance_and_funnel() {
        let fake = crate::tunnel::FakeTunnel::default();
        fake.set_orphan(true);
        fake.set_orphan_funnel(true);
        let (_temp, ctrl) = test_controller_with_fake("share-orphan", &fake);
        assert!(wait_for(|| fake.cleanup_calls() == 1));
        assert!(!fake.orphan_running(), "orphan instance must be cleaned on startup");
        assert!(
            !fake.orphan_funnel_running(),
            "orphan Funnel must be cleaned on startup"
        );
        assert!(ctrl.open_share_login().is_err());
        assert!(ctrl.open_share_help().is_err());
    }

    #[test]
    fn dropping_last_controller_stops_running_service() {
        let fake = crate::tunnel::FakeTunnel::default();
        let (_temp, ctrl) = test_controller_with_fake("share-drop", &fake);
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        drop(listener);
        let state = ctrl.set_service(
            true,
            Some(port as i64),
            Some("secret-key-12345".into()),
            Some("127.0.0.1".into()),
        );
        assert_eq!(state["service"]["enabled"], true, "{state}");
        drop(ctrl);
        assert!(
            wait_for(|| std::net::TcpListener::bind(("127.0.0.1", port)).is_ok()),
            "dropping the last Controller must stop the HTTP listener"
        );
    }
}
