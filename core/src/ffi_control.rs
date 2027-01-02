//! UniFFI bridge for Android device control.
//!
//! The Rust [`ControlCore`] owns the connection state machine, intensity
//! validation, stop handling and foreground-service transitions. Kotlin
//! supplies the BLE transport and foreground-service host through foreign
//! traits so the platform layer stays replaceable in tests.

use std::fmt;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use futures::future::BoxFuture;
use serde_json::Value;

use crate::control::{ControlCore, ControlSnapshotData};
use crate::device::{
    Device, DeviceAction, DeviceCapabilities, DeviceKind, DeviceLink, DeviceSelection,
    DeviceStatus, DeviceTransport,
};
use crate::platform::PlatformCapabilities;
use crate::service::{ServiceBackend, ServiceHost, ServiceInfo};
use crate::sound::{level_from_rms, SoundCapture as CoreSoundCapture, SoundSnapshot};
use crate::wave::{WaveInfo, WaveStep};

#[derive(Clone, Debug, PartialEq, Eq, uniffi::Error)]
pub enum BleError {
    PermissionDenied,
    BluetoothUnavailable,
    NotFound,
    ConnectFailed(String),
    GattFailed(String),
    Io(String),
}

impl fmt::Display for BleError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::PermissionDenied => write!(f, "缺少蓝牙权限"),
            Self::BluetoothUnavailable => write!(f, "蓝牙未开启或不可用"),
            Self::NotFound => write!(f, "未找到设备；请确认设备已开机并靠近手机后重试"),
            Self::ConnectFailed(msg) => write!(f, "连接设备失败：{msg}"),
            Self::GattFailed(msg) => write!(f, "GATT 操作失败：{msg}"),
            Self::Io(msg) => write!(f, "{msg}"),
        }
    }
}

impl std::error::Error for BleError {}

#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct BleDevice {
    pub address: String,
    pub name: String,
    pub rssi: Option<i16>,
}

#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct SavedDevice {
    pub address: Option<String>,
    pub name: String,
    pub kind: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, uniffi::Record)]
pub struct BleStatus {
    pub battery: Option<u8>,
    pub state: Option<u8>,
    pub mode: Option<u8>,
    pub heating: Option<bool>,
}

impl From<BleStatus> for DeviceStatus {
    fn from(status: BleStatus) -> Self {
        DeviceStatus {
            battery: status.battery,
            state: status.state,
            mode: status.mode,
            heating: status.heating,
        }
    }
}

/// Kotlin BLE transport seam. One active connection at a time; the Rust core
/// calls these methods from its control worker thread.
#[uniffi::export(with_foreign)]
pub trait BleTransport: Send + Sync {
    fn connect(
        &self,
        kind: String,
        address: Option<String>,
        name: String,
        timeout_secs: u64,
    ) -> Result<Option<BleStatus>, BleError>;
    /// 三通道百分比强度（0..=100），设备按自身协议映射。
    fn set_levels(
        &self,
        stretch: u8,
        vibration_a: u8,
        vibration_b: u8,
        fast: bool,
    ) -> Result<(), BleError>;
    fn vibrate(&self, level: u8, fast: bool) -> Result<(), BleError>;
    fn set_mode(&self, mode: u8) -> Result<(), BleError>;
    fn heat(&self, on: bool) -> Result<(), BleError>;
    fn stop(&self) -> Result<(), BleError>;
    fn is_connected(&self) -> Result<bool, BleError>;
    fn disconnect(&self);
    fn drain_statuses(&self) -> Vec<BleStatus>;
}

/// Kotlin foreground-service seam driven by the Rust core.
#[uniffi::export(with_foreign)]
pub trait ForegroundServiceHost: Send + Sync {
    fn set_foreground_service(&self, active: bool);
}

/// Kotlin system-audio capture seam. Android implements this with
/// MediaProjection + AudioPlaybackCapture; tests substitute a fake.
#[uniffi::export(with_foreign)]
pub trait SoundCapture: Send + Sync {
    fn snapshot(&self) -> SoundSnapshot;
    fn set_sensitivity(&self, value: f64);
    fn start(&self);
    fn stop(&self);
}

