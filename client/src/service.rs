use std::collections::{HashMap, VecDeque};
use std::io::Read;
use std::net::IpAddr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use serde_json::{json, Value};
use tiny_http::{Header, Method, Request, Response, Server};

use crate::controller::Controller;
use pulsemuse_core::device::{ControlSource, Device, DeviceAction};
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

    fn set_sound(&self, _on: bool) -> Result<(), String> {
        Err("当前后端不支持声音共鸣".into())
    }

    fn set_sensitivity(&self, _value: f64) -> Result<(), String> {
        Err("当前后端不支持声音共鸣".into())
    }
}

impl ServiceBackend for Controller {
    fn api_key(&self) -> String {
        self.service_key()
    }

    fn device(&self) -> &dyn Device {
        self
    }

    fn set_sound(&self, on: bool) -> Result<(), String> {
        Controller::set_sound(self, on);
        Ok(())
    }

    fn set_sensitivity(&self, value: f64) -> Result<(), String> {
        Controller::set_sensitivity(self, value);
        Ok(())
    }
}

const MAX_AUTH_FAILURES: u32 = 5;
const AUTH_LOCKOUT: Duration = Duration::from_secs(30);
const MAX_BODY_BYTES: usize = 1024 * 1024;

#[derive(Default)]
struct AuthLimiter {
    failures: u32,
    blocked_until: Option<Instant>,
    last_failure: Option<Instant>,
}

impl AuthLimiter {
    fn is_blocked(&mut self, now: Instant) -> bool {
        match self.blocked_until {
            Some(until) if now < until => true,
            Some(_) => {
                self.blocked_until = None;
                self.failures = 0;
                self.last_failure = None;
                false
            }
            None => false,
        }
    }

    fn record_failure(&mut self, now: Instant) {
        self.last_failure = Some(now);
        self.failures += 1;
        if self.failures >= MAX_AUTH_FAILURES {
            self.blocked_until = Some(now + AUTH_LOCKOUT);
            self.failures = 0;
        }
    }

    fn record_success(&mut self) {
        self.failures = 0;
        self.last_failure = None;
    }

    fn is_stale(&mut self, now: Instant) -> bool {
        if self.is_blocked(now) {
            return false;
        }
        self.last_failure
            .map(|at| now.duration_since(at) >= AUTH_LOCKOUT)
            .unwrap_or(true)
    }
}

/// 按客户端身份隔离失败计数；Funnel 代理后使用可信代理追加的 X-Forwarded-For。
#[derive(Default)]
struct AuthLimiters {
    clients: HashMap<String, AuthLimiter>,
    fallback: AuthLimiter,
}

impl AuthLimiters {
    fn limiter_for(&mut self, key: Option<&str>, now: Instant) -> &mut AuthLimiter {
        if self.clients.len() > 256 {
            let mut stale = Vec::new();
            for (key, limiter) in self.clients.iter_mut() {
                if limiter.is_stale(now) {
                    stale.push(key.clone());
                }
            }
            for key in stale {
                self.clients.remove(&key);
            }
        }
        match key {
            Some(key) => self.clients.entry(key.to_string()).or_default(),
            None => &mut self.fallback,
        }
    }
}

struct SharedLimiters {
    inner: Mutex<AuthLimiters>,
}

impl Default for SharedLimiters {
    fn default() -> Self {
        Self {
            inner: Mutex::new(AuthLimiters::default()),
        }
    }
}

impl SharedLimiters {
    fn is_blocked(&self, key: Option<&str>, now: Instant) -> bool {
        let mut inner = self.inner.lock().unwrap();
        inner.limiter_for(key, now).is_blocked(now)
    }

    fn record_failure(&self, key: Option<&str>, now: Instant) {
        let mut inner = self.inner.lock().unwrap();
        inner.limiter_for(key, now).record_failure(now);
    }

    fn record_success(&self, key: Option<&str>, now: Instant) {
        let mut inner = self.inner.lock().unwrap();
        inner.limiter_for(key, now).record_success();
    }
}

fn request_client_key(request: &Request) -> Option<String> {
    let remote = request.remote_addr().map(|addr| addr.ip());
    if let Some(ip) = remote {
        if ip.is_loopback() {
            if let Some(header) = request
                .headers()
                .iter()
                .find(|h| h.field.equiv("X-Forwarded-For"))
            {
                // 可信代理（Tailscale Funnel）在末尾追加真实客户端地址；只取最后一项，
                // 末尾不是合法地址时视为不可信并退回回环地址，不跳过无效尾项。
                if let Some(last) = header.value.as_str().rsplit(',').next() {
                    if let Ok(parsed) = last.trim().parse::<IpAddr>() {
                        return Some(parsed.to_string());
                    }
                }
            }
        }
        return Some(ip.to_string());
    }
    None
}

