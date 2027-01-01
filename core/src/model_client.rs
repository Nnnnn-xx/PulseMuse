use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use futures::StreamExt;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ToolFunction {
    pub name: String,
    pub arguments: String,
}

fn function_type() -> String {
    "function".to_string()
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ToolCall {
    #[serde(default)]
    pub id: String,
    #[serde(rename = "type", default = "function_type")]
    pub kind: String,
    pub function: ToolFunction,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatMessage {
    pub role: String,
    pub content: String,
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub tool_calls: Vec<ToolCall>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub tool_call_id: Option<String>,
}

impl ChatMessage {
    pub fn new(role: impl Into<String>, content: impl Into<String>) -> Self {
        ChatMessage {
            role: role.into(),
            content: content.into(),
            tool_calls: Vec::new(),
            tool_call_id: None,
        }
    }

    pub fn system(content: impl Into<String>) -> Self {
        Self::new("system", content)
    }
}

/// 一次主模型（或未来记忆模型）聊天补全请求。
#[derive(Clone, Debug, PartialEq, Default)]
pub struct ChatRequest {
    pub base_url: String,
    pub model: String,
    pub api_key: String,
    pub messages: Vec<ChatMessage>,
    /// OpenAI function calling 工具定义；#3 为空，#4 起使用。
    pub tools: Vec<Value>,
    /// 可选思考强度：low / medium / high；None 表示不发送，使用服务端默认。
    pub reasoning_effort: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum StreamEvent {
    ContentDelta(String),
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct ChatResult {
    pub content: String,
    pub cancelled: bool,
    pub finish_reason: Option<String>,
    pub tool_calls: Vec<ToolCall>,
}

/// 模型客户端接缝：生产使用 OpenAI 兼容 HTTP/SSE，测试使用脚本化假模型。
pub trait ModelClient: Send + Sync {
    fn chat_stream(
        &self,
        request: ChatRequest,
        cancel: Arc<AtomicBool>,
        on_event: &mut (dyn FnMut(StreamEvent) + Send),
    ) -> Result<ChatResult, String>;
}

static TLS_PROVIDER: std::sync::Once = std::sync::Once::new();

#[allow(deprecated)] // ring provider 避免 aws-lc-rs 在 Windows 上的额外原生构建依赖
pub(crate) fn ensure_tls_provider() {
    TLS_PROVIDER.call_once(|| {
        let _ = rustls::crypto::ring::default_provider().install_default();
    });
}

/// Shared HTTP client builder. Android's rustls-platform-verifier 0.2.0 treats
/// transient PKIX/OCSP failures as a revoked certificate, so Android uses the
/// bundled Mozilla root set instead of the platform verifier.
pub(crate) fn http_client_builder() -> reqwest::ClientBuilder {
    let builder = reqwest::Client::builder();
    #[cfg(target_os = "android")]
    {
        let roots = webpki_root_certs::TLS_SERVER_ROOT_CERTS
            .iter()
            .filter_map(|der| reqwest::Certificate::from_der(der.as_ref()).ok());
        builder.tls_certs_only(roots)
    }
    #[cfg(not(target_os = "android"))]
    {
        builder
    }
}

#[derive(Default)]
pub struct HttpModelClient;

impl HttpModelClient {
    pub fn new() -> Self {
        ensure_tls_provider();
        HttpModelClient
    }
}

impl ModelClient for HttpModelClient {
    fn chat_stream(
        &self,
        request: ChatRequest,
        cancel: Arc<AtomicBool>,
        on_event: &mut (dyn FnMut(StreamEvent) + Send),
    ) -> Result<ChatResult, String> {
        ensure_tls_provider();
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|e| format!("初始化模型运行时失败：{e}"))?;
        runtime.block_on(http_chat_stream(request, cancel, on_event))
    }
}

pub fn chat_completions_url(base_url: &str) -> String {
    format!("{}/chat/completions", base_url.trim().trim_end_matches('/'))
}

pub fn models_url(base_url: &str) -> String {
    format!("{}/models", base_url.trim().trim_end_matches('/'))
}

fn model_id_from_item(item: &Value) -> Option<&str> {
    item.get("id")
        .and_then(Value::as_str)
        .or_else(|| item.get("name").and_then(Value::as_str))
        .or_else(|| item.as_str())
}

fn collect_models(items: &[Value], models: &mut Vec<String>) {
    for item in items {
        let Some(raw) = model_id_from_item(item) else {
            continue;
        };
        let id = raw.trim();
        if !id.is_empty() && !models.iter().any(|existing| existing == id) {
            models.push(id.to_string());
        }
    }
}

pub fn parse_models_response(body: &str) -> Result<Vec<String>, String> {
    let value: Value =
        serde_json::from_str(body).map_err(|e| format!("模型列表响应解析失败：{e}"))?;
    let mut models: Vec<String> = Vec::new();
    if let Some(data) = value.get("data").and_then(Value::as_array) {
        collect_models(data, &mut models);
    } else if let Some(data) = value.as_array() {
        collect_models(data, &mut models);
    } else if let Some(data) = value.get("models").and_then(Value::as_array) {
        collect_models(data, &mut models);
    }
    if models.is_empty() {
        return Err("供应商未返回可用模型".to_string());
    }
    models.sort_by_key(|model| model.to_lowercase());
    Ok(models)
}

pub fn fetch_models(base_url: &str, api_key: &str) -> Result<Vec<String>, String> {
    ensure_tls_provider();
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| format!("初始化模型运行时失败：{e}"))?;
    runtime.block_on(http_fetch_models(base_url, api_key))
}

async fn http_fetch_models(base_url: &str, api_key: &str) -> Result<Vec<String>, String> {
    let base_url = base_url.trim();
    if base_url.is_empty() {
        return Err("供应商 Base URL 不能为空".to_string());
    }
    let pin = crate::util::validate_models_fetch_url(base_url)?;
    let mut client_builder = http_client_builder()
        .timeout(Duration::from_secs(20))
        .redirect(reqwest::redirect::Policy::none());
    if let Some((host, addr)) = pin {
        // 固定已校验的公网解析结果，避免第二次解析被 DNS 重绑定到内网地址。
        client_builder = client_builder.resolve(&host, addr);
    }
    let client = client_builder
        .build()
        .map_err(|e| format!("初始化模型请求失败：{e}"))?;
    let mut builder = client
        .get(&models_url(base_url))
        .header(reqwest::header::ACCEPT, "application/json");
    if let Some(auth) = bearer_header(api_key) {
        builder = builder.header(reqwest::header::AUTHORIZATION, auth);
    }
    let response = builder
        .send()
        .await
        .map_err(|e| format!("获取模型列表失败：{}", describe_reqwest_error(&e)))?;
    let status = response.status();
    let text = response.text().await.unwrap_or_default();
    if !status.is_success() {
        return Err(api_error_message(status.as_u16(), &text));
    }
    parse_models_response(&text)
}

pub fn bearer_header(api_key: &str) -> Option<String> {
    let key = api_key.trim();
    if key.is_empty() {
        None
    } else {
        Some(format!("Bearer {key}"))
    }
}

pub fn build_request_body(request: &ChatRequest) -> Value {
    let mut body = json!({
        "model": request.model,
        "messages": request.messages,
        "stream": true,
    });
    if !request.tools.is_empty() {
        body["tools"] = Value::Array(request.tools.clone());
    }
    if let Some(effort) = request.reasoning_effort.as_deref() {
        let effort = effort.trim();
        if !effort.is_empty() {
            body["reasoning_effort"] = Value::String(effort.to_string());
        }
    }
    body
}

fn describe_reqwest_error(error: &reqwest::Error) -> String {
    let mut text = error.to_string();
    let mut source = std::error::Error::source(error);
    while let Some(cause) = source {
        let part = cause.to_string();
        if !part.is_empty() && !text.contains(&part) {
            text.push_str("：");
            text.push_str(&part);
        }
        source = cause.source();
    }
    text
}

fn truncate(text: &str, limit: usize) -> String {
    let mut out: String = text.chars().take(limit).collect();
    if text.chars().count() > limit {
        out.push('…');
    }
    out
}

fn error_detail_from_value(error: &Value) -> String {
    match error {
        Value::String(text) => truncate(text.trim(), 600),
        Value::Object(_) => error
            .get("message")
            .and_then(Value::as_str)
            .map(|text| truncate(text.trim(), 600))
            .unwrap_or_else(|| truncate(error.to_string().trim(), 600)),
        other => truncate(other.to_string().trim(), 600),
    }
}

pub fn extract_api_error(body: &str) -> String {
    if let Ok(value) = serde_json::from_str::<Value>(body) {
        if let Some(error) = value.get("error") {
            let detail = error_detail_from_value(error);
            if !detail.is_empty() {
                return detail;
            }
        }
        if let Some(message) = value.get("message").and_then(Value::as_str) {
            if !message.trim().is_empty() {
                return truncate(message.trim(), 600);
            }
        }
        if let Some(detail) = value.get("detail").and_then(Value::as_str) {
            if !detail.trim().is_empty() {
                return truncate(detail.trim(), 600);
            }
        }
    }
    let trimmed = body.trim();
    if trimmed.is_empty() {
        "服务端未返回错误详情".to_string()
    } else {
        truncate(trimmed, 600)
    }
}

pub fn is_context_length_error(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    [
        "context_length_exceeded",
        "context length",
        "maximum context",
        "max context",
        "too many tokens",
        "prompt is too long",
        "reduce the length",
        "上下文长度",
        "上下文超长",
        "超出上下文",
    ]
    .iter()
    .any(|pattern| lower.contains(pattern))
}

pub fn api_error_message(status: u16, body: &str) -> String {
    let detail = extract_api_error(body);
    if is_context_length_error(&detail) {
        format!(
            "模型上下文超长（HTTP {status}）：{detail}。请降低上下文预算或切换上下文更长的模型。"
        )
    } else {
        format!("模型接口请求失败（HTTP {status}）：{detail}")
    }
}

fn parse_sse_line(raw: &[u8]) -> Option<String> {
    let mut line = raw;
    if line.last() == Some(&b'\r') {
        line = &line[..line.len() - 1];
    }
    let text = String::from_utf8_lossy(line);
    let text = text.trim_start();
    let rest = text.strip_prefix("data:")?;
    Some(rest.trim_start().to_string())
}

/// 把字节流按行拆成 SSE `data:` 负载；允许 UTF-8 与行被网络分片切开。
pub struct SseParser {
    buffer: Vec<u8>,
}

impl SseParser {
    pub fn new() -> Self {
        SseParser { buffer: Vec::new() }
    }

    pub fn push_chunk(&mut self, chunk: &[u8]) -> Vec<String> {
        self.buffer.extend_from_slice(chunk);
        let mut payloads = Vec::new();
        while let Some(pos) = self.buffer.iter().position(|b| *b == b'\n') {
            let line: Vec<u8> = self.buffer.drain(..=pos).collect();
            if let Some(payload) = parse_sse_line(&line[..line.len() - 1]) {
                payloads.push(payload);
            }
        }
        payloads
    }

    pub fn finish(&mut self) -> Vec<String> {
        let rest = std::mem::take(&mut self.buffer);
        parse_sse_line(&rest).into_iter().collect()
    }
}

impl Default for SseParser {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Default)]
struct StreamAccumulator {
    content: String,
    finish_reason: Option<String>,
    saw_done: bool,
    saw_finish_reason: bool,
    cancelled: bool,
    tool_calls: BTreeMap<usize, ToolCall>,
}

impl StreamAccumulator {
    fn into_result(self) -> ChatResult {
        ChatResult {
            content: self.content,
            cancelled: self.cancelled,
            finish_reason: self.finish_reason,
            tool_calls: self.tool_calls.into_values().collect(),
        }
    }
}

fn apply_sse_payload(
    payload: &str,
    state: &mut StreamAccumulator,
    on_event: &mut dyn FnMut(StreamEvent),
) -> Result<(), String> {
    let payload = payload.trim();
    if payload.is_empty() {
        return Ok(());
    }
    if payload == "[DONE]" {
        state.saw_done = true;
        return Ok(());
    }
    let value: Value = serde_json::from_str(payload).map_err(|_| {
        format!(
            "流式响应解析失败：无法解析事件数据 {}",
            truncate(payload, 200)
        )
    })?;
    if let Some(error) = value.get("error") {
        let detail = error_detail_from_value(error);
        if is_context_length_error(&detail) {
            return Err(format!(
                "模型上下文超长：{detail}。请降低上下文预算或切换上下文更长的模型。"
            ));
        }
        return Err(format!("模型接口返回错误：{detail}"));
    }
    let Some(choices) = value.get("choices").and_then(Value::as_array) else {
        return Ok(());
    };
    for choice in choices {
        if let Some(delta) = choice.get("delta") {
            if let Some(text) = delta.get("content").and_then(Value::as_str) {
                if !text.is_empty() {
                    state.content.push_str(text);
                    on_event(StreamEvent::ContentDelta(text.to_string()));
                }
            }
            if let Some(tool_calls) = delta.get("tool_calls").and_then(Value::as_array) {
                for (position, item) in tool_calls.iter().enumerate() {
                    let index = item
                        .get("index")
                        .and_then(Value::as_u64)
                        .map(|n| n as usize)
                        .unwrap_or(position);
                    let entry = state.tool_calls.entry(index).or_insert_with(|| ToolCall {
                        id: String::new(),
                        kind: function_type(),
                        function: ToolFunction {
                            name: String::new(),
                            arguments: String::new(),
                        },
                    });
                    if let Some(id) = item.get("id").and_then(Value::as_str) {
                        if !id.is_empty() {
                            entry.id = id.to_string();
                        }
                    }
                    if let Some(function) = item.get("function") {
                        if let Some(name) = function.get("name").and_then(Value::as_str) {
                            if entry.function.name.is_empty() && !name.is_empty() {
                                entry.function.name = name.to_string();
                            }
                        }
                        if let Some(arguments) = function.get("arguments").and_then(Value::as_str) {
                            entry.function.arguments.push_str(arguments);
                        }
                    }
                }
            }
        }
        if let Some(reason) = choice.get("finish_reason").and_then(Value::as_str) {
            state.finish_reason = Some(reason.to_string());
            state.saw_finish_reason = true;
        }
    }
    Ok(())
}

async fn wait_for_cancel(cancel: Arc<AtomicBool>) {
    loop {
        if cancel.load(Ordering::Relaxed) {
            return;
        }
        tokio::time::sleep(Duration::from_millis(30)).await;
    }
}

async fn http_chat_stream(
    request: ChatRequest,
    cancel: Arc<AtomicBool>,
    on_event: &mut (dyn FnMut(StreamEvent) + Send),
) -> Result<ChatResult, String> {
    if cancel.load(Ordering::Relaxed) {
        return Ok(ChatResult {
            cancelled: true,
            ..Default::default()
        });
    }
    crate::util::validate_transport_url(&request.base_url, "模型 Base URL ")?;
    let url = chat_completions_url(&request.base_url);
    let body = build_request_body(&request);
    let client = http_client_builder()
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .map_err(|e| format!("初始化模型请求失败：{e}"))?;
    let mut builder = client
        .post(&url)
        .header(reqwest::header::ACCEPT, "text/event-stream")
        .json(&body);
    if let Some(auth) = bearer_header(&request.api_key) {
        builder = builder.header(reqwest::header::AUTHORIZATION, auth);
    }
    let response = tokio::select! {
        _ = wait_for_cancel(cancel.clone()) => {
            return Ok(ChatResult { cancelled: true, ..Default::default() });
        }
        result = builder.send() => result.map_err(|e| format!("模型接口请求失败：{}", describe_reqwest_error(&e)))?,
    };
    let status = response.status();
    if !status.is_success() {
        let text = response.text().await.unwrap_or_default();
        return Err(api_error_message(status.as_u16(), &text));
    }

    let mut stream = response.bytes_stream();
    let mut parser = SseParser::new();
    let mut state = StreamAccumulator::default();
    let mut cancel_tick = tokio::time::interval(Duration::from_millis(40));
    cancel_tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);

    'stream: loop {
        tokio::select! {
            _ = cancel_tick.tick() => {
                if cancel.load(Ordering::Relaxed) {
                    state.cancelled = true;
                    return Ok(state.into_result());
                }
            }
            next = stream.next() => {
                match next {
                    Some(Ok(bytes)) => {
                        for payload in parser.push_chunk(&bytes) {
                            apply_sse_payload(&payload, &mut state, on_event)?;
                            if state.saw_done {
                                break 'stream;
                            }
                        }
                    }
                    Some(Err(e)) => return Err(format!("流式响应中断：{e}")),
                    None => break 'stream,
                }
            }
        }
    }

    if !state.saw_done {
        for payload in parser.finish() {
            apply_sse_payload(&payload, &mut state, on_event)?;
            if state.saw_done {
                break;
            }
        }
    }
    if cancel.load(Ordering::Relaxed) && !state.saw_done && !state.saw_finish_reason {
        state.cancelled = true;
        return Ok(state.into_result());
    }
    if !state.saw_done && !state.saw_finish_reason {
        let suffix = if state.content.is_empty() {
            String::new()
        } else {
            "（已收到部分内容）".to_string()
        };
        return Err(format!("流式响应意外中断：连接在回复完成前关闭{suffix}"));
    }
    Ok(state.into_result())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request() -> ChatRequest {
        ChatRequest {
            base_url: "http://127.0.0.1:8080/v1/".into(),
            model: "m".into(),
            api_key: "sk".into(),
            messages: vec![ChatMessage::system("sys"), ChatMessage::new("user", "hi")],
            tools: Vec::new(),
            reasoning_effort: None,
        }
    }

    fn delta_payload(content: &str) -> String {
        json!({"choices": [{"delta": {"content": content}, "finish_reason": null}]}).to_string()
    }

    #[test]
    fn url_bearer_and_body_match_openai_compatible_contract() {
        assert_eq!(
            chat_completions_url(" http://127.0.0.1:8080/v1/// "),
            "http://127.0.0.1:8080/v1/chat/completions"
        );
        assert_eq!(
            models_url(" http://127.0.0.1:8080/v1/// "),
            "http://127.0.0.1:8080/v1/models"
        );
        assert_eq!(
            parse_models_response(r#"{"data":[{"id":"b-model"},{"id":"a-model"},{"id":"a-model"}]}"#)
                .unwrap(),
            vec!["a-model".to_string(), "b-model".to_string()]
        );
        assert!(parse_models_response(r#"{"data":[]}"#).is_err());
        assert_eq!(chat_completions_url("https://api.example.com/v1"), "https://api.example.com/v1/chat/completions");
        assert_eq!(bearer_header(""), None);
        assert_eq!(bearer_header("   "), None);
        assert_eq!(bearer_header(" sk-abc "), Some("Bearer sk-abc".to_string()));

        let body = build_request_body(&request());
        assert_eq!(body["model"], "m");
        assert_eq!(body["stream"], true);
        assert_eq!(body["messages"][0]["role"], "system");
        assert_eq!(body["messages"][1]["content"], "hi");
        assert!(body.get("tools").is_none());
        assert!(body.get("reasoning_effort").is_none());

        let mut with_effort = request();
        with_effort.reasoning_effort = Some("high".into());
        let body = build_request_body(&with_effort);
        assert_eq!(body["reasoning_effort"], "high");

        let mut with_tools = request();
        with_tools.tools = vec![json!({"type": "function"})];
        let body = build_request_body(&with_tools);
        assert_eq!(body["tools"][0]["type"], "function");
        // 空的工具字段不应出现在普通消息里。
        assert!(body["messages"][0].get("tool_calls").is_none());
        assert!(body["messages"][0].get("tool_call_id").is_none());
    }

    #[test]
    fn sse_parser_handles_chunk_boundaries_and_final_line() {
        let mut parser = SseParser::new();
        let first = parser.push_chunk(b"data: {\"a\":1}\r\n\r\n: keepalive\nevent: message\nda");
        assert_eq!(first, vec!["{\"a\":1}".to_string()]);
        let second = parser.push_chunk(b"ta: [DONE]\n");
        assert_eq!(second, vec!["[DONE]".to_string()]);
        assert!(parser.finish().is_empty());

        let mut tail = SseParser::new();
        assert!(tail.push_chunk("data: 你好".as_bytes()).is_empty());
        assert_eq!(tail.finish(), vec!["你好".to_string()]);
    }

    #[test]
    fn sse_payloads_accumulate_content_and_tool_calls() {
        let mut state = StreamAccumulator::default();
        let mut events = Vec::new();
        let mut record = |event: StreamEvent| events.push(event);

        apply_sse_payload(&delta_payload("你"), &mut state, &mut record).unwrap();
        let finish = json!({"choices": [{"delta": {"content": "好"}, "finish_reason": "stop"}]})
            .to_string();
        apply_sse_payload(&finish, &mut state, &mut record).unwrap();
        apply_sse_payload("[DONE]", &mut state, &mut record).unwrap();
        assert_eq!(
            events,
            vec![
                StreamEvent::ContentDelta("你".into()),
                StreamEvent::ContentDelta("好".into())
            ]
        );
        let result = state.into_result();
        assert_eq!(result.content, "你好");
        assert_eq!(result.finish_reason.as_deref(), Some("stop"));
        assert!(!result.cancelled);
        assert!(result.tool_calls.is_empty());

        // 工具调用分片（为 #4 准备）：按 index 累积参数。
        let mut state = StreamAccumulator::default();
        let mut events = Vec::new();
        let mut record = |event: StreamEvent| events.push(event);
        let first = json!({"choices": [{"delta": {"tool_calls": [{"index": 0, "id": "call_1", "function": {"name": "vibrate", "arguments": "{\"level\":"}}]}}]}).to_string();
        let second = json!({"choices": [{"delta": {"tool_calls": [{"index": 0, "function": {"arguments": " 10}"}}]}, "finish_reason": "tool_calls"}]}).to_string();
        apply_sse_payload(&first, &mut state, &mut record).unwrap();
        apply_sse_payload(&second, &mut state, &mut record).unwrap();
        let result = state.into_result();
        assert_eq!(result.tool_calls.len(), 1);
        assert_eq!(result.tool_calls[0].id, "call_1");
        assert_eq!(result.tool_calls[0].function.name, "vibrate");
        assert_eq!(result.tool_calls[0].function.arguments, "{\"level\": 10}");
        assert_eq!(result.finish_reason.as_deref(), Some("tool_calls"));
        assert_eq!(events.len(), 0, "tool call deltas are accumulated into ChatResult, not emitted");
    }

    #[test]
    fn sse_and_http_errors_are_clear_and_detect_context_length() {
        let mut state = StreamAccumulator::default();
        let mut record = |_event: StreamEvent| {};
        let malformed = apply_sse_payload("{not json", &mut state, &mut record).unwrap_err();
        assert!(malformed.contains("流式响应解析失败"), "{malformed}");

        let stream_error = json!({"error": {"message": "maximum context length exceeded"}}).to_string();
        let err = apply_sse_payload(&stream_error, &mut state, &mut record).unwrap_err();
        assert!(err.starts_with("模型上下文超长"), "{err}");

        let stream_error = json!({"error": "overloaded"}).to_string();
        let err = apply_sse_payload(&stream_error, &mut state, &mut record).unwrap_err();
        assert!(err.contains("模型接口返回错误：overloaded"), "{err}");

        assert_eq!(
            api_error_message(500, r#"{"error":{"message":"upstream boom"}}"#),
            "模型接口请求失败（HTTP 500）：upstream boom"
        );
        assert_eq!(api_error_message(502, "body here"), "模型接口请求失败（HTTP 502）：body here");
        assert_eq!(api_error_message(503, ""), "模型接口请求失败（HTTP 503）：服务端未返回错误详情");
        let ctx = api_error_message(400, r#"{"error":{"message":"This model's maximum context length is 8192 tokens"}}"#);
        assert!(ctx.starts_with("模型上下文超长（HTTP 400）："), "{ctx}");
        assert!(is_context_length_error("context_length_exceeded"));
        assert!(!is_context_length_error("connection reset"));
    }
}
