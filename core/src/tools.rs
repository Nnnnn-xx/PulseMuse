use serde_json::{json, Value};

use crate::device::{ControlSource, Device, DeviceAction, DeviceCapabilities};
use crate::wave::{self, WaveStep};

/// 没有注入设备时的占位实现（仅用于不触碰设备的构造路径）。
pub struct UnavailableDevice;

impl Device for UnavailableDevice {
    fn kind(&self) -> crate::device::DeviceKind {
        crate::device::DeviceKind::TfRock
    }

    fn capabilities(&self) -> DeviceCapabilities {
        DeviceCapabilities {
            vibration: false,
            stretch: false,
            vibration_channels: 0,
            presets: false,
            heat: false,
            wave: false,
            sound_mapping: false,
        }
    }

    fn is_connected(&self) -> bool {
        false
    }

    fn execute(&self, _source: ControlSource, action: DeviceAction) -> Result<(), String> {
        match action {
            DeviceAction::Stop => Ok(()),
            _ => Err("设备未连接".into()),
        }
    }

    fn status(&self) -> Result<Value, String> {
        Err("设备未连接".into())
    }
}

pub const TOOL_VIBRATE: &str = "vibrate";
pub const TOOL_WAVE: &str = "wave";
pub const TOOL_STOP: &str = "stop";
pub const TOOL_GET_STATUS: &str = "get_status";

/// 与具体协议无关的工具规格：内置 function calling 与未来 MCP `/mcp` 共用同一份名称、说明与 JSON Schema。
#[derive(Clone, Debug)]
pub struct ToolSpec {
    pub name: &'static str,
    pub description: &'static str,
    pub input_schema: Value,
}

#[derive(Clone, Copy, Debug)]
pub struct ControlLimits {
    pub min_level: i64,
    pub min_seconds: f64,
}

impl Default for ControlLimits {
    fn default() -> Self {
        Self {
            min_level: 25,
            min_seconds: 30.0,
        }
    }
}

/// 玩具控制工具规格（仅 vibrate / wave / stop / get_status，不暴露写表、预设模式、加热或服务配置）。
pub fn toy_tool_specs() -> Vec<ToolSpec> {
    toy_tool_specs_with_limits(ControlLimits::default())
}

pub fn toy_tool_specs_with_limits(limits: ControlLimits) -> Vec<ToolSpec> {
    vec![
        ToolSpec {
            name: TOOL_VIBRATE,
            description: "以指定强度震动，会取消当前正在播放的波形。建议始终传入 seconds，避免用户还没读完回复震动就结束；省略 seconds 则持续震动直到 stop。仅在亲密/性爱情欲张力场景配合剧情时使用。",
            input_schema: json!({
                "type": "object",
                "properties": {
                    "level": {
                        "type": "integer",
                        "minimum": limits.min_level,
                        "maximum": 100,
                        "description": format!("震动强度 {}..100；约 25-40 轻度、45-65 中等、70-100 强烈。", limits.min_level)
                    },
                    "seconds": {
                        "type": "number",
                        "minimum": limits.min_seconds,
                        "description": format!("可选，震动持续秒数（至少 {} 秒）；省略则持续震动直到 stop。", limits.min_seconds)
                    }
                },
                "required": ["level"],
                "additionalProperties": false
            }),
        },
        ToolSpec {
            name: TOOL_WAVE,
            description: "播放按节奏变化的波形。前戏/缓慢阶段可用较长较低强度并循环；高潮/急切阶段用更短更强且非循环。非循环波形总时长尽量不少于 30 秒。",
            input_schema: json!({
                "type": "object",
                "properties": {
                    "steps": {
                        "type": "array",
                        "minItems": 1,
                        "description": "波形步骤列表，按顺序播放。",
                        "items": {
                            "type": "object",
                            "properties": {
                                "strength": {
                                    "type": "number",
                                    "minimum": 0,
                                    "maximum": 100,
                                    "description": "该步骤强度百分比 0..100。"
                                },
                                "seconds": {
                                    "type": "number",
                                    "exclusiveMinimum": 0,
                                    "description": "该步骤持续时间（秒），必须大于 0。"
                                }
                            },
                            "required": ["strength", "seconds"],
                            "additionalProperties": false
                        }
                    },
                    "loop": {
                        "type": "boolean",
                        "description": "true 循环播放；false 最后一步结束后自动停止。"
                    }
                },
                "required": ["steps", "loop"],
                "additionalProperties": false
            }),
        },
        ToolSpec {
            name: TOOL_STOP,
            description: "立即停止震动与波形（如处于声音共鸣模式也会关闭）。场景切换、剧情停顿或结束时调用；设备未连接时也可安全调用。",
            input_schema: json!({
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }),
        },
        ToolSpec {
            name: TOOL_GET_STATUS,
            description: "查看设备连接状态、电量与当前波形状态。设备未连接时返回 connected=false。",
            input_schema: json!({
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }),
        },
    ]
}

