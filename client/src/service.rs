use std::io::Read;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::Duration;

use serde_json::{json, Value};
use tiny_http::{Header, Method, Request, Response, Server};

use crate::controller::Controller;
use crate::wave;

#[derive(Default)]
pub struct ServiceRuntime {
    pub stop: Option<Arc<AtomicBool>>,
    pub thread: Option<JoinHandle<()>>,
}

pub fn run(server: Server, ctrl: Controller, stop: Arc<AtomicBool>) {
    while !stop.load(Ordering::SeqCst) {
        match server.recv_timeout(Duration::from_millis(200)) {
            Ok(Some(request)) => handle(request, &ctrl),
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

fn ok_status(mut body: Value) -> Value {
    if let Value::Object(map) = &mut body {
        map.insert("ok".to_string(), Value::Bool(true));
    }
    body
}

fn read_body(request: &mut Request) -> Result<Value, String> {
    let mut text = String::new();
    {
        let reader = request.as_reader();
        reader
            .take(1024 * 1024)
            .read_to_string(&mut text)
            .map_err(|_| "读取请求体失败".to_string())?;
    }
    if text.trim().is_empty() {
        return Ok(json!({}));
    }
    let value: Value = serde_json::from_str(&text).map_err(|_| "请求体不是合法 JSON".to_string())?;
    if !value.is_object() {
        return Err("请求体必须是 JSON 对象".into());
    }
    Ok(value)
}

enum Action {
    Vibrate(i64),
    Mode(i64),
    Heat(bool),
    Wave(Vec<wave::WaveStep>, bool),
    Stop,
}

fn handle(mut request: Request, ctrl: &Controller) {
    let method = request.method().clone();
    let url = request.url().to_string();
    let path = url.split('?').next().unwrap_or("/").to_string();

    // 鉴权：X-API-Key（兼容 Authorization: Bearer）
    let key = ctrl.service_key();
    if !key.is_empty() {
        let given = api_key_from_headers(request.headers());
        if !constant_time_eq(given.as_bytes(), key.as_bytes()) {
            respond(
                request,
                401,
                json!({"ok": false, "error": "鉴权失败：缺少或错误的 API Key"}),
            );
            return;
        }
    }

    if method == Method::Get {
        if path != "/status" {
            respond(request, 404, json!({"ok": false, "error": "未知接口"}));
            return;
        }
        match ctrl.api_status() {
            Ok(status) => respond(request, 200, ok_status(status)),
            Err(e) => respond(request, 503, json!({"ok": false, "error": e})),
        }
        return;
    }
    if method != Method::Post {
        respond(request, 404, json!({"ok": false, "error": "未知接口"}));
        return;
    }
    if !matches!(path.as_str(), "/vibrate" | "/mode" | "/wave" | "/stop" | "/heat") {
        respond(request, 404, json!({"ok": false, "error": "未知接口"}));
        return;
    }
    let body = match read_body(&mut request) {
        Ok(body) => body,
        Err(e) => {
            respond(request, 400, json!({"ok": false, "error": e}));
            return;
        }
    };

    let action = match path.as_str() {
        "/vibrate" => match body.get("level").and_then(Value::as_i64) {
            Some(level) if (0..=50).contains(&level) => Action::Vibrate(level),
            _ => {
                respond(
                    request,
                    400,
                    json!({"ok": false, "error": "\"level\" 必须是 0..50 的整数"}),
                );
                return;
            }
        },
        "/mode" => match body.get("mode").and_then(Value::as_i64) {
            Some(mode) if (1..=10).contains(&mode) => Action::Mode(mode),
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
            Some(on) => Action::Heat(on),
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
            Action::Wave(steps, loop_flag)
        }
        _ => Action::Stop,
    };

    if !ctrl.is_connected() {
        respond(request, 503, json!({"ok": false, "error": "设备未连接"}));
        return;
    }
    let result = match action {
        Action::Vibrate(level) => ctrl.vibrate(level),
        Action::Mode(mode) => ctrl.set_mode(mode),
        Action::Heat(on) => ctrl.set_heat(on),
        Action::Wave(steps, loop_flag) => ctrl.start_wave_steps(steps, loop_flag),
        Action::Stop => ctrl.stop(),
    };
    if let Err(e) = result {
        respond(request, 400, json!({"ok": false, "error": e}));
        return;
    }
    match ctrl.api_status() {
        Ok(status) => respond(request, 200, ok_status(status)),
        Err(e) => respond(request, 503, json!({"ok": false, "error": e})),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