/// Map system-audio RMS (0..1) and sensitivity (0..100) to device level 0..50.
/// Keeps the desktop mapping rule in the Rust core for the Android adapter.
#[uniffi::export]
pub fn sound_level_from_rms(rms: f64, sensitivity: f64) -> i32 {
    level_from_rms(rms, sensitivity)
}

/// 平滑声音电平，供 Android 采集线程复用桌面端算法。
#[uniffi::export]
pub fn sound_smooth_level(raw: f64, smoothed: f64) -> f64 {
    crate::sound::smooth_level(raw, smoothed)
}

/// 构建 TF-ROCK 7 字节命令帧。
#[uniffi::export]
pub fn tfrock_build_command(cmd: u8, arg: u8, seq: u8) -> Vec<u8> {
    crate::tfrock::build_command(cmd, arg, seq).to_vec()
}

/// 解析 TF-ROCK 状态通知帧。
#[uniffi::export]
pub fn tfrock_parse_status(data: Vec<u8>) -> Option<BleStatus> {
    crate::tfrock::parse_status(&data).map(|status| BleStatus {
        battery: status.battery,
        state: status.state,
        mode: status.mode,
        heating: status.heating,
    })
}

/// 构建 AfterKiss 6 字节控制帧：A0 A0 03 [伸缩%] [震动1%] [震动2%]。
#[uniffi::export]
pub fn afterkiss_build_levels(stretch: u8, vibration_a: u8, vibration_b: u8) -> Vec<u8> {
    crate::afterkiss::build_levels_frame(stretch, vibration_a, vibration_b).to_vec()
}

/// 解析 AfterKiss 0x9001 通知（14 88 xx → 电量）。
#[uniffi::export]
pub fn afterkiss_parse_status(data: Vec<u8>) -> Option<BleStatus> {
    crate::afterkiss::parse_notification(&data).map(|status| BleStatus {
        battery: status.battery,
        state: None,
        mode: None,
        heating: None,
    })
}

#[derive(Clone, Debug, PartialEq, Eq, uniffi::Error)]
pub enum ControlError {
    InvalidInput(String),
    Failed(String),
}

impl fmt::Display for ControlError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidInput(msg) | Self::Failed(msg) => write!(f, "{msg}"),
        }
    }
}

impl std::error::Error for ControlError {}

#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct WaveStepInput {
    pub stretch: f64,
    pub vibration_a: f64,
    pub vibration_b: f64,
    pub seconds: f64,
}

#[derive(Clone, Debug, Default, PartialEq, uniffi::Record)]
pub struct WaveSnapshot {
    pub active: bool,
    pub looping: bool,
    pub index: u32,
    pub total: u32,
    pub strength: f64,
    pub remaining: f64,
    pub elapsed: f64,
    pub duration: f64,
}

impl From<WaveInfo> for WaveSnapshot {
    fn from(info: WaveInfo) -> Self {
        WaveSnapshot {
            active: info.active,
            looping: info.loop_,
            index: info.index as u32,
            total: info.total as u32,
            strength: info.strength,
            remaining: info.remaining,
            elapsed: info.elapsed,
            duration: info.duration,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Record)]
pub struct BleCapabilities {
    pub vibration: bool,
    pub stretch: bool,
    pub vibration_channels: u8,
    pub presets: bool,
    pub heat: bool,
    pub wave: bool,
    pub sound_mapping: bool,
}

impl From<DeviceCapabilities> for BleCapabilities {
    fn from(caps: DeviceCapabilities) -> Self {
        BleCapabilities {
            vibration: caps.vibration,
            stretch: caps.stretch,
            vibration_channels: caps.vibration_channels,
            presets: caps.presets,
            heat: caps.heat,
            wave: caps.wave,
            sound_mapping: caps.sound_mapping,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, uniffi::Record)]
pub struct ChannelLevels {
    pub stretch: u8,
    pub vibration_a: u8,
    pub vibration_b: u8,
}

/// 一次取出的完整 Android 控制状态，避免多次 FFI 调用拼出跨时刻的数据。
#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct DeviceSnapshot {
    pub snapshot: ControlSnapshot,
    pub capabilities: BleCapabilities,
    pub levels: ChannelLevels,
    pub wave_levels: ChannelLevels,
    pub device_kind: String,
}

#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct ControlSnapshot {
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
    pub wave: WaveSnapshot,
    pub sound_on: bool,
    pub sound_error: Option<String>,
    pub sound_level: i32,
    pub sound_db: f64,
    pub sound_running: bool,
    pub ai_controlled: bool,
    pub interface_controlled: bool,
}

