use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc as std_mpsc;
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use serde::Serialize;
use serde_json::{json, Value};
use tokio::sync::mpsc::{unbounded_channel, UnboundedReceiver, UnboundedSender};

use pulsemuse_core::device::{
    Device, DeviceAction, DeviceCapabilities, DeviceKind, DeviceSelection, DiscoveredDevice,
};
use crate::devices::tfrock::{Status, Toy};
use crate::service::{self, ServiceBackend, ServiceRuntime};
use pulsemuse_core::settings::{default_config_path, load_config, update_config};
use crate::sound::SoundMonitor;
use pulsemuse_core::wave::{self, WaveSequencer, WaveStep};

const RECONNECT_DELAY: Duration = Duration::from_secs(2);
const SCAN_TIMEOUT_SECS: u64 = 20;
const DEFAULT_API_PORT: u16 = 8765;

#[derive(Clone, Serialize)]
pub struct WaveInfo {
    pub active: bool,
    #[serde(rename = "loop")]
    pub loop_: bool,
    pub index: usize,
    pub total: usize,
    pub strength: f64,
    pub remaining: f64,
    pub elapsed: f64,
    pub duration: f64,
}

impl Default for WaveInfo {
    fn default() -> Self {
        WaveInfo {
            active: false,
            loop_: false,
            index: 0,
            total: 0,
            strength: 0.0,
            remaining: 0.0,
            elapsed: 0.0,
            duration: 0.0,
        }
    }
}

#[derive(Clone, Serialize)]
pub struct ServiceInfo {
    pub enabled: bool,
    pub port: u16,
    pub key: String,
    pub error: Option<String>,
    pub urls: Vec<String>,
}

struct State {
    phase: String,
    error: Option<String>,
    battery: Option<u8>,
    running: Option<bool>,
    mode: Option<u8>,
    heating: Option<bool>,
    wave: WaveInfo,
    service: ServiceInfo,
}

pub enum Command {
    Connect,
    Reconnect,
    Vibrate(u8),
    Stop,
    SetMode(u8),
    SetHeat(bool),
    Wave(Vec<WaveStep>, bool),
    WaveStop,
    Shutdown(Option<std_mpsc::SyncSender<()>>),
}

struct Inner {
    state: Mutex<State>,
    tx: UnboundedSender<Command>,
    monitor: Arc<SoundMonitor>,
    sound_on: AtomicBool,
    sound_error: Mutex<Option<String>>,
    worker: Mutex<Option<JoinHandle<()>>>,
    service_runtime: Mutex<ServiceRuntime>,
    service_op: Mutex<()>,
    config_path: PathBuf,
    closing: AtomicBool,
    selection: Mutex<DeviceSelection>,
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
    if len < 8 {
        return Err("鉴权密钥至少需要 8 个字符".into());
    }
    if len > 256 {
        return Err("鉴权密钥不能超过 256 个字符".into());
    }
    if key.chars().any(|c| c.is_whitespace()) {
        return Err("鉴权密钥不能包含空白字符".into());
    }
    Ok(key)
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

fn local_urls(port: u16) -> Vec<String> {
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
        let key = cfg
            .get("api_key")
            .and_then(Value::as_str)
            .and_then(|k| check_api_key(Some(k.to_string())).ok())
            .unwrap_or_else(generate_key);

        let monitor = Arc::new(SoundMonitor::new());
        let (tx, rx) = unbounded_channel();
        let mut selection = load_device_selection(&config_path);
        if let Some(address) = address {
            selection.address = Some(address);
        }
        if let Some(name) = name {
            selection.name = name;
        }
        let state = Mutex::new(State {
            phase: "connecting".into(),
            error: None,
            battery: None,
            running: None,
            mode: None,
            heating: None,
            wave: WaveInfo::default(),
            service: ServiceInfo {
                enabled: false,
                port,
                key,
                error: None,
                urls: Vec::new(),
            },
        });
        let inner = Arc::new(Inner {
            state,
            tx,
            monitor,
            sound_on: AtomicBool::new(false),
            sound_error: Mutex::new(None),
            worker: Mutex::new(None),
            service_runtime: Mutex::new(ServiceRuntime::default()),
            service_op: Mutex::new(()),
            config_path,
            closing: AtomicBool::new(false),
            selection: Mutex::new(selection),
        });
        let controller = Controller { inner };
        if spawn_worker {
            let worker_ctrl = controller.clone();
            let handle = thread::Builder::new()
                .name("tfrock-ble".into())
                .spawn(move || {
                    let Ok(rt) = tokio::runtime::Builder::new_current_thread()
                        .enable_all()
                        .build()
                    else {
                        return;
                    };
                    rt.block_on(worker_loop(worker_ctrl, rx));
                })
                .ok();
            *controller.inner.worker.lock().unwrap() = handle;
        }
        controller
    }

