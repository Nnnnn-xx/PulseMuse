use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use windows::Win32::Media::Audio::{
    eConsole, eRender, IAudioCaptureClient, IAudioClient, IMMDeviceEnumerator, MMDeviceEnumerator,
    AUDCLNT_BUFFERFLAGS_SILENT, AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_LOOPBACK,
};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoTaskMemFree, CLSCTX_ALL, COINIT_MULTITHREADED,
};

#[derive(Clone, Default)]
pub struct SoundSnapshot {
    pub level: i32,
    pub db: f64,
    pub device: String,
    pub error: Option<String>,
    pub running: bool,
}

/// 系统音频 RMS（0..1）按敏感度映射到 0..50 的震动强度。
pub fn level_from_rms(rms: f64, sensitivity: f64) -> i32 {
    if rms <= 0.0 {
        return 0;
    }
    let db = 20.0 * rms.log10() + (sensitivity - 50.0) * 0.4;
    if db <= -50.0 {
        return 0;
    }
    if db >= 0.0 {
        return 50;
    }
    ((db + 50.0) / 50.0 * 50.0).round() as i32
}

pub struct SoundMonitor {
    sensitivity: Arc<Mutex<f64>>,
    snapshot: Arc<Mutex<SoundSnapshot>>,
    stop: Arc<AtomicBool>,
    thread: Mutex<Option<JoinHandle<()>>>,
}

impl SoundMonitor {
    pub fn new() -> Self {
        SoundMonitor {
            sensitivity: Arc::new(Mutex::new(50.0)),
            snapshot: Arc::new(Mutex::new(SoundSnapshot {
                level: 0,
                db: -120.0,
                device: String::new(),
                error: None,
                running: false,
            })),
            stop: Arc::new(AtomicBool::new(false)),
            thread: Mutex::new(None),
        }
    }

    pub fn snapshot(&self) -> SoundSnapshot {
        self.snapshot.lock().unwrap().clone()
    }

    pub fn set_sensitivity(&self, value: f64) {
        *self.sensitivity.lock().unwrap() = value.clamp(0.0, 100.0);
    }

    pub fn start(&self) {
        let mut guard = self.thread.lock().unwrap();
        if let Some(handle) = guard.take() {
            self.stop.store(true, Ordering::SeqCst);
            let _ = handle.join();
        }
        self.stop.store(false, Ordering::SeqCst);
        {
            let mut s = self.snapshot.lock().unwrap();
            s.level = 0;
            s.db = -120.0;
            s.device.clear();
            s.error = None;
            s.running = true;
        }
        let snap = self.snapshot.clone();
        let sens = self.sensitivity.clone();
        let stop = self.stop.clone();
        let handle = thread::Builder::new()
            .name("tfrock-sound".into())
            .spawn(move || {
                if let Err(e) = capture_loop(&snap, &sens, &stop) {
                    let mut s = snap.lock().unwrap();
                    s.error = Some(format!("系统音频采集失败：{e}"));
                    s.level = 0;
                    s.running = false;
                }
            })
            .ok();
        *guard = handle;
    }

    pub fn stop(&self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(handle) = self.thread.lock().unwrap().take() {
            let _ = handle.join();
        }
        let mut s = self.snapshot.lock().unwrap();
        s.level = 0;
        s.db = -120.0;
        s.device.clear();
        s.running = false;
    }
}

unsafe fn packet_rms(data: *const u8, frames: usize, channels: usize, bits: u16) -> f64 {
    let count = frames * channels;
    if data.is_null() || count == 0 {
        return 0.0;
    }
    let mut sum = 0.0f64;
    if bits == 32 {
        let samples = std::slice::from_raw_parts(data as *const f32, count);
        for &s in samples {
            let v = s as f64;
            sum += v * v;
        }
    } else if bits == 16 {
        let samples = std::slice::from_raw_parts(data as *const i16, count);
        for &s in samples {
            let v = s as f64 / 32768.0;
            sum += v * v;
        }
    } else {
        return 0.0;
    }
    (sum / count as f64).sqrt()
}

