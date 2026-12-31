//! 设备控制状态机：连接/重连、指令执行、波形推进、声音共鸣与状态查询。
//! BLE 传输、声音采集与平台能力全部通过 trait 注入，核心不直接依赖 Windows BLE/WASAPI。

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc as std_mpsc;
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use serde_json::{json, Value};
use tokio::sync::mpsc::{unbounded_channel, UnboundedReceiver, UnboundedSender};

use crate::device::{
    Device, DeviceAction, DeviceCapabilities, DeviceKind, DeviceLink, DeviceSelection,
    DeviceStatus, DeviceTransport,
};
use crate::platform::PlatformCapabilities;
use crate::sound::{SoundCapture, SoundSnapshot};
use crate::wave::{self, WaveInfo, WaveSequencer, WaveStep};

const RECONNECT_DELAY: Duration = Duration::from_secs(2);
const SCAN_TIMEOUT_SECS: u64 = 20;

pub fn preset_mode_name(mode: u8) -> String {
    match mode {
        1..=10 => format!("模式 {}", mode),
        _ => "待机".to_string(),
    }
}

/// 按当前实际控制功能推导展示用模式名；待机时返回“待机”，不暴露设备的模式 0。
fn control_mode_label(
    sound_on: bool,
    wave: &WaveInfo,
    running: Option<bool>,
    mode: Option<u8>,
    ai_controlled: bool,
) -> String {
    if sound_on {
        "共鸣".into()
    } else if ai_controlled && (wave.active || running == Some(true)) {
        "AI".into()
    } else if wave.active {
        "序列".into()
    } else if running == Some(true) {
        match mode {
            Some(mode @ 1..=10) => preset_mode_name(mode),
            _ => "手动".into(),
        }
    } else {
        "待机".into()
    }
}

#[cfg(test)]
mod mode_label_tests {
    use super::*;

    #[test]
    fn labels_follow_active_control_function_and_never_show_mode_zero() {
        let idle_wave = WaveInfo::default();
        assert_eq!(preset_mode_name(1), "模式 1");
        assert_eq!(preset_mode_name(10), "模式 10");
        assert_eq!(
            control_mode_label(false, &idle_wave, Some(false), Some(0), false),
            "待机"
        );
        assert_eq!(
            control_mode_label(false, &idle_wave, Some(true), Some(0), false),
            "手动"
        );
        assert_eq!(
            control_mode_label(false, &idle_wave, Some(true), Some(3), false),
            "模式 3"
        );
        assert_eq!(
            control_mode_label(false, &idle_wave, Some(true), None, false),
            "手动"
        );
        assert_eq!(
            control_mode_label(false, &idle_wave, Some(true), None, true),
            "AI"
        );
        assert_eq!(
            control_mode_label(true, &idle_wave, Some(false), None, false),
            "共鸣"
        );
        let wave = WaveInfo {
            active: true,
            ..WaveInfo::default()
        };
        assert_eq!(
            control_mode_label(false, &wave, Some(true), Some(2), false),
            "序列"
        );
        assert_eq!(
            control_mode_label(false, &wave, Some(true), Some(2), true),
            "AI"
        );
    }
}

struct ControlState {
    phase: String,
    error: Option<String>,
    battery: Option<u8>,
    running: Option<bool>,
    intensity: Option<u8>,
    mode: Option<u8>,
    heating: Option<bool>,
    wave: WaveInfo,
    suppress_preset_mode: bool,
    ai_controlled: bool,
}

/// 控制核心的强类型状态快照，供 FFI 层直接映射，避免 JSON 往返。
#[derive(Clone, Debug, PartialEq)]
pub struct ControlSnapshotData {
    pub phase: String,
    pub error: Option<String>,
    pub battery: Option<u8>,
    pub running: Option<bool>,
    pub intensity: Option<u8>,
    pub connected: bool,
    pub selected_address: Option<String>,
    pub selected_name: String,
    pub mode: Option<u8>,
    pub heating: Option<bool>,
    pub wave: WaveInfo,
    pub sound_on: bool,
    pub sound_error: Option<String>,
    pub sound_level: i32,
    pub sound_db: f64,
    pub sound_running: bool,
    pub ai_controlled: bool,
}

