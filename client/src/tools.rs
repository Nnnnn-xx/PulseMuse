use serde_json::{json, Value};

use crate::controller::Controller;
use crate::wave::{self, WaveStep};

/// 主模型与 MCP 共用的设备控制接缝。
///
/// 生产使用 `Controller` 适配器，测试使用记录型假设备。
/// 方法语义与现有手动控制保持一致：`vibrate` 会取消正在播放的波形，
/// `wave` 会关闭声音共鸣模式，`stop` 停止波形/关闭声音共鸣模式。
pub trait DeviceControl: Send + Sync {
    fn is_connected(&self) -> bool;
    fn vibrate(&self, level: i64) -> Result<(), String>;
    fn wave(&self, steps: Vec<WaveStep>, loop_flag: bool) -> Result<(), String>;
    fn stop(&self) -> Result<(), String>;
    fn status(&self) -> Result<Value, String>;
}

/// 生产适配器：把工具层调用委托给现有设备控制器。
impl DeviceControl for Controller {
    fn is_connected(&self) -> bool {
        Controller::is_connected(self)
    }

    fn vibrate(&self, level: i64) -> Result<(), String> {
        Controller::vibrate(self, level).map(|_| ())
    }

    fn wave(&self, steps: Vec<WaveStep>, loop_flag: bool) -> Result<(), String> {
        Controller::start_wave_steps(self, steps, loop_flag).map(|_| ())
    }

    fn stop(&self) -> Result<(), String> {
        Controller::stop(self).map(|_| ())
    }

    fn status(&self) -> Result<Value, String> {
        self.api_status()
    }
}

/// 没有注入设备时的占位实现（仅用于不触碰设备的构造路径）。
pub struct UnavailableDevice;

impl DeviceControl for UnavailableDevice {
    fn is_connected(&self) -> bool {
        false
    }

    fn vibrate(&self, _level: i64) -> Result<(), String> {
        Err("设备未连接".into())
    }

    fn wave(&self, _steps: Vec<WaveStep>, _loop_flag: bool) -> Result<(), String> {
        Err("设备未连接".into())
    }

