//! 公网访客入口的限时转发网关。
//!
//! Tailscale Funnel 只指向本网关；网关对每个连接施加整体读写超时、请求头/请求体大小上限、
//! 有界 worker 池与有界等待队列，然后转发到只监听本机的接口服务。这样公网慢连接最多占用
//! 一个 worker 到超时为止，队列满直接 503，无法永久挂死访客入口或让队列无限增长。

use std::collections::{HashSet, VecDeque};
use std::io::{Read, Write};
use std::net::{Shutdown, SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

pub const MAX_HEADER_BYTES: usize = 32 * 1024;
const MAX_BODY_BYTES: usize = 1024 * 1024;
const MAX_RESPONSE_BYTES: usize = 4 * 1024 * 1024;
const DEFAULT_TIMEOUT: Duration = Duration::from_secs(5);
const DEFAULT_WORKERS: usize = 16;
const DEFAULT_QUEUE: usize = 64;

struct Queue {
    pending: Mutex<VecDeque<TcpStream>>,
    cv: Condvar,
}

impl Queue {
    fn push(&self, stream: TcpStream, capacity: usize) -> Result<(), TcpStream> {
        let mut pending = self.pending.lock().unwrap();
        if pending.len() >= capacity {
            return Err(stream);
        }
        pending.push_back(stream);
        self.cv.notify_one();
        Ok(())
    }

    fn pop(&self, stop: &AtomicBool, wait: Duration) -> Option<TcpStream> {
        let mut pending = self.pending.lock().unwrap();
        if pending.is_empty() {
            let (guard, _) = self
                .cv
                .wait_timeout_while(pending, wait, |q| q.is_empty() && !stop.load(Ordering::SeqCst))
                .unwrap();
            pending = guard;
        }
        if stop.load(Ordering::SeqCst) {
            return None;
        }
        pending.pop_front()
    }

    fn clear(&self) {
        self.pending.lock().unwrap().clear();
    }

    fn notify_all(&self) {
        self.cv.notify_all();
    }
}

pub struct ShareGate {
    port: u16,
    stop: Arc<AtomicBool>,
    accept_thread: Option<JoinHandle<()>>,
    workers: Vec<JoinHandle<()>>,
}

impl ShareGate {
    pub fn start(target_port: u16) -> Result<Self, String> {
        Self::start_with(
            target_port,
            DEFAULT_TIMEOUT,
            DEFAULT_WORKERS,
            DEFAULT_QUEUE,
        )
    }

    pub fn start_with(
        target_port: u16,
        timeout: Duration,
        workers: usize,
        queue_capacity: usize,
    ) -> Result<Self, String> {
        let listener =
            TcpListener::bind(("127.0.0.1", 0)).map_err(|e| format!("无法启动分享网关：{e}"))?;
        let port = listener
            .local_addr()
            .map_err(|e| format!("无法获取分享网关端口：{e}"))?
            .port();
        listener
            .set_nonblocking(true)
            .map_err(|e| format!("无法配置分享网关：{e}"))?;

        let stop = Arc::new(AtomicBool::new(false));
        let queue = Arc::new(Queue {
            pending: Mutex::new(VecDeque::new()),
            cv: Condvar::new(),
        });

        let mut worker_handles = Vec::new();
        for idx in 0..workers.max(1) {
            let worker_queue = queue.clone();
            let worker_stop = stop.clone();
            match thread::Builder::new()
                .name(format!("tfrock-share-gate-{idx}"))
                .spawn(move || {
                    while !worker_stop.load(Ordering::SeqCst) {
                        let Some(stream) = worker_queue.pop(&worker_stop, Duration::from_millis(100)) else {
                            continue;
                        };
                        let _ = handle_client(stream, target_port, timeout);
                    }
                })
            {
                Ok(handle) => worker_handles.push(handle),
                Err(e) => {
                    stop.store(true, Ordering::SeqCst);
                    queue.notify_all();
                    for handle in worker_handles {
                        let _ = handle.join();
                    }
                    return Err(format!("无法启动分享网关线程：{e}"));
                }
            }
        }

        let accept_stop = stop.clone();
        let accept_queue = queue.clone();
        let accept_result = thread::Builder::new()
            .name("tfrock-share-gate-accept".into())
            .spawn(move || {
                while !accept_stop.load(Ordering::SeqCst) {
                    match listener.accept() {
                        Ok((stream, _)) => {
                            if stream.set_nonblocking(false).is_err() {
                                continue;
                            }
                            if let Err(stream) = accept_queue.push(stream, queue_capacity) {
                                let _ = reject_busy(stream);
                            }
                        }
                        Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                            thread::sleep(Duration::from_millis(15));
                        }
                        Err(_) => thread::sleep(Duration::from_millis(50)),
                    }
                }
                listener.set_nonblocking(false).ok();
                accept_queue.clear();
            });
        let accept_thread = match accept_result {
            Ok(handle) => handle,
            Err(e) => {
                stop.store(true, Ordering::SeqCst);
                queue.notify_all();
                for handle in worker_handles {
                    let _ = handle.join();
                }
                return Err(format!("无法启动分享网关监听线程：{e}"));
            }
        };

        Ok(Self {
            port,
            stop,
            accept_thread: Some(accept_thread),
            workers: worker_handles,
        })
    }

    pub fn port(&self) -> u16 {
        self.port
    }
}