    /// 测试用构造：指定配置路径且不启动 BLE 扫描线程。
    #[cfg(test)]
    pub(crate) fn new_for_test(config_path: PathBuf) -> Self {
        Self::new_with_config(config_path, None, Some("TF-ROCK".into()), false)
    }

    // ------------------------------------------------------------ 状态与 API

    pub fn get_state(&self) -> Value {
        let (phase, error, battery, running, wave, service) = {
            let st = self.inner.state.lock().unwrap();
            (
                st.phase.clone(),
                st.error.clone(),
                st.battery,
                st.running,
                st.wave.clone(),
                st.service.clone(),
            )
        };
        let snap = self.inner.monitor.snapshot();
        let sound_on = self.inner.sound_on.load(Ordering::SeqCst);
        let sound_error = self.inner.sound_error.lock().unwrap().clone();
        json!({
            "phase": phase,
            "error": error,
            "battery": battery,
            "running": running,
            "wave": wave,
            "service": service,
            "selected_device": self.selected_device(),
            "capabilities": self.capabilities(),
            "sound_on": sound_on,
            "sound_error": sound_error,
            "level": snap.level,
            "db": snap.db,
            "device": snap.device,
            "sound_running": snap.running,
        })
    }

    pub fn is_connected(&self) -> bool {
        self.inner.state.lock().unwrap().phase == "connected"
    }

    fn send(&self, cmd: Command) {
        let _ = self.inner.tx.send(cmd);
    }

    pub fn vibrate(&self, level: i64) -> Result<Value, String> {
        if !(0..=50).contains(&level) {
            return Err("强度必须是 0..50 的整数".into());
        }
        if self.is_connected() {
            self.send(Command::Vibrate(level as u8));
        }
        Ok(self.get_state())
    }

    pub fn stop(&self) -> Result<Value, String> {
        if self.inner.sound_on.load(Ordering::SeqCst) {
            self.set_sound(false);
        } else if self.is_connected() {
            self.send(Command::Stop);
        }
        Ok(self.get_state())
    }

    pub fn set_mode(&self, mode: i64) -> Result<Value, String> {
        if !(1..=10).contains(&mode) {
            return Err("模式必须是 1..10 的整数".into());
        }
        if self.is_connected() {
            self.send(Command::SetMode(mode as u8));
        }
        Ok(self.get_state())
    }

    pub fn set_heat(&self, on: bool) -> Result<Value, String> {
        if self.is_connected() {
            self.send(Command::SetHeat(on));
        }
        Ok(self.get_state())
    }

    pub fn selected_device(&self) -> DeviceSelection {
        self.inner.selection.lock().unwrap().clone()
    }

    pub fn connect_device(
        &self,
        address: Option<String>,
        name: String,
        kind: String,
    ) -> Result<Value, String> {
        let kind = DeviceKind::parse(&kind)?;
        let name = name.trim();
        if name.is_empty() {
            return Err("设备名称不能为空".into());
        }
        let selection = DeviceSelection {
            address: address
                .map(|value| value.trim().to_string())
                .filter(|value| !value.is_empty()),
            name: name.to_string(),
            kind,
        };
        *self.inner.selection.lock().unwrap() = selection.clone();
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
        self.send(Command::Reconnect);
        Ok(self.get_state())
    }

    pub fn reconnect(&self) -> Value {
        if !self.is_connected() {
            self.send(Command::Connect);
        }
        self.get_state()
    }

    pub fn set_sound(&self, on: bool) -> Value {
        if on {
            *self.inner.sound_error.lock().unwrap() = None;
            self.inner.monitor.start();
        } else {
            self.inner.monitor.stop();
        }
        self.inner.sound_on.store(on, Ordering::SeqCst);
        self.get_state()
    }

    pub fn set_sensitivity(&self, value: f64) -> f64 {
        let v = if value.is_finite() {
            value.clamp(0.0, 100.0)
        } else {
            50.0
        };
        self.inner.monitor.set_sensitivity(v);
        v
    }

