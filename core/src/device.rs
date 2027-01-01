use futures::future::BoxFuture;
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

    pub fn all() -> &'static [DeviceKind] {
        &[DeviceKind::TfRock]
    }

    pub fn label(self) -> &'static str {
        match self {
            DeviceKind::TfRock => "TF-ROCK",
        }
    }

    pub fn default_skill(self) -> &'static str {
        match self {
            DeviceKind::TfRock => crate::prompts::DEFAULT_SKILL,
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
        assert!(DeviceKind::parse("unknown").is_err());
        assert_eq!(DeviceSelection::default().kind, DeviceKind::TfRock);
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