fn capture_loop(
    snapshot: &Arc<Mutex<SoundSnapshot>>,
    sensitivity: &Arc<Mutex<f64>>,
    stop: &Arc<AtomicBool>,
) -> Result<(), String> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let enumerator: IMMDeviceEnumerator =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
                .map_err(|e| format!("创建音频设备枚举器失败：{e}"))?;
        let device = enumerator
            .GetDefaultAudioEndpoint(eRender, eConsole)
            .map_err(|e| format!("没有可用的默认播放设备：{e}"))?;
        let client: IAudioClient = device
            .Activate(CLSCTX_ALL, None)
            .map_err(|e| format!("打开音频输出设备失败：{e}"))?;
        let mix = client
            .GetMixFormat()
            .map_err(|e| format!("获取混音格式失败：{e}"))?;
        let channels = (*mix).nChannels as usize;
        let bits = (*mix).wBitsPerSample;
        if bits != 32 && bits != 16 {
            CoTaskMemFree(Some(mix as *const std::ffi::c_void));
            return Err(format!("不支持的音频采样格式（{bits} bit）"));
        }
        let init = client.Initialize(
            AUDCLNT_SHAREMODE_SHARED,
            AUDCLNT_STREAMFLAGS_LOOPBACK,
            1_000_000,
            0,
            mix,
            None,
        );
        CoTaskMemFree(Some(mix as *const std::ffi::c_void));
        init.map_err(|e| format!("初始化音频采集失败：{e}"))?;

        let capture: IAudioCaptureClient = client
            .GetService()
            .map_err(|e| format!("获取采集接口失败：{e}"))?;
        client
            .Start()
            .map_err(|e| format!("启动音频采集失败：{e}"))?;
        {
            let mut s = snapshot.lock().unwrap();
            s.device = "系统默认播放设备".into();
            s.running = true;
        }

        let mut smoothed = 0.0f64;
        let mut last_packet = Instant::now();
        let result = (|| -> Result<(), String> {
            while !stop.load(Ordering::SeqCst) {
                let mut got = false;
                loop {
                    let packet = capture
                        .GetNextPacketSize()
                        .map_err(|e| format!("读取音频数据失败：{e}"))?;
                    if packet == 0 {
                        break;
                    }
                    let mut data: *mut u8 = std::ptr::null_mut();
                    let mut frames: u32 = 0;
                    let mut flags: u32 = 0;
                    capture
                        .GetBuffer(&mut data, &mut frames, &mut flags, None, None)
                        .map_err(|e| format!("读取音频缓冲失败：{e}"))?;
                    let silent = (flags & (AUDCLNT_BUFFERFLAGS_SILENT.0 as u32)) != 0;
                    let rms = if silent {
                        0.0
                    } else {
                        packet_rms(data as *const u8, frames as usize, channels, bits)
                    };
                    capture
                        .ReleaseBuffer(frames)
                        .map_err(|e| format!("释放音频缓冲失败：{e}"))?;
                    got = true;
                    let sens = *sensitivity.lock().unwrap();
                    let db = 20.0 * rms.max(1e-6).log10();
                    let raw = level_from_rms(rms, sens) as f64;
                    if raw >= smoothed {
                        smoothed = 0.6 * raw + 0.4 * smoothed;
                    } else {
                        smoothed = 0.25 * raw + 0.75 * smoothed;
                    }
                    if raw == 0.0 && smoothed < 0.7 {
                        smoothed = 0.0;
                    }
                    let mut s = snapshot.lock().unwrap();
                    s.level = smoothed.round() as i32;
                    s.db = db;
                }
                if got {
                    last_packet = Instant::now();
                } else if last_packet.elapsed() > Duration::from_millis(300) {
                    // WASAPI loopback 在系统停止播放后不再送包，超时后衰减到 0
                    smoothed = 0.25 * 0.0 + 0.75 * smoothed;
                    if smoothed < 0.7 {
                        smoothed = 0.0;
                    }
                    let mut s = snapshot.lock().unwrap();
                    s.level = smoothed.round() as i32;
                    s.db = -120.0;
                }
                thread::sleep(Duration::from_millis(20));
            }
            Ok(())
        })();
        let _ = client.Stop();
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mapping_matches_reference_behavior() {
        assert_eq!(level_from_rms(0.0, 50.0), 0);
        assert_eq!(level_from_rms(1.0, 50.0), 50);
        assert_eq!(level_from_rms(0.01, 0.0), 0);
        assert!(level_from_rms(0.01, 100.0) >= 25);
        let s0 = level_from_rms(0.05, 0.0);
        let s1 = level_from_rms(0.05, 50.0);
        let s2 = level_from_rms(0.05, 100.0);
        assert!(s0 <= s1 && s1 <= s2);
    }
}