    pub fn start_wave(&self, steps: Value, loop_flag: bool) -> Result<Value, String> {
        let parsed = wave::parse_steps(&steps)?;
        self.start_wave_steps(parsed, loop_flag)
    }

    pub fn start_wave_steps(&self, steps: Vec<WaveStep>, loop_flag: bool) -> Result<Value, String> {
        if steps.is_empty() {
            return Err("波形至少需要一个步骤".into());
        }
        if self.inner.sound_on.load(Ordering::SeqCst) {
            self.set_sound(false);
        }
        if self.is_connected() {
            self.send(Command::Wave(steps, loop_flag));
        }
        Ok(self.get_state())
    }

    pub fn stop_wave(&self) -> Value {
        if self.is_connected() {
            self.send(Command::WaveStop);
        }
        self.get_state()
    }

    pub fn api_status(&self) -> Result<Value, String> {
        let st = self.inner.state.lock().unwrap();
        if st.phase != "connected" {
            return Err("设备未连接".into());
        }
        let sound_on = self.inner.sound_on.load(Ordering::SeqCst);
        Ok(json!({
            "connected": true,
            "battery": st.battery,
            "running": st.running,
            "mode": st.mode,
            "heating": st.heating,
            "wave": st.wave.clone(),
            "sound_on": sound_on,
            "capabilities": self.capabilities(),
        }))
    }

    pub fn service_key(&self) -> String {
        self.inner.state.lock().unwrap().service.key.clone()
    }

