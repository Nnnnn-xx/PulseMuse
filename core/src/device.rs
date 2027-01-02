use futures::future::BoxFuture;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::wave::WaveStep;

/// 设备无关的三通道槽位：0=伸缩，1=震动1（TF-ROCK 唯一震动通道），2=震动2。
pub const CHANNEL_COUNT: usize = 3;
pub const CH_STRETCH: usize = 0;
pub const CH_VIBE_A: usize = 1;
pub const CH_VIBE_B: usize = 2;

/// 三通道强度，百分比 0..=100。设备不支持的通道恒为 0。
pub type Levels = [u8; CHANNEL_COUNT];

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum DeviceKind {
    #[serde(rename = "tfrock")]
    TfRock,
    #[serde(rename = "afterkiss")]
    AfterKiss,
}

impl DeviceKind {
    pub fn as_str(self) -> &'static str {
        match self {
            DeviceKind::TfRock => "tfrock",
            DeviceKind::AfterKiss => "afterkiss",
        }
    }

    pub fn parse(raw: &str) -> Result<Self, String> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "tfrock" | "tf-rock" => Ok(DeviceKind::TfRock),
            "afterkiss" | "after-kiss" | "after kiss" => Ok(DeviceKind::AfterKiss),
            other => Err(format!("不支持的设备类型：{other}")),
        }
    }

    pub fn all() -> &'static [DeviceKind] {
        &[DeviceKind::TfRock, DeviceKind::AfterKiss]
    }

    pub fn label(self) -> &'static str {
        match self {
            DeviceKind::TfRock => "TF-ROCK",
            DeviceKind::AfterKiss => "AfterKiss",
        }
    }

    pub fn default_skill(self) -> &'static str {
        match self {
            DeviceKind::TfRock | DeviceKind::AfterKiss => crate::prompts::DEFAULT_SKILL,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DeviceSelection {
    pub address: Option<String>,
    pub name: String,
    pub kind: DeviceKind,
}

impl Default for DeviceSelection {
    fn default() -> Self {
        Self {
            address: None,
            name: "TF-ROCK".into(),
            kind: DeviceKind::TfRock,
        }
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct DiscoveredDevice {
    pub address: String,
    pub name: String,
    pub rssi: Option<i16>,
}

/// 设备能力描述。UI、工具层和接口层据此决定展示或开放哪些控制项。
///
/// 新设备或新模式接入时，在这里增加能力字段，并在 [`DeviceAction`] 增加对应动作；
/// 当前声明 TF-ROCK（单震动 + 预设 + 加热）与 AfterKiss（伸缩 + 双震动）已实现的能力。
#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq)]
pub struct DeviceCapabilities {
    pub vibration: bool,
    pub stretch: bool,
    pub vibration_channels: u8,
    pub presets: bool,
    pub heat: bool,
    pub wave: bool,
    pub sound_mapping: bool,
}

impl DeviceCapabilities {
    pub fn tfrock() -> Self {
        Self {
            vibration: true,
            stretch: false,
            vibration_channels: 1,
            presets: true,
            heat: true,
            wave: true,
            sound_mapping: true,
        }
    }

    pub fn afterkiss() -> Self {
        Self {
            vibration: true,
            stretch: true,
            vibration_channels: 2,
            presets: false,
            heat: false,
            wave: true,
            sound_mapping: true,
        }
    }

    pub fn for_kind(kind: DeviceKind) -> Self {
        match kind {
            DeviceKind::TfRock => Self::tfrock(),
            DeviceKind::AfterKiss => Self::afterkiss(),
        }
    }

    /// 该设备实际使用的通道槽位，按界面顺序排列。
    pub fn channel_indices(&self) -> Vec<usize> {
        let mut out = Vec::new();
        if self.stretch {
            out.push(CH_STRETCH);
        }
        if self.vibration {
            out.push(CH_VIBE_A);
            if self.vibration_channels >= 2 {
                out.push(CH_VIBE_B);
            }
        }
        out
    }

    /// 取启用通道中的最大强度（0..=100）。
    pub fn max_level(&self, levels: Levels) -> u8 {
        self.channel_indices()
            .into_iter()
            .map(|idx| levels[idx])
            .max()
            .unwrap_or(0)
    }

    /// 把同一档位套用到所有启用通道，未启用通道清零。
    pub fn uniform_levels(&self, percent: u8) -> Levels {
        let pct = percent.min(100);
        let mut levels = [0u8; CHANNEL_COUNT];
        for idx in self.channel_indices() {
            levels[idx] = pct;
        }
        levels
    }
}

/// 与具体设备协议无关的控制动作。
///
/// 后续接入伸缩、旋转等模式时，在这里增加动作变体，并由对应设备实现 [`Device::execute`]。
#[derive(Clone, Debug)]
pub enum DeviceAction {
    /// 兼容旧接口：level 为 0..=50 设备档位，把所有启用通道设成同一档（level × 2%）。
    Vibrate { level: u8 },
    /// 三通道百分比强度。
    SetLevels { levels: Levels },
    Wave { steps: Vec<WaveStep>, loop_: bool },
    Stop,
    SetPreset { mode: u8 },
    SetHeat { on: bool },
}

/// 控制动作的来源：本地界面、AI 工具或外部接口。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ControlSource {
    User,
    Ai,
    Interface,
}

/// 设备控制接缝：工具层、MCP 与 HTTP 接口只依赖此 trait，不直接依赖 BLE 或具体协议。
pub trait Device: Send + Sync {
    fn kind(&self) -> DeviceKind;
    fn capabilities(&self) -> DeviceCapabilities;
    fn is_connected(&self) -> bool;
    fn execute(&self, source: ControlSource, action: DeviceAction) -> Result<(), String>;
    fn status(&self) -> Result<Value, String>;
}

/// 与具体设备协议无关的状态快照，由平台传输层解析后上报。
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct DeviceStatus {
    pub battery: Option<u8>,
    pub state: Option<u8>,
    pub mode: Option<u8>,
    pub heating: Option<bool>,
}

/// 已连接设备的异步控制接缝：桌面端由 BLE 适配器实现，移动端由平台 BLE 实现。
pub trait DeviceLink: Send {
    /// 应用三通道百分比强度；单通道设备默认走 `vibrate`（按 0..=50 档位换算）。
    fn set_levels<'a>(&'a mut self, levels: Levels, fast: bool) -> BoxFuture<'a, Result<(), String>> {
        let level = ((levels[CH_VIBE_A] as f64) * 50.0 / 100.0)
            .round()
            .clamp(0.0, 50.0) as u8;
        self.vibrate(level, fast)
    }
    fn vibrate<'a>(&'a mut self, level: u8, fast: bool) -> BoxFuture<'a, Result<(), String>>;
    fn set_mode<'a>(&'a mut self, mode: u8) -> BoxFuture<'a, Result<(), String>>;
    fn heat<'a>(&'a mut self, on: bool) -> BoxFuture<'a, Result<(), String>>;
    fn stop<'a>(&'a mut self) -> BoxFuture<'a, Result<(), String>>;
    fn is_connected<'a>(&'a mut self) -> BoxFuture<'a, Result<bool, String>>;
    fn disconnect<'a>(&'a mut self) -> BoxFuture<'a, ()>;
    fn drain_statuses(&mut self) -> Vec<DeviceStatus>;
}

