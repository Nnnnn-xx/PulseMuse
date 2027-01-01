//! MCP Streamable HTTP（无状态 JSON-RPC 2.0）的编解码与请求处理。
//!
//! 仅暴露共享工具层中的四个玩具控制工具：vibrate / wave / stop / get_status。
//! 不提供 session、SSE 或服务端推送；通知返回 202 空响应。

use serde_json::{json, Value};

use pulsemuse_core::device::{ControlSource, Device};
use pulsemuse_core::tools::toy_tool_registry;

pub const SERVER_NAME: &str = "tfrock-control";
pub const SERVER_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const DEFAULT_PROTOCOL_VERSION: &str = "2025-03-26";

pub const ERR_PARSE: i64 = -32700;
pub const ERR_INVALID_REQUEST: i64 = -32600;
pub const ERR_METHOD_NOT_FOUND: i64 = -32601;
pub const ERR_INVALID_PARAMS: i64 = -32602;

/// HTTP 层要返回的 MCP 响应：`body` 为 `None` 表示空响应体（通知 202）。
#[derive(Clone, Debug, PartialEq)]
pub struct McpReply {
    pub status: u16,
    pub body: Option<Value>,
}

impl McpReply {
    fn result(id: Value, result: Value) -> Self {
        McpReply {
            status: 200,
            body: Some(result_response(id, result)),
        }
    }

    fn error(id: Value, code: i64, message: &str) -> Self {
        McpReply {
            status: 200,
            body: Some(error_response(id, code, message)),
        }
    }

    fn notification() -> Self {
        McpReply {
            status: 202,
            body: None,
        }
    }
}

/// JSON 解析失败时返回的 JSON-RPC 错误响应体（HTTP 400）。
pub fn parse_error_response(message: &str) -> Value {
    error_response(Value::Null, ERR_PARSE, message)
}

pub fn error_response(id: Value, code: i64, message: &str) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "error": {"code": code, "message": message}
    })
}

pub fn result_response(id: Value, result: Value) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "result": result
    })
}

/// 解码后的 JSON-RPC 请求（有 id 需要响应，无 id 为通知）。
#[derive(Clone, Debug, PartialEq)]
pub struct RpcRequest {
    pub id: Value,
    pub method: String,
    pub params: Value,
}

#[derive(Clone, Debug, PartialEq)]
pub enum DecodeOutcome {
    Request(RpcRequest),
    Notification,
    Invalid { id: Value, error: RpcError },
}

#[derive(Clone, Debug, PartialEq)]
pub struct RpcError {
    pub code: i64,
    pub message: String,
}

impl RpcError {
    pub fn new(code: i64, message: impl Into<String>) -> Self {
        RpcError {
            code,
            message: message.into(),
        }
    }
}

/// 校验 JSON-RPC 2.0 请求结构；无 `id` 字段的合法请求视为通知。
pub fn decode_request(value: &Value) -> DecodeOutcome {
    let Some(object) = value.as_object() else {
        return DecodeOutcome::Invalid {
            id: Value::Null,
            error: RpcError::new(ERR_INVALID_REQUEST, "请求必须是 JSON 对象"),
        };
    };
    let raw_id = object.get("id").cloned();
    let id_for_error = match &raw_id {
        Some(id @ (Value::String(_) | Value::Number(_) | Value::Null)) => id.clone(),
        _ => Value::Null,
    };
    if object.get("jsonrpc").and_then(Value::as_str) != Some("2.0") {
        return DecodeOutcome::Invalid {
            id: id_for_error,
            error: RpcError::new(ERR_INVALID_REQUEST, "jsonrpc 必须是 \"2.0\""),
        };
    }
    let Some(method) = object
        .get("method")
        .and_then(Value::as_str)
        .filter(|method| !method.trim().is_empty())
    else {
        return DecodeOutcome::Invalid {
            id: id_for_error,
            error: RpcError::new(ERR_INVALID_REQUEST, "method 必须是非空字符串"),
        };
    };
    let params = object.get("params").cloned().unwrap_or_else(|| json!({}));
    match raw_id {
        None => DecodeOutcome::Notification,
        Some(id) if matches!(id, Value::String(_) | Value::Number(_) | Value::Null) => {
            DecodeOutcome::Request(RpcRequest {
                id,
                method: method.to_string(),
                params,
            })
        }
        Some(_) => DecodeOutcome::Invalid {
            id: Value::Null,
            error: RpcError::new(ERR_INVALID_REQUEST, "id 必须是字符串、数字或 null"),
        },
    }
}

fn params_object<'a>(params: &'a Value, method: &str) -> Result<&'a serde_json::Map<String, Value>, RpcError> {
    params
        .as_object()
        .ok_or_else(|| RpcError::new(ERR_INVALID_PARAMS, format!("{method} 的 params 必须是 JSON 对象")))
}

