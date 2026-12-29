//! 声音共鸣的纯逻辑与平台采集接缝。核心只依赖 [`SoundCapture`]，
//! 桌面端由 WASAPI 适配器实现，移动端由系统音频采集实现。

#[derive(Clone, Debug, Default, PartialEq, uniffi::Record)]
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

/// 平滑声音电平：上升快、下降慢，接近零时归零。
pub fn smooth_level(raw: f64, smoothed: f64) -> f64 {
    let mut next = if raw >= smoothed {
        0.6 * raw + 0.4 * smoothed
    } else {
        0.25 * raw + 0.75 * smoothed
    };
    if raw == 0.0 && next < 0.7 {
        next = 0.0;
    }
    next
}

/// 声音采集接缝：平台适配器负责启动/停止采集并暴露最新电平快照。
pub trait SoundCapture: Send + Sync {
    fn snapshot(&self) -> SoundSnapshot;
    fn set_sensitivity(&self, value: f64);
    fn start(&self);
    fn stop(&self);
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
