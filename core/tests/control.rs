//! 设备控制状态机公共 API 接缝测试：通过注入的 BLE 传输、声音采集与平台能力
//! 驱动连接、指令、波形、声音共鸣与断线重连，不依赖 Windows BLE/WASAPI。

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use futures::future::BoxFuture;
use pulsemuse_core::control::ControlCore;
use pulsemuse_core::device::{
    ControlSource, Device, DeviceAction, DeviceLink, DeviceSelection, DeviceStatus,
    DeviceTransport,
};
use pulsemuse_core::platform::PlatformCapabilities;
use pulsemuse_core::sound::{SoundCapture, SoundSnapshot};
use serde_json::json;

fn wait_until(mut condition: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(3);
    while !condition() {
        assert!(
            Instant::now() < deadline,
            "condition not reached before timeout"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
}

struct FakeTransport {
    calls: Arc<Mutex<Vec<String>>>,
    connects: Arc<AtomicUsize>,
    fail_connect: Arc<AtomicBool>,
    fail_vibrate: Arc<AtomicBool>,
    status: Option<DeviceStatus>,
}

impl FakeTransport {
    fn new(status: Option<DeviceStatus>) -> Self {
        FakeTransport {
            calls: Arc::new(Mutex::new(Vec::new())),
            connects: Arc::new(AtomicUsize::new(0)),
            fail_connect: Arc::new(AtomicBool::new(false)),
            fail_vibrate: Arc::new(AtomicBool::new(false)),
            status,
        }
    }

    fn calls(&self) -> Vec<String> {
        self.calls.lock().unwrap().clone()
    }
}

impl DeviceTransport for FakeTransport {
    fn connect<'a>(
        &'a self,
        selection: &'a DeviceSelection,
        _timeout_secs: u64,
    ) -> BoxFuture<'a, Result<(Box<dyn DeviceLink>, Option<DeviceStatus>), String>> {
        Box::pin(async move {
            self.connects.fetch_add(1, Ordering::SeqCst);
            self.calls
                .lock()
                .unwrap()
                .push(format!("connect:{}", selection.name));
            if self.fail_connect.load(Ordering::SeqCst) {
                return Err("未找到设备".into());
            }
            let link = FakeLink {
                calls: self.calls.clone(),
                fail_vibrate: self.fail_vibrate.clone(),
            };
            Ok((Box::new(link) as Box<dyn DeviceLink>, self.status.clone()))
        })
    }
}

struct FakeLink {
    calls: Arc<Mutex<Vec<String>>>,
    fail_vibrate: Arc<AtomicBool>,
}

impl FakeLink {
    fn record(&self, call: String) {
        self.calls.lock().unwrap().push(call);
    }
}

impl DeviceLink for FakeLink {
    fn vibrate<'a>(&'a mut self, level: u8, fast: bool) -> BoxFuture<'a, Result<(), String>> {
        Box::pin(async move {
            self.record(format!("vibrate:{level}:{fast}"));
            if self.fail_vibrate.load(Ordering::SeqCst) {
                Err("写入失败".into())
            } else {
                Ok(())
            }
        })
    }

    fn set_mode<'a>(&'a mut self, mode: u8) -> BoxFuture<'a, Result<(), String>> {
        Box::pin(async move {
            self.record(format!("mode:{mode}"));
            Ok(())
        })
    }

    fn heat<'a>(&'a mut self, on: bool) -> BoxFuture<'a, Result<(), String>> {
        Box::pin(async move {
            self.record(format!("heat:{on}"));
            Ok(())
        })
    }

    fn stop<'a>(&'a mut self) -> BoxFuture<'a, Result<(), String>> {
        Box::pin(async move {
            self.record("stop".into());
            Ok(())
        })
    }

    fn is_connected<'a>(&'a mut self) -> BoxFuture<'a, Result<bool, String>> {
        Box::pin(async move { Ok(true) })
    }

    fn disconnect<'a>(&'a mut self) -> BoxFuture<'a, ()> {
        Box::pin(async move {
            self.record("disconnect".into());
        })
    }

    fn drain_statuses(&mut self) -> Vec<DeviceStatus> {
        Vec::new()
    }
}

struct FakeSound {
    snapshot: Mutex<SoundSnapshot>,
    sensitivity: Mutex<f64>,
    started: AtomicBool,
    starts: AtomicUsize,
    stops: AtomicUsize,
}