impl Drop for ShareGate {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(thread) = self.accept_thread.take() {
            let _ = thread.join();
        }
        for handle in self.workers.drain(..) {
            let _ = handle.join();
        }
    }
}

fn drain_and_close(stream: &mut TcpStream) {
    let _ = stream.shutdown(Shutdown::Write);
    let deadline = Instant::now() + Duration::from_millis(120);
    let mut sink = [0u8; 4096];
    let mut drained = 0usize;
    while drained < 64 * 1024 {
        let Some(left) = remaining(deadline) else {
            break;
        };
        if stream.set_read_timeout(Some(left)).is_err() {
            break;
        }
        match stream.read(&mut sink) {
            Ok(0) => break,
            Ok(n) => drained += n,
            Err(_) => break,
        }
    }
}

fn write_all_deadline(stream: &mut TcpStream, data: &[u8], deadline: Instant) -> std::io::Result<()> {
    let mut written = 0usize;
    while written < data.len() {
        let Some(left) = remaining(deadline) else {
            return Err(std::io::Error::new(
                std::io::ErrorKind::TimedOut,
                "deadline exceeded",
            ));
        };
        stream.set_write_timeout(Some(left))?;
        match stream.write(&data[written..]) {
            Ok(0) => {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::WriteZero,
                    "write zero",
                ))
            }
            Ok(n) => written += n,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e),
        }
    }
    Ok(())
}

fn reject_busy(mut stream: TcpStream) -> std::io::Result<()> {
    let body = "服务繁忙，请稍后重试";
    let response = format!(
        "HTTP/1.1 503 Service Unavailable\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\nCache-Control: no-store\r\n\r\n{body}",
        body.len()
    );
    let _ = write_all_deadline(
        &mut stream,
        response.as_bytes(),
        Instant::now() + Duration::from_millis(300),
    );
    drain_and_close(&mut stream);
    Ok(())
}

fn write_error(stream: &mut TcpStream, status: u16, reason: &str, message: &str) {
    let body = message.as_bytes();
    let response = format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\n\r\n",
        body.len()
    );
    let deadline = Instant::now() + Duration::from_secs(1);
    let mut payload = response.into_bytes();
    payload.extend_from_slice(body);
    let _ = write_all_deadline(stream, &payload, deadline);
    drain_and_close(stream);
}

fn remaining(deadline: Instant) -> Option<Duration> {
    deadline.checked_duration_since(Instant::now()).filter(|d| !d.is_zero())
}

fn read_with_deadline(
    stream: &mut TcpStream,
    buf: &mut Vec<u8>,
    max_len: usize,
    deadline: Instant,
    stop_at: Option<usize>,
    stop_on_header_end: bool,
) -> Result<(), ()> {
    let mut chunk = [0u8; 4096];
    loop {
        if buf.len() > max_len {
            return Err(());
        }
        if stop_on_header_end && find_header_end(buf).is_some() {
            return Ok(());
        }
        if let Some(limit) = stop_at {
            if buf.len() >= limit {
                return Ok(());
            }
        }
        let left = remaining(deadline).ok_or(())?;
        stream.set_read_timeout(Some(left)).map_err(|_| ())?;
        match stream.read(&mut chunk) {
            Ok(0) => return Err(()),
            Ok(n) => {
                buf.extend_from_slice(&chunk[..n]);
                if buf.len() > max_len {
                    return Err(());
                }
                if stop_on_header_end && find_header_end(buf).is_some() {
                    return Ok(());
                }
                if let Some(limit) = stop_at {
                    if buf.len() >= limit {
                        return Ok(());
                    }
                }
            }
            Err(e)
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ) =>
            {
                return Err(());
            }
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(_) => return Err(()),
        }
    }
}

struct ParsedHeaders {
    content_length: usize,
    expect_continue: bool,
}

/// 拒绝请求行/头字段中的裸控制字符（仅允许 HTAB）：防止上游解析器头混淆或头走私。
fn has_control_bytes(text: &str) -> bool {
    text.bytes().any(|b| (b < 0x20 && b != b'\t') || b == 0x7f)
}