/// 把模型无关的玩具工具规格转换成 OpenAI function calling 工具定义。
pub fn toy_tool_definitions() -> Vec<Value> {
    toy_tool_definitions_with_limits(ControlLimits::default())
}

pub fn toy_tool_definitions_with_limits(limits: ControlLimits) -> Vec<Value> {
    toy_tool_specs_with_limits(limits)
        .into_iter()
        .map(|spec| {
            json!({
                "type": "function",
                "function": {
                    "name": spec.name,
                    "description": spec.description,
                    "parameters": spec.input_schema,
                }
            })
        })
        .collect()
}

/// 解析模型返回的 JSON 参数文本；空字符串视为 `{}`，要求最终为 JSON 对象。
pub fn parse_tool_arguments(raw: &str) -> Result<Value, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(json!({}));
    }
    let value: Value =
        serde_json::from_str(trimmed).map_err(|e| format!("工具参数不是有效的 JSON：{e}"))?;
    if !value.is_object() {
        return Err("工具参数必须是 JSON 对象".into());
    }
    Ok(value)
}

fn object<'a>(args: &'a Value, tool: &str) -> Result<&'a serde_json::Map<String, Value>, String> {
    args.as_object()
        .ok_or_else(|| format!("{tool} 的工具参数必须是 JSON 对象"))
}

fn require_connected(device: &dyn Device, tool: &str) -> Result<(), String> {
    if device.is_connected() {
        Ok(())
    } else {
        Err(format!("设备未连接，无法执行 {tool}"))
    }
}

pub fn parse_vibrate_args(args: &Value) -> Result<(i64, Option<f64>), String> {
    parse_vibrate_args_with_limits(args, ControlLimits::default())
}

pub fn parse_vibrate_args_with_limits(
    args: &Value,
    limits: ControlLimits,
) -> Result<(i64, Option<f64>), String> {
    let obj = object(args, TOOL_VIBRATE)?;
    let level = match obj.get("level").and_then(Value::as_i64) {
        Some(level) if (limits.min_level..=100).contains(&level) => level,
        _ => {
            return Err(format!(
                "vibrate 的 level 必须是 {}..100 的整数",
                limits.min_level
            ))
        }
    };
    let seconds = match obj.get("seconds") {
        None | Some(Value::Null) => None,
        Some(Value::Number(number)) => {
            let value = number
                .as_f64()
                .filter(|value| value.is_finite() && *value >= limits.min_seconds)
                .ok_or_else(|| {
                    format!(
                        "vibrate 的 seconds 必须是 >= {} 的数字",
                        limits.min_seconds
                    )
                })?;
            if value > crate::wave::MAX_STEP_SECONDS {
                return Err(format!(
                    "vibrate 的 seconds 不能超过 {}",
                    crate::wave::MAX_STEP_SECONDS
                ));
            }
            Some(value)
        }
        Some(_) => {
            return Err(format!(
                "vibrate 的 seconds 必须是 >= {} 的数字",
                limits.min_seconds
            ))
        }
    };
    Ok((level, seconds))
}

pub fn timed_vibrate_step(level: i64, seconds: f64) -> WaveStep {
    WaveStep::uniform(level as f64, seconds)
}

