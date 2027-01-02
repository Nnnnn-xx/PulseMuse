use std::collections::HashMap;
use std::io::Read;
use std::net::IpAddr;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use serde::Serialize;
use serde_json::{json, Value};
use tiny_http::{Header, Method, Request, Response, Server};

use crate::device::{ControlSource, Device, DeviceAction};
use crate::mcp;
use crate::secrets;
use crate::settings::{load_config, update_config};
use crate::wave;

pub const DEFAULT_API_PORT: u16 = 8765;
pub const DEFAULT_LISTEN: &str = "127.0.0.1";
pub const SERVICE_API_KEY_SECRET: &str = "service_api_key";
pub const MIN_API_KEY_LEN: usize = 16;

#[derive(Default)]
pub struct ServiceRuntime {
    pub stop: Option<Arc<AtomicBool>>,
    pub thread: Option<JoinHandle<()>>,
    pub port: Option<u16>,
}

/// 接口服务所需的设备接缝：普通接口与 MCP 都通过 `device()` 执行 [`DeviceAction`]。
pub trait ServiceBackend: Send + Sync {
    fn device(&self) -> &dyn Device;
}

#[derive(Clone, Debug, Serialize)]
pub struct ServiceInfo {
    pub enabled: bool,
    pub port: u16,
    pub listen: String,
    pub key: String,
    pub error: Option<String>,
    pub urls: Vec<String>,
}

/// 接口服务生命周期宿主：桌面端与安卓端共用的启停、校验与持久化逻辑。
pub struct ServiceHost {
    info: Mutex<ServiceInfo>,
    runtime: Mutex<ServiceRuntime>,
    op: Mutex<()>,
    config_path: PathBuf,
}

fn generate_key() -> String {
    use rand::distributions::Alphanumeric;
    use rand::Rng;
    rand::thread_rng()
        .sample_iter(&Alphanumeric)
        .take(24)
        .map(char::from)
        .collect()
}

fn check_port(value: Option<i64>) -> Result<u16, String> {
    match value {
        Some(p) if (1..=65535).contains(&p) => Ok(p as u16),
        _ => Err("端口必须是 1–65535 的整数".into()),
    }
}

fn check_api_key(value: Option<String>) -> Result<String, String> {
    let Some(key) = value else {
        return Err("鉴权密钥必须是字符串".into());
    };
    let len = key.chars().count();
    if len < MIN_API_KEY_LEN {
        return Err(format!("鉴权密钥至少需要 {MIN_API_KEY_LEN} 个字符"));
    }
    if len > 256 {
        return Err("鉴权密钥不能超过 256 个字符".into());
    }
    if key.chars().any(|c| c.is_whitespace()) {
        return Err("鉴权密钥不能包含空白字符".into());
    }
    Ok(key)
}

fn check_listen(value: Option<&str>) -> Result<String, String> {
    match value.map(str::trim) {
        None | Some("") | Some("127.0.0.1") => Ok(DEFAULT_LISTEN.into()),
        Some("0.0.0.0") => Ok("0.0.0.0".into()),
        Some(_) => Err("监听地址只能是 127.0.0.1 或 0.0.0.0".into()),
    }
}

fn local_urls(port: u16, listen: &str) -> Vec<String> {
    if listen == DEFAULT_LISTEN {
        return vec![format!("http://127.0.0.1:{port}")];
    }
    let mut ips = Vec::new();
    if let Ok(sock) = std::net::UdpSocket::bind("0.0.0.0:0") {
        if sock.connect("8.8.8.8:80").is_ok() {
            if let Ok(addr) = sock.local_addr() {
                let ip = addr.ip().to_string();
                if !ip.starts_with("127.") {
                    ips.push(ip);
                }
            }
        }
    }
    if ips.is_empty() {
        ips.push("127.0.0.1".into());
    }
    ips.into_iter().map(|ip| format!("http://{ip}:{port}")).collect()
}

impl ServiceHost {
    pub fn load(config_path: PathBuf) -> Self {
        let cfg = load_config(&config_path);
        let port = cfg
            .get("port")
            .and_then(Value::as_i64)
            .and_then(|p| check_port(Some(p)).ok())
            .unwrap_or(DEFAULT_API_PORT);
        let listen = check_listen(cfg.pointer("/service/listen").and_then(Value::as_str))
            .unwrap_or_else(|_| DEFAULT_LISTEN.into());
        let key = secrets::get(&config_path, SERVICE_API_KEY_SECRET)
            .and_then(|k| check_api_key(Some(k)).ok())
            .unwrap_or_else(generate_key);
        ServiceHost {
            info: Mutex::new(ServiceInfo {
                enabled: false,
                port,
                listen,
                key,
                error: None,
                urls: Vec::new(),
            }),
            runtime: Mutex::new(ServiceRuntime::default()),
            op: Mutex::new(()),
            config_path,
        }
    }