struct ControlShared {
    state: Mutex<ControlState>,
    sound_on: AtomicBool,
    sound_error: Mutex<Option<String>>,
    selection: Mutex<DeviceSelection>,
}

pub enum ControlCommand {
    Connect,
    Reconnect,
    Disconnect,
    Vibrate(u8),
    Stop,
    SetMode(u8),
    SetHeat(bool),
    Wave(Vec<WaveStep>, bool),
    WaveStop,
    Shutdown(Option<std_mpsc::SyncSender<()>>),
}

struct ControlInner {
    shared: Arc<ControlShared>,
    tx: UnboundedSender<ControlCommand>,
    sound: Arc<dyn SoundCapture>,
    worker: Mutex<Option<JoinHandle<()>>>,
    closing: AtomicBool,
}

/// 设备控制核心句柄：桌面端与移动端共用，平台差异通过构造时注入的适配器提供。
#[derive(Clone)]
pub struct ControlCore {
    inner: Arc<ControlInner>,
}

impl ControlCore {
    pub fn new(
        transport: Arc<dyn DeviceTransport>,
        sound: Arc<dyn SoundCapture>,
        platform: Arc<dyn PlatformCapabilities>,
        selection: DeviceSelection,
    ) -> Self {
        Self::with_worker(transport, sound, platform, selection, true, true)
    }

    /// 启动控制线程但不自动连接，等待宿主显式调用 [`Self::connect_device`]。
    /// 移动端在用户授权并选择设备前不发起 BLE 扫描/连接。
    pub fn new_idle(
        transport: Arc<dyn DeviceTransport>,
        sound: Arc<dyn SoundCapture>,
        platform: Arc<dyn PlatformCapabilities>,
        selection: DeviceSelection,
    ) -> Self {
        Self::with_worker(transport, sound, platform, selection, true, false)
    }

    /// 不启动控制线程的构造，供只查询/配置状态的测试与宿主使用。
    pub fn new_detached(
        transport: Arc<dyn DeviceTransport>,
        sound: Arc<dyn SoundCapture>,
        platform: Arc<dyn PlatformCapabilities>,
        selection: DeviceSelection,
    ) -> Self {
        Self::with_worker(transport, sound, platform, selection, false, false)
    }

    fn with_worker(
        transport: Arc<dyn DeviceTransport>,
        sound: Arc<dyn SoundCapture>,
        platform: Arc<dyn PlatformCapabilities>,
        selection: DeviceSelection,
        spawn_worker: bool,
        auto_connect: bool,
    ) -> Self {
        let (tx, rx) = unbounded_channel();
        let shared = Arc::new(ControlShared {
            state: Mutex::new(ControlState {
                phase: if auto_connect { "connecting" } else { "disconnected" }.into(),
                error: None,
                battery: None,
                running: None,
                intensity: None,
                mode: None,
                heating: None,
                wave: WaveInfo::default(),
                suppress_preset_mode: false,
                ai_controlled: false,
            }),
            sound_on: AtomicBool::new(false),
            sound_error: Mutex::new(None),
            selection: Mutex::new(selection),
        });
        let inner = Arc::new(ControlInner {
            shared: shared.clone(),
            tx,
            sound: sound.clone(),
            worker: Mutex::new(None),
            closing: AtomicBool::new(false),
        });
        let core = ControlCore { inner };
        if spawn_worker {
            let worker_shared = shared;
            let worker_sound = sound;
            let handle = thread::Builder::new()
                .name("pulsemuse-control".into())
                .spawn(move || {
                    let Ok(rt) = tokio::runtime::Builder::new_current_thread()
                        .enable_all()
                        .build()
                    else {
                        return;
                    };
                    rt.block_on(worker_loop(
                        worker_shared,
                        transport,
                        worker_sound,
                        platform,
                        rx,
                        auto_connect,
                    ));
                })
                .ok();
            *core.inner.worker.lock().unwrap() = handle;
        }
        core
    }

    // ------------------------------------------------------------ 状态与 API