fn parse_wave_args(args: &Value) -> Result<(Vec<WaveStep>, bool), String> {
    let obj = object(args, TOOL_WAVE)?;
    let raw_steps = obj
        .get("steps")
        .ok_or_else(|| "wave 缺少 steps 参数（需为非空数组）".to_string())?;
    // 与普通 HTTP /wave 共用同一校验/规范化逻辑。
    let steps = wave::parse_steps(raw_steps)?;
    let loop_flag = match obj.get("loop") {
        None => false,
        Some(Value::Bool(flag)) => *flag,
        Some(_) => return Err("wave 的 loop 必须是 true 或 false".into()),
    };
    Ok((steps, loop_flag))
}

fn tool_vibrate(
    device: &dyn Device,
    args: &Value,
    limits: ControlLimits,
    source: ControlSource,
) -> Result<Value, String> {
    let (level, seconds) = parse_vibrate_args_with_limits(args, limits)?;
    require_connected(device, TOOL_VIBRATE)?;
    if let Some(seconds) = seconds {
        // 定时震动复用波形单步：level 0..100 直接作为 strength 百分比，结束后自动停止。
        device.execute(
            source,
            DeviceAction::Wave {
                steps: vec![timed_vibrate_step(level, seconds)],
                loop_: false,
            },
        )?;
        Ok(json!({
            "ok": true,
            "action": TOOL_VIBRATE,
            "level": level,
            "seconds": seconds
        }))
    } else {
        device.execute(
            source,
            DeviceAction::Vibrate {
                level: ((level as f64) * 50.0 / 100.0).round().clamp(0.0, 50.0) as u8,
            },
        )?;
        Ok(json!({"ok": true, "action": TOOL_VIBRATE, "level": level}))
    }
}

fn tool_wave(device: &dyn Device, args: &Value, source: ControlSource) -> Result<Value, String> {
    let (steps, loop_flag) = parse_wave_args(args)?;
    require_connected(device, TOOL_WAVE)?;
    device.execute(
        source,
        DeviceAction::Wave {
            steps: steps.clone(),
            loop_: loop_flag,
        },
    )?;
    Ok(json!({
        "ok": true,
        "action": TOOL_WAVE,
        "steps": steps.len(),
        "step_list": steps.iter().map(|step| json!({
            "strength": step.strength,
            "seconds": step.seconds
        })).collect::<Vec<_>>(),
        "loop": loop_flag
    }))
}

fn tool_stop(device: &dyn Device, source: ControlSource) -> Result<Value, String> {
    // stop 是幂等的安全操作：设备未连接时也调用控制器停止（控制器本身会安全处理），
    // 与“场景结束务必停止”的要求一致。
    device.execute(source, DeviceAction::Stop)?;
    Ok(json!({"ok": true, "action": TOOL_STOP}))
}

fn tool_get_status(device: &dyn Device) -> Result<Value, String> {
    // get_status 的用途就是查看连接状态，未连接时返回 connected=false 而不是工具错误。
    if !device.is_connected() {
        return Ok(json!({"connected": false}));
    }
    let status = device.status()?;
    Ok(status)
}

/// 主模型在流式剧情中遇到这些控制工具时立即执行。
pub fn is_control_tool(name: &str) -> bool {
    matches!(name, TOOL_VIBRATE | TOOL_WAVE | TOOL_STOP)
}

/// 校验玩具工具参数但不触碰设备；用于主模型延迟执行前先返回可读参数错误。
pub fn validate_toy_tool(name: &str, args: &Value) -> Result<(), String> {
    validate_toy_tool_with_limits(name, args, ControlLimits::default())
}

pub fn validate_toy_tool_with_limits(
    name: &str,
    args: &Value,
    limits: ControlLimits,
) -> Result<(), String> {
    match name {
        TOOL_VIBRATE => parse_vibrate_args_with_limits(args, limits).map(|_| ()),
        TOOL_WAVE => parse_wave_args(args).map(|_| ()),
        TOOL_STOP => object(args, name).map(|_| ()),
        other => Err(format!("未知工具：{other}")),
    }
}

/// 执行一个玩具控制工具；返回模型可读的成功结果或错误文本。
pub fn execute_toy_tool(
    device: &dyn Device,
    name: &str,
    args: &Value,
    source: ControlSource,
) -> Result<Value, String> {
    execute_toy_tool_with_limits(device, name, args, ControlLimits::default(), source)
}

