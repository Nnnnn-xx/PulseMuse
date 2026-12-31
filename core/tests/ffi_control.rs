//! Android control FFI seam tests: fake BLE transport and foreground host
//! drive the shared Rust ControlCore without any Android runtime.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use pulsemuse_core::ffi_control::{
    intensity_to_device_level, read_device_selection, save_device_selection,
    sound_level_from_rms, AndroidControl, BleError, BleStatus, BleTransport,
    ForegroundServiceHost, SoundCapture, WaveStepInput,
};
use pulsemuse_core::sound::SoundSnapshot;

fn wait_until(mut condition: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < deadline {
        if condition() {
            return;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    panic!("condition not met before timeout");
}

#[derive(Default)]
struct FakeTransport {
    connect_calls: AtomicUsize,
    last_address: Mutex<Option<Option<String>>>,
    last_name: Mutex<Option<String>>,
    vibrates: Mutex<Vec<(u8, bool)>>,
    modes: Mutex<Vec<u8>>,
    heats: Mutex<Vec<bool>>,
    stop_calls: AtomicUsize,
    disconnect_calls: AtomicUsize,
    connected: AtomicBool,
    fail_connect: AtomicBool,
    fail_vibrate: AtomicBool,
    status: Mutex<Option<BleStatus>>,
}

impl BleTransport for FakeTransport {
    fn connect(
        &self,
        address: Option<String>,
        name: String,
        _timeout_secs: u64,
    ) -> Result<Option<BleStatus>, BleError> {
        self.connect_calls.fetch_add(1, Ordering::SeqCst);
        *self.last_address.lock().unwrap() = Some(address);
        *self.last_name.lock().unwrap() = Some(name);
        if self.fail_connect.load(Ordering::SeqCst) {
            return Err(BleError::NotFound);
        }
        self.connected.store(true, Ordering::SeqCst);
        Ok(self.status.lock().unwrap().clone())
    }

    fn vibrate(&self, level: u8, fast: bool) -> Result<(), BleError> {
        if self.fail_vibrate.load(Ordering::SeqCst) {
            return Err(BleError::GattFailed("写入失败".into()));
        }
        self.vibrates.lock().unwrap().push((level, fast));
        Ok(())
    }

    fn set_mode(&self, mode: u8) -> Result<(), BleError> {
        self.modes.lock().unwrap().push(mode);
        Ok(())
    }

    fn heat(&self, on: bool) -> Result<(), BleError> {
        self.heats.lock().unwrap().push(on);
        Ok(())
    }

    fn stop(&self) -> Result<(), BleError> {
        self.stop_calls.fetch_add(1, Ordering::SeqCst);
        Ok(())
    }

    fn is_connected(&self) -> Result<bool, BleError> {
        Ok(self.connected.load(Ordering::SeqCst))
    }

    fn disconnect(&self) {
        self.disconnect_calls.fetch_add(1, Ordering::SeqCst);
        self.connected.store(false, Ordering::SeqCst);
    }

    fn drain_statuses(&self) -> Vec<BleStatus> {
        Vec::new()
    }
}

#[derive(Default)]
struct FakeForeground {
    active: AtomicBool,
    transitions: Mutex<Vec<bool>>,
}

impl ForegroundServiceHost for FakeForeground {
    fn set_foreground_service(&self, active: bool) {
        self.active.store(active, Ordering::SeqCst);
        self.transitions.lock().unwrap().push(active);
    }
}

#[derive(Default)]
struct FakeSound {
    snapshot: Mutex<SoundSnapshot>,
    sensitivity: Mutex<f64>,
    starts: AtomicUsize,
    stops: AtomicUsize,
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
        self.starts.fetch_add(1, Ordering::SeqCst);
        self.snapshot.lock().unwrap().running = true;
    }

    fn stop(&self) {
        self.stops.fetch_add(1, Ordering::SeqCst);
        self.snapshot.lock().unwrap().running = false;
    }
}

#[test]
fn intensity_mapping_matches_desktop_rounding() {
    assert_eq!(intensity_to_device_level(0), 0);
    assert_eq!(intensity_to_device_level(1), 1);
    assert_eq!(intensity_to_device_level(2), 1);
    assert_eq!(intensity_to_device_level(3), 2);
    assert_eq!(intensity_to_device_level(50), 25);
    assert_eq!(intensity_to_device_level(99), 50);
    assert_eq!(intensity_to_device_level(100), 50);
    assert_eq!(intensity_to_device_level(200), 50);
}

#[test]
fn android_control_waits_for_explicit_connect_and_controls_device() {
    let transport = Arc::new(FakeTransport::default());
    *transport.status.lock().unwrap() = Some(BleStatus {
        battery: Some(80),
        state: Some(1),
        mode: Some(2),
        heating: Some(false),
    });
    let foreground = Arc::new(FakeForeground::default());
    let sound = Arc::new(FakeSound::default());
    let control = AndroidControl::new(
        transport.clone(),
        foreground.clone(),
        sound.clone(),
        None,
        "TF-ROCK".into(),
        "tfrock".into(),
    );

    std::thread::sleep(Duration::from_millis(120));
    assert_eq!(transport.connect_calls.load(Ordering::SeqCst), 0);
    let initial = control.snapshot();
    assert_eq!(initial.phase, "disconnected");
    assert!(!initial.connected);
    assert!(!foreground.active.load(Ordering::SeqCst));

    control
        .connect_device(Some("AA:BB:CC:DD:EE:FF".into()), "TF-ROCK".into(), "tfrock".into())
        .unwrap();
    wait_until(|| control.snapshot().connected);
    assert_eq!(transport.connect_calls.load(Ordering::SeqCst), 1);
    assert_eq!(
        transport.last_address.lock().unwrap().clone(),
        Some(Some("AA:BB:CC:DD:EE:FF".into()))
    );
    assert_eq!(
        transport.last_name.lock().unwrap().clone(),
        Some("TF-ROCK".into())
    );
    assert!(foreground.active.load(Ordering::SeqCst));
    let connected = control.snapshot();
    assert_eq!(connected.phase, "connected");
    assert_eq!(connected.battery, Some(80));
    assert_eq!(connected.running, Some(false));
    assert_eq!(connected.selected_address.as_deref(), Some("AA:BB:CC:DD:EE:FF"));

    control.set_intensity(50).unwrap();
    control.set_intensity(100).unwrap();
    control.set_intensity(1).unwrap();
    control.set_intensity(0).unwrap();
    wait_until(|| transport.vibrates.lock().unwrap().len() == 4);
    assert_eq!(
        transport.vibrates.lock().unwrap().clone(),
        vec![(25, false), (50, false), (1, false), (0, false)]
    );
    wait_until(|| control.snapshot().intensity == Some(0));
    assert_eq!(control.snapshot().running, Some(false));

    control.stop().unwrap();
    wait_until(|| transport.stop_calls.load(Ordering::SeqCst) >= 2);
    wait_until(|| control.snapshot().running == Some(false));

    control.shutdown();
    wait_until(|| transport.disconnect_calls.load(Ordering::SeqCst) >= 1);
    assert!(!foreground.active.load(Ordering::SeqCst));
}

#[test]
fn android_control_reports_connect_error_and_stays_disconnected() {
    let transport = Arc::new(FakeTransport::default());
    transport.fail_connect.store(true, Ordering::SeqCst);
    let foreground = Arc::new(FakeForeground::default());
    let sound = Arc::new(FakeSound::default());
    let control = AndroidControl::new(
        transport.clone(),
        foreground.clone(),
        sound.clone(),
        None,
        "TF-ROCK".into(),
        "tfrock".into(),
    );

    control.connect_device(None, "TF-ROCK".into(), "tfrock".into()).unwrap();
    wait_until(|| control.snapshot().error.is_some());
    let snapshot = control.snapshot();
    assert_eq!(snapshot.phase, "disconnected");
    assert!(!snapshot.connected);
    assert!(snapshot.error.unwrap().contains("未找到设备"));
    assert!(!foreground.active.load(Ordering::SeqCst));
    control.shutdown();
}

#[test]
fn android_control_supports_presets_heat_and_wave_progress() {
    let transport = Arc::new(FakeTransport::default());
    let foreground = Arc::new(FakeForeground::default());
    let sound = Arc::new(FakeSound::default());
    let control = AndroidControl::new(transport.clone(), foreground, sound, None, "TF-ROCK".into(), "tfrock".into());
    control
        .connect_device(Some("AA:BB".into()), "TF-ROCK".into(), "tfrock".into())
        .unwrap();
    wait_until(|| control.snapshot().connected);

    control.set_mode(7).unwrap();
    control.set_heat(true).unwrap();
    wait_until(|| transport.modes.lock().unwrap().as_slice() == [7]);
    wait_until(|| transport.heats.lock().unwrap().as_slice() == [true]);
    assert!(control.set_mode(0).is_err());
    assert!(control.set_mode(11).is_err());

    control
        .start_wave(
            vec![
                WaveStepInput { strength: 30.0, seconds: 5.0 },
                WaveStepInput { strength: 50.0, seconds: 10.0 },
            ],
            true,
        )
        .unwrap();
    wait_until(|| control.snapshot().wave.active);
    let wave = control.snapshot().wave;
    assert!(wave.looping);
    assert_eq!(wave.index, 1);
    assert_eq!(wave.total, 2);
    assert_eq!(wave.strength, 30.0);
    assert_eq!(wave.duration, 15.0);
    wait_until(|| transport.vibrates.lock().unwrap().contains(&(15, true)));

    control.stop_wave().unwrap();
    wait_until(|| transport.stop_calls.load(Ordering::SeqCst) >= 1);
    wait_until(|| !control.snapshot().wave.active);

    assert!(control
        .start_wave(vec![WaveStepInput { strength: 101.0, seconds: 1.0 }], false)
        .is_err());
    assert!(control
        .start_wave(vec![WaveStepInput { strength: 10.0, seconds: 0.0 }], false)
        .is_err());
    control.shutdown();
}

#[test]
fn sound_level_mapping_is_exposed_to_android() {
    assert_eq!(sound_level_from_rms(0.0, 50.0), 0);
    assert_eq!(sound_level_from_rms(1.0, 50.0), 50);
    assert!(sound_level_from_rms(0.05, 100.0) >= sound_level_from_rms(0.05, 50.0));
}

#[test]
fn android_control_starts_sound_and_drives_device_from_level() {
    let transport = Arc::new(FakeTransport::default());
    let foreground = Arc::new(FakeForeground::default());
    let sound = Arc::new(FakeSound::default());
    let control = AndroidControl::new(
        transport.clone(),
        foreground.clone(),
        sound.clone(),
        None,
        "TF-ROCK".into(),
        "tfrock".into(),
    );
    control.connect_device(None, "TF-ROCK".into(), "tfrock".into()).unwrap();
    wait_until(|| control.snapshot().connected);

    assert_eq!(control.set_sensitivity(75.0), 75.0);
    assert_eq!(control.set_sensitivity(200.0), 100.0);
    assert_eq!(*sound.sensitivity.lock().unwrap(), 100.0);

    sound.set_level(30);
    control.set_sound(true);
    wait_until(|| {
        transport
            .vibrates
            .lock()
            .unwrap()
            .contains(&(30, true))
    });
    let snapshot = control.snapshot();
    assert!(snapshot.sound_on);
    assert_eq!(snapshot.sound_level, 30);
    assert!(snapshot.sound_running);
    assert_eq!(sound.starts.load(Ordering::SeqCst), 1);
    assert!(foreground.active.load(Ordering::SeqCst));

    control.set_sound(false);
    wait_until(|| sound.stops.load(Ordering::SeqCst) == 1);
    assert!(!control.snapshot().sound_on);
    control.shutdown();
}

#[test]
fn android_control_auto_reconnects_after_ble_disconnect() {
    let transport = Arc::new(FakeTransport::default());
    let foreground = Arc::new(FakeForeground::default());
    let sound = Arc::new(FakeSound::default());
    let control = AndroidControl::new(transport.clone(), foreground, sound, None, "TF-ROCK".into(), "tfrock".into());
    control
        .connect_device(Some("AA:BB".into()), "TF-ROCK".into(), "tfrock".into())
        .unwrap();
    wait_until(|| control.snapshot().connected);
    assert_eq!(transport.connect_calls.load(Ordering::SeqCst), 1);

    transport.fail_vibrate.store(true, Ordering::SeqCst);
    control.set_intensity(50).unwrap();
    wait_until(|| !control.snapshot().connected);
    assert!(control.snapshot().error.is_some());

    transport.fail_vibrate.store(false, Ordering::SeqCst);
    wait_until(|| control.snapshot().connected);
    assert!(transport.connect_calls.load(Ordering::SeqCst) >= 2);
    control.shutdown();
}

#[test]
fn android_control_surfaces_sound_capture_error_and_stops_sound() {
    let transport = Arc::new(FakeTransport::default());
    let foreground = Arc::new(FakeForeground::default());
    let sound = Arc::new(FakeSound::default());
    let control = AndroidControl::new(
        transport.clone(),
        foreground.clone(),
        sound.clone(),
        None,
        "TF-ROCK".into(),
        "tfrock".into(),
    );
    control.connect_device(None, "TF-ROCK".into(), "tfrock".into()).unwrap();
    wait_until(|| control.snapshot().connected);

    sound.set_error(Some("系统音频采集不可用"));
    control.set_sound(true);
    wait_until(|| control.snapshot().sound_error.is_some());
    let snapshot = control.snapshot();
    assert!(!snapshot.sound_on);
    assert_eq!(
        snapshot.sound_error.as_deref(),
        Some("系统音频采集不可用")
    );
    assert!(sound.stops.load(Ordering::SeqCst) >= 1);
    control.shutdown();
}

#[test]
fn device_selection_persists_in_config_json() {
    let dir = std::env::temp_dir().join(format!(
        "pulsemuse-ffi-device-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let data_dir = dir.to_string_lossy().into_owned();

    let initial = read_device_selection(data_dir.clone());
    assert_eq!(initial.address, None);
    assert_eq!(initial.name, "TF-ROCK");
    assert_eq!(initial.kind, "tfrock");

    save_device_selection(data_dir.clone(), Some("AA:BB".into()), "TF-ROCK".into(), "tfrock".into()).unwrap();
    let saved = read_device_selection(data_dir.clone());
    assert_eq!(saved.address.as_deref(), Some("AA:BB"));
    assert_eq!(saved.name, "TF-ROCK");
    assert_eq!(saved.kind, "tfrock");
    let json: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(dir.join("config.json")).unwrap()).unwrap();
    assert_eq!(json["device"]["address"], "AA:BB");
    assert_eq!(json["device"]["kind"], "tfrock");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn android_control_runs_interface_service_with_shared_logic() {
    use std::io::{Read, Write};
    use std::net::{TcpListener, TcpStream};
    use std::time::Duration;

    let dir = std::env::temp_dir().join(format!(
        "pulsemuse-ffi-service-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let config_path = dir
        .join("config.json")
        .to_string_lossy()
        .into_owned();
    let port = {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        listener.local_addr().unwrap().port()
    };

    let transport = Arc::new(FakeTransport::default());
    let foreground = Arc::new(FakeForeground::default());
    let sound = Arc::new(FakeSound::default());
    let control = AndroidControl::new(transport, foreground, sound, None, "TF-ROCK".into(), "tfrock".into());

    let initial = control.init_service(config_path.clone());
    assert!(!initial.enabled);
    assert_eq!(initial.port, 8765);
    assert_eq!(initial.listen, "127.0.0.1");
    assert!(initial.key.chars().count() >= 16);

    let key = "android-service-key-123456";
    let started = control.set_service(true, Some(port as i32), Some(key.into()), None);
    assert!(started.enabled);
    assert_eq!(started.port, port as i32);
    assert_eq!(started.urls, vec![format!("http://127.0.0.1:{port}")]);

    let request = |with_key: Option<&str>| -> String {
        let mut stream = TcpStream::connect_timeout(
            &std::net::SocketAddr::from(([127, 0, 0, 1], port)),
            Duration::from_millis(500),
        )
        .unwrap();
        stream.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
        let mut req = format!(
            "GET /status HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n"
        );
        if let Some(value) = with_key {
            req.push_str(&format!("X-API-Key: {value}\r\n"));
        }
        req.push_str("\r\n");
        stream.write_all(req.as_bytes()).unwrap();
        let mut response = String::new();
        stream.read_to_string(&mut response).unwrap();
        response
    };
    assert!(request(None).starts_with("HTTP/1.1 401"));
    assert!(request(Some(key)).starts_with("HTTP/1.1 503"));

    let snap = control.service_snapshot();
    assert!(snap.enabled);
    assert_eq!(snap.key, key);

    let invalid = control.set_service(true, Some(port as i32), Some("short".into()), None);
    assert!(invalid.enabled);
    assert!(invalid.error.unwrap_or_default().contains("至少需要 16"));

    // Re-initializing replaces the host and stops the previous listener.
    let reinitialized = control.init_service(config_path.clone());
    assert!(!reinitialized.enabled);
    let deadline = std::time::Instant::now() + Duration::from_secs(2);
    while TcpListener::bind(("127.0.0.1", port)).is_err()
        && std::time::Instant::now() < deadline
    {
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(TcpListener::bind(("127.0.0.1", port)).is_ok());

    // shutdown() stops a running service and releases the port.
    let restarted = control.set_service(true, Some(port as i32), Some(key.into()), None);
    assert!(restarted.enabled);
    control.shutdown();
    let deadline = std::time::Instant::now() + Duration::from_secs(2);
    while TcpListener::bind(("127.0.0.1", port)).is_err()
        && std::time::Instant::now() < deadline
    {
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(TcpListener::bind(("127.0.0.1", port)).is_ok());
    let _ = std::fs::remove_dir_all(&dir);
}