/// 设备传输接缝：负责按选择信息发现并连接设备，返回可控制的连接。
pub trait DeviceTransport: Send + Sync {
    fn connect<'a>(
        &'a self,
        selection: &'a DeviceSelection,
        timeout_secs: u64,
    ) -> BoxFuture<'a, Result<(Box<dyn DeviceLink>, Option<DeviceStatus>), String>>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn device_kind_parses_known_names_and_rejects_unknown() {
        assert_eq!(DeviceKind::parse("tfrock").unwrap(), DeviceKind::TfRock);
        assert_eq!(DeviceKind::parse(" TF-ROCK ").unwrap(), DeviceKind::TfRock);
        assert_eq!(DeviceKind::parse("afterkiss").unwrap(), DeviceKind::AfterKiss);
        assert_eq!(DeviceKind::parse(" AfterKiss ").unwrap(), DeviceKind::AfterKiss);
        assert!(DeviceKind::parse("unknown").is_err());
        assert_eq!(DeviceSelection::default().kind, DeviceKind::TfRock);
        assert_eq!(DeviceKind::all().len(), 2);
        assert_eq!(DeviceKind::AfterKiss.label(), "AfterKiss");
    }

    #[test]
    fn afterkiss_capabilities_expose_three_channels_without_presets_or_heat() {
        let caps = DeviceCapabilities::afterkiss();
        assert_eq!(caps.channel_indices(), vec![CH_STRETCH, CH_VIBE_A, CH_VIBE_B]);
        assert!(!caps.presets);
        assert!(!caps.heat);
        assert_eq!(caps.uniform_levels(50), [50, 50, 50]);
        assert_eq!(caps.max_level([10, 50, 30]), 50);
        let rock = DeviceCapabilities::tfrock();
        assert_eq!(rock.channel_indices(), vec![CH_VIBE_A]);
        assert!(rock.presets && rock.heat);
        assert_eq!(rock.uniform_levels(40), [0, 40, 0]);
    }

    #[test]
    fn device_status_round_trips_through_json() {
        let status = DeviceStatus {
            battery: Some(55),
            state: Some(1),
            mode: Some(3),
            heating: Some(true),
        };
        let raw = serde_json::to_value(&status).unwrap();
        assert_eq!(raw["battery"], 55);
        assert_eq!(serde_json::from_value::<DeviceStatus>(raw).unwrap(), status);
    }
}