pub fn execute_toy_tool_with_limits(
    device: &dyn Device,
    name: &str,
    args: &Value,
    limits: ControlLimits,
    source: ControlSource,
) -> Result<Value, String> {
    match name {
        TOOL_VIBRATE => tool_vibrate(device, args, limits, source),
        TOOL_WAVE => tool_wave(device, args, source),
        TOOL_STOP => tool_stop(device, source),
        TOOL_GET_STATUS => tool_get_status(device),
        other => Err(format!("未知工具：{other}")),
    }
}

/// 可复用的玩具工具注册表：内置主模型 function calling 与 MCP 接口共用同一份工具规格、定义与调度。
#[derive(Clone, Copy, Debug, Default)]
pub struct ToyToolRegistry;

pub fn toy_tool_registry() -> ToyToolRegistry {
    ToyToolRegistry
}

impl ToyToolRegistry {
    pub fn specs(&self) -> Vec<ToolSpec> {
        toy_tool_specs()
    }

    pub fn definitions(&self) -> Vec<Value> {
        self.specs()
            .into_iter()
            .map(|spec| {
                json!({
                    "type": "function",
                    "function": {
                        "name": spec.name,
                        "description": spec.description,
                        "parameters": spec.input_schema,
                    }
                })
            })
            .collect()
    }

    /// MCP `tools/list` 使用的工具描述（`inputSchema` 驼峰字段）。
    pub fn mcp_tools(&self) -> Vec<Value> {
        self.specs()
            .into_iter()
            .map(|spec| {
                json!({
                    "name": spec.name,
                    "description": spec.description,
                    "inputSchema": spec.input_schema,
                })
            })
            .collect()
    }

    pub fn has_tool(&self, name: &str) -> bool {
        self.specs().iter().any(|spec| spec.name == name)
    }

    pub fn execute(
        &self,
        device: &dyn Device,
        name: &str,
        args: &Value,
        source: ControlSource,
    ) -> Result<Value, String> {
        execute_toy_tool(device, name, args, source)
    }
}

pub use test_support::{DeviceCall, RecordingDevice};

pub mod test_support {
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Mutex;

    #[derive(Clone, Debug, PartialEq)]
    pub enum DeviceCall {
        Vibrate(i64),
        Wave(Vec<(f64, f64)>, bool),
        Stop,
        Status,
    }

    /// 测试用记录型假设备：记录调用并可模拟未连接与 BLE 写入失败。
    pub struct RecordingDevice {
        connected: AtomicBool,
        calls: Mutex<Vec<DeviceCall>>,
        failure: Mutex<Option<String>>,
        status_value: Mutex<Value>,
        last_source: Mutex<Option<ControlSource>>,
    }

    impl Default for RecordingDevice {
        fn default() -> Self {
            Self::new()
        }
    }

    impl RecordingDevice {
        pub fn new() -> Self {
            RecordingDevice {
                connected: AtomicBool::new(true),
                calls: Mutex::new(Vec::new()),
                failure: Mutex::new(None),
                last_source: Mutex::new(None),
                status_value: Mutex::new(json!({
                    "connected": true,
                    "battery": 80,
                    "running": false,
                    "mode": 1,
                    "heating": false,
                    "wave": Value::Null,
                    "sound_on": false
                })),
            }
        }

        pub fn set_connected(&self, connected: bool) {
            self.connected.store(connected, Ordering::SeqCst);
        }

        pub fn set_failure(&self, failure: Option<&str>) {
            *self.failure.lock().unwrap() = failure.map(str::to_string);
        }

        pub fn calls(&self) -> Vec<DeviceCall> {
            self.calls.lock().unwrap().clone()
        }

        pub fn last_source(&self) -> Option<ControlSource> {
            *self.last_source.lock().unwrap()
        }

        fn maybe_fail(&self) -> Result<(), String> {
            match self.failure.lock().unwrap().clone() {
                Some(message) => Err(message),
                None => Ok(()),
            }
        }
    }

    impl Device for RecordingDevice {
        fn kind(&self) -> crate::device::DeviceKind {
            crate::device::DeviceKind::TfRock
        }

        fn capabilities(&self) -> DeviceCapabilities {
            DeviceCapabilities::tfrock()
        }