    pub fn snapshot(&self) -> ControlSnapshotData {
        let (phase, error, battery, running, intensity, mode, heating, wave, ai_controlled) = {
            let st = self.inner.shared.state.lock().unwrap();
            (
                st.phase.clone(),
                st.error.clone(),
                st.battery,
                st.running,
                st.intensity,
                st.mode,
                st.heating,
                st.wave.clone(),
                st.ai_controlled,
            )
        };
        let sound = self.inner.sound.snapshot();
        let selected = self.selected_device();
        ControlSnapshotData {
            phase,
            error,
            battery,
            running,
            intensity,
            connected: self.is_connected(),
            selected_address: selected.address,
            selected_name: selected.name,
            mode,
            heating,
            wave,
            sound_on: self.inner.shared.sound_on.load(Ordering::SeqCst),
            sound_error: self.inner.shared.sound_error.lock().unwrap().clone(),
            sound_level: sound.level,
            sound_db: sound.db,
            sound_running: sound.running,
            ai_controlled,
        }
    }

    pub fn get_state(&self) -> Value {
        let snap = self.snapshot();
        let sound = self.inner.sound.snapshot();
        let mode_label = control_mode_label(
            snap.sound_on,
            &snap.wave,
            snap.running,
            snap.mode,
            snap.ai_controlled,
        );
        json!({
            "phase": snap.phase,
            "error": snap.error,
            "battery": snap.battery,
            "running": snap.running,
            "intensity": snap.intensity,
            "mode": snap.mode,
            "mode_label": mode_label,
            "ai_controlled": snap.ai_controlled,
            "heating": snap.heating,
            "wave": snap.wave,
            "selected_device": self.selected_device(),
            "capabilities": self.capabilities(),
            "sound_on": snap.sound_on,
            "sound_error": snap.sound_error,
            "level": snap.sound_level,
            "db": snap.sound_db,
            "device": sound.device,
            "sound_running": snap.sound_running,
        })
    }

    pub fn is_connected(&self) -> bool {
        self.inner.shared.state.lock().unwrap().phase == "connected"
    }

    pub fn capabilities(&self) -> DeviceCapabilities {
        DeviceCapabilities::tfrock()
    }

    pub fn selected_device(&self) -> DeviceSelection {
        self.inner.shared.selection.lock().unwrap().clone()
    }

    fn send(&self, cmd: ControlCommand) {
        let _ = self.inner.tx.send(cmd);
    }

    pub fn vibrate(&self, level: i64) -> Result<Value, String> {
        self.vibrate_inner(level, false)
    }

    fn vibrate_inner(&self, level: i64, ai: bool) -> Result<Value, String> {
        if !(0..=50).contains(&level) {
            return Err("强度必须是 0..50 的整数".into());
        }
        if self.is_connected() {
            if self.inner.shared.sound_on.load(Ordering::SeqCst) {
                self.set_sound(false);
            }
            {
                let mut st = self.inner.shared.state.lock().unwrap();
                st.intensity = Some((level as u16 * 2).min(100) as u8);
                st.running = Some(level > 0);
                st.mode = None;
                st.suppress_preset_mode = true;
                st.ai_controlled = ai;
            }
            self.send(ControlCommand::Vibrate(level as u8));
        }
        Ok(self.get_state())
    }

    pub fn stop(&self) -> Result<Value, String> {
        if self.inner.shared.sound_on.load(Ordering::SeqCst) {
            self.set_sound(false);
        } else if self.is_connected() {
            {
                let mut st = self.inner.shared.state.lock().unwrap();
                st.intensity = Some(0);
                st.running = Some(false);
                st.mode = None;
                st.suppress_preset_mode = false;
                st.ai_controlled = false;
            }
            self.send(ControlCommand::Stop);
        }
        Ok(self.get_state())
    }

    pub fn set_mode(&self, mode: i64) -> Result<Value, String> {
        if !(1..=10).contains(&mode) {
            return Err("模式必须是 1..10 的整数".into());
        }
        if self.is_connected() {
            if self.inner.shared.sound_on.load(Ordering::SeqCst) {
                self.set_sound(false);
            }
            {
                let mut st = self.inner.shared.state.lock().unwrap();
                st.mode = Some(mode as u8);
                st.suppress_preset_mode = false;
                st.ai_controlled = false;
            }
            self.send(ControlCommand::SetMode(mode as u8));
        }
        Ok(self.get_state())
    }