/// 网关只放行访客控制页使用的路径（Funnel 已剥掉 /share 前缀），
/// 其余路径（如本地 /status、/mcp）在转发前直接 404，避免把本地接口带到公网。
fn guest_route_allowed(method: &str, target: &str) -> bool {
    let path = target.split('?').next().unwrap_or("");
    match method {
        "GET" => path == "/" || path == "/api/status",
        "POST" => matches!(
            path,
            "/session"
                | "/api/vibrate"
                | "/api/stop"
                | "/api/mode"
                | "/api/wave"
                | "/api/sound"
                | "/api/sensitivity"
        ),
        _ => false,
    }
}

fn parse_request_headers(headers_bytes: &[u8]) -> Result<ParsedHeaders, ()> {
    let text = std::str::from_utf8(headers_bytes).map_err(|_| ())?;
    let mut content_length = None;
    let mut expect_continue = false;
    for line in text.split("\r\n").skip(1) {
        if line.is_empty() {
            continue;
        }
        if has_control_bytes(line) {
            return Err(());
        }
        if line.starts_with(' ') || line.starts_with('\t') {
            return Err(());
        }
        let Some((name, value)) = line.split_once(':') else {
            return Err(());
        };
        let name = name.trim();
        if name.is_empty() {
            return Err(());
        }
        if name.eq_ignore_ascii_case("Transfer-Encoding") {
            return Err(());
        }
        if name.eq_ignore_ascii_case("Content-Length") {
            if content_length.is_some() {
                return Err(());
            }
            let parsed = value.trim().parse::<usize>().map_err(|_| ())?;
            content_length = Some(parsed);
        }
        if name.eq_ignore_ascii_case("Expect")
            && value.to_ascii_lowercase().contains("100-continue")
        {
            expect_continue = true;
        }
    }
    Ok(ParsedHeaders {
        content_length: content_length.unwrap_or(0),
        expect_continue,
    })
}

fn add_connection_close(headers_bytes: &[u8]) -> Vec<u8> {
    let Ok(text) = std::str::from_utf8(headers_bytes) else {
        return Vec::new();
    };
    let lines: Vec<&str> = text.split("\r\n").filter(|line| !line.is_empty()).collect();
    if lines.is_empty() {
        return Vec::new();
    }
    let mut skip: HashSet<String> = [
        "connection",
        "proxy-connection",
        "keep-alive",
        "te",
        "trailer",
        "transfer-encoding",
        "upgrade",
        "expect",
    ]
    .into_iter()
    .map(str::to_string)
    .collect();
    for line in lines.iter().skip(1) {
        if let Some((name, value)) = line.split_once(':') {
            if name.trim().eq_ignore_ascii_case("Connection") {
                for token in value.split(',') {
                    let token = token.trim().to_ascii_lowercase();
                    if !token.is_empty() {
                        skip.insert(token);
                    }
                }
            }
        }
    }
    let mut out = String::new();
    out.push_str(lines[0]);
    out.push_str("\r\n");
    for line in lines.iter().skip(1) {
        let skip_line = line
            .split_once(':')
            .map(|(name, _)| skip.contains(&name.trim().to_ascii_lowercase()))
            .unwrap_or(false);
        if !skip_line {
            out.push_str(line);
            out.push_str("\r\n");
        }
    }
    out.push_str("Connection: close\r\n\r\n");
    out.into_bytes()
}

fn response_complete(response: &[u8]) -> bool {
    let Some(header_end) = find_header_end(response) else {
        return false;
    };
    let Ok(text) = std::str::from_utf8(&response[..header_end]) else {
        return false;
    };
    let lower = text.to_ascii_lowercase();
    if lower.contains("transfer-encoding:") {
        return response.ends_with(b"0\r\n\r\n");
    }
    for line in text.split("\r\n").skip(1) {
        if let Some((name, value)) = line.split_once(':') {
            if name.trim().eq_ignore_ascii_case("Content-Length") {
                return value
                    .trim()
                    .parse::<usize>()
                    .map(|len| response.len() >= header_end + 4 + len)
                    .unwrap_or(false);
            }
        }
    }
    true
}