        fn is_connected(&self) -> bool {
            self.connected.load(Ordering::SeqCst)
        }

        fn execute(&self, source: ControlSource, action: DeviceAction) -> Result<(), String> {
            *self.last_source.lock().unwrap() = Some(source);
            match action {
                DeviceAction::Vibrate { level } => {
                    self.calls.lock().unwrap().push(DeviceCall::Vibrate(level as i64));
                }
                DeviceAction::SetLevels { levels } => {
                    // 与单通道 TF-ROCK 的映射保持一致：取震动槽位并四舍五入到 0..=50。
                    let level = ((levels[crate::device::CH_VIBE_A] as f64) * 50.0 / 100.0).round() as i64;
                    self.calls.lock().unwrap().push(DeviceCall::Vibrate(level));
                }
                DeviceAction::Wave { steps, loop_ } => {
                    self.calls.lock().unwrap().push(DeviceCall::Wave(
                        steps
                            .iter()
                            .map(|step| (step.strength, step.seconds))
                            .collect(),
                        loop_,
                    ));
                }
                DeviceAction::Stop => {
                    self.calls.lock().unwrap().push(DeviceCall::Stop);
                }
                DeviceAction::SetPreset { .. } | DeviceAction::SetHeat { .. } => {
                    return Err("RecordingDevice 不支持该动作".into());
                }
            }
            self.maybe_fail()
        }