    pub fn set_heat(&self, on: bool) -> Result<Value, String> {
        if self.is_connected() {
            self.inner.shared.state.lock().unwrap().heating = Some(on);
            self.send(ControlCommand::SetHeat(on));
        }
        Ok(self.get_state())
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
        *self.inner.shared.selection.lock().unwrap() = selection;
        self.send(ControlCommand::Reconnect);
        Ok(self.get_state())
    }

    pub fn reconnect(&self) -> Value {
        if !self.is_connected() {
            self.send(ControlCommand::Connect);
        }
        self.get_state()
    }

    /// 主动断开当前设备：停止输出与声音共鸣，并保持断开直到宿主再次连接。
    pub fn disconnect(&self) -> Value {
        self.set_sound(false);
        {
            let mut st = self.inner.shared.state.lock().unwrap();
            st.phase = "disconnected".into();
            st.error = None;
            st.running = Some(false);
            st.intensity = Some(0);
            st.mode = None;
            st.suppress_preset_mode = false;
            st.ai_controlled = false;
            st.wave = WaveInfo::default();
        }
        self.send(ControlCommand::Disconnect);
        self.get_state()
    }

    pub fn set_sound(&self, on: bool) -> Value {
        if on {
            if self.inner.closing.load(Ordering::SeqCst) {
                return self.get_state();
            }
            *self.inner.shared.sound_error.lock().unwrap() = None;
            self.inner.sound.start();
            self.inner.shared.state.lock().unwrap().ai_controlled = false;
        } else {
            let was_on = self.inner.shared.sound_on.swap(false, Ordering::SeqCst);
            self.inner.sound.stop();
            if was_on {
                let mut st = self.inner.shared.state.lock().unwrap();
                st.intensity = Some(0);
                st.running = Some(false);
                st.mode = None;
                st.suppress_preset_mode = false;
                st.ai_controlled = false;
            }
        }
        if on {
            self.inner.shared.sound_on.store(true, Ordering::SeqCst);
        }
        self.get_state()
    }

    pub fn set_sensitivity(&self, value: f64) -> f64 {
        let v = if value.is_finite() {
            value.clamp(0.0, 100.0)
        } else {
            50.0
        };
        self.inner.sound.set_sensitivity(v);
        v
    }

    pub fn start_wave(&self, steps: Value, loop_flag: bool) -> Result<Value, String> {
        let parsed = wave::parse_steps(&steps)?;
        self.start_wave_steps(parsed, loop_flag)
    }

    pub fn start_wave_steps(&self, steps: Vec<WaveStep>, loop_flag: bool) -> Result<Value, String> {
        self.start_wave_steps_inner(steps, loop_flag, false)
    }

    fn start_wave_steps_inner(
        &self,
        steps: Vec<WaveStep>,
        loop_flag: bool,
        ai: bool,
    ) -> Result<Value, String> {
        wave::validate_steps(&steps)?;
        if self.inner.shared.sound_on.load(Ordering::SeqCst) {
            self.set_sound(false);
        }
        if self.is_connected() {
            {
                let mut st = self.inner.shared.state.lock().unwrap();
                st.intensity = Some(0);
                st.running = Some(true);
                st.mode = None;
                st.suppress_preset_mode = true;
                st.ai_controlled = ai;
            }
            self.send(ControlCommand::Wave(steps, loop_flag));
        }
        Ok(self.get_state())
    }

    pub fn stop_wave(&self) -> Value {
        if self.is_connected() {
            {
                let mut st = self.inner.shared.state.lock().unwrap();
                st.intensity = Some(0);
                st.running = Some(false);
                st.mode = None;
                st.suppress_preset_mode = false;
                st.ai_controlled = false;
            }
            self.send(ControlCommand::WaveStop);
        }
        self.get_state()
    }

    pub fn api_status(&self) -> Result<Value, String> {
        let st = self.inner.shared.state.lock().unwrap();
        if st.phase != "connected" {
            return Err("设备未连接".into());
        }
        let sound_on = self.inner.shared.sound_on.load(Ordering::SeqCst);
        let mode_label = control_mode_label(
            sound_on,
            &st.wave,
            st.running,
            st.mode,
            st.ai_controlled,
        );
        Ok(json!({
            "connected": true,
            "battery": st.battery,
            "running": st.running,
            "mode": st.mode,
            "mode_label": mode_label,
            "ai_controlled": st.ai_controlled,
            "heating": st.heating,
            "wave": st.wave.clone(),
            "sound_on": sound_on,
            "capabilities": self.capabilities(),
        }))
    }

