use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::wave::WaveStep;

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum DeviceKind {
    #[serde(rename = "tfrock")]
    TfRock,
}

impl DeviceKind {
    pub fn as_str(self) -> &'static str {
        match self {
            DeviceKind::TfRock => "tfrock",
        }
    }

    pub fn parse(raw: &str) -> Result<Self, String> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "tfrock" | "tf-rock" => Ok(DeviceKind::TfRock),
            other => Err(format!("不支持的设备类型：{other}")),
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            DeviceKind::TfRock => "TF-ROCK",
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
/// 当前只声明 TF-ROCK 已实现的能力，不为尚未实现的模式预留空字段。
#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq)]
pub struct DeviceCapabilities {
    pub vibration: bool,
    pub presets: bool,
    pub heat: bool,
    pub wave: bool,
    pub sound_mapping: bool,
}

impl DeviceCapabilities {
    pub fn tfrock() -> Self {
        Self {
            vibration: true,
            presets: true,
            heat: true,
            wave: true,
            sound_mapping: true,
        }
    }
}

/// 与具体设备协议无关的控制动作。
///
/// 后续接入伸缩、旋转等模式时，在这里增加动作变体，并由对应设备实现 [`Device::execute`]。
#[derive(Clone, Debug)]
pub enum DeviceAction {
    Vibrate { level: u8 },
    Wave { steps: Vec<WaveStep>, loop_: bool },
    Stop,
    SetPreset { mode: u8 },
    SetHeat { on: bool },
}

/// 设备控制接缝：工具层、MCP 与 HTTP 接口只依赖此 trait，不直接依赖 BLE 或具体协议。
pub trait Device: Send + Sync {
    fn capabilities(&self) -> DeviceCapabilities;
    fn is_connected(&self) -> bool;
    fn execute(&self, action: DeviceAction) -> Result<(), String>;
    fn status(&self) -> Result<Value, String>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn device_kind_parses_known_names_and_rejects_unknown() {
        assert_eq!(DeviceKind::parse("tfrock").unwrap(), DeviceKind::TfRock);
        assert_eq!(DeviceKind::parse(" TF-ROCK ").unwrap(), DeviceKind::TfRock);
        assert!(DeviceKind::parse("unknown").is_err());
        assert_eq!(DeviceSelection::default().kind, DeviceKind::TfRock);
    }
}
