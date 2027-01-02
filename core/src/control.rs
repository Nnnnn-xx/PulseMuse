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
    ControlSource, Device, DeviceAction, DeviceCapabilities, DeviceKind, DeviceLink,
    DeviceSelection, DeviceStatus, DeviceTransport, Levels, CHANNEL_COUNT,
};
use crate::platform::PlatformCapabilities;
use crate::sound::{SoundCapture, SoundSnapshot};
use crate::wave::{self, WaveInfo, WaveSequencer, WaveStep};

const SCAN_TIMEOUT_SECS: u64 = 20;

pub fn preset_mode_name(mode: u8) -> String {
    match mode {
        1..=10 => format!("模式 {}", mode),
        _ => "待机".to_string(),
    }
}

/// 按当前实际控制功能推导展示用模式名；待机时返回“待机”，不暴露设备的模式 0。
/// AI 与接口控制也落在恒定/序列等实际模式中，不单独占模式名。
fn control_mode_label(
    sound_on: bool,
    wave: &WaveInfo,
    running: Option<bool>,
    mode: Option<u8>,
) -> String {
    if sound_on {
        "共鸣".into()
    } else if wave.active {
        "序列".into()
    } else if running == Some(true) {
        match mode {
            Some(mode @ 1..=10) => preset_mode_name(mode),
            _ => "恒定".into(),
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
            control_mode_label(false, &idle_wave, Some(false), Some(0)),
            "待机"
        );
        assert_eq!(
            control_mode_label(false, &idle_wave, Some(true), Some(0)),
            "恒定"
        );
        assert_eq!(
            control_mode_label(false, &idle_wave, Some(true), Some(3)),
            "模式 3"
        );
        assert_eq!(
            control_mode_label(false, &idle_wave, Some(true), None),
            "恒定"
        );
        assert_eq!(
            control_mode_label(true, &idle_wave, Some(false), None),
            "共鸣"
        );
        let wave = WaveInfo {
            active: true,
            ..WaveInfo::default()
        };
        assert_eq!(
            control_mode_label(false, &wave, Some(true), Some(2)),
            "序列"
        );
    }
}

struct ControlState {
    phase: String,
    error: Option<String>,
    battery: Option<u8>,
    running: Option<bool>,
    intensity: Option<u8>,
    levels: Levels,
    mode: Option<u8>,
    heating: Option<bool>,
    wave: WaveInfo,
    suppress_preset_mode: bool,
    control_source: ControlSource,
}