    pub fn sound_snapshot(&self) -> SoundSnapshot {
        self.inner.sound.snapshot()
    }

    pub fn shutdown(&self) {
        if self.inner.closing.swap(true, Ordering::SeqCst) {
            return;
        }
        self.inner.sound.stop();
        self.inner.shared.sound_on.store(false, Ordering::SeqCst);
        let connected = self.is_connected();
        let handle = self.inner.worker.lock().unwrap().take();
        if connected {
            let (ack_tx, ack_rx) = std_mpsc::sync_channel(1);
            if self
                .inner
                .tx
                .send(ControlCommand::Shutdown(Some(ack_tx)))
                .is_ok()
            {
                let _ = ack_rx.recv_timeout(Duration::from_millis(2500));
            }
            if let Some(h) = handle {
                let _ = h.join();
            }
        } else {
            let _ = self.inner.tx.send(ControlCommand::Shutdown(None));
        }
    }
}

impl Device for ControlCore {
    fn kind(&self) -> crate::device::DeviceKind {
        self.selected_device().kind
    }

    fn execute_ai(&self, action: DeviceAction) -> Result<(), String> {
        match action {
            DeviceAction::Vibrate { level } => {
                self.vibrate_inner(level as i64, true).map(|_| ())
            }
            DeviceAction::Wave { steps, loop_ } => {
                self.start_wave_steps_inner(steps, loop_, true).map(|_| ())
            }
            DeviceAction::Stop => self.stop().map(|_| ()),
            DeviceAction::SetPreset { mode } => self.set_mode(mode as i64).map(|_| ()),
            DeviceAction::SetHeat { on } => self.set_heat(on).map(|_| ()),
        }
    }

    fn capabilities(&self) -> DeviceCapabilities {
        ControlCore::capabilities(self)
    }

    fn is_connected(&self) -> bool {
        ControlCore::is_connected(self)
    }

    fn execute(&self, action: DeviceAction) -> Result<(), String> {
        match action {
            DeviceAction::Vibrate { level } => ControlCore::vibrate(self, level as i64).map(|_| ()),
            DeviceAction::Wave { steps, loop_ } => {
                ControlCore::start_wave_steps(self, steps, loop_).map(|_| ())
            }
            DeviceAction::Stop => ControlCore::stop(self).map(|_| ()),
            DeviceAction::SetPreset { mode } => {
                ControlCore::set_mode(self, mode as i64).map(|_| ())
            }
            DeviceAction::SetHeat { on } => ControlCore::set_heat(self, on).map(|_| ()),
        }
    }

    fn status(&self) -> Result<Value, String> {
        self.api_status()
    }
}

async fn worker_loop(
    shared: Arc<ControlShared>,
    transport: Arc<dyn DeviceTransport>,
    sound: Arc<dyn SoundCapture>,
    platform: Arc<dyn PlatformCapabilities>,
    mut rx: UnboundedReceiver<ControlCommand>,
    auto_connect: bool,
) {
    let mut worker = ControlMachine::new(shared, transport, sound, platform);
    if auto_connect {
        let ok = worker.connect().await;
        worker.retry_after = if ok {
            Instant::now()
        } else {
            Instant::now() + RECONNECT_DELAY
        };
    } else {
        worker.retry_after = Instant::now() + RECONNECT_DELAY;
    }
    let mut ticker = tokio::time::interval(Duration::from_millis(50));
    ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    loop {
        tokio::select! {
            _ = ticker.tick() => worker.on_tick().await,
            cmd = rx.recv() => match cmd {
                Some(ControlCommand::Shutdown(ack)) => {
                    worker.shutdown(ack).await;
                    break;
                }
                Some(cmd) => worker.on_cmd(cmd).await,
                None => break,
            }
        }
    }
}