    pub fn info(&self) -> ServiceInfo {
        self.info.lock().unwrap().clone()
    }

    /// 接口服务开关：开启后同一端口同时提供普通接口与 MCP 接口；关闭即停止监听并释放端口。
    /// 开关状态不持久化。
    pub fn set_service(
        &self,
        backend: Arc<dyn ServiceBackend>,
        enabled: bool,
        port: Option<i64>,
        api_key: Option<String>,
        listen: Option<String>,
    ) -> ServiceInfo {
        let _guard = self.op.lock().unwrap();
        if !enabled {
            self.stop_locked();
            return self.info();
        }
        let port_val = match check_port(port) {
            Ok(p) => p,
            Err(e) => {
                self.set_error(&e);
                return self.info();
            }
        };
        let key_val = match check_api_key(api_key) {
            Ok(k) => k,
            Err(e) => {
                self.set_error(&e);
                return self.info();
            }
        };
        let listen_val = match check_listen(listen.as_deref()) {
            Ok(value) => value,
            Err(e) => {
                self.set_error(&e);
                return self.info();
            }
        };

        let (current_listen, current_key) = {
            let st = self.info.lock().unwrap();
            (st.listen.clone(), st.key.clone())
        };
        let running = self
            .runtime
            .lock()
            .unwrap()
            .port
            .map(|running_port| {
                running_port == port_val && current_listen == listen_val && current_key == key_val
            })
            .unwrap_or(false);
        if !running {
            self.stop_locked();
            let server = match Server::http((listen_val.as_str(), port_val)) {
                Ok(server) => server,
                Err(e) => {
                    self.set_error(&format!("无法监听端口 {port_val}：{e}"));
                    return self.info();
                }
            };
            if let Err(e) = self.save_config(port_val, &listen_val, &key_val) {
                self.set_error(&format!("保存接口服务配置失败：{e}"));
                return self.info();
            }
            let stop = Arc::new(AtomicBool::new(false));
            let stop_flag = stop.clone();
            let key_for_thread = key_val.clone();
            let thread = match std::thread::Builder::new()
                .name("tfrock-http".into())
                .spawn(move || run(server, backend, key_for_thread, stop_flag))
            {
                Ok(thread) => thread,
                Err(e) => {
                    self.set_error(&format!("无法启动接口服务线程：{e}"));
                    return self.info();
                }
            };
            let mut rt = self.runtime.lock().unwrap();
            rt.stop = Some(stop);
            rt.thread = Some(thread);
            rt.port = Some(port_val);
        } else if let Err(e) = self.save_config(port_val, &listen_val, &key_val) {
            self.set_error(&format!("保存接口服务配置失败：{e}"));
            return self.info();
        }
        let urls = local_urls(port_val, &listen_val);
        self.update(|st| {
            st.enabled = true;
            st.port = port_val;
            st.listen = listen_val.clone();
            st.key = key_val.clone();
            st.error = None;
            st.urls = urls;
        });
        self.info()
    }

    pub fn stop(&self) {
        let _guard = self.op.lock().unwrap();
        self.stop_locked();
    }

    pub fn shutdown(&self) {
        self.stop();
    }

    fn update<F: FnOnce(&mut ServiceInfo)>(&self, f: F) {
        let mut st = self.info.lock().unwrap();
        f(&mut st);
    }

    fn set_error(&self, msg: &str) {
        self.update(|st| {
            st.error = Some(msg.to_string());
            st.urls.clear();
        });
    }