fn channel_levels(levels: crate::device::Levels) -> ChannelLevels {
    ChannelLevels {
        stretch: levels[0],
        vibration_a: levels[1],
        vibration_b: levels[2],
    }
}

fn wave_channel_levels(wave: &WaveInfo) -> ChannelLevels {
    let conv = |value: f64| value.round().clamp(0.0, 100.0) as u8;
    ChannelLevels {
        stretch: conv(wave.stretch),
        vibration_a: conv(wave.vibration_a),
        vibration_b: conv(wave.vibration_b),
    }
}

fn control_snapshot_to_ffi(snap: ControlSnapshotData) -> ControlSnapshot {
    ControlSnapshot {
        phase: snap.phase,
        error: snap.error,
        battery: snap.battery,
        running: snap.running,
        intensity: snap.intensity,
        connected: snap.connected,
        selected_address: snap.selected_address,
        selected_name: snap.selected_name,
        mode: snap.mode,
        heating: snap.heating,
        wave: WaveSnapshot::from(snap.wave),
        sound_on: snap.sound_on,
        sound_error: snap.sound_error,
        sound_level: snap.sound_level,
        sound_db: snap.sound_db,
        sound_running: snap.sound_running,
        ai_controlled: snap.ai_controlled,
        interface_controlled: snap.interface_controlled,
    }
}

struct AndroidTransport(Arc<dyn BleTransport>);

impl DeviceTransport for AndroidTransport {
    fn connect<'a>(
        &'a self,
        selection: &'a DeviceSelection,
        timeout_secs: u64,
    ) -> BoxFuture<'a, Result<(Box<dyn DeviceLink>, Option<DeviceStatus>), String>> {
        Box::pin(async move {
            let status = self
                .0
                .connect(
                    selection.kind.as_str().to_string(),
                    selection.address.clone(),
                    selection.name.clone(),
                    timeout_secs,
                )
                .map_err(|e| e.to_string())?;
            let link: Box<dyn DeviceLink> = Box::new(AndroidLink(self.0.clone()));
            Ok((link, status.map(DeviceStatus::from)))
        })
    }
}

struct AndroidLink(Arc<dyn BleTransport>);

impl DeviceLink for AndroidLink {
    fn set_levels<'a>(
        &'a mut self,
        levels: crate::device::Levels,
        fast: bool,
    ) -> BoxFuture<'a, Result<(), String>> {
        Box::pin(async move {
            self.0
                .set_levels(levels[0], levels[1], levels[2], fast)
                .map_err(|e| e.to_string())
        })
    }

    fn vibrate<'a>(&'a mut self, level: u8, fast: bool) -> BoxFuture<'a, Result<(), String>> {
        Box::pin(async move { self.0.vibrate(level, fast).map_err(|e| e.to_string()) })
    }

    fn set_mode<'a>(&'a mut self, mode: u8) -> BoxFuture<'a, Result<(), String>> {
        Box::pin(async move { self.0.set_mode(mode).map_err(|e| e.to_string()) })
    }

    fn heat<'a>(&'a mut self, on: bool) -> BoxFuture<'a, Result<(), String>> {
        Box::pin(async move { self.0.heat(on).map_err(|e| e.to_string()) })
    }

    fn stop<'a>(&'a mut self) -> BoxFuture<'a, Result<(), String>> {
        Box::pin(async move { self.0.stop().map_err(|e| e.to_string()) })
    }

    fn is_connected<'a>(&'a mut self) -> BoxFuture<'a, Result<bool, String>> {
        Box::pin(async move { self.0.is_connected().map_err(|e| e.to_string()) })
    }

    fn disconnect<'a>(&'a mut self) -> BoxFuture<'a, ()> {
        Box::pin(async move { self.0.disconnect() })
    }

    fn drain_statuses(&mut self) -> Vec<DeviceStatus> {
        self.0
            .drain_statuses()
            .into_iter()
            .map(DeviceStatus::from)
            .collect()
    }
}