struct ControlMachine {
    shared: Arc<ControlShared>,
    transport: Arc<dyn DeviceTransport>,
    sound: Arc<dyn SoundCapture>,
    platform: Arc<dyn PlatformCapabilities>,
    link: Option<Box<dyn DeviceLink>>,
    connected: bool,
    last_sent: Option<i32>,
    prev_sound: bool,
    wave: WaveSequencer,
    retry_after: Instant,
    disconnect_strikes: u32,
    last_connection_check: Instant,
    foreground_active: bool,
    want_connected: bool,
}

impl ControlMachine {
    fn new(
        shared: Arc<ControlShared>,
        transport: Arc<dyn DeviceTransport>,
        sound: Arc<dyn SoundCapture>,
        platform: Arc<dyn PlatformCapabilities>,
    ) -> Self {
        ControlMachine {
            shared,
            transport,
            sound,
            platform,
            link: None,
            connected: false,
            last_sent: None,
            prev_sound: false,
            wave: WaveSequencer::default(),
            retry_after: Instant::now(),
            disconnect_strikes: 0,
            last_connection_check: Instant::now(),
            foreground_active: false,
            want_connected: false,
        }
    }

    fn update_state<F: FnOnce(&mut ControlState)>(&self, f: F) {
        let mut st = self.shared.state.lock().unwrap();
        f(&mut st);
    }

    fn apply_status(&self, status: &DeviceStatus) {
        self.update_state(|st| {
            if status.battery.is_some() {
                st.battery = status.battery;
            }
            if status.state.is_some() {
                st.running = Some(status.state == Some(1));
            }
            if let Some(mode) = status.mode {
                if !st.suppress_preset_mode {
                    // 设备的 0 表示无预设/待机，不应当作为“模式 0”暴露。
                    st.mode = if (1..=10).contains(&mode) { Some(mode) } else { None };
                }
            }
            st.heating = status.heating;
        });
    }

    fn sync_foreground_service(&mut self) {
        let active = self.connected
            || self.shared.sound_on.load(Ordering::SeqCst)
            || self.wave.active();
        if active != self.foreground_active {
            self.foreground_active = active;
            self.platform.set_foreground_service(active);
        }
    }

    async fn connect(&mut self) -> bool {
        self.update_state(|st| {
            st.phase = "connecting".into();
            st.error = None;
        });
        let selection = self.shared.selection.lock().unwrap().clone();
        let result = self
            .transport
            .connect(&selection, SCAN_TIMEOUT_SECS)
            .await;
        match result {
            Ok((link, status)) => {
                self.link = Some(link);
                self.connected = true;
                self.last_sent = None;
                self.disconnect_strikes = 0;
                self.last_connection_check = Instant::now();
                // 连接后先停一次并在状态里归零，避免设备残留的运行状态被当成“已启动”。
                if let Some(link) = self.link.as_mut() {
                    let _ = link.stop().await;
                }
                if let Some(status) = status {
                    self.apply_status(&status);
                }
                self.update_state(|st| {
                    st.phase = "connected".into();
                    st.error = None;
                    st.running = Some(false);
                    st.intensity = Some(0);
                    st.mode = None;
                    st.suppress_preset_mode = false;
                    st.ai_controlled = false;
                });
                self.sync_foreground_service();
                true
            }
            Err(e) => {
                self.link = None;
                self.connected = false;
                self.update_state(|st| {
                    st.phase = "disconnected".into();
                    st.error = Some(e);
                });
                self.sync_foreground_service();
                false
            }
        }
    }

    async fn drop_connection(&mut self, msg: String) {
        self.wave.stop();
        if let Some(link) = self.link.as_mut() {
            link.disconnect().await;
        }
        self.link = None;
        self.connected = false;
        self.last_sent = None;
        self.disconnect_strikes = 0;
        self.last_connection_check = Instant::now();
        self.retry_after = Instant::now() + RECONNECT_DELAY;
        self.update_state(|st| {
            st.phase = "disconnected".into();
            st.error = Some(msg);
            st.ai_controlled = false;
        });
        self.sync_foreground_service();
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
        let sound_on = self.shared.sound_on.load(Ordering::SeqCst);
        if self.prev_sound && !sound_on {
            self.prev_sound = false;
            self.last_sent = None;
            if self.connected {
                let res = match self.link.as_mut() {
                    Some(link) => link.stop().await,
                    None => Ok(()),
                };
                self.guard(res).await;
            }
            self.update_state(|st| {
                st.intensity = Some(0);
                st.running = Some(false);
                st.mode = None;
                st.suppress_preset_mode = false;
                st.ai_controlled = false;
            });
        }
    }