impl Default for FakeSound {
    fn default() -> Self {
        FakeSound {
            snapshot: Mutex::new(SoundSnapshot {
                level: 0,
                db: -120.0,
                device: String::new(),
                error: None,
                running: false,
            }),
            sensitivity: Mutex::new(50.0),
            started: AtomicBool::new(false),
            starts: AtomicUsize::new(0),
            stops: AtomicUsize::new(0),
        }
    }
}

impl FakeSound {
    fn set_level(&self, level: i32) {
        self.snapshot.lock().unwrap().level = level;
    }

    fn set_error(&self, error: Option<&str>) {
        self.snapshot.lock().unwrap().error = error.map(str::to_string);
    }
}

impl SoundCapture for FakeSound {
    fn snapshot(&self) -> SoundSnapshot {
        self.snapshot.lock().unwrap().clone()
    }

    fn set_sensitivity(&self, value: f64) {
        *self.sensitivity.lock().unwrap() = value;
    }

    fn start(&self) {
        self.started.store(true, Ordering::SeqCst);
        self.starts.fetch_add(1, Ordering::SeqCst);
        let mut snapshot = self.snapshot.lock().unwrap();
        snapshot.running = true;
        snapshot.level = 0;
    }

    fn stop(&self) {
        self.started.store(false, Ordering::SeqCst);
        self.stops.fetch_add(1, Ordering::SeqCst);
        let mut snapshot = self.snapshot.lock().unwrap();
        snapshot.running = false;
        snapshot.level = 0;
    }
}

#[derive(Default)]
struct FakePlatform {
    active: AtomicBool,
    transitions: Mutex<Vec<bool>>,
}

impl PlatformCapabilities for FakePlatform {
    fn set_foreground_service(&self, active: bool) {
        self.active.store(active, Ordering::SeqCst);
        self.transitions.lock().unwrap().push(active);
    }
}

fn start_core(
    transport: Arc<FakeTransport>,
    sound: Arc<FakeSound>,
    platform: Arc<FakePlatform>,
) -> ControlCore {
    let core = ControlCore::new(
        transport,
        sound,
        platform,
        DeviceSelection::default(),
    );
    // 不再自动重连上次设备，测试显式发起一次连接。
    core.reconnect();
    core
}

#[test]
fn control_core_connects_applies_status_and_executes_commands() {
    let transport = Arc::new(FakeTransport::new(Some(DeviceStatus {
        battery: Some(80),
        state: Some(1),
        mode: Some(3),
        heating: Some(true),
    })));
    let sound = Arc::new(FakeSound::default());
    let platform = Arc::new(FakePlatform::default());
    let core = start_core(transport.clone(), sound, platform.clone());
    wait_until(|| core.is_connected());

    let state = core.get_state();
    assert_eq!(state["phase"], "connected");
    assert_eq!(state["battery"], 80);
    assert_eq!(state["running"], false);
    assert_eq!(state["intensity"], 0);
    assert_eq!(state["mode"], serde_json::Value::Null);
    let status = core.api_status().unwrap();
    assert_eq!(status["heating"], true);
    assert!(transport.calls().iter().any(|call| call == "stop"));
    assert!(platform.active.load(Ordering::SeqCst));

    core.vibrate(30).unwrap();
    wait_until(|| transport.calls().iter().any(|call| call == "vibrate:30:false"));
    core.set_mode(2).unwrap();
    wait_until(|| transport.calls().iter().any(|call| call == "mode:2"));
    core.set_heat(true).unwrap();
    wait_until(|| transport.calls().iter().any(|call| call == "heat:true"));
    core.stop().unwrap();
    wait_until(|| transport.calls().iter().any(|call| call == "stop"));

    assert!(core.vibrate(51).is_err());
    assert!(core.set_mode(0).is_err());
    core.shutdown();
    assert!(!platform.active.load(Ordering::SeqCst));
}

#[test]
fn control_core_wave_advances_and_finishes() {
    let transport = Arc::new(FakeTransport::new(None));
    let sound = Arc::new(FakeSound::default());
    let platform = Arc::new(FakePlatform::default());
    let core = start_core(transport.clone(), sound, platform);
    wait_until(|| core.is_connected());

    core.start_wave(
        json!([
            {"strength": 30, "seconds": 0.1},
            {"strength": 50, "seconds": 0.1}
        ]),
        false,
    )
    .unwrap();
    wait_until(|| core.get_state()["wave"]["active"] == true);
    let wave = core.get_state()["wave"].clone();
    assert_eq!(wave["total"], 2);
    assert_eq!(wave["index"], 1);

    wait_until(|| transport.calls().iter().any(|call| call == "vibrate:15:true"));
    wait_until(|| transport.calls().iter().any(|call| call == "vibrate:25:true"));
    wait_until(|| transport.calls().iter().any(|call| call == "stop"));
    wait_until(|| {
        let state = core.get_state();
        state["wave"]["active"] == false && state["running"] == false
    });
    let state = core.get_state();
    assert_eq!(state["intensity"], 0);
    assert_eq!(state["mode"], serde_json::Value::Null);
    core.shutdown();
}

