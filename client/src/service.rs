use std::collections::HashMap;
use std::io::Read;
use std::net::IpAddr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use serde_json::{json, Value};
use tiny_http::{Header, Method, Request, Response, Server};

use crate::controller::Controller;
use pulsemuse_core::device::{Device, DeviceAction};
use crate::mcp;
use crate::share::{ExchangeOutcome, ShareState, SHARE_COOKIE};
use pulsemuse_core::wave;

const SHARE_PAGE: &str = include_str!("share_page.html");

#[derive(Default)]
pub struct ServiceRuntime {
    pub stop: Option<Arc<AtomicBool>>,
    pub thread: Option<JoinHandle<()>>,
    pub port: Option<u16>,
}

/// 接口服务所需的设备接缝：鉴权密钥 + 通用设备控制。
///
/// 普通接口与 MCP 都通过 `device()` 执行 [`DeviceAction`]，不再依赖具体设备协议。
pub trait ServiceBackend: Send + Sync {
    fn api_key(&self) -> String;
    fn device(&self) -> &dyn Device;
}

impl ServiceBackend for Controller {
    fn api_key(&self) -> String {
        self.service_key()
    }

    fn device(&self) -> &dyn Device {
        self
    }
}

const MAX_AUTH_FAILURES: u32 = 5;
const AUTH_LOCKOUT: Duration = Duration::from_secs(30);

#[derive(Default)]
struct AuthLimiter {
    failures: u32,
    blocked_until: Option<Instant>,
}

impl AuthLimiter {
    fn is_blocked(&mut self, now: Instant) -> bool {
        match self.blocked_until {
            Some(until) if now < until => true,
            Some(_) => {
                self.blocked_until = None;
                self.failures = 0;
                false
            }
            None => false,
        }
    }

    fn record_failure(&mut self, now: Instant) {
        self.failures += 1;
        if self.failures >= MAX_AUTH_FAILURES {
            self.blocked_until = Some(now + AUTH_LOCKOUT);
            self.failures = 0;
        }
    }

    fn record_success(&mut self) {
        self.failures = 0;
    }
}

/// 按客户端地址隔离失败计数，避免任意来源用错误密钥锁死所有调用方。
#[derive(Default)]
struct AuthLimiters {
    clients: HashMap<IpAddr, AuthLimiter>,
    fallback: AuthLimiter,
}

impl AuthLimiters {
    fn limiter_for(&mut self, ip: Option<IpAddr>, now: Instant) -> &mut AuthLimiter {
        if self.clients.len() > 256 {
            self.clients
                .retain(|_, limiter| limiter.is_blocked(now) || limiter.failures > 0);
        }
        match ip {
            Some(ip) => self.clients.entry(ip).or_default(),
            None => &mut self.fallback,
        }
    }
}

fn request_ip(request: &Request) -> Option<IpAddr> {
    request.remote_addr().map(|addr| addr.ip())
}

pub fn run(
    server: Server,
    backend: Arc<dyn ServiceBackend>,
    stop: Arc<AtomicBool>,
    share: Arc<ShareState>,
) {
    let mut limiters = AuthLimiters::default();
    let mut share_limiters = AuthLimiters::default();
    while !stop.load(Ordering::SeqCst) {
        match server.recv_timeout(Duration::from_millis(200)) {
            Ok(Some(request)) => handle(
                request,
                backend.as_ref(),
                &mut limiters,
                &mut share_limiters,
                share.as_ref(),
            ),
            Ok(None) => {}
            Err(_) => break,
        }
    }
}

pub(crate) fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

fn api_key_from_headers(headers: &[Header]) -> String {
    if let Some(value) = headers
        .iter()
        .find(|h| h.field.equiv("X-API-Key"))
        .map(|h| h.value.as_str().trim())
        .filter(|v| !v.is_empty())
    {
        return value.to_string();
    }
    if let Some(value) = headers.iter().find(|h| h.field.equiv("Authorization")) {
        let raw = value.value.as_str().trim();
        if let Some(token) = raw
            .strip_prefix("Bearer ")
            .or_else(|| raw.strip_prefix("bearer "))
        {
            return token.trim().to_string();
        }
    }
    String::new()
}

const JSON_CONTENT_TYPE: &str = "application/json; charset=utf-8";
const HTML_CONTENT_TYPE: &str = "text/html; charset=utf-8";

fn respond_raw(
    request: Request,
    code: u16,
    content_type: &str,
    body: String,
    extra_headers: &[(&[u8], &[u8])],
) {
    let mut response = Response::from_string(body)
        .with_status_code(code)
        .with_header(
            Header::from_bytes(&b"Content-Type"[..], content_type.as_bytes()).unwrap(),
        )
        .with_header(Header::from_bytes(&b"Cache-Control"[..], &b"no-store"[..]).unwrap());
    for (name, value) in extra_headers {
        response = response.with_header(Header::from_bytes(*name, *value).unwrap());
    }
    let _ = request.respond(response);
}

fn respond_json(request: Request, code: u16, value: &Value, extra_headers: &[(&[u8], &[u8])]) {
    let body = serde_json::to_string(value).unwrap_or_else(|_| "{\"ok\":false}".to_string());
    respond_raw(request, code, JSON_CONTENT_TYPE, body, extra_headers);
}

fn respond(request: Request, code: u16, value: Value) {
    respond_json(request, code, &value, &[]);
}

fn respond_empty(request: Request, code: u16) {
    let response = Response::from_string("").with_status_code(code);
    let _ = request.respond(response);
}

fn respond_html(request: Request, code: u16, html: &str) {
    respond_raw(request, code, HTML_CONTENT_TYPE, html.to_string(), &[]);
}

fn respond_with_cookie(request: Request, code: u16, value: Value, cookie: String) {
    respond_json(
        request,
        code,
        &value,
        &[(b"Set-Cookie", cookie.as_bytes())],
    );
}

fn share_cookie_from_headers(headers: &[Header]) -> Option<String> {
    for header in headers.iter().filter(|h| h.field.equiv("Cookie")) {
        for part in header.value.as_str().split(';') {
            if let Some((name, value)) = part.trim().split_once('=') {
                let token = value.trim();
                if name.trim() == SHARE_COOKIE && !token.is_empty() {
                    return Some(token.to_string());
                }
            }
        }
    }
    None
}

fn ok_status(mut body: Value) -> Value {
    if let Value::Object(map) = &mut body {
        map.insert("ok".to_string(), Value::Bool(true));
    }
    body
}

fn read_text(request: &mut Request) -> Result<String, String> {
    let mut text = String::new();
    {
        let reader = request.as_reader();
        reader
            .take(1024 * 1024)
            .read_to_string(&mut text)
            .map_err(|_| "读取请求体失败".to_string())?;
    }
    Ok(text)
}