    fn mark_stopped(&self) {
        self.update_state(|st| {
            st.intensity = Some(0);
            st.running = Some(false);
            st.mode = None;
            st.suppress_preset_mode = false;
            st.ai_controlled = false;
        });
    }

    fn publish_wave(&mut self, now: Instant) {
        let info = WaveInfo::from_sequencer(&self.wave, now);
        self.update_state(|st| st.wave = info);
    }

    async fn on_tick(&mut self) {
        let now = Instant::now();
        let mut sound_on = self.shared.sound_on.load(Ordering::SeqCst);
        if sound_on {
            if let Some(err) = self.sound.snapshot().error {
                self.sound.stop();
                self.shared.sound_on.store(false, Ordering::SeqCst);
                *self.shared.sound_error.lock().unwrap() = Some(err);
                sound_on = false;
            }
        }

        if let Some(link) = self.link.as_mut() {
            let statuses = link.drain_statuses();
            for status in statuses {
                self.apply_status(&status);
            }
        }

        if self.connected
            && now.duration_since(self.last_connection_check) >= Duration::from_secs(1)
        {
            self.last_connection_check = now;
            let still_connected = match self.link.as_mut() {
                Some(link) => match link.is_connected().await {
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
            if (sound_on || self.want_connected) && now >= self.retry_after {
                let ok = self.connect().await;
                self.retry_after = if ok {
                    Instant::now()
                } else {
                    Instant::now() + RECONNECT_DELAY
                };
            }
            self.prev_sound = false;
            self.publish_wave(now);
            self.sync_foreground_service();
            return;
        }

        self.sync_sound_transition().await;
        if !self.connected {
            self.publish_wave(now);
            self.sync_foreground_service();
            return;
        }

        // 波形推进
        if self.wave.active() {
            if sound_on {
                self.wave.stop();
                self.last_sent = None;
                self.mark_stopped();
            } else {
                let (step, alive) = self.wave.tick(now);
                let res = if let Some(link) = self.link.as_mut() {
                    if !alive {
                        self.wave.stop();
                        link.stop().await
                    } else if let Some(step) = step {
                        link.vibrate(step.level(), true).await
                    } else {
                        Ok(())
                    }
                } else {
                    Ok(())
                };
                self.guard(res).await;
                if !alive && self.connected {
                    self.last_sent = None;
                    self.mark_stopped();
                }
            }
        }

        // 声音共鸣：强度变化时走无响应通道
        if self.connected && sound_on {
            let level = self.sound.snapshot().level.clamp(0, 50) as u8;
            if self.last_sent != Some(level as i32) {
                let res = match self.link.as_mut() {
                    Some(link) => link.vibrate(level, true).await,
                    None => Ok(()),
                };
                if self.guard(res).await {
                    self.last_sent = Some(level as i32);
                }
            }
        }

        self.prev_sound = sound_on;
        self.publish_wave(now);
        self.sync_foreground_service();
    }

    async fn on_cmd(&mut self, cmd: ControlCommand) {
        self.sync_sound_transition().await;
        match cmd {
            ControlCommand::Connect => {
                self.want_connected = true;
                if !self.connected {
                    let ok = self.connect().await;
                    self.retry_after = if ok {
                        Instant::now()
                    } else {
                        Instant::now() + RECONNECT_DELAY
                    };
                }
            }
            ControlCommand::Reconnect => {
                self.want_connected = true;
                self.wave.stop();
                let was_connected = self.connected;
                if let Some(link) = self.link.as_mut() {
                    if was_connected {
                        let _ = link.stop().await;
                    }
                    link.disconnect().await;
                }
                self.link = None;
                self.connected = false;
                self.last_sent = None;
                let ok = self.connect().await;
                self.retry_after = if ok {
                    Instant::now()
                } else {
                    Instant::now() + RECONNECT_DELAY
                };
            }
            ControlCommand::Disconnect => {
                self.want_connected = false;
                self.wave.stop();
                if self.connected {
                    if let Some(link) = self.link.as_mut() {
                        let _ = link.stop().await;
                        link.disconnect().await;
                    }
                }
                self.link = None;
                self.connected = false;
                self.last_sent = None;
                self.disconnect_strikes = 0;
                self.retry_after = Instant::now() + RECONNECT_DELAY;
                self.sync_foreground_service();
                self.update_state(|st| {
                    st.phase = "disconnected".into();
                    st.error = None;
                    st.running = Some(false);
                    st.intensity = Some(0);
                    st.mode = None;
                    st.suppress_preset_mode = false;
                    st.ai_controlled = false;
                });
                self.publish_wave(Instant::now());
                self.sync_foreground_service();
            }
            ControlCommand::Vibrate(level) => {
                if self.connected {
                    self.wave.stop();
                    {
                        let mut st = self.shared.state.lock().unwrap();
                        st.intensity = Some((level as u16 * 2).min(100) as u8);
                        st.running = Some(level > 0);
                        st.mode = None;
                        st.suppress_preset_mode = true;
                    }
                    let res = match self.link.as_mut() {
                        Some(link) => link.vibrate(level, false).await,
                        None => Ok(()),
                    };
                    self.guard(res).await;
                }
            }
            ControlCommand::SetMode(mode) => {
                if self.connected {
                    self.wave.stop();
                    {
                        let mut st = self.shared.state.lock().unwrap();
                        st.intensity = Some(0);
                        st.running = Some(true);
                        st.mode = Some(mode);
                        st.suppress_preset_mode = false;
                    }
                    let res = match self.link.as_mut() {
                        Some(link) => link.set_mode(mode).await,
                        None => Ok(()),
                    };
                    self.guard(res).await;
                }
            }
            ControlCommand::SetHeat(on) => {
                if self.connected {
                    let res = match self.link.as_mut() {
                        Some(link) => link.heat(on).await,
                        None => Ok(()),
                    };
                    self.guard(res).await;
                }
            }
            ControlCommand::Wave(steps, loop_flag) => {
                if self.connected && !self.shared.sound_on.load(Ordering::SeqCst) {
                    self.wave.stop();
                    {
                        let mut st = self.shared.state.lock().unwrap();
                        st.intensity = Some(0);
                        st.running = Some(true);
                        st.mode = None;
                        st.suppress_preset_mode = true;
                    }
                    let first = self.wave.start(steps, loop_flag, Instant::now());
                    let res = match self.link.as_mut() {
                        Some(link) => link.vibrate(first.level(), true).await,
                        None => Ok(()),
                    };
                    self.guard(res).await;
                }
            }
            ControlCommand::WaveStop => {
                if self.connected && self.wave.active() {
                    self.wave.stop();
                    {
                        let mut st = self.shared.state.lock().unwrap();
                        st.intensity = Some(0);
                        st.running = Some(false);
                        st.mode = None;
                        st.suppress_preset_mode = false;
                        st.ai_controlled = false;
                    }
                    let res = match self.link.as_mut() {
                        Some(link) => link.stop().await,
                        None => Ok(()),
                    };
                    self.guard(res).await;
                }
            }
            ControlCommand::Stop => {
                if self.connected {
                    self.wave.stop();
                    {
                        let mut st = self.shared.state.lock().unwrap();
                        st.intensity = Some(0);
                        st.running = Some(false);
                        st.mode = None;
                        st.suppress_preset_mode = false;
                        st.ai_controlled = false;
                    }
                    let res = match self.link.as_mut() {
                        Some(link) => link.stop().await,
                        None => Ok(()),
                    };
                    self.guard(res).await;
                }
            }
            ControlCommand::Shutdown(_) => {}
        }
        self.publish_wave(Instant::now());
        self.sync_foreground_service();
    }

    async fn shutdown(&mut self, ack: Option<std_mpsc::SyncSender<()>>) {
        self.want_connected = false;
        self.wave.stop();
        let was_connected = self.connected;
        if let Some(link) = self.link.as_mut() {
            if was_connected {
                let _ = link.stop().await;
            }
            link.disconnect().await;
        }
        self.link = None;
        self.connected = false;
        self.sync_foreground_service();
        if let Some(tx) = ack {
            let _ = tx.send(());
        }
    }
}