#[test]
fn control_core_fractional_wave_strength_matches_legacy_level_rounding() {
    let transport = Arc::new(FakeTransport::new(None));
    let sound = Arc::new(FakeSound::default());
    let platform = Arc::new(FakePlatform::default());
    let core = start_core(transport.clone(), sound, platform);
    wait_until(|| core.is_connected());

    // 旧实现：round(80.5 * 50 / 100) = 40；不能因 80.5 -> 81% -> 41 档而偏移。
    core.start_wave(json!([{"strength": 80.5, "seconds": 1.0}]), false)
        .unwrap();
    wait_until(|| transport.calls().iter().any(|call| call == "vibrate:40:true"));
    assert!(!transport.calls().iter().any(|call| call == "vibrate:41:true"));
    core.stop_wave();
    core.shutdown();
}

#[test]
fn control_core_sound_resonance_tracks_level_and_stops() {
    let transport = Arc::new(FakeTransport::new(None));
    let sound = Arc::new(FakeSound::default());
    let platform = Arc::new(FakePlatform::default());
    let core = start_core(transport.clone(), sound.clone(), platform);
    wait_until(|| core.is_connected());

    let state = core.set_sound(true);
    assert_eq!(state["sound_on"], true);
    sound.set_level(20);
    wait_until(|| transport.calls().iter().any(|call| call == "vibrate:20:true"));

    sound.set_level(35);
    wait_until(|| transport.calls().iter().any(|call| call == "vibrate:35:true"));

    let state = core.set_sound(false);
    assert_eq!(state["sound_on"], false);
    wait_until(|| transport.calls().iter().any(|call| call == "stop"));
    assert!(!sound.started.load(Ordering::SeqCst));
    core.shutdown();
}

#[test]
fn control_core_manual_and_preset_close_sound_resonance() {
    let transport = Arc::new(FakeTransport::new(None));
    let sound = Arc::new(FakeSound::default());
    let platform = Arc::new(FakePlatform::default());
    let core = start_core(transport.clone(), sound, platform);
    wait_until(|| core.is_connected());

    core.set_sound(true);
    assert_eq!(core.get_state()["sound_on"], true);
    core.vibrate(20).unwrap();
    let state = core.get_state();
    assert_eq!(state["sound_on"], false);
    assert_eq!(state["running"], true);
    assert_eq!(state["mode_label"], "恒定");
    wait_until(|| transport.calls().iter().any(|call| call == "vibrate:20:false"));

    core.set_sound(true);
    core.set_mode(3).unwrap();
    let state = core.get_state();
    assert_eq!(state["sound_on"], false);
    assert_eq!(state["mode"], 3);
    wait_until(|| transport.calls().iter().any(|call| call == "mode:3"));
    core.shutdown();
}

#[test]
fn control_core_sound_off_when_already_off_keeps_manual_output_state() {
    let transport = Arc::new(FakeTransport::new(None));
    let sound = Arc::new(FakeSound::default());
    let platform = Arc::new(FakePlatform::default());
    let core = start_core(transport.clone(), sound, platform);
    wait_until(|| core.is_connected());

    core.vibrate(20).unwrap();
    let before = core.get_state();
    assert_eq!(before["running"], true);
    assert_eq!(before["intensity"], 40);
    assert_eq!(before["mode_label"], "恒定");

    let state = core.set_sound(false);
    assert_eq!(state["sound_on"], false);
    assert_eq!(state["running"], true);
    assert_eq!(state["intensity"], 40);
    assert_eq!(state["mode_label"], "恒定");
    core.shutdown();
}