fn handle_initialize(params: &Value) -> Result<Value, RpcError> {
    let params = params_object(params, "initialize")?;
    let protocol_version = params
        .get("protocolVersion")
        .and_then(Value::as_str)
        .filter(|version| !version.trim().is_empty())
        .unwrap_or(DEFAULT_PROTOCOL_VERSION);
    Ok(json!({
        "protocolVersion": protocol_version,
        "capabilities": {"tools": {"listChanged": false}},
        "serverInfo": {"name": SERVER_NAME, "version": SERVER_VERSION}
    }))
}

fn handle_tools_list() -> Value {
    json!({"tools": toy_tool_registry().mcp_tools()})
}

fn handle_tools_call(device: &dyn Device, params: &Value) -> Result<Value, RpcError> {
    let params = params_object(params, "tools/call")?;
    let Some(name) = params
        .get("name")
        .and_then(Value::as_str)
        .filter(|name| !name.trim().is_empty())
    else {
        return Err(RpcError::new(ERR_INVALID_PARAMS, "tools/call 缺少 name 参数"));
    };
    let registry = toy_tool_registry();
    if !registry.has_tool(name) {
        return Err(RpcError::new(
            ERR_INVALID_PARAMS,
            format!("未知工具：{name}"),
        ));
    }
    let arguments = match params.get("arguments") {
        None | Some(Value::Null) => json!({}),
        Some(value @ Value::Object(_)) => value.clone(),
        Some(_) => {
            return Err(RpcError::new(
                ERR_INVALID_PARAMS,
                "tools/call 的 arguments 必须是 JSON 对象",
            ))
        }
    };
    let (text, is_error) = match registry.execute(device, name, &arguments, ControlSource::Interface)
    {
        Ok(value) => (
            serde_json::to_string(&value).unwrap_or_else(|_| "{\"ok\":true}".to_string()),
            false,
        ),
        Err(message) => (message, true),
    };
    Ok(json!({
        "content": [{"type": "text", "text": text}],
        "isError": is_error
    }))
}

fn handle_request(device: &dyn Device, request: &RpcRequest) -> McpReply {
    match request.method.as_str() {
        "initialize" => match handle_initialize(&request.params) {
            Ok(result) => McpReply::result(request.id.clone(), result),
            Err(error) => McpReply::error(request.id.clone(), error.code, &error.message),
        },
        "ping" => McpReply::result(request.id.clone(), json!({})),
        "tools/list" => McpReply::result(request.id.clone(), handle_tools_list()),
        "tools/call" => match handle_tools_call(device, &request.params) {
            Ok(result) => McpReply::result(request.id.clone(), result),
            Err(error) => McpReply::error(request.id.clone(), error.code, &error.message),
        },
        other => McpReply::error(
            request.id.clone(),
            ERR_METHOD_NOT_FOUND,
            &format!("未知方法：{other}"),
        ),
    }
}