        fn status(&self) -> Result<Value, String> {
            self.calls.lock().unwrap().push(DeviceCall::Status);
            self.maybe_fail()?;
            Ok(self.status_value.lock().unwrap().clone())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tools::test_support::DeviceCall;

    fn connected_device() -> RecordingDevice {
        RecordingDevice::new()
    }

    #[test]
    fn registry_exposes_the_same_four_tools_for_function_calling_and_mcp() {
        let registry = toy_tool_registry();
        assert_eq!(registry.definitions().len(), 4);
        let mcp_tools = registry.mcp_tools();
        let names: Vec<&str> = mcp_tools
            .iter()
            .map(|tool| tool["name"].as_str().unwrap())
            .collect();
        assert_eq!(names, vec!["vibrate", "wave", "stop", "get_status"]);
        assert!(registry.has_tool("vibrate"));
        assert!(registry.has_tool("get_status"));
        assert!(!registry.has_tool("table_upsert"));
        assert!(!registry.has_tool("mode"));
        assert!(!registry.has_tool("heat"));

        let device = RecordingDevice::new();
        registry
            .execute(&device, "vibrate", &json!({"level": 30}), ControlSource::Ai)
            .unwrap();
        registry
            .execute(&device, "stop", &json!({}), ControlSource::Ai)
            .unwrap();
        assert_eq!(
            device.calls(),
            vec![            DeviceCall::Vibrate(15), DeviceCall::Stop]
        );
        assert_eq!(device.last_source(), Some(ControlSource::Ai));
        let err = registry
            .execute(&device, "table_read", &json!({}), ControlSource::Ai)
            .unwrap_err();
        assert!(err.contains("未知工具"));
    }

    #[test]
    fn tool_definitions_expose_only_the_four_toy_controls() {
        let specs = toy_tool_specs();
        assert_eq!(
            specs.iter().map(|spec| spec.name).collect::<Vec<_>>(),
            vec!["vibrate", "wave", "stop", "get_status"]
        );
        let defs = toy_tool_definitions();
        let names: Vec<&str> = defs
            .iter()
            .map(|def| def["function"]["name"].as_str().unwrap())
            .collect();
        assert_eq!(names, vec!["vibrate", "wave", "stop", "get_status"]);
        assert!(defs.iter().all(|def| def["type"] == "function"));
        let vibrate = &defs[0]["function"]["parameters"]["properties"]["level"];
        assert_eq!(vibrate["type"], "integer");
        assert_eq!(vibrate["minimum"], 25);
        assert_eq!(vibrate["maximum"], 100);
        let vibrate_seconds = &defs[0]["function"]["parameters"]["properties"]["seconds"];
        assert_eq!(vibrate_seconds["type"], "number");
        assert_eq!(vibrate_seconds["minimum"].as_f64(), Some(30.0));
        let wave = &defs[1]["function"]["parameters"]["properties"];
        assert_eq!(wave["steps"]["items"]["properties"]["strength"]["maximum"], 100);
        assert_eq!(
            wave["steps"]["items"]["properties"]["seconds"]["exclusiveMinimum"],
            0
        );
        assert_eq!(wave["loop"]["type"], "boolean");
        for def in &defs {
            let name = def["function"]["name"].as_str().unwrap();
            assert!(
                !matches!(
                    name,
                    "table_upsert" | "table_delete" | "table_list" | "table_describe" | "table_read"
                ),
                "unexpected tool {name}"
            );
        }
    }

    #[test]
    fn vibrate_validates_level_integer_range_and_connection() {
        let device = connected_device();
        assert!(execute_toy_tool(&device, "vibrate", &json!({"level": 30}), ControlSource::Ai).is_ok());
        assert_eq!(device.calls(), vec![DeviceCall::Vibrate(15)]);

        let device = connected_device();
        for invalid in [
            json!({}),
            json!({"level": -1}),
            json!({"level": 101}),
            json!({"level": 10.5}),
            json!({"level": "10"}),
            json!({"level": true}),
        ] {
            let err = execute_toy_tool(&device, "vibrate", &invalid, ControlSource::Ai).unwrap_err();
            assert!(err.contains("level") && err.contains("25..100"), "{err}");
        }
        assert!(device.calls().is_empty());

        let device = connected_device();
        device.set_connected(false);
        let err = execute_toy_tool(&device, "vibrate", &json!({"level": 30}), ControlSource::Ai).unwrap_err();
        assert!(err.contains("设备未连接"), "{err}");
        assert!(device.calls().is_empty());
    }

    #[test]
    fn vibrate_seconds_maps_to_timed_wave_and_enforces_minimum_thirty() {
        let device = connected_device();
        let result = execute_toy_tool(
            &device,
            "vibrate",
            &json!({"level": 30, "seconds": 30}),
            ControlSource::Ai,
        )
        .unwrap();
        assert_eq!(result["ok"], true);
        assert_eq!(result["seconds"], 30.0);
        assert_eq!(
            device.calls(),
            vec![DeviceCall::Wave(vec![(30.0, 30.0)], false)]
        );
        assert_eq!(device.last_source(), Some(ControlSource::Ai));

        for invalid in [
            json!({"level": 30, "seconds": 5}),
            json!({"level": 30, "seconds": 0}),
            json!({"level": 30, "seconds": "15"}),
            json!({"level": 30, "seconds": -1}),
        ] {
            let device = connected_device();
            let err = execute_toy_tool(&device, "vibrate", &invalid, ControlSource::Ai).unwrap_err();
            assert!(err.contains("seconds") && err.contains("30"), "{err}");
            assert!(device.calls().is_empty());
        }

        assert!(validate_toy_tool("vibrate", &json!({"level": 30, "seconds": 30})).is_ok());
        assert!(validate_toy_tool("wave", &json!({"steps": [{"strength": 30, "seconds": 5}], "loop": false})).is_ok());
        assert!(is_control_tool("vibrate"));
        assert!(is_control_tool("wave"));
        assert!(is_control_tool("stop"));
        assert!(!is_control_tool("get_status"));
    }

    #[test]
    fn wave_shares_parser_validation_and_loop_defaults_false() {
        let device = connected_device();
        let result = execute_toy_tool(
            &device,
            "wave",
            &json!({"steps": [{"strength": 40, "seconds": 2}, {"strength": 80.5, "seconds": 0.5}], "loop": true}),
            ControlSource::Ai,
        )
        .unwrap();
        assert_eq!(result["ok"], true);
        assert_eq!(result["steps"], 2);
        assert_eq!(result["loop"], true);
        assert_eq!(
            device.calls(),
            vec![DeviceCall::Wave(vec![(40.0, 2.0), (80.5, 0.5)], true)]
        );
        assert_eq!(device.last_source(), Some(ControlSource::Ai));

        let device = connected_device();
        execute_toy_tool(&device, "wave", &json!({"steps": [{"strength": 30, "seconds": 1}]}), ControlSource::Ai)
            .unwrap();
        assert_eq!(
            device.calls(),
            vec![DeviceCall::Wave(vec![(30.0, 1.0)], false)]
        );

        for (args, expected) in [
            (json!({}), "steps"),
            (json!({"steps": []}), "steps"),
            (json!({"steps": [{"strength": 101, "seconds": 1}]}), "strength"),
            (json!({"steps": [{"strength": 10, "seconds": 0}]}), "seconds"),
            (json!({"steps": [{"strength": 10, "seconds": 1}], "loop": "yes"}), "loop"),
        ] {
            let device = connected_device();
            let err = execute_toy_tool(&device, "wave", &args, ControlSource::Ai).unwrap_err();
            assert!(err.contains(expected), "{expected} not in {err}");
            assert!(device.calls().is_empty());
        }

        let device = connected_device();
        device.set_connected(false);
        let err = execute_toy_tool(
            &device,
            "wave",
            &json!({"steps": [{"strength": 10, "seconds": 1}], "loop": false}),
            ControlSource::Ai,
        )
        .unwrap_err();
        assert!(err.contains("设备未连接"), "{err}");
        assert!(device.calls().is_empty());
    }

    #[test]
    fn stop_is_idempotent_and_succeeds_when_disconnected() {
        let device = connected_device();
        execute_toy_tool(&device, "stop", &json!({}), ControlSource::Ai).unwrap();
        execute_toy_tool(&device, "stop", &json!({}), ControlSource::Ai).unwrap();
        assert_eq!(device.calls(), vec![DeviceCall::Stop, DeviceCall::Stop]);

        let device = connected_device();
        device.set_connected(false);
        let result = execute_toy_tool(&device, "stop", &json!({}), ControlSource::Ai).unwrap();
        assert_eq!(result["ok"], true);
        assert_eq!(device.calls(), vec![DeviceCall::Stop]);
    }

    #[test]
    fn get_status_reports_disconnected_without_error_and_connected_status_from_device() {
        let device = connected_device();
        device.set_connected(false);
        let status = execute_toy_tool(&device, "get_status", &json!({}), ControlSource::Ai).unwrap();
        assert_eq!(status["connected"], false);
        assert!(device.calls().is_empty());

        let device = connected_device();
        let status = execute_toy_tool(&device, "get_status", &json!({}), ControlSource::Ai).unwrap();
        assert_eq!(status["connected"], true);
        assert_eq!(status["battery"], 80);
        assert_eq!(device.calls(), vec![DeviceCall::Status]);
    }

    #[test]
    fn device_failures_unknown_tools_and_bad_arguments_return_readable_errors() {
        let device = connected_device();
        device.set_failure(Some("BLE 写入失败：GATT 写入超时"));
        let err = execute_toy_tool(&device, "vibrate", &json!({"level": 30}), ControlSource::Ai).unwrap_err();
        assert!(err.contains("BLE 写入失败"), "{err}");
        let err = execute_toy_tool(&device, "get_status", &json!({}), ControlSource::Ai).unwrap_err();
        assert!(err.contains("BLE 写入失败"), "{err}");

        let err = execute_toy_tool(&connected_device(), "table_upsert", &json!({}), ControlSource::Ai).unwrap_err();
        assert!(err.contains("未知工具") && err.contains("table_upsert"), "{err}");

        let err = parse_tool_arguments("{not json").unwrap_err();
        assert!(err.contains("JSON"), "{err}");
        let err = parse_tool_arguments("[1,2]").unwrap_err();
        assert!(err.contains("对象"), "{err}");
        assert_eq!(parse_tool_arguments("  ").unwrap(), json!({}));
    }

    #[test]
    fn tools_forward_control_source_to_device() {
        let device = connected_device();
        execute_toy_tool(
            &device,
            "vibrate",
            &json!({"level": 30, "seconds": 30}),
            ControlSource::Ai,
        )
        .unwrap();
        assert_eq!(device.last_source(), Some(ControlSource::Ai));

        execute_toy_tool(
            &device,
            "wave",
            &json!({"steps": [{"strength": 10, "seconds": 1}]}),
            ControlSource::Interface,
        )
        .unwrap();
        assert_eq!(device.last_source(), Some(ControlSource::Interface));
    }
}