    fn stop(&self) -> Result<(), String> {
        Ok(())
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

/// 玩具控制工具规格（仅 vibrate / wave / stop / get_status，不暴露写表、预设模式、加热或服务配置）。
pub fn toy_tool_specs() -> Vec<ToolSpec> {
    vec![
        ToolSpec {
            name: TOOL_VIBRATE,
            description: "以指定强度震动，会取消当前正在播放的波形。建议始终传入 seconds（至少 10 秒），避免用户还没读完回复震动就结束；省略 seconds 则持续震动直到 stop。仅在亲密/性爱情欲张力场景配合剧情时使用。",
            input_schema: json!({
                "type": "object",
                "properties": {
                    "level": {
                        "type": "integer",
                        "minimum": 0,
                        "maximum": 50,
                        "description": "震动强度 0..50；约 10-20 轻度、25-35 中等、40-50 强烈。"
                    },
                    "seconds": {
                        "type": "number",
                        "minimum": 10,
                        "description": "可选，震动持续秒数（至少 10 秒）；省略则持续震动直到 stop。"
                    }
                },
                "required": ["level"],
                "additionalProperties": false
            }),
        },
        ToolSpec {
            name: TOOL_WAVE,
            description: "播放按节奏变化的波形。前戏/缓慢阶段可用较长较低强度并循环；高潮/急切阶段用更短更强且非循环。播放波形会关闭声音共鸣模式。",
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
    toy_tool_registry().definitions()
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

fn require_connected(device: &dyn DeviceControl, tool: &str) -> Result<(), String> {
    if device.is_connected() {
        Ok(())
    } else {
        Err(format!("设备未连接，无法执行 {tool}"))
    }
}

pub fn parse_vibrate_args(args: &Value) -> Result<(i64, Option<f64>), String> {
    let obj = object(args, TOOL_VIBRATE)?;
    let level = match obj.get("level").and_then(Value::as_i64) {
        Some(level) if (0..=50).contains(&level) => level,
        _ => return Err("vibrate 的 level 必须是 0..50 的整数".into()),
    };
    let seconds = match obj.get("seconds") {
        None | Some(Value::Null) => None,
        Some(Value::Number(number)) => {
            let value = number
                .as_f64()
                .filter(|value| value.is_finite() && *value >= 10.0)
                .ok_or_else(|| "vibrate 的 seconds 必须是 >= 10 的数字".to_string())?;
            Some(value)
        }
        Some(_) => return Err("vibrate 的 seconds 必须是 >= 10 的数字".into()),
    };
    Ok((level, seconds))
}

pub fn timed_vibrate_step(level: i64, seconds: f64) -> WaveStep {
    WaveStep {
        strength: level as f64 * 2.0,
        seconds,
    }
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

fn tool_vibrate(device: &dyn DeviceControl, args: &Value) -> Result<Value, String> {
    let (level, seconds) = parse_vibrate_args(args)?;
    require_connected(device, TOOL_VIBRATE)?;
    if let Some(seconds) = seconds {
        // 定时震动复用波形单步：level 0..50 映射到 strength 0..100，结束后自动停止。
        device.wave(vec![timed_vibrate_step(level, seconds)], false)?;
        Ok(json!({
            "ok": true,
            "action": TOOL_VIBRATE,
            "level": level,
            "seconds": seconds
        }))
    } else {
        device.vibrate(level)?;
        Ok(json!({"ok": true, "action": TOOL_VIBRATE, "level": level}))
    }
}

fn tool_wave(device: &dyn DeviceControl, args: &Value) -> Result<Value, String> {
    let (steps, loop_flag) = parse_wave_args(args)?;
    require_connected(device, TOOL_WAVE)?;
    device.wave(steps.clone(), loop_flag)?;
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

fn tool_stop(device: &dyn DeviceControl) -> Result<Value, String> {
    // stop 是幂等的安全操作：设备未连接时也调用控制器停止（控制器本身会安全处理），
    // 与“场景结束务必停止”的要求一致。
    device.stop()?;
    Ok(json!({"ok": true, "action": TOOL_STOP}))
}

fn tool_get_status(device: &dyn DeviceControl) -> Result<Value, String> {
    // get_status 的用途就是查看连接状态，未连接时返回 connected=false 而不是工具错误。
    if !device.is_connected() {
        return Ok(json!({"connected": false}));
    }
    let status = device.status()?;
    Ok(status)
}

/// 主模型在回复显示前只校验并排队这些会产生震动的工具；`get_status` 仍立即执行。
pub fn is_deferred_control_tool(name: &str) -> bool {
    matches!(name, TOOL_VIBRATE | TOOL_WAVE | TOOL_STOP)
}

/// 校验玩具工具参数但不触碰设备；用于主模型延迟执行前先返回可读参数错误。
pub fn validate_toy_tool(name: &str, args: &Value) -> Result<(), String> {
    match name {
        TOOL_VIBRATE => parse_vibrate_args(args).map(|_| ()),
        TOOL_WAVE => parse_wave_args(args).map(|_| ()),
        TOOL_STOP => object(args, name).map(|_| ()),
        other => Err(format!("未知工具：{other}")),
    }
}

/// 执行一个玩具控制工具；返回模型可读的成功结果或错误文本。
pub fn execute_toy_tool(
    device: &dyn DeviceControl,
    name: &str,
    args: &Value,
) -> Result<Value, String> {
    match name {
        TOOL_VIBRATE => tool_vibrate(device, args),
        TOOL_WAVE => tool_wave(device, args),
        TOOL_STOP => tool_stop(device),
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
        device: &dyn DeviceControl,
        name: &str,
        args: &Value,
    ) -> Result<Value, String> {
        execute_toy_tool(device, name, args)
    }
}

#[cfg(test)]
pub use test_support::{DeviceCall, RecordingDevice};

#[cfg(test)]
mod test_support {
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

        fn maybe_fail(&self) -> Result<(), String> {
            match self.failure.lock().unwrap().clone() {
                Some(message) => Err(message),
                None => Ok(()),
            }
        }
    }

    impl DeviceControl for RecordingDevice {
        fn is_connected(&self) -> bool {
            self.connected.load(Ordering::SeqCst)
        }

        fn vibrate(&self, level: i64) -> Result<(), String> {
            self.calls.lock().unwrap().push(DeviceCall::Vibrate(level));
            self.maybe_fail()
        }

        fn wave(&self, steps: Vec<WaveStep>, loop_flag: bool) -> Result<(), String> {
            self.calls.lock().unwrap().push(DeviceCall::Wave(
                steps
                    .iter()
                    .map(|step| (step.strength, step.seconds))
                    .collect(),
                loop_flag,
            ));
            self.maybe_fail()
        }

        fn stop(&self) -> Result<(), String> {
            self.calls.lock().unwrap().push(DeviceCall::Stop);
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
            .execute(&device, "vibrate", &json!({"level": 12}))
            .unwrap();
        registry.execute(&device, "stop", &json!({})).unwrap();
        assert_eq!(
            device.calls(),
            vec![DeviceCall::Vibrate(12), DeviceCall::Stop]
        );
        let err = registry
            .execute(&device, "table_read", &json!({}))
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
        assert_eq!(vibrate["minimum"], 0);
        assert_eq!(vibrate["maximum"], 50);
        let vibrate_seconds = &defs[0]["function"]["parameters"]["properties"]["seconds"];
        assert_eq!(vibrate_seconds["type"], "number");
        assert_eq!(vibrate_seconds["minimum"], 10);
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
        assert!(execute_toy_tool(&device, "vibrate", &json!({"level": 30})).is_ok());
        assert_eq!(device.calls(), vec![DeviceCall::Vibrate(30)]);

        let device = connected_device();
        for invalid in [
            json!({}),
            json!({"level": -1}),
            json!({"level": 51}),
            json!({"level": 10.5}),
            json!({"level": "10"}),
            json!({"level": true}),
        ] {
            let err = execute_toy_tool(&device, "vibrate", &invalid).unwrap_err();
            assert!(err.contains("level") && err.contains("0..50"), "{err}");
        }
        assert!(device.calls().is_empty());

        let device = connected_device();
        device.set_connected(false);
        let err = execute_toy_tool(&device, "vibrate", &json!({"level": 10})).unwrap_err();
        assert!(err.contains("设备未连接"), "{err}");
        assert!(device.calls().is_empty());
    }

    #[test]
    fn vibrate_seconds_maps_to_timed_wave_and_enforces_minimum_ten() {
        let device = connected_device();
        let result = execute_toy_tool(
            &device,
            "vibrate",
            &json!({"level": 30, "seconds": 15}),
        )
        .unwrap();
        assert_eq!(result["ok"], true);
        assert_eq!(result["seconds"], 15.0);
        assert_eq!(
            device.calls(),
            vec![DeviceCall::Wave(vec![(60.0, 15.0)], false)]
        );

        for invalid in [
            json!({"level": 30, "seconds": 5}),
            json!({"level": 30, "seconds": 0}),
            json!({"level": 30, "seconds": "15"}),
            json!({"level": 30, "seconds": -1}),
        ] {
            let device = connected_device();
            let err = execute_toy_tool(&device, "vibrate", &invalid).unwrap_err();
            assert!(err.contains("seconds") && err.contains("10"), "{err}");
            assert!(device.calls().is_empty());
        }

        assert!(validate_toy_tool("vibrate", &json!({"level": 30, "seconds": 15})).is_ok());
        assert!(validate_toy_tool("wave", &json!({"steps": [{"strength": 30, "seconds": 5}], "loop": false})).is_ok());
        assert!(is_deferred_control_tool("vibrate"));
        assert!(is_deferred_control_tool("wave"));
        assert!(is_deferred_control_tool("stop"));
        assert!(!is_deferred_control_tool("get_status"));
    }

    #[test]
    fn wave_shares_parser_validation_and_loop_defaults_false() {
        let device = connected_device();
        let result = execute_toy_tool(
            &device,
            "wave",
            &json!({"steps": [{"strength": 40, "seconds": 2}, {"strength": 80.5, "seconds": 0.5}], "loop": true}),
        )
        .unwrap();
        assert_eq!(result["ok"], true);
        assert_eq!(result["steps"], 2);
        assert_eq!(result["loop"], true);
        assert_eq!(
            device.calls(),
            vec![DeviceCall::Wave(vec![(40.0, 2.0), (80.5, 0.5)], true)]
        );

        let device = connected_device();
        execute_toy_tool(&device, "wave", &json!({"steps": [{"strength": 30, "seconds": 1}]}))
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
            let err = execute_toy_tool(&device, "wave", &args).unwrap_err();
            assert!(err.contains(expected), "{expected} not in {err}");
            assert!(device.calls().is_empty());
        }

        let device = connected_device();
        device.set_connected(false);
        let err = execute_toy_tool(
            &device,
            "wave",
            &json!({"steps": [{"strength": 10, "seconds": 1}], "loop": false}),
        )
        .unwrap_err();
        assert!(err.contains("设备未连接"), "{err}");
        assert!(device.calls().is_empty());
    }

    #[test]
    fn stop_is_idempotent_and_succeeds_when_disconnected() {
        let device = connected_device();
        execute_toy_tool(&device, "stop", &json!({})).unwrap();
        execute_toy_tool(&device, "stop", &json!({})).unwrap();
        assert_eq!(device.calls(), vec![DeviceCall::Stop, DeviceCall::Stop]);

        let device = connected_device();
        device.set_connected(false);
        let result = execute_toy_tool(&device, "stop", &json!({})).unwrap();
        assert_eq!(result["ok"], true);
        assert_eq!(device.calls(), vec![DeviceCall::Stop]);
    }

    #[test]
    fn get_status_reports_disconnected_without_error_and_connected_status_from_device() {
        let device = connected_device();
        device.set_connected(false);
        let status = execute_toy_tool(&device, "get_status", &json!({})).unwrap();
        assert_eq!(status["connected"], false);
        assert!(device.calls().is_empty());

        let device = connected_device();
        let status = execute_toy_tool(&device, "get_status", &json!({})).unwrap();
        assert_eq!(status["connected"], true);
        assert_eq!(status["battery"], 80);
        assert_eq!(device.calls(), vec![DeviceCall::Status]);
    }

    #[test]
    fn device_failures_unknown_tools_and_bad_arguments_return_readable_errors() {
        let device = connected_device();
        device.set_failure(Some("BLE 写入失败：GATT 写入超时"));
        let err = execute_toy_tool(&device, "vibrate", &json!({"level": 20})).unwrap_err();
        assert!(err.contains("BLE 写入失败"), "{err}");
        let err = execute_toy_tool(&device, "get_status", &json!({})).unwrap_err();
        assert!(err.contains("BLE 写入失败"), "{err}");

        let err = execute_toy_tool(&connected_device(), "table_upsert", &json!({})).unwrap_err();
        assert!(err.contains("未知工具") && err.contains("table_upsert"), "{err}");

        let err = parse_tool_arguments("{not json").unwrap_err();
        assert!(err.contains("JSON"), "{err}");
        let err = parse_tool_arguments("[1,2]").unwrap_err();
        assert!(err.contains("对象"), "{err}");
        assert_eq!(parse_tool_arguments("  ").unwrap(), json!({}));
    }
}