    fn stop_locked(&self) {
        let (stop, thread, port) = {
            let mut rt = self.runtime.lock().unwrap();
            let port = rt.port.take();
            (rt.stop.take(), rt.thread.take(), port)
        };
        if let Some(stop) = stop {
            stop.store(true, Ordering::SeqCst);
        }
        if let Some(thread) = thread {
            let _ = thread.join();
        }
        if let Some(port) = port {
            // tiny_http 在 0.0.0.0 上监听时，Server drop 内部用 0.0.0.0 自连唤醒 accept 线程在 Windows 上不生效；
            // 这里主动连 127.0.0.1 唤醒 accept 线程，并等待监听套接字真正释放。
            let addr = std::net::SocketAddr::from(([127, 0, 0, 1], port));
            let _ = std::net::TcpStream::connect_timeout(&addr, Duration::from_millis(100));
            let deadline = Instant::now() + Duration::from_millis(1000);
            while Instant::now() < deadline {
                match std::net::TcpListener::bind(("0.0.0.0", port)) {
                    Ok(listener) => {
                        drop(listener);
                        break;
                    }
                    Err(_) => std::thread::sleep(Duration::from_millis(5)),
                }
            }
        }
        self.update(|st| {
            st.enabled = false;
            st.error = None;
            st.urls.clear();
        });
    }

    fn save_config(&self, port: u16, listen: &str, key: &str) -> Result<(), String> {
        secrets::set(&self.config_path, SERVICE_API_KEY_SECRET, Some(key))?;
        update_config(
            &self.config_path,
            &json!({"port": port, "api_key": "", "service": {"listen": listen}}),
        )
    }
}

impl Drop for ServiceHost {
    fn drop(&mut self) {
        self.stop();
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
    api_key: String,
    stop: Arc<AtomicBool>,
) {
    let mut limiters = AuthLimiters::default();
    while !stop.load(Ordering::SeqCst) {
        match server.recv_timeout(Duration::from_millis(200)) {
            Ok(Some(request)) => handle(request, backend.as_ref(), &api_key, &mut limiters),
            Ok(None) => {}
            Err(_) => break,
        }
    }
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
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

fn respond(request: Request, code: u16, value: Value) {
    let body = serde_json::to_string(&value).unwrap_or_else(|_| "{\"ok\":false}".to_string());
    let header =
        Header::from_bytes(&b"Content-Type"[..], &b"application/json; charset=utf-8"[..]).unwrap();
    let response = Response::from_string(body)
        .with_status_code(code)
        .with_header(header);
    let _ = request.respond(response);
}

fn respond_empty(request: Request, code: u16) {
    let response = Response::from_string("").with_status_code(code);
    let _ = request.respond(response);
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
        "/vibrate" => match crate::tools::parse_vibrate_args(&body) {
            Ok((level, Some(seconds))) => DeviceAction::Wave {
                steps: vec![crate::tools::timed_vibrate_step(level, seconds)],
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
    key: &str,
    limiters: &mut AuthLimiters,
) {
    let method = request.method().clone();
    let url = request.url().to_string();
    let path = url.split('?').next().unwrap_or("/").to_string();
    let ip = request_ip(&request);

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
        connected: AtomicBool,
        failure: Mutex<Option<String>>,
        calls: Mutex<Vec<BackendCall>>,
        status: Mutex<Value>,
        last_source: Mutex<Option<ControlSource>>,
    }

    impl RecordingBackend {
        fn new() -> Self {
            RecordingBackend {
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
        fn kind(&self) -> crate::device::DeviceKind {
            crate::device::DeviceKind::TfRock
        }

        fn capabilities(&self) -> crate::device::DeviceCapabilities {
            crate::device::DeviceCapabilities::tfrock()
        }

        fn is_connected(&self) -> bool {
            self.connected.load(Ordering::SeqCst)
        }

        fn execute(&self, source: ControlSource, action: DeviceAction) -> Result<(), String> {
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
    }

    impl TestServer {
        fn start(key: &str) -> Self {
            let server = Server::http(("127.0.0.1", 0)).expect("bind ephemeral port");
            let port = server
                .server_addr()
                .to_ip()
                .expect("ip listen addr")
                .port();
            let backend = Arc::new(RecordingBackend::new());
            let backend_dyn: Arc<dyn ServiceBackend> = backend.clone();
            let stop = Arc::new(AtomicBool::new(false));
            let stop_flag = stop.clone();
            let api_key = key.to_string();
            let thread = std::thread::Builder::new()
                .name("tfrock-test-http".into())
                .spawn(move || run(server, backend_dyn, api_key, stop_flag))
                .expect("spawn server thread");
            TestServer {
                port,
                stop,
                thread: Some(thread),
                backend,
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
        loop {
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            let trimmed = line.trim();
            if trimmed.is_empty() {
                break;
            }
            if let Some(value) = trimmed
                .to_ascii_lowercase()
                .strip_prefix("content-length:")
                .map(str::trim)
                .and_then(|value| value.parse::<usize>().ok())
            {
                content_length = value;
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
}