/// 控制核心的强类型状态快照，供 FFI 层直接映射，避免 JSON 往返。
#[derive(Clone, Debug, PartialEq)]
pub struct ControlSnapshotData {
    pub phase: String,
    pub error: Option<String>,
    pub battery: Option<u8>,
    pub running: Option<bool>,
    pub intensity: Option<u8>,
    pub levels: Levels,
    pub connected: bool,
    pub selected_address: Option<String>,
    pub selected_name: String,
    pub kind: DeviceKind,
    pub capabilities: DeviceCapabilities,
    pub mode: Option<u8>,
    pub heating: Option<bool>,
    pub wave: WaveInfo,
    pub sound_on: bool,
    pub sound_error: Option<String>,
    pub sound_level: i32,
    pub sound_db: f64,
    pub sound_running: bool,
    pub ai_controlled: bool,
    pub interface_controlled: bool,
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
    SetLevels(Levels, bool),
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
        Self::with_worker(transport, sound, platform, selection, true)
    }

    /// 启动控制线程但不自动连接，等待宿主显式调用 [`Self::connect_device`]。
    pub fn new_idle(
        transport: Arc<dyn DeviceTransport>,
        sound: Arc<dyn SoundCapture>,
        platform: Arc<dyn PlatformCapabilities>,
        selection: DeviceSelection,
    ) -> Self {
        Self::with_worker(transport, sound, platform, selection, true)
    }

    /// 不启动控制线程的构造，供只查询/配置状态的测试与宿主使用。
    pub fn new_detached(
        transport: Arc<dyn DeviceTransport>,
        sound: Arc<dyn SoundCapture>,
        platform: Arc<dyn PlatformCapabilities>,
        selection: DeviceSelection,
    ) -> Self {
        Self::with_worker(transport, sound, platform, selection, false)
    }

    fn with_worker(
        transport: Arc<dyn DeviceTransport>,
        sound: Arc<dyn SoundCapture>,
        platform: Arc<dyn PlatformCapabilities>,
        selection: DeviceSelection,
        spawn_worker: bool,
    ) -> Self {
        let (tx, rx) = unbounded_channel();
        let shared = Arc::new(ControlShared {
            state: Mutex::new(ControlState {
                phase: "disconnected".into(),
                error: None,
                battery: None,
                running: None,
                intensity: None,
                levels: [0; CHANNEL_COUNT],
                mode: None,
                heating: None,
                wave: WaveInfo::default(),
                suppress_preset_mode: false,
                control_source: ControlSource::User,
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
                    ));
                })
                .ok();
            *core.inner.worker.lock().unwrap() = handle;
        }
        core
    }

    // ------------------------------------------------------------ 状态与 API

    pub fn snapshot(&self) -> ControlSnapshotData {
        let (phase, error, battery, running, intensity, levels, mode, heating, wave, control_source) = {
            let st = self.inner.shared.state.lock().unwrap();
            (
                st.phase.clone(),
                st.error.clone(),
                st.battery,
                st.running,
                st.intensity,
                st.levels,
                st.mode,
                st.heating,
                st.wave.clone(),
                st.control_source,
            )
        };
        let ai_controlled = control_source == ControlSource::Ai;
        let interface_controlled = control_source == ControlSource::Interface;
        let sound = self.inner.sound.snapshot();
        let selected = self.selected_device();
        let capabilities = DeviceCapabilities::for_kind(selected.kind);
        ControlSnapshotData {
            phase,
            error,
            battery,
            running,
            intensity,
            levels,
            connected: self.is_connected(),
            selected_address: selected.address,
            selected_name: selected.name,
            kind: selected.kind,
            capabilities,
            mode,
            heating,
            wave,
            sound_on: self.inner.shared.sound_on.load(Ordering::SeqCst),
            sound_error: self.inner.shared.sound_error.lock().unwrap().clone(),
            sound_level: sound.level,
            sound_db: sound.db,
            sound_running: sound.running,
            ai_controlled,
            interface_controlled,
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
        );
        json!({
            "phase": snap.phase,
            "error": snap.error,
            "battery": snap.battery,
            "running": snap.running,
            "intensity": snap.intensity,
            "levels": snap.levels,
            "mode": snap.mode,
            "mode_label": mode_label,
            "ai_controlled": snap.ai_controlled,
            "interface_controlled": snap.interface_controlled,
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
        DeviceCapabilities::for_kind(self.selected_device().kind)
    }

    pub fn selected_device(&self) -> DeviceSelection {
        self.inner.shared.selection.lock().unwrap().clone()
    }

    fn send(&self, cmd: ControlCommand) {
        let _ = self.inner.tx.send(cmd);
    }

    pub fn vibrate(&self, level: i64) -> Result<Value, String> {
        self.vibrate_inner(level, ControlSource::User)
    }

    fn vibrate_inner(&self, level: i64, source: ControlSource) -> Result<Value, String> {
        if !(0..=50).contains(&level) {
            return Err("强度必须是 0..50 的整数".into());
        }
        if self.is_connected() {
            if self.inner.shared.sound_on.load(Ordering::SeqCst) {
                self.set_sound(false);
            }
            let caps = self.capabilities();
            let pct = (level as u16 * 2).min(100) as u8;
            let levels = caps.uniform_levels(pct);
            {
                let mut st = self.inner.shared.state.lock().unwrap();
                st.intensity = Some(pct);
                st.levels = levels;
                st.running = Some(pct > 0);
                st.mode = None;
                st.suppress_preset_mode = true;
                st.control_source = source;
            }
            self.send(ControlCommand::SetLevels(levels, false));
        }
        Ok(self.get_state())
    }

    /// 三通道百分比强度（0..=100）。未启用通道忽略并按 0 处理。
    pub fn set_levels(
        &self,
        stretch: i64,
        vibration_a: i64,
        vibration_b: i64,
    ) -> Result<Value, String> {
        self.set_levels_inner(stretch, vibration_a, vibration_b, ControlSource::User, false)
    }

    fn set_levels_inner(
        &self,
        stretch: i64,
        vibration_a: i64,
        vibration_b: i64,
        source: ControlSource,
        fast: bool,
    ) -> Result<Value, String> {
        for (name, value) in [
            ("伸缩", stretch),
            ("震动 1", vibration_a),
            ("震动 2", vibration_b),
        ] {
            if !(0..=100).contains(&value) {
                return Err(format!("{name}强度必须是 0..100 的整数"));
            }
        }
        if self.is_connected() {
            if self.inner.shared.sound_on.load(Ordering::SeqCst) {
                self.set_sound(false);
            }
            let caps = self.capabilities();
            let raw = [stretch as u8, vibration_a as u8, vibration_b as u8];
            let mut levels = [0u8; CHANNEL_COUNT];
            for idx in caps.channel_indices() {
                levels[idx] = raw[idx];
            }
            let max = caps.max_level(levels);
            {
                let mut st = self.inner.shared.state.lock().unwrap();
                st.intensity = Some(max);
                st.levels = levels;
                st.running = Some(max > 0);
                st.mode = None;
                st.suppress_preset_mode = true;
                st.control_source = source;
            }
            self.send(ControlCommand::SetLevels(levels, fast));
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
                st.levels = [0; CHANNEL_COUNT];
                st.running = Some(false);
                st.mode = None;
                st.suppress_preset_mode = false;
                st.control_source = ControlSource::User;
            }
            self.send(ControlCommand::Stop);
        }
        Ok(self.get_state())
    }

    pub fn set_mode(&self, mode: i64) -> Result<Value, String> {
        self.set_mode_inner(mode, ControlSource::User)
    }

    fn set_mode_inner(&self, mode: i64, source: ControlSource) -> Result<Value, String> {
        if !self.capabilities().presets {
            return Err("当前设备不支持预设模式".into());
        }
        if !(1..=10).contains(&mode) {
            return Err("模式必须是 1..10 的整数".into());
        }
        if self.is_connected() {
            if self.inner.shared.sound_on.load(Ordering::SeqCst) {
                self.set_sound(false);
            }
            {
                let mut st = self.inner.shared.state.lock().unwrap();
                st.intensity = Some(0);
                st.running = Some(true);
                st.levels = [0; CHANNEL_COUNT];
                st.mode = Some(mode as u8);
                st.suppress_preset_mode = false;
                st.control_source = source;
            }
            self.send(ControlCommand::SetMode(mode as u8));
        }
        Ok(self.get_state())
    }

    pub fn set_heat(&self, on: bool) -> Result<Value, String> {
        if !self.capabilities().heat {
            return Err("当前设备不支持加热".into());
        }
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

    /// 只切换当前选择的设备类型（用于未连接时预览控制界面），不发起连接/扫描。
    /// 连接中或已连接时拒绝切换，避免能力描述与实时链路不一致。
    pub fn set_device_kind(&self, kind: &str) -> Result<Value, String> {
        let parsed = DeviceKind::parse(kind)?;
        {
            let phase = self.inner.shared.state.lock().unwrap().phase.clone();
            if phase != "disconnected" {
                return Err("请先断开设备再切换设备类型".into());
            }
        }
        {
            let mut selection = self.inner.shared.selection.lock().unwrap();
            if selection.kind != parsed {
                selection.kind = parsed;
                selection.address = None;
                selection.name = parsed.label().to_string();
            }
        }
        Ok(self.get_state())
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
            st.levels = [0; CHANNEL_COUNT];
            st.mode = None;
            st.suppress_preset_mode = false;
            st.control_source = ControlSource::User;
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
            self.inner.shared.state.lock().unwrap().control_source = ControlSource::User;
        } else {
            let was_on = self.inner.shared.sound_on.swap(false, Ordering::SeqCst);
            self.inner.sound.stop();
            if was_on {
                let mut st = self.inner.shared.state.lock().unwrap();
                st.intensity = Some(0);
                st.levels = [0; CHANNEL_COUNT];
                st.running = Some(false);
                st.mode = None;
                st.suppress_preset_mode = false;
                st.control_source = ControlSource::User;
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
        self.start_wave_steps_inner(steps, loop_flag, ControlSource::User)
    }

    fn start_wave_steps_inner(
        &self,
        steps: Vec<WaveStep>,
        loop_flag: bool,
        source: ControlSource,
    ) -> Result<Value, String> {
        wave::validate_steps(&steps)?;
        if self.inner.shared.sound_on.load(Ordering::SeqCst) {
            self.set_sound(false);
        }
        if self.is_connected() {
            {
                let mut st = self.inner.shared.state.lock().unwrap();
                st.intensity = Some(0);
                st.levels = [0; CHANNEL_COUNT];
                st.running = Some(true);
                st.mode = None;
                st.suppress_preset_mode = true;
                st.control_source = source;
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
                st.levels = [0; CHANNEL_COUNT];
                st.running = Some(false);
                st.mode = None;
                st.suppress_preset_mode = false;
                st.control_source = ControlSource::User;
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
        );
        Ok(json!({
            "connected": true,
            "battery": st.battery,
            "running": st.running,
            "intensity": st.intensity,
            "levels": st.levels,
            "mode": st.mode,
            "mode_label": mode_label,
            "ai_controlled": st.control_source == ControlSource::Ai,
            "interface_controlled": st.control_source == ControlSource::Interface,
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

    fn capabilities(&self) -> DeviceCapabilities {
        ControlCore::capabilities(self)
    }

    fn is_connected(&self) -> bool {
        ControlCore::is_connected(self)
    }

    fn execute(&self, source: ControlSource, action: DeviceAction) -> Result<(), String> {
        match action {
            DeviceAction::Vibrate { level } => {
                self.vibrate_inner(level as i64, source).map(|_| ())
            }
            DeviceAction::SetLevels { levels } => self
                .set_levels_inner(
                    levels[0] as i64,
                    levels[1] as i64,
                    levels[2] as i64,
                    source,
                    true,
                )
                .map(|_| ()),
            DeviceAction::Wave { steps, loop_ } => {
                self.start_wave_steps_inner(steps, loop_, source).map(|_| ())
            }
            DeviceAction::Stop => ControlCore::stop(self).map(|_| ()),
            DeviceAction::SetPreset { mode } => {
                self.set_mode_inner(mode as i64, source).map(|_| ())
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
) {
    let mut worker = ControlMachine::new(shared, transport, sound, platform);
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
    disconnect_strikes: u32,
    last_connection_check: Instant,
    foreground_active: bool,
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
            disconnect_strikes: 0,
            last_connection_check: Instant::now(),
            foreground_active: false,
        }
    }

    fn capabilities(&self) -> DeviceCapabilities {
        DeviceCapabilities::for_kind(self.shared.selection.lock().unwrap().kind)
    }

    /// 波形步骤发送给设备的百分比级别。
    /// 单震动设备（TF-ROCK）沿用旧版 0..=50 档位的一次取整，避免小数百分比经整数百分比
    /// 二次取整产生 1 档偏差；多通道设备仍按百分比四舍五入。
    fn wave_step_levels(&self, step: &WaveStep) -> Levels {
        let caps = self.capabilities();
        if caps.stretch {
            step.levels()
        } else {
            // 逐个通道先取旧版 0..=50 档位再还原为偶数百分比，保证均匀步骤的
            // 三通道负载形状与旧版一致，同时主震动通道映射结果不变。
            let conv = |v: f64| {
                (((v * 50.0 / 100.0).round().clamp(0.0, 50.0) as u16) * 2).min(100) as u8
            };
            [
                conv(step.stretch),
                conv(step.vibration_a),
                conv(step.vibration_b),
            ]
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
                    st.levels = [0; CHANNEL_COUNT];
                    st.mode = None;
                    st.suppress_preset_mode = false;
                    st.control_source = ControlSource::User;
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
        self.update_state(|st| {
            st.phase = "disconnected".into();
            st.error = Some(msg);
            st.intensity = Some(0);
            st.levels = [0; CHANNEL_COUNT];
            st.running = Some(false);
            st.control_source = ControlSource::User;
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
                st.levels = [0; CHANNEL_COUNT];
                st.running = Some(false);
                st.mode = None;
                st.suppress_preset_mode = false;
                st.control_source = ControlSource::User;
            });
        }
    }

    fn mark_stopped(&self) {
        self.update_state(|st| {
            st.intensity = Some(0);
            st.levels = [0; CHANNEL_COUNT];
            st.running = Some(false);
            st.mode = None;
            st.suppress_preset_mode = false;
            st.control_source = ControlSource::User;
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
                let levels = step.as_ref().map(|step| self.wave_step_levels(step));
                let res = if let Some(link) = self.link.as_mut() {
                    if !alive {
                        self.wave.stop();
                        link.stop().await
                    } else if let Some(levels) = levels {
                        link.set_levels(levels, true).await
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

        // 声音共鸣：三个启用通道按同一档位输出（无响应通道）
        if self.connected && sound_on {
            let level = self.sound.snapshot().level.clamp(0, 50) as u8;
            if self.last_sent != Some(level as i32) {
                let pct = (level as u16 * 2).min(100) as u8;
                let levels = self.capabilities().uniform_levels(pct);
                let res = match self.link.as_mut() {
                    Some(link) => link.set_levels(levels, true).await,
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
                if !self.connected {
                    self.connect().await;
                }
            }
            ControlCommand::Reconnect => {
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
                self.connect().await;
            }
            ControlCommand::Disconnect => {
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
                self.sync_foreground_service();
                self.update_state(|st| {
                    st.phase = "disconnected".into();
                    st.error = None;
                    st.running = Some(false);
                    st.intensity = Some(0);
                    st.levels = [0; CHANNEL_COUNT];
                    st.mode = None;
                    st.suppress_preset_mode = false;
                    st.control_source = ControlSource::User;
                });
                self.publish_wave(Instant::now());
                self.sync_foreground_service();
            }
            ControlCommand::SetLevels(levels, fast) => {
                if self.connected {
                    self.wave.stop();
                    {
                        let mut st = self.shared.state.lock().unwrap();
                        let max = self.capabilities().max_level(levels);
                        st.levels = levels;
                        st.intensity = Some(max);
                        st.running = Some(max > 0);
                        st.mode = None;
                        st.suppress_preset_mode = true;
                    }
                    let res = match self.link.as_mut() {
                        Some(link) => link.set_levels(levels, fast).await,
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
                        st.levels = [0; CHANNEL_COUNT];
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
                    let levels = self.wave_step_levels(&first);
                    let res = match self.link.as_mut() {
                        Some(link) => link.set_levels(levels, true).await,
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
                        st.levels = [0; CHANNEL_COUNT];
                        st.running = Some(false);
                        st.mode = None;
                        st.suppress_preset_mode = false;
                        st.control_source = ControlSource::User;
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
                        st.levels = [0; CHANNEL_COUNT];
                        st.running = Some(false);
                        st.mode = None;
                        st.suppress_preset_mode = false;
                        st.control_source = ControlSource::User;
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