#[test]
fn control_core_ai_and_interface_actions_keep_actual_mode_and_mark_source() {
    let transport = Arc::new(FakeTransport::new(None));
    let sound = Arc::new(FakeSound::default());
    let platform = Arc::new(FakePlatform::default());
    let core = start_core(transport.clone(), sound, platform);
    wait_until(|| core.is_connected());

    core.execute(ControlSource::Ai, DeviceAction::Vibrate { level: 20 })
        .unwrap();
    let state = core.get_state();
    assert_eq!(state["ai_controlled"], true);
    assert_eq!(state["interface_controlled"], false);
    assert_eq!(state["mode_label"], "恒定");
    assert_eq!(state["mode"], serde_json::Value::Null);

    core.vibrate(10).unwrap();
    let state = core.get_state();
    assert_eq!(state["ai_controlled"], false);
    assert_eq!(state["interface_controlled"], false);
    assert_eq!(state["mode_label"], "恒定");

    core.execute(ControlSource::Interface, DeviceAction::Vibrate { level: 20 })
        .unwrap();
    let state = core.get_state();
    assert_eq!(state["ai_controlled"], false);
    assert_eq!(state["interface_controlled"], true);
    assert_eq!(state["mode_label"], "恒定");
    let api = core.api_status().unwrap();
    assert_eq!(api["ai_controlled"], false);
    assert_eq!(api["interface_controlled"], true);
    assert_eq!(api["mode_label"], "恒定");

    core.execute(ControlSource::Interface, DeviceAction::SetPreset { mode: 3 })
        .unwrap();
    wait_until(|| core.get_state()["mode_label"] == "模式 3");
    let state = core.get_state();
    assert_eq!(state["interface_controlled"], true);
    assert_eq!(state["mode_label"], "模式 3");

    core.execute(
        ControlSource::Ai,
        DeviceAction::Wave {
            steps: vec![pulsemuse_core::wave::WaveStep::uniform(20.0, 0.2)],
            loop_: true,
        },
    )
    .unwrap();
    wait_until(|| core.get_state()["mode_label"] == "序列");
    let state = core.get_state();
    assert_eq!(state["ai_controlled"], true);
    assert_eq!(state["interface_controlled"], false);
    assert_eq!(state["mode_label"], "序列");

    core.execute(ControlSource::Interface, DeviceAction::Stop)
        .unwrap();
    wait_until(|| core.get_state()["mode_label"] == "待机");
    let state = core.get_state();
    assert_eq!(state["ai_controlled"], false);
    assert_eq!(state["interface_controlled"], false);
    assert_eq!(state["mode_label"], "待机");
    core.shutdown();
}

#[test]
fn control_core_wave_steps_reject_overflowing_seconds() {
    let transport = Arc::new(FakeTransport::new(None));
    let sound = Arc::new(FakeSound::default());
    let platform = Arc::new(FakePlatform::default());
    let core = start_core(transport, sound, platform);
    wait_until(|| core.is_connected());

    let steps = vec![pulsemuse_core::wave::WaveStep::uniform(10.0, 1e20)];
    assert!(core.start_wave_steps(steps, false).is_err());
    assert!(core.is_connected());
    core.shutdown();
}

#[test]
fn control_core_sound_error_disables_sound() {
    let transport = Arc::new(FakeTransport::new(None));
    let sound = Arc::new(FakeSound::default());
    let platform = Arc::new(FakePlatform::default());
    let core = start_core(transport, sound.clone(), platform);
    wait_until(|| core.is_connected());

    sound.set_error(Some("系统音频采集失败"));
    core.set_sound(true);
    wait_until(|| core.get_state()["sound_on"] == false);
    assert_eq!(core.get_state()["sound_error"], "系统音频采集失败");
    assert!(!sound.started.load(Ordering::SeqCst));
    core.shutdown();
}

#[test]
fn control_core_disconnect_on_link_error_and_reconnects() {
    let transport = Arc::new(FakeTransport::new(None));
    transport.fail_vibrate.store(true, Ordering::SeqCst);
    let sound = Arc::new(FakeSound::default());
    let platform = Arc::new(FakePlatform::default());
    let core = start_core(transport.clone(), sound, platform);
    wait_until(|| core.is_connected());

    core.vibrate(10).unwrap();
    wait_until(|| core.get_state()["phase"] == "disconnected");
    let state = core.get_state();
    assert!(state["error"]
        .as_str()
        .unwrap()
        .contains("连接断开"));

    // 断线后不会自动重连，直到用户显式发起连接。
    let connects_after_drop = transport.connects.load(Ordering::SeqCst);
    std::thread::sleep(Duration::from_millis(2300));
    assert_eq!(transport.connects.load(Ordering::SeqCst), connects_after_drop);

    transport.fail_vibrate.store(false, Ordering::SeqCst);
    core.reconnect();
    wait_until(|| core.is_connected());
    assert!(transport.connects.load(Ordering::SeqCst) > connects_after_drop);
    core.shutdown();
}