struct AndroidPlatform(Arc<dyn ForegroundServiceHost>);

impl PlatformCapabilities for AndroidPlatform {
    fn set_foreground_service(&self, active: bool) {
        self.0.set_foreground_service(active);
    }
}

struct AndroidSound(Arc<dyn SoundCapture>);

impl CoreSoundCapture for AndroidSound {
    fn snapshot(&self) -> SoundSnapshot {
        self.0.snapshot()
    }

    fn set_sensitivity(&self, value: f64) {
        self.0.set_sensitivity(value);
    }

    fn start(&self) {
        self.0.start();
    }

    fn stop(&self) {
        self.0.stop();
    }
}

/// Map the 0–100 manual intensity shown on mobile to the device's 0–50 level,
/// matching the desktop client's rounding.
pub fn intensity_to_device_level(percent: u8) -> u8 {
    let clamped = percent.min(100) as f64;
    (clamped / 2.0).round() as u8
}

#[derive(Clone, Debug, PartialEq, Eq, uniffi::Record)]
pub struct ServiceSnapshot {
    pub enabled: bool,
    pub port: i32,
    pub listen: String,
    pub key: String,
    pub error: Option<String>,
    pub urls: Vec<String>,
}

impl Default for ServiceSnapshot {
    fn default() -> Self {
        ServiceSnapshot {
            enabled: false,
            port: 8765,
            listen: "127.0.0.1".into(),
            key: String::new(),
            error: None,
            urls: Vec::new(),
        }
    }
}

impl From<ServiceInfo> for ServiceSnapshot {
    fn from(info: ServiceInfo) -> Self {
        ServiceSnapshot {
            enabled: info.enabled,
            port: info.port as i32,
            listen: info.listen,
            key: info.key,
            error: info.error,
            urls: info.urls,
        }
    }
}

struct AndroidServiceBackend {
    core: ControlCore,
}

impl ServiceBackend for AndroidServiceBackend {
    fn device(&self) -> &dyn Device {
        &self.core
    }
}

/// Android control handle backed by the shared Rust [`ControlCore`].
#[derive(uniffi::Object)]
pub struct AndroidControl {
    core: ControlCore,
    service: Mutex<Option<ServiceHost>>,
}

#[uniffi::export]
impl AndroidControl {
    #[uniffi::constructor]
    pub fn new(
        transport: Arc<dyn BleTransport>,
        foreground: Arc<dyn ForegroundServiceHost>,
        sound: Arc<dyn SoundCapture>,
        address: Option<String>,
        name: String,
        kind: String,
    ) -> Self {
        let selection = DeviceSelection {
            address: address
                .map(|value| value.trim().to_string())
                .filter(|value| !value.is_empty()),
            name: if name.trim().is_empty() {
                "TF-ROCK".to_string()
            } else {
                name.trim().to_string()
            },
            kind: DeviceKind::parse(&kind).unwrap_or(DeviceKind::TfRock),
        };
        let core = ControlCore::new_idle(
            Arc::new(AndroidTransport(transport)),
            Arc::new(AndroidSound(sound)),
            Arc::new(AndroidPlatform(foreground)),
            selection,
        );
        Self {
            core,
            service: Mutex::new(None),
        }
    }