fn read_body(request: &mut Request) -> Result<Value, String> {
    let text = read_text(request)?;
    if text.trim().is_empty() {
        return Ok(json!({}));
    }
    let value: Value = serde_json::from_str(&text).map_err(|_| "请求体不是合法 JSON".to_string())?;
    if !value.is_object() {
        return Err("请求体必须是 JSON 对象".into());
    }
    Ok(value)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Route {
    Status,
    OrdinaryPost,
    Mcp,
}

/// 访客只能拿到控制页需要的最小状态：连接、运行状态、模式与当前强度/波形活动。
fn guest_status_payload(status: Value) -> Value {
    let mut out = serde_json::Map::new();
    for key in ["connected", "running", "mode"] {
        if let Some(value) = status.get(key) {
            out.insert(key.into(), value.clone());
        }
    }
    let wave = status.get("wave").and_then(Value::as_object).map(|wave| {
        let mut projected = serde_json::Map::new();
        for key in ["active", "strength"] {
            if let Some(value) = wave.get(key) {
                projected.insert(key.into(), value.clone());
            }
        }
        Value::Object(projected)
    });
    out.insert("wave".into(), wave.unwrap_or(Value::Null));
    Value::Object(out)
}

fn execute_device_action(request: Request, backend: &dyn ServiceBackend, action: DeviceAction) {
    let device = backend.device();
    if !device.is_connected() {
        respond(request, 503, json!({"ok": false, "error": "设备未连接"}));
        return;
    }
    if let Err(e) = device.execute(action) {
        respond(request, 400, json!({"ok": false, "error": e}));
        return;
    }
    match device.status() {
        Ok(status) => respond(
            request,
            200,
            ok_status(guest_status_payload(status)),
        ),
        Err(e) => respond(request, 503, json!({"ok": false, "error": e})),
    }
}

fn handle_share_session(
    mut request: Request,
    share: &ShareState,
    share_limiters: &mut AuthLimiters,
) {
    let ip = request_ip(&request);
    let now = Instant::now();
    let limiter = share_limiters.limiter_for(ip, now);
    if limiter.is_blocked(now) {
        respond(
            request,
            429,
            json!({"ok": false, "error": "分享票据尝试次数过多，请稍后再试"}),
        );
        return;
    }
    let body = match read_body(&mut request) {
        Ok(body) => body,
        Err(e) => {
            respond(request, 400, json!({"ok": false, "error": e}));
            return;
        }
    };
    let ticket = body.get("ticket").and_then(Value::as_str).unwrap_or("");
    let presented = share_cookie_from_headers(request.headers());
    match share.exchange(ticket, presented.as_deref()) {
        ExchangeOutcome::Session(token) => {
            limiter.record_success();
            let cookie =
                format!("{SHARE_COOKIE}={token}; HttpOnly; SameSite=Strict; Path=/share");
            respond_with_cookie(request, 200, json!({"ok": true}), cookie);
        }
        ExchangeOutcome::Busy => {
            limiter.record_success();
            respond(
                request,
                409,
                json!({"ok": false, "error": "已有其他访客在线，请稍后再试"}),
            );
        }
        ExchangeOutcome::Invalid => {
            limiter.record_failure(now);
            respond(
                request,
                401,
                json!({"ok": false, "error": "分享票据无效或已失效"}),
            );
        }
    }
}

fn handle_share_api(
    mut request: Request,
    method: &Method,
    path: &str,
    backend: &dyn ServiceBackend,
    share: &ShareState,
) {
    if !share.active() {
        respond(request, 410, json!({"ok": false, "error": "分享已结束"}));
        return;
    }
    let session = share_cookie_from_headers(request.headers());
    let authorized = session
        .as_deref()
        .map(|token| share.validate_session(token))
        .unwrap_or(false);
    if !authorized {
        respond(
            request,
            401,
            json!({"ok": false, "error": "访客会话无效或已失效"}),
        );
        return;
    }

    let allowed = (*method == Method::Get && path == "/share/api/status")
        || (*method == Method::Post
            && matches!(
                path,
                "/share/api/vibrate" | "/share/api/stop" | "/share/api/mode"
            ));
    if !allowed {
        respond(request, 403, json!({"ok": false, "error": "访客无权访问该接口"}));
        return;
    }

    match path {
        "/share/api/status" => match backend.device().status() {
            Ok(status) => respond(request, 200, ok_status(guest_status_payload(status))),
            Err(e) => respond(request, 503, json!({"ok": false, "error": e})),
        },
        "/share/api/vibrate" => {
            let body = match read_body(&mut request) {
                Ok(body) => body,
                Err(e) => {
                    respond(request, 400, json!({"ok": false, "error": e}));
                    return;
                }
            };
            let action = match pulsemuse_core::tools::parse_vibrate_args(&body) {
                Ok((level, Some(seconds))) => DeviceAction::Wave {
                    steps: vec![pulsemuse_core::tools::timed_vibrate_step(level, seconds)],
                    loop_: false,
                },
                Ok((level, None)) => DeviceAction::Vibrate {
                    level: ((level as f64) * 50.0 / 100.0).round().clamp(0.0, 50.0) as u8,
                },
                Err(error) => {
                    respond(request, 400, json!({"ok": false, "error": error}));
                    return;
                }
            };
            execute_device_action(request, backend, action);
        }
        "/share/api/mode" => {
            let body = match read_body(&mut request) {
                Ok(body) => body,
                Err(e) => {
                    respond(request, 400, json!({"ok": false, "error": e}));
                    return;
                }
            };
            let action = match body.get("mode").and_then(Value::as_i64) {
                Some(mode) if (1..=10).contains(&mode) => {
                    DeviceAction::SetPreset { mode: mode as u8 }
                }
                _ => {
                    respond(
                        request,
                        400,
                        json!({"ok": false, "error": "\"mode\" 必须是 1..10 的整数"}),
                    );
                    return;
                }
            };
            execute_device_action(request, backend, action);
        }
        _ => {
            if let Err(e) = read_body(&mut request) {
                respond(request, 400, json!({"ok": false, "error": e}));
                return;
            }
            execute_device_action(request, backend, DeviceAction::Stop);
        }
    }
}

/// 按路径/方法匹配路由；未知路径一律 404，鉴权只作用于已匹配路径。
fn route(method: &Method, path: &str) -> Option<Route> {
    if *method == Method::Get {
        return (path == "/status").then_some(Route::Status);
    }
    if *method == Method::Post {
        if path == "/mcp" {
            return Some(Route::Mcp);
        }
        if matches!(
            path,
            "/vibrate" | "/mode" | "/wave" | "/stop" | "/heat"
        ) {
            return Some(Route::OrdinaryPost);
        }
    }
    None
}

fn handle_ordinary_post(mut request: Request, backend: &dyn ServiceBackend) {
    let url = request.url().to_string();
    let path = url.split('?').next().unwrap_or("/").to_string();
    let body = match read_body(&mut request) {
        Ok(body) => body,
        Err(e) => {
            respond(request, 400, json!({"ok": false, "error": e}));
            return;
        }
    };

    let action = match path.as_str() {
        "/vibrate" => match pulsemuse_core::tools::parse_vibrate_args(&body) {
            Ok((level, Some(seconds))) => DeviceAction::Wave {
                steps: vec![pulsemuse_core::tools::timed_vibrate_step(level, seconds)],
                loop_: false,
            },
            Ok((level, None)) => DeviceAction::Vibrate {
                level: ((level as f64) * 50.0 / 100.0).round().clamp(0.0, 50.0) as u8,
            },
            Err(error) => {
                respond(request, 400, json!({"ok": false, "error": error}));
                return;
            }
        },
        "/mode" => match body.get("mode").and_then(Value::as_i64) {
            Some(mode) if (1..=10).contains(&mode) => DeviceAction::SetPreset {
                mode: mode as u8,
            },
            _ => {
                respond(
                    request,
                    400,
                    json!({"ok": false, "error": "\"mode\" 必须是 1..10 的整数"}),
                );
                return;
            }
        },
        "/heat" => match body.get("on").and_then(Value::as_bool) {
            Some(on) => DeviceAction::SetHeat { on },
            None => {
                respond(
                    request,
                    400,
                    json!({"ok": false, "error": "\"on\" 必须是 true 或 false"}),
                );
                return;
            }
        },
        "/wave" => {
            let raw = if let Some(steps) = body.get("steps") {
                steps.clone()
            } else {
                json!({"strength": body.get("strength"), "seconds": body.get("seconds")})
            };
            let steps = match wave::parse_steps(&raw) {
                Ok(steps) => steps,
                Err(e) => {
                    respond(request, 400, json!({"ok": false, "error": e}));
                    return;
                }
            };
            let loop_flag = match body.get("loop") {
                None => false,
                Some(Value::Bool(b)) => *b,
                Some(_) => {
                    respond(
                        request,
                        400,
                        json!({"ok": false, "error": "\"loop\" 必须是 true 或 false"}),
                    );
                    return;
                }
            };
            DeviceAction::Wave {
                steps,
                loop_: loop_flag,
            }
        }
        _ => DeviceAction::Stop,
    };

    let device = backend.device();
    if !device.is_connected() {
        respond(request, 503, json!({"ok": false, "error": "设备未连接"}));
        return;
    }
    if let Err(e) = device.execute(action) {
        respond(request, 400, json!({"ok": false, "error": e}));
        return;
    }
    match device.status() {
        Ok(status) => respond(request, 200, ok_status(status)),
        Err(e) => respond(request, 503, json!({"ok": false, "error": e})),
    }
}

fn handle_mcp(mut request: Request, backend: &dyn ServiceBackend) {
    let text = match read_text(&mut request) {
        Ok(text) => text,
        Err(e) => {
            respond(request, 400, mcp::parse_error_response(&e));
            return;
        }
    };
    let payload: Value = match serde_json::from_str(&text) {
        Ok(value) => value,
        Err(_) => {
            respond(request, 400, mcp::parse_error_response("请求体不是合法 JSON"));
            return;
        }
    };
    let reply = mcp::handle_mcp_request(backend.device(), &payload);
    match reply.body {
        Some(body) => respond(request, reply.status, body),
        None => respond_empty(request, reply.status),
    }
}

fn handle(
    request: Request,
    backend: &dyn ServiceBackend,
    limiters: &mut AuthLimiters,
    share_limiters: &mut AuthLimiters,
    share: &ShareState,
) {
    let method = request.method().clone();
    let url = request.url().to_string();
    let path = url.split('?').next().unwrap_or("/").to_string();
    let ip = request_ip(&request);

    if method == Method::Get && path == "/share" {
        respond_html(request, 200, SHARE_PAGE);
        return;
    }
    if method == Method::Post && path == "/share/session" {
        handle_share_session(request, share, share_limiters);
        return;
    }
    if path == "/share" || path.starts_with("/share/") {
        if path.starts_with("/share/api/") {
            handle_share_api(request, &method, &path, backend, share);
        } else {
            respond(request, 404, json!({"ok": false, "error": "未知接口"}));
        }
        return;
    }

    let Some(route) = route(&method, &path) else {
        respond(request, 404, json!({"ok": false, "error": "未知接口"}));
        return;
    };

    let now = Instant::now();
    let limiter = limiters.limiter_for(ip, now);
    if limiter.is_blocked(now) {
        respond(
            request,
            429,
            json!({"ok": false, "error": "鉴权失败次数过多，请稍后再试"}),
        );
        return;
    }

    // 鉴权：X-API-Key（兼容 Authorization: Bearer），仅对已启用路径生效。
    let key = backend.api_key();
    if !key.is_empty() {
        let given = api_key_from_headers(request.headers());
        if !constant_time_eq(given.as_bytes(), key.as_bytes()) {
            limiter.record_failure(now);
            respond(
                request,
                401,
                json!({"ok": false, "error": "鉴权失败：缺少或错误的 API Key"}),
            );
            return;
        }
        limiter.record_success();
    }

    match route {
        Route::Status => match backend.device().status() {
            Ok(status) => respond(request, 200, ok_status(status)),
            Err(e) => respond(request, 503, json!({"ok": false, "error": e})),
        },
        Route::OrdinaryPost => handle_ordinary_post(request, backend),
        Route::Mcp => handle_mcp(request, backend),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Write as _};
    use std::net::TcpStream;
    use std::sync::atomic::AtomicBool;
    use std::sync::Mutex;

    #[derive(Clone, Debug, PartialEq)]
    enum BackendCall {
        Vibrate(i64),
        Wave(Vec<(f64, f64)>, bool),
        Stop,
        Status,
        SetMode(i64),
        SetHeat(bool),
    }

    /// 测试用记录型假后端：实现普通接口所需的 `ServiceBackend`。
    struct RecordingBackend {
        key: String,
        connected: AtomicBool,
        failure: Mutex<Option<String>>,
        calls: Mutex<Vec<BackendCall>>,
        status: Mutex<Value>,
    }

    impl RecordingBackend {
        fn new(key: &str) -> Self {
            RecordingBackend {
                key: key.to_string(),
                connected: AtomicBool::new(true),
                failure: Mutex::new(None),
                calls: Mutex::new(Vec::new()),
                status: Mutex::new(json!({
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

        fn set_connected(&self, connected: bool) {
            self.connected.store(connected, Ordering::SeqCst);
        }

        fn set_failure(&self, failure: Option<&str>) {
            *self.failure.lock().unwrap() = failure.map(str::to_string);
        }

        fn calls(&self) -> Vec<BackendCall> {
            self.calls.lock().unwrap().clone()
        }

        fn record(&self, call: BackendCall) -> Result<(), String> {
            self.calls.lock().unwrap().push(call);
            match self.failure.lock().unwrap().clone() {
                Some(message) => Err(message),
                None => Ok(()),
            }
        }

        fn current_status(&self) -> Value {
            self.status.lock().unwrap().clone()
        }
    }

    impl Device for RecordingBackend {
        fn capabilities(&self) -> pulsemuse_core::device::DeviceCapabilities {
            pulsemuse_core::device::DeviceCapabilities::tfrock()
        }

        fn is_connected(&self) -> bool {
            self.connected.load(Ordering::SeqCst)
        }

        fn execute(&self, action: DeviceAction) -> Result<(), String> {
            match action {
                DeviceAction::Vibrate { level } => {
                    self.record(BackendCall::Vibrate(level as i64))
                }
                DeviceAction::Wave { steps, loop_ } => self.record(BackendCall::Wave(
                    steps.iter().map(|step| (step.strength, step.seconds)).collect(),
                    loop_,
                )),
                DeviceAction::Stop => self.record(BackendCall::Stop),
                DeviceAction::SetPreset { mode } => {
                    self.record(BackendCall::SetMode(mode as i64))
                }
                DeviceAction::SetHeat { on } => self.record(BackendCall::SetHeat(on)),
            }
        }

        fn status(&self) -> Result<Value, String> {
            if !self.connected.load(Ordering::SeqCst) {
                return Err("设备未连接".into());
            }
            self.record(BackendCall::Status)?;
            Ok(self.current_status())
        }
    }

    impl ServiceBackend for RecordingBackend {
        fn api_key(&self) -> String {
            self.key.clone()
        }

        fn device(&self) -> &dyn Device {
            self
        }
    }

    /// 绑定 127.0.0.1 临时端口并启动真实接口服务线程；drop 时停止并释放端口。
    struct TestServer {
        port: u16,
        stop: Arc<AtomicBool>,
        thread: Option<JoinHandle<()>>,
        backend: Arc<RecordingBackend>,
        share: Arc<ShareState>,
    }

    impl TestServer {
        fn start(key: &str) -> Self {
            let server = Server::http(("127.0.0.1", 0)).expect("bind ephemeral port");
            let port = server
                .server_addr()
                .to_ip()
                .expect("ip listen addr")
                .port();
            let backend = Arc::new(RecordingBackend::new(key));
            let backend_dyn: Arc<dyn ServiceBackend> = backend.clone();
            let stop = Arc::new(AtomicBool::new(false));
            let stop_flag = stop.clone();
            let share = Arc::new(ShareState::new());
            let share_thread = share.clone();
            let thread = std::thread::Builder::new()
                .name("tfrock-test-http".into())
                .spawn(move || run(server, backend_dyn, stop_flag, share_thread))
                .expect("spawn server thread");
            TestServer {
                port,
                stop,
                thread: Some(thread),
                backend,
                share,
            }
        }
    }

    impl Drop for TestServer {
        fn drop(&mut self) {
            self.stop.store(true, Ordering::SeqCst);
            if let Some(thread) = self.thread.take() {
                let _ = thread.join();
            }
        }
    }

    /// 最小 HTTP/1.1 客户端：通过 Content-Length 读取响应体，避免测试引入额外依赖。
    fn http_raw(
        port: u16,
        method: &str,
        path: &str,
        headers: &[(&str, &str)],
        body: Option<&str>,
    ) -> (u16, String) {
        let (status, _headers, body) = http_full(port, method, path, headers, body);
        (status, body)
    }

    fn http_full(
        port: u16,
        method: &str,
        path: &str,
        headers: &[(&str, &str)],
        body: Option<&str>,
    ) -> (u16, Vec<(String, String)>, String) {
        let mut stream = TcpStream::connect(("127.0.0.1", port)).expect("connect test server");
        stream
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        let body = body.unwrap_or("");
        let mut request = format!(
            "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\nAccept: application/json\r\n"
        );
        for (name, value) in headers {
            request.push_str(&format!("{name}: {value}\r\n"));
        }
        if method == "POST" || !body.is_empty() {
            request.push_str(&format!(
                "Content-Length: {}\r\nContent-Type: application/json\r\n",
                body.len()
            ));
        }
        request.push_str("\r\n");
        request.push_str(body);
        stream.write_all(request.as_bytes()).unwrap();
        stream.flush().unwrap();

        let mut reader = BufReader::new(stream);
        let mut status_line = String::new();
        reader.read_line(&mut status_line).unwrap();
        let status = status_line
            .split_whitespace()
            .nth(1)
            .and_then(|code| code.parse().ok())
            .unwrap_or(0);
        let mut content_length = 0usize;
        let mut response_headers = Vec::new();
        loop {
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            let trimmed = line.trim();
            if trimmed.is_empty() {
                break;
            }
            if let Some((name, value)) = trimmed.split_once(':') {
                let name = name.trim().to_string();
                let value = value.trim().to_string();
                if name.eq_ignore_ascii_case("content-length") {
                    content_length = value.parse::<usize>().unwrap_or(0);
                }
                response_headers.push((name, value));
            }
        }
        let mut body = vec![0u8; content_length];
        let mut read = 0;
        while read < content_length {
            match reader.read(&mut body[read..]) {
                Ok(0) | Err(_) => break,
                Ok(n) => read += n,
            }
        }
        (
            status,
            response_headers,
            String::from_utf8_lossy(&body[..read]).to_string(),
        )
    }

    fn parse_json(body: &str) -> Value {
        serde_json::from_str(body).unwrap_or_else(|e| panic!("invalid JSON body {body:?}: {e}"))
    }

    fn headers(pairs: &[(&str, &str)]) -> Vec<Header> {
        pairs
            .iter()
            .map(|(k, v)| Header::from_bytes(k.as_bytes(), v.as_bytes()).unwrap())
            .collect()
    }

    #[test]
    fn api_key_accepts_x_api_key_and_bearer_token() {
        assert_eq!(
            api_key_from_headers(&headers(&[("X-API-Key", " key-a ")])),
            "key-a"
        );
        assert_eq!(
            api_key_from_headers(&headers(&[("Authorization", "Bearer key-b")])),
            "key-b"
        );
        assert_eq!(
            api_key_from_headers(&headers(&[("Authorization", "bearer key-c")])),
            "key-c"
        );
        assert_eq!(
            api_key_from_headers(&headers(&[
                ("X-API-Key", "key-a"),
                ("Authorization", "Bearer key-b")
            ])),
            "key-a"
        );
        assert_eq!(
            api_key_from_headers(&headers(&[("Authorization", "Basic zzz")])),
            ""
        );
        assert_eq!(api_key_from_headers(&headers(&[])), "");
    }

    #[test]
    fn unknown_paths_return_404_before_auth() {
        let server = TestServer::start("secret-key-123");
        for (method, path) in [
            ("GET", "/unknown"),
            ("GET", "/vibrate"),
            ("POST", "/status"),
            ("PUT", "/status"),
            ("GET", "/mcp"),
            ("POST", "/unknown"),
        ] {
            let (status, _) = http_raw(server.port, method, path, &[], Some("{}"));
            assert_eq!(status, 404, "{method} {path}");
        }
        assert!(server.backend.calls().is_empty());
    }

    #[test]
    fn single_service_serves_ordinary_and_mcp_on_same_port() {
        let key = "secret-key-123";
        let server = TestServer::start(key);

        let (status, body) = http_raw(server.port, "GET", "/status", &[], None);
        assert_eq!(status, 401);
        assert_eq!(parse_json(&body)["ok"], false);
        let (status, _) = http_raw(
            server.port,
            "GET",
            "/status",
            &[("X-API-Key", "wrong-key-123")],
            None,
        );
        assert_eq!(status, 401);
        let (status, _) = http_raw(
            server.port,
            "GET",
            "/status",
            &[("Authorization", "Basic zzz")],
            None,
        );
        assert_eq!(status, 401);

        let (status, body) = http_raw(
            server.port,
            "GET",
            "/status",
            &[("X-API-Key", key)],
            None,
        );
        assert_eq!(status, 200);
        let json = parse_json(&body);
        assert_eq!(json["ok"], true);
        assert_eq!(json["connected"], true);
        assert_eq!(json["battery"], 80);

        let (status, _) = http_raw(
            server.port,
            "GET",
            "/status?verbose=1",
            &[("Authorization", "Bearer secret-key-123")],
            None,
        );
        assert_eq!(status, 200);

        let init = r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-03-26"}}"#;
        let (status, _) = http_raw(server.port, "POST", "/mcp", &[], Some(init));
        assert_eq!(status, 401);
        let (status, _) = http_raw(
            server.port,
            "POST",
            "/mcp",
            &[("X-API-Key", "wrong-key-123")],
            Some(init),
        );
        assert_eq!(status, 401);
        let (status, body) = http_raw(
            server.port,
            "POST",
            "/mcp",
            &[("Authorization", "Bearer secret-key-123")],
            Some(init),
        );
        assert_eq!(status, 200);
        let json = parse_json(&body);
        assert_eq!(json["jsonrpc"], "2.0");
        assert_eq!(json["result"]["protocolVersion"], "2025-03-26");

        let list = r#"{"jsonrpc":"2.0","id":"l1","method":"tools/list","params":{}}"#;
        let (status, body) = http_raw(
            server.port,
            "POST",
            "/mcp",
            &[("X-API-Key", key)],
            Some(list),
        );
        assert_eq!(status, 200);
        let json = parse_json(&body);
        let names: Vec<&str> = json["result"]["tools"]
            .as_array()
            .unwrap()
            .iter()
            .map(|tool| tool["name"].as_str().unwrap())
            .collect();
        assert_eq!(names, vec!["vibrate", "wave", "stop", "get_status"]);

        for method in ["GET", "PUT", "DELETE"] {
            let (status, _) = http_raw(server.port, method, "/mcp", &[("X-API-Key", key)], None);
            assert_eq!(status, 404, "{method} /mcp");
        }
    }

    #[test]
    fn ordinary_endpoints_keep_existing_validation_and_response_shapes() {
        let key = "secret-key-123";
        let server = TestServer::start(key);
        let auth = [("X-API-Key", key)];
        let post = |path: &str, body: &str| {
            http_raw(server.port, "POST", path, &auth, Some(body))
        };

        let (status, body) = post("/vibrate", r#"{"level":30}"#);
        assert_eq!(status, 200);
        let json = parse_json(&body);
        assert_eq!(json["ok"], true);
        assert_eq!(json["connected"], true);
        assert_eq!(
            server.backend.calls(),
            vec![BackendCall::Vibrate(15), BackendCall::Status]
        );

        let (status, _) = post("/vibrate", r#"{"level":30,"seconds":30}"#);
        assert_eq!(status, 200);
        assert!(server
            .backend
            .calls()
            .contains(&BackendCall::Wave(vec![(30.0, 30.0)], false)));

        for bad in [
            r#"{"level":-1}"#,
            r#"{"level":30,"seconds":5}"#,
            r#"{"level":30,"seconds":"15"}"#,
            r#"{"level":30,"seconds":0}"#,
            r#"{"level":101}"#,
            r#"{"level":10.5}"#,
            r#"{"level":"10"}"#,
            r#"{}"#,
            r#"not json"#,
            r#"[1]"#,
        ] {
            let (status, body) = post("/vibrate", bad);
            assert_eq!(status, 400, "body {bad}");
            assert_eq!(parse_json(&body)["ok"], false);
        }

        let before = server.backend.calls();
        let (status, _) = post("/mode", r#"{"mode":5}"#);
        assert_eq!(status, 200);
        assert_eq!(
            server.backend.calls().last().cloned(),
            Some(BackendCall::Status)
        );
        assert!(server.backend.calls().contains(&BackendCall::SetMode(5)));
        assert_eq!(server.backend.calls().len(), before.len() + 2);
        for bad in [r#"{"mode":0}"#, r#"{"mode":11}"#, r#"{"mode":"5"}"#, r#"{}"#] {
            let (status, _) = post("/mode", bad);
            assert_eq!(status, 400, "body {bad}");
        }

        let (status, _) = post("/heat", r#"{"on":true}"#);
        assert_eq!(status, 200);
        assert!(server.backend.calls().contains(&BackendCall::SetHeat(true)));
        for bad in [r#"{"on":"true"}"#, r#"{}"#] {
            let (status, _) = post("/heat", bad);
            assert_eq!(status, 400, "body {bad}");
        }

        let (status, _) = post(
            "/wave",
            r#"{"steps":[{"strength":40,"seconds":2},{"strength":80.5,"seconds":0.5}],"loop":true}"#,
        );
        assert_eq!(status, 200);
        assert!(server
            .backend
            .calls()
            .contains(&BackendCall::Wave(vec![(40.0, 2.0), (80.5, 0.5)], true)));

        let (status, _) = post("/wave", r#"{"strength":25,"seconds":1.5}"#);
        assert_eq!(status, 200);
        assert!(server
            .backend
            .calls()
            .contains(&BackendCall::Wave(vec![(25.0, 1.5)], false)));

        for bad in [
            r#"{}"#,
            r#"{"steps":[]}"#,
            r#"{"steps":[{"strength":101,"seconds":1}]}"#,
            r#"{"steps":[{"strength":10,"seconds":0}]}"#,
            r#"{"steps":[{"strength":10,"seconds":1}],"loop":"yes"}"#,
        ] {
            let (status, _) = post("/wave", bad);
            assert_eq!(status, 400, "body {bad}");
        }

        let (status, body) = post("/stop", r#"{}"#);
        assert_eq!(status, 200);
        assert_eq!(parse_json(&body)["ok"], true);
        assert!(server.backend.calls().contains(&BackendCall::Stop));

        // 设备未连接时所有普通接口保持原有 503 行为（包括 /stop）。
        server.backend.set_connected(false);
        for path in ["/vibrate", "/mode", "/wave", "/stop", "/heat"] {
            let body = match path {
                "/vibrate" => r#"{"level":30}"#,
                "/mode" => r#"{"mode":1}"#,
                "/wave" => r#"{"strength":10,"seconds":1}"#,
                "/heat" => r#"{"on":true}"#,
                _ => r#"{}"#,
            };
            let (status, body) = post(path, body);
            assert_eq!(status, 503, "{path}");
            assert_eq!(parse_json(&body)["error"], "设备未连接");
        }
        let (status, _) = http_raw(server.port, "GET", "/status", &auth, None);
        assert_eq!(status, 503);

        // 设备写入失败返回 400 及错误文本。
        server.backend.set_connected(true);
        server.backend.set_failure(Some("BLE 写入失败"));
        let (status, body) = post("/vibrate", r#"{"level":30}"#);
        assert_eq!(status, 400);
        assert_eq!(parse_json(&body)["error"], "BLE 写入失败");
    }

    #[test]
    fn mcp_initialize_tools_list_notifications_and_protocol_errors() {
        let key = "secret-key-123";
        let server = TestServer::start(key);
        let auth = [("X-API-Key", key)];
        let post = |body: &str| http_raw(server.port, "POST", "/mcp", &auth, Some(body));

        let (status, body) = post(
            r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2024-11-05","capabilities":{},"clientInfo":{"name":"t","version":"1"}}}"#,
        );
        assert_eq!(status, 200);
        let json = parse_json(&body);
        assert_eq!(json["jsonrpc"], "2.0");
        assert_eq!(json["id"], 1);
        assert_eq!(json["result"]["protocolVersion"], "2024-11-05");
        assert!(json["result"]["capabilities"]["tools"].is_object());
        assert_eq!(json["result"]["serverInfo"]["name"], "tfrock-control");
        assert!(!json["result"]["serverInfo"]["version"]
            .as_str()
            .unwrap()
            .is_empty());

        let (status, body) = post(r#"{"jsonrpc":"2.0","id":"list-1","method":"tools/list"}"#);
        assert_eq!(status, 200);
        let json = parse_json(&body);
        assert_eq!(json["id"], "list-1");
        let tools = json["result"]["tools"].as_array().unwrap();
        assert_eq!(tools.len(), 4);
        let names: Vec<&str> = tools
            .iter()
            .map(|tool| tool["name"].as_str().unwrap())
            .collect();
        assert_eq!(names, vec!["vibrate", "wave", "stop", "get_status"]);
        for tool in tools {
            let name = tool["name"].as_str().unwrap();
            assert!(!name.contains("table"));
            assert!(!name.contains("memory"));
            assert!(!matches!(name, "mode" | "heat" | "service"));
            assert_eq!(tool["inputSchema"]["type"], "object");
        }
        // 工具调用不会修改任何设备状态。
        assert!(server.backend.calls().is_empty());

        // 通知（无 id）-> 202 空响应体。
        let (status, body) = post(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#);
        assert_eq!(status, 202);
        assert!(body.is_empty(), "notification body should be empty, got {body:?}");

        // 未知方法 -> JSON-RPC -32601。
        let (status, body) = post(r#"{"jsonrpc":"2.0","id":2,"method":"resources/list","params":{}}"#);
        assert_eq!(status, 200);
        let json = parse_json(&body);
        assert_eq!(json["error"]["code"], -32601);
        assert_eq!(json["id"], 2);

        // 畸形 JSON -> 400 + -32700。
        let (status, body) = post(r#"{"jsonrpc":"2.0","id":3,"method":"#);
        assert_eq!(status, 400);
        let json = parse_json(&body);
        assert_eq!(json["error"]["code"], -32700);
        assert_eq!(json["jsonrpc"], "2.0");

        // 非对象/缺少 method -> -32600。
        let (status, body) = post(r#"[1,2,3]"#);
        assert_eq!(status, 200);
        assert_eq!(parse_json(&body)["error"]["code"], -32600);
        let (status, body) = post(r#"{"jsonrpc":"2.0","id":4}"#);
        assert_eq!(status, 200);
        let json = parse_json(&body);
        assert_eq!(json["error"]["code"], -32600);
        assert_eq!(json["id"], 4);
    }

    #[test]
    fn mcp_tool_calls_reach_shared_device_layer_and_return_mcp_results() {
        let key = "secret-key-123";
        let server = TestServer::start(key);
        let auth = [("Authorization", "Bearer secret-key-123")];
        let call = |payload: Value| {
            let body = serde_json::to_string(&payload).unwrap();
            http_raw(server.port, "POST", "/mcp", &auth, Some(&body))
        };

        let (status, body) = call(json!({
            "jsonrpc": "2.0",
            "id": 10,
            "method": "tools/call",
            "params": {"name": "vibrate", "arguments": {"level": 30}}
        }));
        assert_eq!(status, 200);
        let json = parse_json(&body);
        assert_eq!(json["result"]["isError"], false);
        assert_eq!(json["result"]["content"][0]["type"], "text");
        let text: Value =
            serde_json::from_str(json["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
        assert_eq!(text["action"], "vibrate");
        assert_eq!(server.backend.calls(), vec![BackendCall::Vibrate(15)]);

        let (status, body) = call(json!({
            "jsonrpc": "2.0",
            "id": 11,
            "method": "tools/call",
            "params": {"name": "wave", "arguments": {"steps": [{"strength": 60, "seconds": 1.5}], "loop": false}}
        }));
        assert_eq!(status, 200);
        assert_eq!(parse_json(&body)["result"]["isError"], false);
        assert_eq!(server.backend.calls().last(), Some(&BackendCall::Wave(vec![(60.0, 1.5)], false)));

        let (status, body) = call(json!({
            "jsonrpc": "2.0",
            "id": 12,
            "method": "tools/call",
            "params": {"name": "stop", "arguments": {}}
        }));
        assert_eq!(status, 200);
        assert_eq!(parse_json(&body)["result"]["isError"], false);
        assert_eq!(server.backend.calls().last(), Some(&BackendCall::Stop));

        let (status, body) = call(json!({
            "jsonrpc": "2.0",
            "id": 13,
            "method": "tools/call",
            "params": {"name": "get_status"}
        }));
        assert_eq!(status, 200);
        let json = parse_json(&body);
        assert_eq!(json["result"]["isError"], false);
        let status_text: Value =
            serde_json::from_str(json["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
        assert_eq!(status_text["connected"], true);
        assert_eq!(server.backend.calls().last(), Some(&BackendCall::Status));

        // 工具参数错误与设备错误 -> MCP result isError=true，调用不落到设备。
        let before = server.backend.calls().len();
        let (status, body) = call(json!({
            "jsonrpc": "2.0",
            "id": 14,
            "method": "tools/call",
            "params": {"name": "vibrate", "arguments": {"level": 101}}
        }));
        assert_eq!(status, 200);
        let json = parse_json(&body);
        assert!(json.get("result").is_some());
        assert_eq!(json["result"]["isError"], true);
        assert!(json["result"]["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("25..100"));
        assert_eq!(server.backend.calls().len(), before);

        // 未知工具（如记忆表工具）-> JSON-RPC 错误，不执行。
        let (status, body) = call(json!({
            "jsonrpc": "2.0",
            "id": 15,
            "method": "tools/call",
            "params": {"name": "table_upsert", "arguments": {}}
        }));
        assert_eq!(status, 200);
        let json = parse_json(&body);
        assert_eq!(json["error"]["code"], -32602);
        assert!(json.get("result").is_none());
        assert_eq!(server.backend.calls().len(), before);

        // 设备未连接：vibrate 返回 isError=true；get_status 仍返回 connected=false。
        server.backend.set_connected(false);
        let (status, body) = call(json!({
            "jsonrpc": "2.0",
            "id": 16,
            "method": "tools/call",
            "params": {"name": "vibrate", "arguments": {"level": 30}}
        }));
        assert_eq!(status, 200);
        let json = parse_json(&body);
        assert_eq!(json["result"]["isError"], true);
        assert!(json["result"]["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("设备未连接"));
        assert_eq!(server.backend.calls().len(), before);

        let (status, body) = call(json!({
            "jsonrpc": "2.0",
            "id": 17,
            "method": "tools/call",
            "params": {"name": "get_status", "arguments": {}}
        }));
        assert_eq!(status, 200);
        let json = parse_json(&body);
        assert_eq!(json["result"]["isError"], false);
        let status_text: Value =
            serde_json::from_str(json["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
        assert_eq!(status_text["connected"], false);

        // stop 在未连接时也是幂等成功。
        let (status, body) = call(json!({
            "jsonrpc": "2.0",
            "id": 18,
            "method": "tools/call",
            "params": {"name": "stop", "arguments": {}}
        }));
        assert_eq!(status, 200);
        assert_eq!(parse_json(&body)["result"]["isError"], false);
    }

    fn set_cookie_from(headers: &[(String, String)]) -> Option<String> {
        headers
            .iter()
            .find(|(name, _)| name.eq_ignore_ascii_case("set-cookie"))
            .map(|(_, value)| value.clone())
    }

    fn cookie_value(set_cookie: &str) -> String {
        set_cookie
            .split(';')
            .next()
            .unwrap()
            .trim()
            .to_string()
    }

    fn exchange(port: u16, ticket: &str, cookie: Option<&str>) -> (u16, Vec<(String, String)>, String) {
        let body = json!({"ticket": ticket}).to_string();
        let headers = cookie.map(|c| vec![("Cookie", c)]).unwrap_or_default();
        http_full(port, "POST", "/share/session", &headers, Some(&body))
    }

    #[test]
    fn share_page_and_ticket_exchange_issue_httponly_samesite_cookie() {
        let server = TestServer::start("secret-key-123");
        let ticket = server.share.start().ticket.unwrap();

        let (status, headers, body) = http_full(server.port, "GET", "/share", &[], None);
        assert_eq!(status, 200);
        assert!(headers
            .iter()
            .any(|(name, value)| name.eq_ignore_ascii_case("content-type")
                && value.starts_with("text/html")));
        assert!(body.contains("访客控制"));
        assert!(body.contains("location.hash"));
        assert!(body.contains("history.replaceState"));
        assert!(body.contains("/share/session"));
        assert!(body.contains("clearTicketFromHash"));
        assert!(body.contains("id=\"retryBtn\""));
        assert!(body.contains("#0b0a0d"), "page should use Noir Rose dark tokens");
        assert!(body.contains("#b51f55"), "page should use Noir Rose light accent");
        assert!(!body.contains("电量"));
        assert!(!body.contains("加热"));
        assert!(!body.contains("statusBattery"));
        assert!(!body.contains("statusHeating"));
        assert!(!body.contains(&ticket), "page must not embed the ticket");

        let (status, _, body) = exchange(server.port, "wrong-ticket", None);
        assert_eq!(status, 401);
        assert_eq!(parse_json(&body)["ok"], false);

        let (status, headers, body) = exchange(server.port, &ticket, None);
        assert_eq!(status, 200);
        assert_eq!(parse_json(&body)["ok"], true);
        let set_cookie = set_cookie_from(&headers).expect("Set-Cookie header");
        assert!(set_cookie.contains(&format!("{SHARE_COOKIE}=")));
        assert!(set_cookie.contains("HttpOnly"));
        assert!(set_cookie.contains("SameSite=Strict"));
        assert!(set_cookie.contains("Path=/share"));
    }

    #[test]
    fn guest_session_can_only_use_status_vibrate_timed_stop_and_presets() {
        let key = "secret-key-123";
        let server = TestServer::start(key);
        let ticket = server.share.start().ticket.unwrap();
        let (_, headers, _) = exchange(server.port, &ticket, None);
        let cookie = cookie_value(&set_cookie_from(&headers).unwrap());

        let guest = |method: &str, path: &str, body: Option<&str>| {
            let cookie_ref = cookie.as_str();
            http_full(server.port, method, path, &[("Cookie", cookie_ref)], body)
        };

        let (status, _, body) = guest("GET", "/share/api/status", None);
        assert_eq!(status, 200);
        let json = parse_json(&body);
        assert_eq!(json["connected"], true);
        for forbidden in ["battery", "heating", "sound_on", "capabilities"] {
            assert!(
                json.get(forbidden).is_none(),
                "guest status must not expose {forbidden}: {json}"
            );
        }
        assert!(json.get("wave").is_some());

        let (status, _, body) = guest("POST", "/share/api/vibrate", Some(r#"{"level":30}"#));
        assert_eq!(status, 200);
        let json = parse_json(&body);
        assert_eq!(json["ok"], true);
        for forbidden in ["battery", "heating", "sound_on", "capabilities"] {
            assert!(
                json.get(forbidden).is_none(),
                "guest action response must not expose {forbidden}: {json}"
            );
        }
        assert!(server
            .backend
            .calls()
            .contains(&BackendCall::Vibrate(15)));
        let (status, _, _) = guest(
            "POST",
            "/share/api/vibrate",
            Some(r#"{"level":30,"seconds":30}"#),
        );
        assert_eq!(status, 200);
        assert!(server
            .backend
            .calls()
            .contains(&BackendCall::Wave(vec![(30.0, 30.0)], false)));

        let (status, _, _) = guest("POST", "/share/api/mode", Some(r#"{"mode":7}"#));
        assert_eq!(status, 200);
        assert!(server.backend.calls().contains(&BackendCall::SetMode(7)));

        let (status, _, _) = guest("POST", "/share/api/stop", Some("{}"));
        assert_eq!(status, 200);
        assert!(server.backend.calls().contains(&BackendCall::Stop));

        // 参数校验保持在访客面上。
        let (status, _, _) = guest("POST", "/share/api/vibrate", Some(r#"{"level":30,"seconds":5}"#));
        assert_eq!(status, 400);
        let (status, _, _) = guest("POST", "/share/api/mode", Some(r#"{"mode":11}"#));
        assert_eq!(status, 400);

        // 无访客会话拒绝。
        let (status, _, _) = http_full(server.port, "GET", "/share/api/status", &[], None);
        assert_eq!(status, 401);

        let calls_before = server.backend.calls();

        // 访客会话不能使用既有 API Key 通道（即使路径在普通接口里存在）。
        for (method, path, body) in [
            ("GET", "/status", None),
            ("POST", "/vibrate", Some(r#"{"level":30}"#)),
            ("POST", "/wave", Some(r#"{"strength":10,"seconds":1}"#)),
            ("POST", "/heat", Some(r#"{"on":true}"#)),
            ("POST", "/mcp", Some(r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}"#)),
        ] {
            let (status, _, _) = guest(method, path, body);
            assert_eq!(status, 401, "{method} {path}");
        }

        // 访客面不存在波形/加热等越权能力。
        for (method, path, body) in [
            ("POST", "/share/api/wave", Some(r#"{"steps":[{"strength":10,"seconds":1}]}"#)),
            ("POST", "/share/api/heat", Some(r#"{"on":true}"#)),
            ("GET", "/share/api/wave", None),
            ("POST", "/share/api/status", Some("{}")),
        ] {
            let (status, _, _) = guest(method, path, body);
            assert!(matches!(status, 401 | 403 | 404), "{method} {path} -> {status}");
        }
        assert_eq!(server.backend.calls(), calls_before, "rejected guest requests must not reach device");
    }

    #[test]
    fn second_guest_is_rejected_while_existing_session_reconnects_and_disconnect_frees_slot() {
        let server = TestServer::start("secret-key-123");
        let ticket = server.share.start().ticket.unwrap();

        let (status, headers, _) = exchange(server.port, &ticket, None);
        assert_eq!(status, 200);
        let cookie = cookie_value(&set_cookie_from(&headers).unwrap());

        // 同一访客刷新/重连复用名额。
        let (status, headers, _) = exchange(server.port, &ticket, Some(&cookie));
        assert_eq!(status, 200);
        let reused = cookie_value(&set_cookie_from(&headers).unwrap());
        assert_eq!(reused, cookie);

        // 第二名访客拿到明确拒绝（409）。
        let (status, _, body) = exchange(server.port, &ticket, None);
        assert_eq!(status, 409);
        assert!(parse_json(&body)["error"]
            .as_str()
            .unwrap()
            .contains("已有其他访客在线"));

        // 桌面切换开访客后释放名额，旧会话立即失效。
        server.share.disconnect_guest();
        let (status, _, _) = http_full(
            server.port,
            "GET",
            "/share/api/status",
            &[("Cookie", cookie.as_str())],
            None,
        );
        assert_eq!(status, 401);
        let (status, headers, _) = exchange(server.port, &ticket, None);
        assert_eq!(status, 200);
        let fresh = cookie_value(&set_cookie_from(&headers).unwrap());
        assert_ne!(fresh, cookie);
    }

    #[test]
    fn closing_share_invalidates_ticket_and_sessions_immediately() {
        let server = TestServer::start("secret-key-123");
        let ticket = server.share.start().ticket.unwrap();
        let (_, headers, _) = exchange(server.port, &ticket, None);
        let cookie = cookie_value(&set_cookie_from(&headers).unwrap());

        server.share.stop();

        let (status, _, _) = http_full(
            server.port,
            "GET",
            "/share/api/status",
            &[("Cookie", cookie.as_str())],
            None,
        );
        assert!(matches!(status, 401 | 410));
        let (status, _, _) = exchange(server.port, &ticket, None);
        assert_eq!(status, 401);
        let (status, _, _) = http_full(server.port, "GET", "/share", &[], None);
        assert_eq!(status, 200, "guest page still loads and shows share ended");
    }

    #[test]
    fn wrong_ticket_rate_limit_is_isolated_from_local_api_key_access() {
        let key = "secret-key-123";
        let server = TestServer::start(key);
        let ticket = server.share.start().ticket.unwrap();

        for _ in 0..MAX_AUTH_FAILURES {
            let (status, _, _) = exchange(server.port, "wrong-ticket", None);
            assert_eq!(status, 401);
        }
        let (status, _, body) = exchange(server.port, "wrong-ticket", None);
        assert_eq!(status, 429);
        assert_eq!(parse_json(&body)["ok"], false);

        // 本机 API Key 通道不受分享票据限速影响。
        let (status, _) = http_raw(
            server.port,
            "GET",
            "/status",
            &[("X-API-Key", key)],
            None,
        );
        assert_eq!(status, 200);
        let (status, _) = http_raw(server.port, "POST", "/vibrate", &[("X-API-Key", key)], Some(r#"{"level":30}"#));
        assert_eq!(status, 200);
        let _ = ticket;
    }

    #[test]
    fn guest_status_reports_disconnected_device_clearly_and_stop_still_rejects() {
        let server = TestServer::start("secret-key-123");
        let ticket = server.share.start().ticket.unwrap();
        let (_, headers, _) = exchange(server.port, &ticket, None);
        let cookie = cookie_value(&set_cookie_from(&headers).unwrap());
        server.backend.set_connected(false);

        let (status, _, body) = http_full(
            server.port,
            "GET",
            "/share/api/status",
            &[("Cookie", cookie.as_str())],
            None,
        );
        assert_eq!(status, 503);
        assert_eq!(parse_json(&body)["error"], "设备未连接");

        let (status, _, body) = http_full(
            server.port,
            "POST",
            "/share/api/vibrate",
            &[("Cookie", cookie.as_str())],
            Some(r#"{"level":30}"#),
        );
        assert_eq!(status, 503);
        assert_eq!(parse_json(&body)["error"], "设备未连接");
    }
}