    /// 接口服务开关：开启后同一端口同时提供普通接口与 MCP 接口；关闭即停止监听并释放端口。
    /// 开关状态不持久化。
    pub fn set_service(&self, enabled: bool, port: Option<i64>, api_key: Option<String>) -> Value {
        let _guard = self.inner.service_op.lock().unwrap();
        if !enabled {
            self.stop_service();
            self.update_state(|st| {
                st.service.enabled = false;
                st.service.error = None;
                st.service.urls.clear();
            });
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

        let running = self
            .inner
            .service_runtime
            .lock()
            .unwrap()
            .port
            .map(|running_port| running_port == port_val)
            .unwrap_or(false);
        if !running {
            self.stop_service();
            let server = match tiny_http::Server::http(("0.0.0.0", port_val)) {
                Ok(server) => server,
                Err(e) => {
                    self.set_service_error(&format!("无法监听端口 {port_val}：{e}"));
                    return self.get_state();
                }
            };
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
        }
        let urls = local_urls(port_val);
        self.update_state(|st| {
            st.service.enabled = true;
            st.service.port = port_val;
            st.service.key = key_val.clone();
            st.service.error = None;
            st.service.urls = urls;
        });
        self.save_config(port_val, &key_val);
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
        self.inner.monitor.stop();
        self.inner.sound_on.store(false, Ordering::SeqCst);
        let connected = self.is_connected();
        let handle = self.inner.worker.lock().unwrap().take();
        if connected {
            let (ack_tx, ack_rx) = std_mpsc::sync_channel(1);
            if self.inner.tx.send(Command::Shutdown(Some(ack_tx))).is_ok() {
                let _ = ack_rx.recv_timeout(Duration::from_millis(2500));
            }
            if let Some(h) = handle {
                let _ = h.join();
            }
        } else {
            let _ = self.inner.tx.send(Command::Shutdown(None));
        }
    }

    // ------------------------------------------------------------ 内部

    fn update_state<F: FnOnce(&mut State)>(&self, f: F) {
        let mut st = self.inner.state.lock().unwrap();
        f(&mut st);
    }

    fn apply_status(&self, status: &Status) {
        self.update_state(|st| {
            if status.battery.is_some() {
                st.battery = status.battery;
            }
            if status.state.is_some() {
                st.running = Some(status.state == Some(1));
            }
            if status.mode.is_some() {
                st.mode = status.mode;
            }
            st.heating = status.heating;
        });
    }

    fn set_service_error(&self, msg: &str) {
        self.update_state(|st| {
            st.service.error = Some(msg.to_string());
            st.service.urls.clear();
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
        self.update_state(|st| {
            st.service.enabled = false;
            st.service.error = None;
            st.service.urls.clear();
        });
    }

    fn save_config(&self, port: u16, key: &str) {
        let _ = update_config(
            &self.inner.config_path,
            &json!({"port": port, "api_key": key}),
        );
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

async fn worker_loop(ctrl: Controller, mut rx: UnboundedReceiver<Command>) {
    let mut worker = Worker {
        ctrl: ctrl.clone(),
        toy: None,
        connected: false,
        last_sent: None,
        prev_sound: false,
        wave: WaveSequencer::default(),
        retry_after: Instant::now(),
        disconnect_strikes: 0,
        last_connection_check: Instant::now(),
    };
    let ok = worker.connect().await;
    worker.retry_after = if ok {
        Instant::now()
    } else {
        Instant::now() + RECONNECT_DELAY
    };
    let mut ticker = tokio::time::interval(Duration::from_millis(50));
    ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    loop {
        tokio::select! {
            _ = ticker.tick() => worker.on_tick().await,
            cmd = rx.recv() => match cmd {
                Some(Command::Shutdown(ack)) => {
                    worker.shutdown(ack).await;
                    break;
                }
                Some(cmd) => worker.on_cmd(cmd).await,
                None => break,
            }
        }
    }
}

struct Worker {
    ctrl: Controller,
    toy: Option<Toy>,
    connected: bool,
    last_sent: Option<i32>,
    prev_sound: bool,
    wave: WaveSequencer,
    retry_after: Instant,
    disconnect_strikes: u32,
    last_connection_check: Instant,
}

impl Worker {
    async fn connect(&mut self) -> bool {
        self.ctrl.update_state(|st| {
            st.phase = "connecting".into();
            st.error = None;
        });
        let selection = self.ctrl.selected_device();
        let result = match selection.kind {
            DeviceKind::TfRock => {
                Toy::connect(
                    selection.address.as_deref(),
                    &selection.name,
                    SCAN_TIMEOUT_SECS,
                )
                .await
            }
        };
        match result {
            Ok((toy, status)) => {
                self.toy = Some(toy);
                self.connected = true;
                self.last_sent = None;
                self.disconnect_strikes = 0;
                self.last_connection_check = Instant::now();
                if let Some(status) = status {
                    self.ctrl.apply_status(&status);
                }
                self.ctrl.update_state(|st| {
                    st.phase = "connected".into();
                    st.error = None;
                });
                true
            }
            Err(e) => {
                self.toy = None;
                self.connected = false;
                self.ctrl.update_state(|st| {
                    st.phase = "disconnected".into();
                    st.error = Some(e);
                });
                false
            }
        }
    }

    async fn drop_connection(&mut self, msg: String) {
        self.wave.stop();
        if let Some(toy) = self.toy.as_mut() {
            toy.disconnect().await;
        }
        self.toy = None;
        self.connected = false;
        self.last_sent = None;
        self.disconnect_strikes = 0;
        self.last_connection_check = Instant::now();
        self.retry_after = Instant::now() + RECONNECT_DELAY;
        self.ctrl.update_state(|st| {
            st.phase = "disconnected".into();
            st.error = Some(msg);
        });
    }

    async fn guard(&mut self, result: Result<(), String>) -> bool {
        match result {
            Ok(()) => true,
            Err(e) => {
                if self.connected {
                    self.drop_connection(format!("连接断开（{e}）")).await;
                }
                false
            }
        }
    }

    async fn sync_sound_transition(&mut self) {
        let sound_on = self.ctrl.inner.sound_on.load(Ordering::SeqCst);
        if self.prev_sound && !sound_on {
            self.prev_sound = false;
            self.last_sent = None;
            if self.connected {
                let res = match self.toy.as_mut() {
                    Some(toy) => toy.stop().await,
                    None => Ok(()),
                };
                self.guard(res).await;
            }
        }
    }

    fn publish_wave(&mut self, now: Instant) {
        let info = match self.wave.current() {
            Some(step) => WaveInfo {
                active: true,
                loop_: self.wave.is_loop(),
                index: self.wave.index() + 1,
                total: self.wave.len(),
                strength: step.strength,
                remaining: (self.wave.remaining(now) * 100.0).round() / 100.0,
                elapsed: (self.wave.elapsed(now) * 100.0).round() / 100.0,
                duration: (self.wave.total_seconds() * 100.0).round() / 100.0,
            },
            None => WaveInfo::default(),
        };
        self.ctrl.update_state(|st| st.wave = info);
    }

    async fn on_tick(&mut self) {
        let now = Instant::now();
        let mut sound_on = self.ctrl.inner.sound_on.load(Ordering::SeqCst);
        if sound_on {
            if let Some(err) = self.ctrl.inner.monitor.snapshot().error {
                self.ctrl.inner.monitor.stop();
                self.ctrl.inner.sound_on.store(false, Ordering::SeqCst);
                *self.ctrl.inner.sound_error.lock().unwrap() = Some(err);
                sound_on = false;
            }
        }

        if let Some(toy) = self.toy.as_mut() {
            let statuses = toy.drain_statuses();
            for status in statuses {
                self.ctrl.apply_status(&status);
            }
        }

        if self.connected && now.duration_since(self.last_connection_check) >= Duration::from_secs(1) {
            self.last_connection_check = now;
            let still_connected = match self.toy.as_ref() {
                Some(toy) => match toy.is_connected().await {
                    Ok(connected) => connected,
                    Err(_) => true,
                },
                None => false,
            };
            if !still_connected {
                self.disconnect_strikes += 1;
                if self.disconnect_strikes >= 2 {
                    self.drop_connection("连接断开（设备已断开）".into()).await;
                }
            } else {
                self.disconnect_strikes = 0;
            }
        }

        if !self.connected {
            if sound_on && now >= self.retry_after {
                let ok = self.connect().await;
                self.retry_after = if ok {
                    Instant::now()
                } else {
                    Instant::now() + RECONNECT_DELAY
                };
            }
            self.prev_sound = false;
            self.publish_wave(now);
            return;
        }

        self.sync_sound_transition().await;
        if !self.connected {
            self.publish_wave(now);
            return;
        }

        // 波形推进
        if self.wave.active() {
            if sound_on {
                self.wave.stop();
            } else {
                let (step, alive) = self.wave.tick(now);
                let res = if let Some(toy) = self.toy.as_mut() {
                    if !alive {
                        self.wave.stop();
                        toy.stop().await
                    } else if let Some(step) = step {
                        toy.vibrate(step.level(), true).await
                    } else {
                        Ok(())
                    }
                } else {
                    Ok(())
                };
                self.guard(res).await;
            }
        }

        // 声音共鸣：强度变化时走无响应通道
        if self.connected && sound_on {
            let level = self.ctrl.inner.monitor.snapshot().level.clamp(0, 50) as u8;
            if self.last_sent != Some(level as i32) {
                let res = match self.toy.as_mut() {
                    Some(toy) => toy.vibrate(level, true).await,
                    None => Ok(()),
                };
                if self.guard(res).await {
                    self.last_sent = Some(level as i32);
                }
            }
        }

        self.prev_sound = sound_on;
        self.publish_wave(now);
    }

    async fn on_cmd(&mut self, cmd: Command) {
        self.sync_sound_transition().await;
        match cmd {
            Command::Connect => {
                if !self.connected {
                    let ok = self.connect().await;
                    self.retry_after = if ok {
                        Instant::now()
                    } else {
                        Instant::now() + RECONNECT_DELAY
                    };
                }
            }
            Command::Reconnect => {
                self.wave.stop();
                if let Some(toy) = self.toy.as_mut() {
                    if self.connected {
                        let _ = toy.stop().await;
                    }
                    toy.disconnect().await;
                }
                self.toy = None;
                self.connected = false;
                self.last_sent = None;
                let ok = self.connect().await;
                self.retry_after = if ok {
                    Instant::now()
                } else {
                    Instant::now() + RECONNECT_DELAY
                };
            }
            Command::Vibrate(level) => {
                if self.connected {
                    self.wave.stop();
                    let res = match self.toy.as_mut() {
                        Some(toy) => toy.vibrate(level, false).await,
                        None => Ok(()),
                    };
                    self.guard(res).await;
                }
            }
            Command::SetMode(mode) => {
                if self.connected {
                    self.wave.stop();
                    let res = match self.toy.as_mut() {
                        Some(toy) => toy.set_mode(mode).await,
                        None => Ok(()),
                    };
                    self.guard(res).await;
                }
            }
            Command::SetHeat(on) => {
                if self.connected {
                    let res = match self.toy.as_mut() {
                        Some(toy) => toy.heat(on).await,
                        None => Ok(()),
                    };
                    self.guard(res).await;
                }
            }
            Command::Wave(steps, loop_flag) => {
                if self.connected && !self.ctrl.inner.sound_on.load(Ordering::SeqCst) {
                    self.wave.stop();
                    let first = self.wave.start(steps, loop_flag, Instant::now());
                    let res = match self.toy.as_mut() {
                        Some(toy) => toy.vibrate(first.level(), true).await,
                        None => Ok(()),
                    };
                    self.guard(res).await;
                }
            }
            Command::WaveStop => {
                if self.connected && self.wave.active() {
                    self.wave.stop();
                    let res = match self.toy.as_mut() {
                        Some(toy) => toy.stop().await,
                        None => Ok(()),
                    };
                    self.guard(res).await;
                }
            }
            Command::Stop => {
                if self.connected {
                    self.wave.stop();
                    let res = match self.toy.as_mut() {
                        Some(toy) => toy.stop().await,
                        None => Ok(()),
                    };
                    self.guard(res).await;
                }
            }
            Command::Shutdown(_) => {}
        }
        self.publish_wave(Instant::now());
    }

    async fn shutdown(&mut self, ack: Option<std_mpsc::SyncSender<()>>) {
        self.wave.stop();
        if let Some(toy) = self.toy.as_mut() {
            if self.connected {
                let _ = toy.stop().await;
            }
            toy.disconnect().await;
        }
        self.toy = None;
        self.connected = false;
        if let Some(tx) = ack {
            let _ = tx.send(());
        }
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
        assert!(state["service"]["key"].as_str().unwrap().chars().count() >= 8);

        let port = free_port();
        let key = "{{SECRET_2k66jjbn}}";

        let state = ctrl.set_service(true, Some(port as i64), Some(key.into()));
        assert_eq!(state["service"]["enabled"], true);
        assert_eq!(state["service"]["port"], port);
        assert_eq!(state["service"]["key"], key);
        assert!(state["service"]["error"].is_null());
        assert!(!state["service"]["urls"].as_array().unwrap().is_empty());
        assert!(can_connect(port));
        let cfg = load_config(&config_path);
        assert_eq!(cfg["port"], port);
        assert_eq!(cfg["api_key"], key);
        assert!(cfg.get("enabled").is_none());
        assert!(cfg.get("service").is_none());

        let init = r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}"#;
        assert_eq!(http_status(port, "GET", "/status", Some(key), ""), 503);
        assert_eq!(http_status(port, "GET", "/status", None, ""), 401);
        assert_eq!(http_status(port, "POST", "/mcp", Some(key), init), 200);
        assert_eq!(http_status(port, "POST", "/mcp", None, init), 401);

        let state = ctrl.set_service(false, Some(port as i64), Some(key.into()));
        assert_eq!(state["service"]["enabled"], false);
        assert!(state["service"]["urls"].as_array().unwrap().is_empty());
        assert!(state["service"]["error"].is_null());
        assert!(!can_connect(port), "listener should stop when service is off");
        let rebound = TcpListener::bind(("0.0.0.0", port));
        assert!(rebound.is_ok(), "port {port} should be released: {:?}", rebound.err());
        drop(rebound);
        let cfg = load_config(&config_path);
        assert_eq!(cfg["port"], port);
        assert_eq!(cfg["api_key"], key);
        assert!(cfg.get("enabled").is_none());
        assert!(cfg.get("service").is_none());

        let restarted = Controller::new_for_test(config_path.clone());
        let state = restarted.get_state();
        assert_eq!(state["service"]["enabled"], false);
        assert_eq!(state["service"]["port"], port);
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

        let state = ctrl.set_service(true, Some(0), Some(key.into()));
        assert_eq!(state["service"]["enabled"], false);
        assert!(state["service"]["error"]
            .as_str()
            .unwrap()
            .contains("端口"));
        assert!(!config_path.exists());

        let state = ctrl.set_service(true, Some(port as i64), Some("short".into()));
        assert_eq!(state["service"]["enabled"], false);
        assert!(state["service"]["error"]
            .as_str()
            .unwrap()
            .contains("至少需要 8"));
        assert!(!config_path.exists());

        let busy = TcpListener::bind(("0.0.0.0", port)).unwrap();
        let state = ctrl.set_service(true, Some(port as i64), Some(key.into()));
        assert_eq!(state["service"]["enabled"], false);
        assert!(state["service"]["error"]
            .as_str()
            .unwrap()
            .contains("无法监听端口"));
        assert!(!config_path.exists());
        drop(busy);

        let state = ctrl.set_service(true, Some(port as i64), Some(key.into()));
        assert_eq!(state["service"]["enabled"], true);
        assert!(can_connect(port));
        let state = ctrl.set_service(true, Some(port as i64), Some("short".into()));
        assert_eq!(state["service"]["enabled"], true);
        assert!(!state["service"]["error"].is_null());
        assert!(can_connect(port));
        ctrl.set_service(false, None, None);
        assert!(!can_connect(port));
    }
}