    /// 载入接口服务配置（端口、监听地址、密钥），必须在其他服务方法之前调用。
    pub fn init_service(&self, config_path: String) -> ServiceSnapshot {
        let mut guard = self.service.lock().unwrap();
        if let Some(old) = guard.take() {
            old.shutdown();
        }
        let host = ServiceHost::load(PathBuf::from(config_path));
        let snapshot = host.info().into();
        *guard = Some(host);
        snapshot
    }

    pub fn service_snapshot(&self) -> ServiceSnapshot {
        self.service
            .lock()
            .unwrap()
            .as_ref()
            .map(|host| host.info().into())
            .unwrap_or_default()
    }

    pub fn set_service(
        &self,
        enabled: bool,
        port: Option<i32>,
        api_key: Option<String>,
        listen: Option<String>,
    ) -> ServiceSnapshot {
        let guard = self.service.lock().unwrap();
        let Some(host) = guard.as_ref() else {
            return ServiceSnapshot {
                error: Some("接口服务尚未初始化".into()),
                ..ServiceSnapshot::default()
            };
        };
        let backend: Arc<dyn ServiceBackend> = Arc::new(AndroidServiceBackend {
            core: self.core.clone(),
        });
        host.set_service(backend, enabled, port.map(i64::from), api_key, listen)
            .into()
    }

    pub fn stop_service(&self) -> ServiceSnapshot {
        let guard = self.service.lock().unwrap();
        match guard.as_ref() {
            Some(host) => {
                host.stop();
                host.info().into()
            }
            None => ServiceSnapshot::default(),
        }
    }

    pub fn snapshot(&self) -> ControlSnapshot {
        control_snapshot_to_ffi(self.core.snapshot())
    }

    /// 原子地取出当前控制状态、能力、三通道级别与设备类型。
    pub fn state(&self) -> DeviceSnapshot {
        let snap = self.core.snapshot();
        let capabilities = BleCapabilities::from(snap.capabilities);
        let levels = channel_levels(snap.levels);
        let wave_levels = wave_channel_levels(&snap.wave);
        let device_kind = snap.kind.as_str().to_string();
        DeviceSnapshot {
            snapshot: control_snapshot_to_ffi(snap),
            capabilities,
            levels,
            wave_levels,
            device_kind,
        }
    }

    /// Set manual intensity as 0–100; mapped to the device's 0–50 level.
    /// Returns the actual percentage applied by the core (even steps only).
    pub fn set_intensity(&self, percent: i64) -> Result<u8, ControlError> {
        let clamped = percent.clamp(0, 100) as u8;
        let level = intensity_to_device_level(clamped);
        self.core
            .vibrate(level as i64)
            .map(|_| (level * 2).min(100))
            .map_err(ControlError::Failed)
    }


    /// 三通道百分比强度（0..=100），用于多通道设备的恒定控制。
    pub fn set_levels(
        &self,
        stretch: i64,
        vibration_a: i64,
        vibration_b: i64,
    ) -> Result<(), ControlError> {
        self.core
            .set_levels(stretch, vibration_a, vibration_b)
            .map(|_| ())
            .map_err(ControlError::InvalidInput)
    }

    pub fn stop(&self) -> Result<(), ControlError> {
        self.core.stop().map(|_| ()).map_err(ControlError::Failed)
    }

    pub fn set_mode(&self, mode: i64) -> Result<(), ControlError> {
        self.core
            .set_mode(mode)
            .map(|_| ())
            .map_err(ControlError::InvalidInput)
    }

    pub fn set_heat(&self, on: bool) -> Result<(), ControlError> {
        self.core
            .set_heat(on)
            .map(|_| ())
            .map_err(ControlError::Failed)
    }