const GUEST_QUEUE_CAPACITY: usize = 64;

struct GuestQueue {
    pending: Mutex<VecDeque<Request>>,
    ready: Condvar,
}

impl GuestQueue {
    fn new() -> Self {
        Self {
            pending: Mutex::new(VecDeque::new()),
            ready: Condvar::new(),
        }
    }

    fn push(&self, request: Request) -> Result<(), Request> {
        let mut queue = self.pending.lock().unwrap();
        if queue.len() >= GUEST_QUEUE_CAPACITY {
            return Err(request);
        }
        queue.push_back(request);
        drop(queue);
        self.ready.notify_one();
        Ok(())
    }

    fn pop(&self, stop: &AtomicBool, timeout: Duration) -> Option<Request> {
        let mut queue = self.pending.lock().unwrap();
        if queue.is_empty() && !stop.load(Ordering::SeqCst) {
            let (guard, _) = self.ready.wait_timeout(queue, timeout).unwrap();
            queue = guard;
        }
        queue.pop_front()
    }
}

pub fn run(
    server: Server,
    backend: Arc<dyn ServiceBackend>,
    stop: Arc<AtomicBool>,
    share: Arc<ShareState>,
) {
    let limiters = Arc::new(SharedLimiters::default());
    let share_limiters = Arc::new(SharedLimiters::default());
    let queue = Arc::new(GuestQueue::new());
    const GUEST_WORKERS: usize = 8;
    for _ in 0..GUEST_WORKERS {
        let backend = backend.clone();
        let stop = stop.clone();
        let share = share.clone();
        let limiters = limiters.clone();
        let share_limiters = share_limiters.clone();
        let queue = queue.clone();
        std::thread::spawn(move || {
            while !stop.load(Ordering::SeqCst) {
                let Some(request) = queue.pop(&stop, Duration::from_millis(200)) else {
                    continue;
                };
                handle(
                    request,
                    backend.as_ref(),
                    &limiters,
                    &share_limiters,
                    share.as_ref(),
                );
            }
        });
    }
    while !stop.load(Ordering::SeqCst) {
        match server.recv_timeout(Duration::from_millis(200)) {
            Ok(Some(request)) => {
                let url = request.url().to_owned();
                let path = url.split('?').next().unwrap_or("/");
                let is_guest = path == "/"
                    || path == "/session"
                    || path.starts_with("/api/")
                    || path == "/share"
                    || path.starts_with("/share/");
                if is_guest {
                    if let Err(request) = queue.push(request) {
                        respond(
                            request,
                            503,
                            json!({"ok": false, "error": "访客服务繁忙，请稍后重试"}),
                        );
                    }
                } else {
                    handle(
                        request,
                        backend.as_ref(),
                        &limiters,
                        &share_limiters,
                        share.as_ref(),
                    );
                }
            }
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
        .with_chunked_threshold(usize::MAX)
        .with_status_code(code)
        .with_header(
            Header::from_bytes(&b"Content-Type"[..], content_type.as_bytes()).unwrap(),
        )
        .with_header(Header::from_bytes(&b"Cache-Control"[..], &b"no-store"[..]).unwrap())
        .with_header(Header::from_bytes(&b"X-Content-Type-Options"[..], &b"nosniff"[..]).unwrap())
        .with_header(Header::from_bytes(&b"X-Frame-Options"[..], &b"DENY"[..]).unwrap())
        .with_header(Header::from_bytes(&b"Referrer-Policy"[..], &b"no-referrer"[..]).unwrap());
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
    use rand::distributions::Alphanumeric;
    use rand::Rng;
    let nonce: String = rand::thread_rng()
        .sample_iter(&Alphanumeric)
        .take(24)
        .map(char::from)
        .collect();
    let body = html.replace("__CSP_NONCE__", &nonce);
    let csp = format!(
        "default-src 'none'; script-src 'nonce-{nonce}'; style-src 'nonce-{nonce}'; connect-src 'self'; img-src 'self' data:; base-uri 'none'; form-action 'none'; frame-ancestors 'none'"
    );
    respond_raw(
        request,
        code,
        HTML_CONTENT_TYPE,
        body,
        &[
            (b"Content-Security-Policy", csp.as_bytes()),
            (
                b"Permissions-Policy",
                b"camera=(), microphone=(), geolocation=()",
            ),
        ],
    );
}

fn respond_with_cookie(request: Request, code: u16, value: Value, cookie: String) {
    respond_json(
        request,
        code,
        &value,
        &[(b"Set-Cookie", cookie.as_bytes())],
    );
}

fn guest_post_guard(request: &Request) -> Result<(), (u16, &'static str)> {
    if let Some(header) = request
        .headers()
        .iter()
        .find(|h| h.field.equiv("Sec-Fetch-Site"))
    {
        let site = header.value.as_str().trim();
        if !site.eq_ignore_ascii_case("same-origin") && !site.eq_ignore_ascii_case("none") {
            return Err((403, "禁止跨站请求"));
        }
    }
    let json = request
        .headers()
        .iter()
        .find(|h| h.field.equiv("Content-Type"))
        .map(|h| {
            h.value
                .as_str()
                .trim()
                .to_ascii_lowercase()
                .starts_with("application/json")
        })
        .unwrap_or(false);
    if !json {
        return Err((415, "Content-Type 必须是 application/json"));
    }
    Ok(())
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
    if let Some(len) = request
        .headers()
        .iter()
        .find(|h| h.field.equiv("Content-Length"))
        .and_then(|h| h.value.as_str().trim().parse::<usize>().ok())
    {
        if len > MAX_BODY_BYTES {
            return Err("请求体过大".into());
        }
    }
    let mut text = String::new();
    {
        let reader = request.as_reader();
        reader
            .take((MAX_BODY_BYTES + 1) as u64)
            .read_to_string(&mut text)
            .map_err(|_| "读取请求体失败".to_string())?;
    }
    if text.len() > MAX_BODY_BYTES {
        return Err("请求体过大".into());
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
    for key in ["connected", "running", "mode", "mode_label", "sound_on"] {
        if let Some(value) = status.get(key) {
            out.insert(key.into(), value.clone());
        }
    }
    let wave = status.get("wave").and_then(Value::as_object).map(|wave| {
        let mut projected = serde_json::Map::new();
        for key in ["active", "strength", "index", "total", "remaining", "loop"] {
            if let Some(value) = wave.get(key) {
                projected.insert(key.into(), value.clone());
            }
        }
        Value::Object(projected)
    });
    out.insert("wave".into(), wave.unwrap_or(Value::Null));
    Value::Object(out)
}

fn respond_with_device_status(request: Request, backend: &dyn ServiceBackend) {
    match backend.device().status() {
        Ok(status) => respond(request, 200, ok_status(guest_status_payload(status))),
        Err(e) => respond(request, 503, json!({"ok": false, "error": e})),
    }
}

fn execute_device_action(request: Request, backend: &dyn ServiceBackend, action: DeviceAction) {
    let device = backend.device();
    if !device.is_connected() {
        respond(request, 503, json!({"ok": false, "error": "设备未连接"}));
        return;
    }
    if let Err(e) = device.execute(ControlSource::Interface, action) {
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
    share_limiters: &SharedLimiters,
) {
    let ip = request_client_key(&request);
    let now = Instant::now();
    if share_limiters.is_blocked(ip.as_deref(), now) {
        respond(
            request,
            429,
            json!({"ok": false, "error": "分享票据尝试次数过多，请稍后再试"}),
        );
        return;
    }
    if let Err((code, error)) = guest_post_guard(&request) {
        respond(request, code, json!({"ok": false, "error": error}));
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
            share_limiters.record_success(ip.as_deref(), now);
            let cookie = format!(
                "{SHARE_COOKIE}={token}; HttpOnly; SameSite=Strict; Secure; Path=/share"
            );
            respond_with_cookie(request, 200, json!({"ok": true}), cookie);
        }
        ExchangeOutcome::Busy => {
            share_limiters.record_success(ip.as_deref(), now);
            respond(
                request,
                409,
                json!({"ok": false, "error": "已有其他访客在线，请稍后再试"}),
            );
        }
        ExchangeOutcome::Invalid => {
            share_limiters.record_failure(ip.as_deref(), now);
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

    if *method == Method::Post {
        if let Err((code, error)) = guest_post_guard(&request) {
            respond(request, code, json!({"ok": false, "error": error}));
            return;
        }
    }
    let allowed = (*method == Method::Get && path == "/share/api/status")
        || (*method == Method::Post
            && matches!(
                path,
                "/share/api/vibrate"
                    | "/share/api/stop"
                    | "/share/api/mode"
                    | "/share/api/wave"
                    | "/share/api/sound"
                    | "/share/api/sensitivity"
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
            let action = match pulsemuse_core::tools::parse_vibrate_args_with_limits(
                &body,
                pulsemuse_core::tools::ControlLimits {
                    min_level: 0,
                    min_seconds: 30.0,
                },
            ) {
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
        "/share/api/wave" => {
            let body = match read_body(&mut request) {
                Ok(body) => body,
                Err(e) => {
                    respond(request, 400, json!({"ok": false, "error": e}));
                    return;
                }
            };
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
                    respond(request, 400, json!({"ok": false, "error": "\"loop\" 必须是 true 或 false"}));
                    return;
                }
            };
            execute_device_action(request, backend, DeviceAction::Wave { steps, loop_: loop_flag });
        }
        "/share/api/sound" => {
            let body = match read_body(&mut request) {
                Ok(body) => body,
                Err(e) => {
                    respond(request, 400, json!({"ok": false, "error": e}));
                    return;
                }
            };
            let Some(on) = body.get("on").and_then(Value::as_bool) else {
                respond(request, 400, json!({"ok": false, "error": "\"on\" 必须是 true 或 false"}));
                return;
            };
            if !backend.device().is_connected() {
                respond(request, 503, json!({"ok": false, "error": "设备未连接"}));
                return;
            }
            if let Err(e) = backend.set_sound(on) {
                respond(request, 400, json!({"ok": false, "error": e}));
                return;
            }
            respond_with_device_status(request, backend);
        }
        "/share/api/sensitivity" => {
            let body = match read_body(&mut request) {
                Ok(body) => body,
                Err(e) => {
                    respond(request, 400, json!({"ok": false, "error": e}));
                    return;
                }
            };
            let value = match body.get("value").and_then(Value::as_f64) {
                Some(v) if (0.0..=100.0).contains(&v) => v,
                _ => {
                    respond(request, 400, json!({"ok": false, "error": "\"value\" 必须是 0–100 的数字"}));
                    return;
                }
            };
            if !backend.device().is_connected() {
                respond(request, 503, json!({"ok": false, "error": "设备未连接"}));
                return;
            }
            if let Err(e) = backend.set_sensitivity(value) {
                respond(request, 400, json!({"ok": false, "error": e}));
                return;
            }
            respond_with_device_status(request, backend);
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
    if let Err(e) = device.execute(ControlSource::Interface, action) {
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
    limiters: &SharedLimiters,
    share_limiters: &SharedLimiters,
    share: &ShareState,
) {
    let method = request.method().clone();
    let url = request.url().to_string();
    let path = url.split('?').next().unwrap_or("/").to_string();
    let ip = request_client_key(&request);

    // Tailscale Funnel 以 --set-path=/share 挂载时会剥掉 /share 前缀再转发：
    // 公网 /share -> 本地 /，/share/session -> /session，/share/api/* -> /api/*。
    let stripped = if path == "/" {
        Some("/share".to_owned())
    } else if path == "/session" {
        Some("/share/session".to_owned())
    } else if path.starts_with("/api/") {
        Some(format!("/share{path}"))
    } else {
        None
    };
    let path = stripped.as_deref().unwrap_or(path.as_str());

    // 访客页面与 API 只允许本机直连或 ShareGate（同为回环连接）访问；
    // 接口服务监听 0.0.0.0 时，局域网客户端不能绕过限时网关直接打访客入口。
    if (path == "/share" || path.starts_with("/share/"))
        && !request
            .remote_addr()
            .map(|addr| addr.ip().is_loopback())
            .unwrap_or(false)
    {
        respond(
            request,
            403,
            json!({"ok": false, "error": "访客页面仅允许本机或分享网关访问"}),
        );
        return;
    }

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
    if limiters.is_blocked(ip.as_deref(), now) {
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
            limiters.record_failure(ip.as_deref(), now);
            respond(
                request,
                401,
                json!({"ok": false, "error": "鉴权失败：缺少或错误的 API Key"}),
            );
            return;
        }
        limiters.record_success(ip.as_deref(), now);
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
        Sound(bool),
        Sensitivity(u16),
    }

    /// 测试用记录型假后端：实现普通接口所需的 `ServiceBackend`。
    struct RecordingBackend {
        key: String,
        connected: AtomicBool,
        failure: Mutex<Option<String>>,
        calls: Mutex<Vec<BackendCall>>,
        status: Mutex<Value>,
        last_source: Mutex<Option<ControlSource>>,
    }

    impl RecordingBackend {
        fn new(key: &str) -> Self {
            RecordingBackend {
                key: key.to_string(),
                connected: AtomicBool::new(true),
                failure: Mutex::new(None),
                calls: Mutex::new(Vec::new()),
                last_source: Mutex::new(None),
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

        fn last_source(&self) -> Option<ControlSource> {
            *self.last_source.lock().unwrap()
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
        fn kind(&self) -> pulsemuse_core::device::DeviceKind {
            pulsemuse_core::device::DeviceKind::TfRock
        }

        fn capabilities(&self) -> pulsemuse_core::device::DeviceCapabilities {
            pulsemuse_core::device::DeviceCapabilities::tfrock()
        }

        fn is_connected(&self) -> bool {
            self.connected.load(Ordering::SeqCst)
        }

        fn execute(
            &self,
            source: ControlSource,
            action: DeviceAction,
        ) -> Result<(), String> {
            *self.last_source.lock().unwrap() = Some(source);
            match action {
                DeviceAction::Vibrate { level } => {
                    self.record(BackendCall::Vibrate(level as i64))
                }
                DeviceAction::SetLevels { levels } => {
                    let max = *levels.iter().max().unwrap_or(&0);
                    self.record(BackendCall::Vibrate((max / 2) as i64))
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

        fn set_sound(&self, on: bool) -> Result<(), String> {
            self.record(BackendCall::Sound(on))?;
            if let Some(status) = self.status.lock().unwrap().as_object_mut() {
                status.insert("sound_on".into(), Value::Bool(on));
            }
            Ok(())
        }

        fn set_sensitivity(&self, value: f64) -> Result<(), String> {
            self.record(BackendCall::Sensitivity(value.round() as u16))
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
        assert_eq!(server.backend.last_source(), Some(ControlSource::Interface));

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
        assert_eq!(server.backend.last_source(), Some(ControlSource::Interface));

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
        for endpoint in [
            "/share/api/status",
            "/share/api/vibrate",
            "/share/api/stop",
            "/share/api/mode",
            "/share/api/wave",
            "/share/api/sound",
            "/share/api/sensitivity",
        ] {
            assert!(body.contains(endpoint), "guest page must reference {endpoint}");
        }
        for field in ["connected", "running", "sound_on", "wave"] {
            assert!(body.contains(field), "guest page must render status field {field}");
        }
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
        assert!(set_cookie.contains("Secure"));
        assert!(set_cookie.contains("Path=/share"));
    }

    #[test]
    fn funnel_stripped_paths_reach_guest_surface_only() {
        let server = TestServer::start("secret-key-123");
        let ticket = server.share.start().ticket.unwrap();

        // Funnel 以 --set-path=/share 挂载时会剥掉前缀：公网 GET /share 到达本地 "/"。
        let (status, headers, body) = http_full(server.port, "GET", "/", &[], None);
        assert_eq!(status, 200);
        assert!(headers
            .iter()
            .any(|(name, value)| name.eq_ignore_ascii_case("content-type")
                && value.starts_with("text/html")));
        assert!(body.contains("访客控制"));

        // 公网 POST /share/session 到达本地 "/session"。
        let body = json!({"ticket": ticket}).to_string();
        let (status, headers, _) = http_full(server.port, "POST", "/session", &[], Some(&body));
        assert_eq!(status, 200);
        let cookie = cookie_value(&set_cookie_from(&headers).unwrap());

        // 公网 GET /share/api/status 到达本地 "/api/status"。
        let (status, _, body) = http_full(
            server.port,
            "GET",
            "/api/status",
            &[("Cookie", &cookie)],
            None,
        );
        assert_eq!(status, 200);
        let stripped_status = parse_json(&body);
        assert_eq!(stripped_status["ok"], true);
        assert!(stripped_status.get("connected").is_some());
        for forbidden in ["battery", "heating", "capabilities"] {
            assert!(stripped_status.get(forbidden).is_none());
        }
        // 公网 POST /share/api/vibrate 到达本地 /api/vibrate。
        let (status, _, _) = http_full(
            server.port,
            "POST",
            "/api/vibrate",
            &[("Cookie", &cookie)],
            Some(r#"{"level":30}"#),
        );
        assert_eq!(status, 200);
        assert!(server.backend.calls().contains(&BackendCall::Vibrate(15)));

        // 去掉前缀的本地路径不会绕过既有 API Key 鉴权或暴露其它接口。
        let (status, _, _) = http_full(
            server.port,
            "GET",
            "/status",
            &[("Cookie", &cookie)],
            None,
        );
        assert_eq!(status, 401);
        let (status, _, _) = http_full(server.port, "POST", "/session", &[], Some("{}"));
        assert_eq!(status, 401);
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
        for forbidden in ["battery", "heating", "capabilities"] {
            assert!(
                json.get(forbidden).is_none(),
                "guest status must not expose {forbidden}: {json}"
            );
        }
        assert!(json.get("sound_on").is_some());
        assert!(json.get("wave").is_some());

        let (status, _, body) = guest("POST", "/share/api/vibrate", Some(r#"{"level":30}"#));
        assert_eq!(status, 200);
        let json = parse_json(&body);
        assert_eq!(json["ok"], true);
        for forbidden in ["battery", "heating", "capabilities"] {
            assert!(
                json.get(forbidden).is_none(),
                "guest action response must not expose {forbidden}: {json}"
            );
        }
        assert!(server
            .backend
            .calls()
            .contains(&BackendCall::Vibrate(15)));
        assert_eq!(server.backend.last_source(), Some(ControlSource::Interface));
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
        let (status, _, _) = guest(
            "POST",
            "/share/api/vibrate",
            Some(r#"{"level":30,"seconds":1e30}"#),
        );
        assert_eq!(status, 400);
        let (status, _, _) = guest(
            "POST",
            "/share/api/vibrate",
            Some(r#"{"level":30,"seconds":30.5}"#),
        );
        assert_eq!(status, 200);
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
        assert_eq!(
            server.backend.calls(),
            calls_before,
            "cookie-authenticated ordinary/MCP requests must not reach device"
        );

        // 访客可使用的四种模式：波形、声音共鸣与敏感度；加热仍对访客关闭。
        let (status, _, _) = guest(
            "POST",
            "/share/api/wave",
            Some(r#"{"steps":[{"strength":25,"seconds":2}],"loop":true}"#),
        );
        assert_eq!(status, 200);
        assert!(server
            .backend
            .calls()
            .contains(&BackendCall::Wave(vec![(25.0, 2.0)], true)));
        let (status, _, body) = guest("POST", "/share/api/sound", Some(r#"{"on":true}"#));
        assert_eq!(status, 200);
        assert_eq!(parse_json(&body)["sound_on"], true);
        assert!(server.backend.calls().contains(&BackendCall::Sound(true)));
        let (status, _, _) = guest(
            "POST",
            "/share/api/sensitivity",
            Some(r#"{"value":72}"#),
        );
        assert_eq!(status, 200);
        assert!(server
            .backend
            .calls()
            .contains(&BackendCall::Sensitivity(72)));

        let calls_before_rejected = server.backend.calls();

        // 访客面不存在加热等越权能力；错误参数被拒绝。
        for (method, path, body) in [
            ("POST", "/share/api/heat", Some(r#"{"on":true}"#)),
            ("GET", "/share/api/wave", None),
            ("POST", "/share/api/status", Some("{}")),
            ("POST", "/share/api/sound", Some(r#"{"on":"yes"}"#)),
            ("POST", "/share/api/sensitivity", Some(r#"{"value":120}"#)),
            ("POST", "/share/api/wave", Some(r#"{"steps":[]}"#)),
        ] {
            let (status, _, _) = guest(method, path, body);
            assert!(matches!(status, 400..=404), "{method} {path} -> {status}");
        }
        assert_eq!(
            server.backend.calls(),
            calls_before_rejected,
            "rejected guest requests must not reach device"
        );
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

    #[test]
    fn auth_limiter_locks_out_and_recovers_per_ip() {
        let mut limiters = AuthLimiters::default();
        let now = Instant::now();
        for _ in 0..MAX_AUTH_FAILURES {
            let limiter = limiters.limiter_for(Some("10.0.0.1"), now);
            assert!(!limiter.is_blocked(now));
            limiter.record_failure(now);
        }
        let limiter = limiters.limiter_for(Some("10.0.0.1"), now);
        assert!(limiter.is_blocked(now));
        assert!(!limiter.is_blocked(now + AUTH_LOCKOUT));
        assert!(!limiters.limiter_for(Some("10.0.0.2"), now).is_blocked(now));
    }

    #[test]
    fn share_gate_rejects_ambiguous_framing_and_oversized_requests() {
        use crate::share_gate::ShareGate;
        let server = TestServer::start("secret-key-123");
        let gate = ShareGate::start_with(server.port, Duration::from_secs(2), 2, 8).unwrap();
        let cases: [(Vec<u8>, &str); 4] = [
            (
                b"POST /session HTTP/1.1\r\nHost: x\r\nContent-Type: application/json\r\nContent-Length: 2\r\nContent-Length: 3\r\n\r\n{}".to_vec(),
                "HTTP/1.1 400",
            ),
            (
                b"POST /session HTTP/1.1\r\nHost: x\r\nContent-Type: application/json\r\nTransfer-Encoding: gzip\r\nContent-Length: 2\r\n\r\n{}".to_vec(),
                "HTTP/1.1 400",
            ),
            (
                format!(
                    "POST /session HTTP/1.1\r\nHost: x\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n",
                    MAX_BODY_BYTES + 1
                )
                .into_bytes(),
                "HTTP/1.1 413",
            ),
            (
                format!(
                    "GET /{} HTTP/1.1\r\nHost: x\r\n\r\n",
                    "a".repeat(crate::share_gate::MAX_HEADER_BYTES + 1024)
                )
                .into_bytes(),
                "HTTP/1.1 431",
            ),
        ];
        for (request, expected) in cases {
            let mut stream = TcpStream::connect(("127.0.0.1", gate.port())).unwrap();
            stream.write_all(&request).unwrap();
            stream.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
            let mut reply = String::new();
            let _ = std::io::Read::read_to_string(&mut stream, &mut reply);
            assert!(
                reply.starts_with(expected),
                "expected {expected}, got {:?}",
                reply.chars().take(60).collect::<String>()
            );
        }
    }

    #[test]
    fn share_gate_forwards_guest_exchange_and_api() {
        use crate::share_gate::ShareGate;
        let server = TestServer::start("secret-key-123");
        let ticket = server.share.start().ticket.unwrap();
        let gate = ShareGate::start_with(server.port, Duration::from_secs(2), 2, 4).unwrap();
        let body = serde_json::json!({ "ticket": ticket }).to_string();
        let (status, headers, _) =
            http_full(gate.port(), "POST", "/session", &[], Some(&body));
        assert_eq!(status, 200);
        let set_cookie = headers
            .iter()
            .find(|(name, _)| name.eq_ignore_ascii_case("set-cookie"))
            .map(|(_, value)| value.clone())
            .unwrap();
        assert!(set_cookie.contains("HttpOnly") && set_cookie.contains("Secure"));
        let cookie = set_cookie.split(';').next().unwrap().to_string();
        let (status, _, status_body) =
            http_full(gate.port(), "GET", "/api/status", &[("Cookie", &cookie)], None);
        assert_eq!(status, 200, "{status_body}");
        assert!(status_body.contains("\"ok\":true"));
    }

    #[test]
    fn share_gate_enforces_timeout_bounded_queue_and_recovers() {
        use crate::share_gate::ShareGate;
        let server = TestServer::start("secret-key-123");
        let gate = ShareGate::start_with(server.port, Duration::from_millis(500), 1, 1).unwrap();

        // 一个 slow 占满 worker + 一个排队。
        let mut slow = Vec::new();
        for _ in 0..2 {
            let mut s = TcpStream::connect(("127.0.0.1", gate.port())).unwrap();
            s.write_all(b"POST /session HTTP/1.1\r\nHost: x\r\nContent-Type: application/json\r\nContent-Length: 50\r\n\r\n{")
                .unwrap();
            slow.push(s);
            std::thread::sleep(Duration::from_millis(80));
        }
        // 队列已满，新连接立即 503。
        let mut extra = TcpStream::connect(("127.0.0.1", gate.port())).unwrap();
        extra
            .write_all(b"GET / HTTP/1.1\r\nHost: x\r\n\r\n")
            .unwrap();
        extra.set_read_timeout(Some(Duration::from_secs(1))).unwrap();
        let mut busy = String::new();
        std::io::Read::read_to_string(&mut extra, &mut busy).unwrap();
        assert!(busy.starts_with("HTTP/1.1 503"), "{busy}");

        // slow 请求在超时后收到 408 并被关闭。
        for mut s in slow {
            s.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
            let mut reply = String::new();
            std::io::Read::read_to_string(&mut s, &mut reply).unwrap();
            assert!(
                reply.starts_with("HTTP/1.1 408") || reply.starts_with("HTTP/1.1 400"),
                "{reply}"
            );
        }
        // worker 归还后正常访客请求恢复。
        let mut ok = TcpStream::connect(("127.0.0.1", gate.port())).unwrap();
        ok.write_all(b"GET / HTTP/1.1\r\nHost: x\r\n\r\n").unwrap();
        ok.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
        let mut page = String::new();
        std::io::Read::read_to_string(&mut ok, &mut page).unwrap();
        assert!(page.starts_with("HTTP/1.1 200"), "{}", page.chars().take(80).collect::<String>());
        assert!(page.contains("访客控制"));
    }

    #[test]
    fn oversized_declared_body_is_rejected_and_slow_guest_post_does_not_block_local_api() {
        let server = TestServer::start("secret-key-123");

        // 声明超过 1 MiB 的请求体在读取前被拒绝；不发 body 也能立刻收到 400。
        let request = format!(
            "POST /share/session HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            server.port,
            MAX_BODY_BYTES + 1
        );
        let mut stream = TcpStream::connect(("127.0.0.1", server.port)).unwrap();
        stream.write_all(request.as_bytes()).unwrap();
        let mut reply = String::new();
        std::io::Read::read_to_string(&mut stream, &mut reply).unwrap();
        assert!(reply.starts_with("HTTP/1.1 400"), "{reply}");

        // 一个挂起的公网请求不应阻塞本机普通接口。
        let mut slow = TcpStream::connect(("127.0.0.1", server.port)).unwrap();
        let slow_head = format!(
            "POST /share/session HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nContent-Type: application/json\r\nContent-Length: 100\r\n\r\n{{",
            server.port
        );
        slow.write_all(slow_head.as_bytes()).unwrap();
        std::thread::sleep(Duration::from_millis(80));
        let (status, _, _) = http_full(
            server.port,
            "GET",
            "/status",
            &[("X-API-Key", "secret-key-123")],
            None,
        );
        assert_eq!(status, 200);
        drop(slow);
    }

    #[test]
    fn guest_post_requires_json_content_type_and_same_origin() {
        let server = TestServer::start("secret-key-123");
        let ticket = server.share.start().ticket.unwrap();
        let (_, headers, _) = exchange(server.port, &ticket, None);
        let cookie = cookie_value(&set_cookie_from(&headers).unwrap());

        // 无 Content-Type 的简单跨站 POST 被拒绝。
        let body = format!("{{\"ticket\":\"{ticket}\"}}");
        let request = format!(
            "POST /share/session HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{}",
            server.port,
            body.len(),
            body
        );
        let mut stream = TcpStream::connect(("127.0.0.1", server.port)).unwrap();
        stream.write_all(request.as_bytes()).unwrap();
        let mut reply = String::new();
        std::io::Read::read_to_string(&mut stream, &mut reply).unwrap();
        assert!(reply.starts_with("HTTP/1.1 415"), "{reply}");

        let (status, _, _) = http_full(
            server.port,
            "POST",
            "/share/api/sound",
            &[("Cookie", &cookie), ("Sec-Fetch-Site", "cross-site")],
            Some(r#"{"on":true}"#),
        );
        assert_eq!(status, 403);
    }

    #[test]
    fn guest_sound_and_sensitivity_reject_disconnected_without_side_effect() {
        let server = TestServer::start("secret-key-123");
        let ticket = server.share.start().ticket.unwrap();
        let (_, headers, _) = exchange(server.port, &ticket, None);
        let cookie = cookie_value(&set_cookie_from(&headers).unwrap());
        server.backend.set_connected(false);
        let before = server.backend.calls();
        let (status, _, _) = http_full(
            server.port,
            "POST",
            "/share/api/sound",
            &[("Cookie", &cookie)],
            Some(r#"{"on":true}"#),
        );
        assert_eq!(status, 503);
        let (status, _, _) = http_full(
            server.port,
            "POST",
            "/share/api/sensitivity",
            &[("Cookie", &cookie)],
            Some(r#"{"value":60}"#),
        );
        assert_eq!(status, 503);
        assert_eq!(server.backend.calls(), before);
    }

    #[test]
    fn share_gate_only_forwards_guest_routes_and_rejects_control_bytes() {
        use crate::share_gate::ShareGate;
        let server = TestServer::start("secret-key-123");
        let gate = ShareGate::start_with(server.port, Duration::from_secs(2), 2, 8).unwrap();

        let send = |raw: &[u8]| {
            let mut stream = TcpStream::connect(("127.0.0.1", gate.port())).unwrap();
            stream.write_all(raw).unwrap();
            stream.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
            let mut reply = String::new();
            let _ = std::io::Read::read_to_string(&mut stream, &mut reply);
            reply
        };

        // Funnel 剥掉 /share 后，本地 /status、/mcp、/vibrate 等接口路径不得经网关转发。
        for (method, path) in [
            ("GET", "/status"),
            ("POST", "/mcp"),
            ("POST", "/vibrate"),
            ("GET", "/api/unknown"),
        ] {
            let request = format!(
                "{method} {path} HTTP/1.1\r\nHost: x\r\nContent-Type: application/json\r\nContent-Length: 2\r\n\r\n{{}}"
            );
            let reply = send(request.as_bytes());
            assert!(reply.starts_with("HTTP/1.1 404"), "{method} {path}: {reply}");
        }

        // 裸控制字符（NUL、裸 LF）触发 400，不透传到上游解析器。
        let nul = send(b"GET / HTTP/1.1\r\nHost: x\r\nX-Test: a\x00b\r\n\r\n");
        assert!(nul.starts_with("HTTP/1.1 400"), "{nul}");
        let bare_lf = send(b"GET / HTTP/1.1\r\nHost: x\r\nX-Test: a\nInjected: 1\r\n\r\n");
        assert!(bare_lf.starts_with("HTTP/1.1 400"), "{bare_lf}");

        assert!(server.backend.calls().is_empty());
    }
}