/// 处理一条已解析的 JSON-RPC 消息。
pub fn handle_mcp_request(device: &dyn Device, payload: &Value) -> McpReply {
    match decode_request(payload) {
        DecodeOutcome::Notification => McpReply::notification(),
        DecodeOutcome::Invalid { id, error } => McpReply::error(id, error.code, &error.message),
        DecodeOutcome::Request(request) => handle_request(device, &request),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pulsemuse_core::tools::{DeviceCall, RecordingDevice};

    fn request(method: &str, params: Value) -> Value {
        json!({"jsonrpc": "2.0", "id": 1, "method": method, "params": params})
    }

    fn text_of(reply: &McpReply) -> Value {
        reply.body.clone().expect("response body")
    }

    #[test]
    fn decode_request_distinguishes_requests_notifications_and_invalid_messages() {
        assert_eq!(
            decode_request(&json!({"jsonrpc": "2.0", "id": "a", "method": "tools/list"})),
            DecodeOutcome::Request(RpcRequest {
                id: json!("a"),
                method: "tools/list".into(),
                params: json!({}),
            })
        );
        assert_eq!(
            decode_request(&json!({"jsonrpc": "2.0", "id": 7, "method": "initialize", "params": {"x": 1}})),
            DecodeOutcome::Request(RpcRequest {
                id: json!(7),
                method: "initialize".into(),
                params: json!({"x": 1}),
            })
        );
        assert_eq!(
            decode_request(&json!({"jsonrpc": "2.0", "method": "notifications/initialized"})),
            DecodeOutcome::Notification
        );

        match decode_request(&json!({"jsonrpc": "1.0", "id": 5, "method": "ping"})) {
            DecodeOutcome::Invalid { id, error } => {
                assert_eq!(id, json!(5));
                assert_eq!(error.code, ERR_INVALID_REQUEST);
            }
            other => panic!("unexpected {other:?}"),
        }
        match decode_request(&json!({"jsonrpc": "2.0", "id": 3})) {
            DecodeOutcome::Invalid { id, error } => {
                assert_eq!(id, json!(3));
                assert_eq!(error.code, ERR_INVALID_REQUEST);
            }
            other => panic!("unexpected {other:?}"),
        }
        match decode_request(&json!([1, 2, 3])) {
            DecodeOutcome::Invalid { id, error } => {
                assert_eq!(id, Value::Null);
                assert_eq!(error.code, ERR_INVALID_REQUEST);
            }
            other => panic!("unexpected {other:?}"),
        }
    }

    #[test]
    fn result_and_error_responses_use_json_rpc_2_envelope() {
        assert_eq!(
            result_response(json!(4), json!({"ok": true})),
            json!({"jsonrpc": "2.0", "id": 4, "result": {"ok": true}})
        );
        assert_eq!(
            error_response(json!("x"), ERR_METHOD_NOT_FOUND, "未知方法"),
            json!({
                "jsonrpc": "2.0",
                "id": "x",
                "error": {"code": -32601, "message": "未知方法"}
            })
        );
        assert_eq!(
            parse_error_response("bad"),
            json!({
                "jsonrpc": "2.0",
                "id": null,
                "error": {"code": -32700, "message": "bad"}
            })
        );
    }

    #[test]
    fn initialize_echoes_protocol_version_and_reports_server_info() {
        let device = RecordingDevice::new();
        let reply = handle_mcp_request(
            &device,
            &json!({
                "jsonrpc": "2.0",
                "id": 1,
                "method": "initialize",
                "params": {
                    "protocolVersion": "2024-11-05",
                    "capabilities": {},
                    "clientInfo": {"name": "client", "version": "1"}
                }
            }),
        );
        assert_eq!(reply.status, 200);
        let body = text_of(&reply);
        assert_eq!(body["jsonrpc"], "2.0");
        assert_eq!(body["id"], 1);
        assert_eq!(body["result"]["protocolVersion"], "2024-11-05");
        assert!(body["result"]["capabilities"]["tools"].is_object());
        assert_eq!(body["result"]["serverInfo"]["name"], SERVER_NAME);
        assert_eq!(body["result"]["serverInfo"]["version"], SERVER_VERSION);

        // 没有 protocolVersion 时使用服务端默认版本。
        let reply = handle_mcp_request(&device, &request("initialize", json!({})));
        assert_eq!(
            text_of(&reply)["result"]["protocolVersion"],
            DEFAULT_PROTOCOL_VERSION
        );
    }

    #[test]
    fn tools_list_only_contains_the_four_toy_tools_with_schemas() {
        let device = RecordingDevice::new();
        let reply = handle_mcp_request(&device, &request("tools/list", json!({})));
        assert_eq!(reply.status, 200);
        let body = text_of(&reply);
        let tools = body["result"]["tools"].as_array().unwrap();
        let names: Vec<&str> = tools.iter().map(|tool| tool["name"].as_str().unwrap()).collect();
        assert_eq!(names, vec!["vibrate", "wave", "stop", "get_status"]);
        let vibrate = &tools[0]["inputSchema"]["properties"]["level"];
        assert_eq!(vibrate["type"], "integer");
        assert_eq!(vibrate["minimum"], 25);
        assert_eq!(vibrate["maximum"], 100);
        let wave = &tools[1]["inputSchema"]["properties"];
        assert_eq!(wave["steps"]["items"]["properties"]["strength"]["maximum"], 100);
        assert_eq!(wave["steps"]["items"]["properties"]["seconds"]["exclusiveMinimum"], 0);
        assert_eq!(wave["loop"]["type"], "boolean");
        for tool in tools {
            assert!(tool["inputSchema"]["type"] == "object");
            assert!(tool["description"].as_str().is_some_and(|d| !d.is_empty()));
            let name = tool["name"].as_str().unwrap();
            assert!(
                !matches!(
                    name,
                    "table_list" | "table_describe" | "table_read" | "table_upsert" | "table_delete"
                ),
                "memory tool leaked: {name}"
            );
            assert!(!matches!(name, "mode" | "heat" | "service" | "config"));
        }
    }

    #[test]
    fn notifications_return_202_and_unsupported_methods_return_json_rpc_errors() {
        let device = RecordingDevice::new();
        let notification = handle_mcp_request(
            &device,
            &json!({"jsonrpc": "2.0", "method": "notifications/initialized"}),
        );
        assert_eq!(notification.status, 202);
        assert!(notification.body.is_none());

        let unknown = handle_mcp_request(&device, &request("resources/list", json!({})));
        assert_eq!(unknown.status, 200);
        let body = text_of(&unknown);
        assert_eq!(body["error"]["code"], ERR_METHOD_NOT_FOUND);
        assert_eq!(body["id"], 1);

        let invalid = handle_mcp_request(&device, &json!({"jsonrpc": "2.0", "id": 9}));
        assert_eq!(text_of(&invalid)["error"]["code"], ERR_INVALID_REQUEST);
    }

    #[test]
    fn tools_call_runs_shared_dispatcher_and_returns_content_with_is_error() {
        let device = RecordingDevice::new();
        let reply = handle_mcp_request(
            &device,
            &request("tools/call", json!({"name": "vibrate", "arguments": {"level": 30}})),
        );
        assert_eq!(reply.status, 200);
        let body = text_of(&reply);
        assert_eq!(body["result"]["isError"], false);
        assert_eq!(body["result"]["content"][0]["type"], "text");
        let text: Value =
            serde_json::from_str(body["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
        assert_eq!(text["ok"], true);
        assert_eq!(text["action"], "vibrate");
        assert_eq!(text["level"], 30);
        assert_eq!(device.calls(), vec![DeviceCall::Vibrate(15)]);

        let reply = handle_mcp_request(
            &device,
            &request(
                "tools/call",
                json!({"name": "wave", "arguments": {"steps": [{"strength": 40, "seconds": 2}], "loop": true}}),
            ),
        );
        assert_eq!(text_of(&reply)["result"]["isError"], false);
        assert_eq!(
            device.calls().last(),
            Some(&DeviceCall::Wave(vec![(40.0, 2.0)], true))
        );

        let reply = handle_mcp_request(
            &device,
            &request("tools/call", json!({"name": "stop", "arguments": {}})),
        );
        assert_eq!(text_of(&reply)["result"]["isError"], false);
        assert_eq!(device.calls().last(), Some(&DeviceCall::Stop));

        let reply = handle_mcp_request(
            &device,
            &request("tools/call", json!({"name": "get_status"})),
        );
        let body = text_of(&reply);
        assert_eq!(body["result"]["isError"], false);
        let status: Value =
            serde_json::from_str(body["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
        assert_eq!(status["connected"], true);
        assert_eq!(device.calls().last(), Some(&DeviceCall::Status));

        // 参数校验失败与设备错误返回 isError=true 的 MCP 工具结果，而不是 JSON-RPC 错误。
        let bad = handle_mcp_request(
            &device,
            &request("tools/call", json!({"name": "vibrate", "arguments": {"level": 101}})),
        );
        let body = text_of(&bad);
        assert!(body.get("result").is_some());
        assert_eq!(body["result"]["isError"], true);
        assert!(body["result"]["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("25..100"));

        device.set_connected(false);
        let before = device.calls().len();
        let disconnected = handle_mcp_request(
            &device,
            &request("tools/call", json!({"name": "vibrate", "arguments": {"level": 30}})),
        );
        let body = text_of(&disconnected);
        assert_eq!(body["result"]["isError"], true);
        assert!(body["result"]["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("设备未连接"));
        assert_eq!(device.calls().len(), before);

        let status = handle_mcp_request(
            &device,
            &request("tools/call", json!({"name": "get_status", "arguments": {}})),
        );
        let body = text_of(&status);
        assert_eq!(body["result"]["isError"], false);
        let status: Value =
            serde_json::from_str(body["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
        assert_eq!(status["connected"], false);

        device.set_failure(Some("BLE 写入失败"));
        let failed = handle_mcp_request(
            &device,
            &request("tools/call", json!({"name": "stop", "arguments": {}})),
        );
        assert_eq!(text_of(&failed)["result"]["isError"], true);
        assert!(text_of(&failed)["result"]["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("BLE 写入失败"));
    }

    #[test]
    fn tools_call_rejects_unknown_tools_and_bad_arguments_as_json_rpc_errors() {
        let device = RecordingDevice::new();
        let unknown = handle_mcp_request(
            &device,
            &request("tools/call", json!({"name": "table_upsert", "arguments": {}})),
        );
        let body = text_of(&unknown);
        assert_eq!(body["error"]["code"], ERR_INVALID_PARAMS);
        assert!(body["error"]["message"].as_str().unwrap().contains("table_upsert"));
        assert!(body.get("result").is_none());
        assert!(device.calls().is_empty());

        let missing_name = handle_mcp_request(&device, &request("tools/call", json!({})));
        assert_eq!(text_of(&missing_name)["error"]["code"], ERR_INVALID_PARAMS);

        let bad_args = handle_mcp_request(
            &device,
            &request("tools/call", json!({"name": "stop", "arguments": []})),
        );
        assert_eq!(text_of(&bad_args)["error"]["code"], ERR_INVALID_PARAMS);

        let bad_params = handle_mcp_request(&device, &request("tools/call", json!("stop")));
        assert_eq!(text_of(&bad_params)["error"]["code"], ERR_INVALID_PARAMS);
        assert!(device.calls().is_empty());
    }
}