    pub fn start_wave(&self, steps: Vec<WaveStepInput>, loop_flag: bool) -> Result<(), ControlError> {
        let mut parsed = Vec::with_capacity(steps.len());
        for (i, step) in steps.into_iter().enumerate() {
            let idx = i + 1;
            for (name, value) in [
                ("stretch", step.stretch),
                ("vibration_a", step.vibration_a),
                ("vibration_b", step.vibration_b),
            ] {
                if !value.is_finite() || !(0.0..=100.0).contains(&value) {
                    return Err(ControlError::InvalidInput(format!(
                        "第 {idx} 步的 {name} 超出范围 0..100（收到 {value}）"
                    )));
                }
            }
            if !step.seconds.is_finite() || step.seconds <= 0.0 {
                return Err(ControlError::InvalidInput(format!(
                    "第 {idx} 步的 seconds 必须大于 0（收到 {}）",
                    step.seconds
                )));
            }
            parsed.push(WaveStep::from_channels(
                step.stretch,
                step.vibration_a,
                step.vibration_b,
                step.seconds,
            ));
        }
        self.core
            .start_wave_steps(parsed, loop_flag)
            .map(|_| ())
            .map_err(ControlError::InvalidInput)
    }

    pub fn stop_wave(&self) -> Result<(), ControlError> {
        self.core.stop_wave();
        Ok(())
    }

    /// Turn sound resonance on/off. The platform adapter must already hold
    /// MediaProjection consent before turning it on.
    pub fn set_sound(&self, on: bool) {
        self.core.set_sound(on);
    }

    /// Set sensitivity 0..100; returns the clamped value applied by the core.
    pub fn set_sensitivity(&self, value: f64) -> f64 {
        self.core.set_sensitivity(value)
    }

    pub fn connect_device(
        &self,
        address: Option<String>,
        name: String,
        kind: String,
    ) -> Result<(), ControlError> {
        self.core
            .connect_device(address, name, kind)
            .map(|_| ())
            .map_err(ControlError::InvalidInput)
    }

    pub fn reconnect(&self) {
        let _ = self.core.reconnect();
    }

    /// 只切换选择的设备类型（未连接时预览控制界面），不发起连接。
    pub fn set_device_kind(&self, kind: String) -> Result<(), ControlError> {
        self.core
            .set_device_kind(&kind)
            .map(|_| ())
            .map_err(ControlError::InvalidInput)
    }

    pub fn disconnect(&self) {
        let _ = self.core.disconnect();
    }

    pub fn shutdown(&self) {
        if let Some(host) = self.service.lock().unwrap().take() {
            host.shutdown();
        }
        self.core.shutdown();
    }
}

impl Device for AndroidControl {
    fn kind(&self) -> DeviceKind {
        self.core.selected_device().kind
    }

    fn capabilities(&self) -> DeviceCapabilities {
        self.core.capabilities()
    }

    fn is_connected(&self) -> bool {
        self.core.is_connected()
    }

    fn execute(
        &self,
        source: crate::device::ControlSource,
        action: DeviceAction,
    ) -> Result<(), String> {
        self.core.execute(source, action)
    }

    fn status(&self) -> Result<Value, String> {
        self.core.status()
    }
}

/// Read the last selected device from `config.json` (`device` object).
#[uniffi::export]
pub fn read_device_selection(data_dir: String) -> SavedDevice {
    let cfg = crate::settings::load_config(&std::path::PathBuf::from(data_dir).join("config.json"));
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
        .and_then(|value| DeviceKind::parse(value).ok())
        .unwrap_or(DeviceKind::TfRock)
        .as_str()
        .to_string();
    SavedDevice { address, name, kind }
}

/// Persist the last selected device into `config.json` (`device` object).
#[uniffi::export]
pub fn save_device_selection(
    data_dir: String,
    address: Option<String>,
    name: String,
    kind: String,
) -> Result<(), crate::ffi::CoreError> {
    let address = address
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty());
    let name = if name.trim().is_empty() {
        "TF-ROCK".to_string()
    } else {
        name.trim().to_string()
    };
    let kind = DeviceKind::parse(&kind)
        .map_err(crate::ffi::CoreError::InvalidInput)?;
    let patch = serde_json::json!({
        "device": {
            "address": address,
            "name": name,
            "kind": kind.as_str(),
        }
    });
    crate::settings::update_config(
        &std::path::PathBuf::from(data_dir).join("config.json"),
        &patch,
    )
    .map_err(|_| crate::ffi::CoreError::Io)
}