#[test]
fn control_core_disconnect_stops_output_and_stays_disconnected() {
    let transport = Arc::new(FakeTransport::new(None));
    let sound = Arc::new(FakeSound::default());
    let platform = Arc::new(FakePlatform::default());
    let core = ControlCore::new_idle(
        transport.clone(),
        sound.clone(),
        platform,
        DeviceSelection::default(),
    );
    core.reconnect();
    wait_until(|| core.is_connected());

    core.vibrate(10).unwrap();
    core.set_sound(true);
    wait_until(|| sound.started.load(Ordering::SeqCst));

    let state = core.disconnect();
    assert_eq!(state["phase"], "disconnected");
    assert_eq!(state["sound_on"], false);
    wait_until(|| transport.calls().iter().any(|call| call == "disconnect"));
    wait_until(|| {
        let st = core.get_state();
        st["phase"] == "disconnected" && st["running"] == false && st["wave"]["active"] == false
    });
    let connects_after_disconnect = transport.connects.load(Ordering::SeqCst);
    std::thread::sleep(Duration::from_millis(2500));
    assert_eq!(
        transport.connects.load(Ordering::SeqCst),
        connects_after_disconnect
    );
    assert_eq!(core.get_state()["error"], serde_json::Value::Null);

    core.reconnect();
    wait_until(|| core.is_connected());
    assert!(transport.connects.load(Ordering::SeqCst) > connects_after_disconnect);
    core.shutdown();
}

#[test]
fn control_core_connect_device_updates_selection_and_reconnects() {
    let transport = Arc::new(FakeTransport::new(None));
    let sound = Arc::new(FakeSound::default());
    let platform = Arc::new(FakePlatform::default());
    let core = start_core(transport.clone(), sound, platform);
    wait_until(|| core.is_connected());

    let state = core
        .connect_device(Some("AA:BB".into()), "My Toy".into(), "tfrock".into())
        .unwrap();
    assert_eq!(state["selected_device"]["address"], "AA:BB");
    assert_eq!(state["selected_device"]["name"], "My Toy");
    wait_until(|| transport.calls().iter().any(|call| call == "connect:My Toy"));

    assert!(core
        .connect_device(None, " ".into(), "tfrock".into())
        .is_err());
    assert!(core
        .connect_device(None, "x".into(), "bad".into())
        .is_err());
    core.shutdown();
}

#[test]
fn control_core_preset_mode_clears_manual_levels() {
    let transport = Arc::new(FakeTransport::new(None));
    let sound = Arc::new(FakeSound::default());
    let platform = Arc::new(FakePlatform::default());
    let core = start_core(transport.clone(), sound, platform);
    wait_until(|| core.is_connected());

    core.vibrate(30).unwrap();
    wait_until(|| core.get_state()["intensity"] == 60);
    assert_eq!(core.get_state()["levels"], json!([0, 60, 0]));
    wait_until(|| {
        transport
            .calls()
            .iter()
            .any(|call| call == "vibrate:30:false")
    });

    core.set_mode(2).unwrap();
    let state = core.get_state();
    assert_eq!(state["mode"], 2);
    assert_eq!(state["intensity"], 0);
    assert_eq!(state["levels"], json!([0, 0, 0]));
    wait_until(|| transport.calls().iter().any(|call| call == "mode:2"));
    core.shutdown();
}

#[test]
fn control_core_set_device_kind_requires_disconnected_phase() {
    let transport = Arc::new(FakeTransport::new(None));
    let sound = Arc::new(FakeSound::default());
    let platform = Arc::new(FakePlatform::default());
    let core = start_core(transport.clone(), sound, platform);
    wait_until(|| core.is_connected());

    let err = core.set_device_kind("afterkiss").unwrap_err();
    assert!(err.contains("断开"));
    assert_eq!(core.get_state()["selected_device"]["kind"], "tfrock");

    core.disconnect();
    wait_until(|| core.get_state()["phase"] == "disconnected");
    let state = core.set_device_kind("afterkiss").unwrap();
    assert_eq!(state["selected_device"]["kind"], "afterkiss");
    assert_eq!(state["capabilities"]["stretch"], true);
    assert!(core.capabilities().stretch);
    assert_eq!(core.capabilities().vibration_channels, 2);
    core.shutdown();
}