fn handle_client(mut client: TcpStream, target_port: u16, timeout: Duration) -> Result<(), ()> {
    let deadline = Instant::now() + timeout;
    let _ = client.set_nodelay(true);

    let mut request = Vec::with_capacity(4096);
    let header_end = loop {
        if let Some(pos) = find_header_end(&request) {
            break pos;
        }
        if request.len() > MAX_HEADER_BYTES {
            write_error(&mut client, 431, "Request Header Fields Too Large", "请求头过大");
            return Ok(());
        }
        let before = request.len();
        if read_with_deadline(&mut client, &mut request, MAX_HEADER_BYTES, deadline, Some(MAX_HEADER_BYTES + 1), true).is_err() {
            if request.len() > MAX_HEADER_BYTES {
                write_error(&mut client, 431, "Request Header Fields Too Large", "请求头过大");
            } else {
                write_error(&mut client, 408, "Request Timeout", "请求超时");
            }
            return Ok(());
        }
        if request.len() == before {
            write_error(&mut client, 400, "Bad Request", "请求不完整");
            return Ok(());
        }
    };
    if header_end > MAX_HEADER_BYTES {
        write_error(&mut client, 431, "Request Header Fields Too Large", "请求头过大");
        return Ok(());
    }

    let headers_bytes = &request[..header_end];
    let first_line = std::str::from_utf8(
        headers_bytes
            .split(|b| *b == b'\r')
            .next()
            .unwrap_or(&[]),
    )
    .ok();
    let Some(first_line) = first_line else {
        write_error(&mut client, 400, "Bad Request", "请求格式错误");
        return Ok(());
    };
    let mut parts = first_line.split_whitespace();
    let method = parts.next().unwrap_or("");
    let target = parts.next().unwrap_or("");
    let version = parts.next().unwrap_or("");
    if !matches!(method, "GET" | "POST") || !target.starts_with('/') || !version.starts_with("HTTP/1.") {
        write_error(&mut client, 400, "Bad Request", "请求格式错误");
        return Ok(());
    }
    if has_control_bytes(first_line) {
        write_error(&mut client, 400, "Bad Request", "请求格式错误");
        return Ok(());
    }
    if !guest_route_allowed(method, target) {
        write_error(&mut client, 404, "Not Found", "未知接口");
        return Ok(());
    }

    let parsed = match parse_request_headers(headers_bytes) {
        Ok(parsed) => parsed,
        Err(()) => {
            write_error(&mut client, 400, "Bad Request", "请求头格式或传输编码不受支持");
            return Ok(());
        }
    };
    let content_length = parsed.content_length;
    if content_length > MAX_BODY_BYTES {
        write_error(&mut client, 413, "Payload Too Large", "请求体过大");
        return Ok(());
    }
    let total = header_end + 4 + content_length;
    let mut forwarded = add_connection_close(headers_bytes);
    if forwarded.is_empty() {
        write_error(&mut client, 400, "Bad Request", "请求头编码错误");
        return Ok(());
    }
    if parsed.expect_continue && request.len() < total {
        if write_all_deadline(
            &mut client,
            b"HTTP/1.1 100 Continue\r\n\r\n",
            deadline,
        )
        .is_err()
        {
            return Ok(());
        }
    }
    if request.len() < total {
        read_with_deadline(&mut client, &mut request, total, deadline, Some(total), false).map_err(|_| {
            write_error(&mut client, 408, "Request Timeout", "请求体读取超时");
        })?;
    }
    if request.len() < total {
        write_error(&mut client, 400, "Bad Request", "请求体不完整");
        return Ok(());
    }
    forwarded.extend_from_slice(&request[header_end + 4..total]);

    let addr = SocketAddr::from(([127, 0, 0, 1], target_port));
    let mut upstream = TcpStream::connect_timeout(&addr, timeout).map_err(|_| {
        write_error(&mut client, 502, "Bad Gateway", "本地服务不可用");
    })?;
    let _ = upstream.set_nodelay(true);
    if write_all_deadline(&mut upstream, &forwarded, deadline).is_err() {
        write_error(&mut client, 502, "Bad Gateway", "本地服务不可用");
        return Ok(());
    }
    let _ = upstream.shutdown(Shutdown::Write);

    let mut response = Vec::new();
    let mut chunk = [0u8; 8192];
    let mut upstream_failed = false;
    loop {
        let Some(left) = remaining(deadline) else {
            write_error(&mut client, 504, "Gateway Timeout", "本地服务响应超时");
            return Ok(());
        };
        let _ = upstream.set_read_timeout(Some(left));
        match upstream.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => {
                if response.len() + n > MAX_RESPONSE_BYTES {
                    write_error(&mut client, 502, "Bad Gateway", "响应过大");
                    return Ok(());
                }
                response.extend_from_slice(&chunk[..n]);
            }
            Err(e)
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ) =>
            {
                write_error(&mut client, 504, "Gateway Timeout", "本地服务响应超时");
                return Ok(());
            }
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(_) => {
                upstream_failed = true;
                break;
            }
        }
    }

    if upstream_failed || response.is_empty() || !response_complete(&response) {
        write_error(&mut client, 502, "Bad Gateway", "本地服务响应异常");
        return Ok(());
    }
    if write_all_deadline(&mut client, &response, deadline).is_err() {
        return Ok(());
    }
    let _ = client.shutdown(Shutdown::Both);
    Ok(())
}

fn find_header_end(buf: &[u8]) -> Option<usize> {
    buf.windows(4).position(|w| w == b"\r\n\r\n")
}
