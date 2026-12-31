//! 远程分享的隧道适配器接缝与内置 Tailscale 用户态实例实现。

use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde_json::Value;

use crate::share::SHARE_PATH;

const TAILSCALE_DNS_ADMIN_URL: &str = "https://login.tailscale.com/admin/dns";
const TAILSCALE_ACL_ADMIN_URL: &str = "https://login.tailscale.com/admin/acls";

/// 由状态目录派生独立控制管道名：Windows 用路径哈希命名管道，Unix 用状态目录下的 socket。
fn control_socket(state_dir: &Path) -> String {
    #[cfg(windows)]
    {
        format!(
            r"\\.\pipe\pulsemuse-tailscale-{:016x}",
            stable_path_hash(state_dir)
        )
    }
    #[cfg(not(windows))]
    {
        state_dir
            .join("tailscaled.sock")
            .to_string_lossy()
            .into_owned()
    }
}

fn stable_path_hash(state_dir: &Path) -> u64 {
    let canonical = fs::canonicalize(state_dir).unwrap_or_else(|_| state_dir.to_path_buf());
    let text = canonical.to_string_lossy().into_owned();
    #[cfg(windows)]
    let text = text
        .strip_prefix(r"\\?\")
        .unwrap_or(&text)
        .to_ascii_lowercase();
    // FNV-1a 64-bit：固定算法，保证同一状态目录在不同进程/重启间得到相同管道名。
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in text.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    hash
}

fn daemon_args(state_dir: &Path, socket: &str) -> Vec<String> {
    let mut args = vec![
        "--tun=userspace-networking".to_string(),
        format!("--statedir={}", state_dir.display()),
        format!("--socket={socket}"),
        "--port=0".to_string(),
        format!(
            "--syspolicy-file={}",
            state_dir.join("syspolicy.json").display()
        ),
    ];
    #[cfg(windows)]
    args.push("--windows-mode=dev".to_string());
    args
}

/// Funnel 只挂载访客页面路径，避免把本地 API/MCP 接口暴露到公网。
fn funnel_enable_args(local_port: u16) -> Vec<String> {
    vec![
        "funnel".into(),
        "--bg".into(),
        "--yes".into(),
        format!("--set-path={SHARE_PATH}"),
        local_port.to_string(),
    ]
}

#[cfg(windows)]
fn acquire_instance_lock(state_dir: &Path) -> Option<isize> {
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS};
    use windows::Win32::System::Threading::CreateMutexW;

    let name = format!(
        r"Local\pulsemuse-tailscale-{:016x}-instance",
        stable_path_hash(state_dir)
    );
    let wide: Vec<u16> = name.encode_utf16().chain(Some(0)).collect();
    unsafe {
        let handle = CreateMutexW(None, false, PCWSTR(wide.as_ptr())).ok()?;
        if GetLastError() == ERROR_ALREADY_EXISTS {
            let _ = CloseHandle(handle);
            None
        } else {
            Some(handle.0 as isize)
        }
    }
}

#[cfg(windows)]
fn release_instance_lock(handle: isize) {
    use windows::Win32::Foundation::{CloseHandle, HANDLE};
    unsafe {
        let _ = CloseHandle(HANDLE(handle as *mut core::ffi::c_void));
    }
}

#[cfg(unix)]
fn acquire_instance_lock(state_dir: &Path) -> Option<isize> {
    use std::os::unix::io::AsRawFd;
    let path = state_dir.join("instance.lock");
    let file = fs::OpenOptions::new()
        .create(true)
        .read(true)
        .write(true)
        .open(path)
        .ok()?;
    let ok = unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) == 0 };
    if !ok {
        return None;
    }
    Some(Box::into_raw(Box::new(file)) as isize)
}

#[cfg(unix)]
fn release_instance_lock(handle: isize) {
    unsafe {
        let file = Box::from_raw(handle as *mut fs::File);
        drop(file);
    }
}

#[cfg(not(any(windows, unix)))]
fn acquire_instance_lock(_state_dir: &Path) -> Option<isize> {
    None
}

#[cfg(not(any(windows, unix)))]
fn release_instance_lock(_handle: isize) {}

/// 查询指定 PID 的可执行文件路径；查询失败或无权限时返回 `None`（调用方应拒绝终止该进程）。
#[cfg(windows)]
fn probe_process_exe(pid: u32) -> Option<PathBuf> {
    use std::os::windows::ffi::OsStringExt;
    use windows::core::PWSTR;
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32,
        PROCESS_QUERY_LIMITED_INFORMATION,
    };

    if pid == 0 {
        return None;
    }
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let result = QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_WIN32,
            PWSTR(buf.as_mut_ptr()),
            &mut len,
        );
        let _ = CloseHandle(handle);
        result.ok()?;
        if len == 0 {
            return None;
        }
        Some(PathBuf::from(std::ffi::OsString::from_wide(
            &buf[..len as usize],
        )))
    }
}

#[cfg(unix)]
fn probe_process_exe(pid: u32) -> Option<PathBuf> {
    if pid == 0 {
        return None;
    }
    fs::read_link(format!("/proc/{pid}/exe")).ok()
}

#[cfg(not(any(windows, unix)))]
fn probe_process_exe(_pid: u32) -> Option<PathBuf> {
    None
}

fn executable_matches(actual: &Path, expected: &Path) -> bool {
    if let (Ok(actual), Ok(expected)) = (fs::canonicalize(actual), fs::canonicalize(expected)) {
        return actual == expected;
    }
    #[cfg(windows)]
    {
        actual
            .to_string_lossy()
            .eq_ignore_ascii_case(&expected.to_string_lossy())
    }
    #[cfg(not(windows))]
    {
        actual == expected
    }
}

/// 仅当 PID 对应的可执行文件正是随包内置的 tailscaled 时才允许终止，避免重启后 PID 复用误杀。
fn pid_matches_daemon(
    pid: u32,
    expected_daemon: &Path,
    probe: &dyn Fn(u32) -> Option<PathBuf>,
) -> bool {
    if pid == 0 || pid == std::process::id() {
        return false;
    }
    match probe(pid) {
        Some(actual) => executable_matches(&actual, expected_daemon),
        None => false,
    }
}

/// Funnel 操作失败：面向用户的明确原因，必要时附带 Tailscale 管理后台链接。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FunnelError {
    pub message: String,
    pub help_url: Option<String>,
}

impl FunnelError {
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            help_url: None,
        }
    }

    pub fn with_help(message: impl Into<String>, help_url: &str) -> Self {
        Self {
            message: message.into(),
            help_url: Some(help_url.into()),
        }
    }
}

fn normalize_funnel_origin(raw: &str) -> Option<String> {
    let trimmed = raw
        .trim()
        .trim_end_matches(|c: char| matches!(c, '/' | '.' | ',' | ';' | ')' | ']' | '|'));
    let rest = trimmed.strip_prefix("https://")?;
    let host = rest.split('/').next()?;
    if host.is_empty()
        || !host.ends_with(".ts.net")
        || !host
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-')
    {
        return None;
    }
    Some(format!("https://{}", host.to_ascii_lowercase()))
}

fn extract_funnel_origin(text: &str) -> Option<String> {
    for token in text.split(|c: char| {
        c.is_whitespace()
            || matches!(
                c,
                '"' | '\'' | '<' | '>' | '(' | ')' | '[' | ']' | ',' | ';' | '|'
            )
    }) {
        let Some(index) = token.find("https://") else {
            continue;
        };
        if let Some(origin) = normalize_funnel_origin(&token[index..]) {
            return Some(origin);
        }
    }
    None
}

fn classify_funnel_error(detail: &str) -> FunnelError {
    let raw = detail.trim();
    let lower = raw
        .to_lowercase()
        .split_whitespace()
        .filter(|token| !token.contains("://"))
        .collect::<Vec<_>>()
        .join(" ");
    let message = if raw.is_empty() {
        "内置 Tailscale 未返回具体错误".to_string()
    } else {
        raw.to_string()
    };
    if lower.contains("magicdns") || lower.contains("magic dns") {
        return FunnelError::with_help(
            format!("Tailscale 未开启 MagicDNS：{message}"),
            TAILSCALE_DNS_ADMIN_URL,
        );
    }
    let https_missing = lower.contains("https")
        && (lower.contains("not enabled")
            || lower.contains("must be enabled")
            || lower.contains("funnel not available")
            || lower.contains("disabled")
            || lower.contains("enable https")
            || lower.contains("certificate")
            || lower.contains("tls"));
    if https_missing {
        return FunnelError::with_help(
            format!("Tailscale 未开启 HTTPS 证书：{message}"),
            TAILSCALE_DNS_ADMIN_URL,
        );
    }
    let funnel_missing = lower.contains("funnel")
        && (lower.contains("not enabled")
            || lower.contains("disabled")
            || lower.contains("not allowed")
            || lower.contains("not authorized")
            || lower.contains("attribute")
            || lower.contains("acls")
            || lower.contains("permission")
            || lower.contains("policy"));
    if funnel_missing {
        return FunnelError::with_help(
            format!("Tailscale 未开启节点 Funnel 属性：{message}"),
            TAILSCALE_ACL_ADMIN_URL,
        );
    }
    let path_mount_failed = lower.contains("set-path")
        || lower.contains("path mount")
        || (lower.contains("path")
            && (lower.contains("unsupported")
                || lower.contains("not supported")
                || lower.contains("invalid")
                || lower.contains("reserved")
                || lower.contains("already in use")
                || lower.contains("conflict")));
    if path_mount_failed {
        return FunnelError::new(format!(
            "内置 Tailscale 不支持或拒绝了 Funnel 路径挂载 {SHARE_PATH}：{message}"
        ));
    }
    FunnelError::new(format!("开启 Tailscale Funnel 失败：{message}"))
}

/// 分享隧道接缝：真实实现驱动随包内置的用户的 Tailscale 实例，测试用假实现替换。
pub trait Tunnel: Send + Sync {
    /// 登录态是否已保存在本地状态目录，后续开启分享无需再次登录。
    fn is_logged_in(&self) -> bool;
    /// 发起交互式登录。返回待访问的登录 URL；已登录时返回 `None`。
    fn start_login(&self) -> Result<Option<String>, String>;
    /// 轮询登录是否完成。
    fn poll_login(&self) -> Result<bool, String>;
    /// 为接口服务的本地端口启动隧道。
    fn start(&self, local_port: u16) -> Result<(), String>;
    /// 为接口服务的本地端口开启 Funnel。
    fn enable_funnel(&self, local_port: u16) -> Result<(), FunnelError>;
    /// 解析当前 Funnel 的公网 HTTPS 源站地址，例如 `https://host.tailnet.ts.net`。
    fn funnel_origin(&self) -> Result<String, FunnelError>;
    /// 关闭 Funnel。
    fn disable_funnel(&self) -> Result<(), String>;
    /// 关闭隧道并终止专用实例。
    fn stop(&self) -> Result<(), String>;
    /// 启动时清理上次异常退出残留的专用实例与 Funnel。
    fn cleanup_orphan(&self) -> Result<(), String>;
}

/// 使用系统默认浏览器打开 http(s) 链接。
pub fn open_url(url: &str) -> Result<(), String> {
    if !(url.starts_with("https://") || url.starts_with("http://")) {
        return Err("只能打开 http(s) 链接".into());
    }
    #[cfg(windows)]
    {
        use windows::core::PCWSTR;
        use windows::Win32::UI::Shell::ShellExecuteW;
        use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
        let wide: Vec<u16> = url.encode_utf16().chain(Some(0)).collect();
        let result = unsafe {
            ShellExecuteW(
                None,
                windows::core::w!("open"),
                PCWSTR(wide.as_ptr()),
                None,
                None,
                SW_SHOWNORMAL,
            )
        };
        let code = result.0 as isize;
        if code <= 32 {
            return Err(format!("无法打开浏览器：ShellExecuteW 返回 {code}"));
        }
        Ok(())
    }
    #[cfg(target_os = "macos")]
    {
        Command::new("open")
            .arg(url)
            .spawn()
            .map(|_| ())
            .map_err(|e| format!("无法打开浏览器：{e}"))
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        Command::new("xdg-open")
            .arg(url)
            .spawn()
            .map(|_| ())
            .map_err(|e| format!("无法打开浏览器：{e}"))
    }
}

#[cfg(windows)]
fn hide_console(cmd: &mut Command) {
    use std::os::windows::process::CommandExt;
    // CREATE_NO_WINDOW：只隐藏控制台窗口，不请求管理员权限（不触发 UAC）。
    cmd.creation_flags(0x0800_0000);
}

#[cfg(not(windows))]
fn hide_console(_cmd: &mut Command) {}

fn sidecar_names(base: &str) -> Vec<String> {
    #[cfg(windows)]
    {
        let mut names = vec![format!("{base}.exe")];
        for triple in ["x86_64-pc-windows-msvc", "aarch64-pc-windows-msvc"] {
            names.push(format!("{base}-{triple}.exe"));
        }
        names
    }
    #[cfg(not(windows))]
    {
        vec![base.to_string()]
    }
}

fn find_sidecar(dir: &Path, base: &str) -> Option<PathBuf> {
    sidecar_names(base)
        .into_iter()
        .map(|name| dir.join(name))
        .find(|path| path.is_file())
}

fn resolve_binaries() -> Result<(PathBuf, PathBuf), String> {
    let mut dirs = Vec::new();
    if let Some(dir) = std::env::var_os("TFROCK_TAILSCALE_DIR").filter(|v| !v.is_empty()) {
        dirs.push(PathBuf::from(dir));
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(parent) = exe.parent() {
            dirs.push(parent.to_path_buf());
            dirs.push(parent.join("binaries"));
        }
    }
    for dir in &dirs {
        let cli = find_sidecar(dir, "tailscale");
        let daemon = find_sidecar(dir, "tailscaled");
        if let (Some(cli), Some(daemon)) = (cli, daemon) {
            return Ok((cli, daemon));
        }
    }
    Err("未找到内置 Tailscale 程序（tailscale / tailscaled）。请使用随包构建的安装包，或开发时先运行 client/scripts/fetch-tailscale.ps1 准备 sidecar。".into())
}

fn kill_pid(pid: u32) {
    if pid == 0 || pid == std::process::id() {
        return;
    }
    #[cfg(windows)]
    {
        let mut cmd = Command::new("taskkill");
        cmd.args(["/PID", &pid.to_string(), "/T", "/F"]);
        hide_console(&mut cmd);
        let _ = cmd.output();
    }
    #[cfg(not(windows))]
    {
        let _ = Command::new("kill")
            .args(["-9", &pid.to_string()])
            .output();
    }
}

/// 随包内置的 Tailscale 用户态实例：独立状态目录、独立控制管道，不读写系统 Tailscale。
pub struct RealTunnel {
    state_dir: PathBuf,
    socket: String,
    daemon: Mutex<Option<Child>>,
    login_child: Mutex<Option<Child>>,
    funnel_origin: Mutex<Option<String>>,
    instance_lock: Option<isize>,
}

impl RealTunnel {
    pub fn new(state_dir: PathBuf) -> Self {
        let _ = fs::create_dir_all(&state_dir);
        let socket = control_socket(&state_dir);
        let instance_lock = acquire_instance_lock(&state_dir);
        Self {
            state_dir,
            socket,
            daemon: Mutex::new(None),
            login_child: Mutex::new(None),
            funnel_origin: Mutex::new(None),
            instance_lock,
        }
    }

    fn owns_instance(&self) -> bool {
        self.instance_lock.is_some()
    }

    fn marker_path(&self) -> PathBuf {
        self.state_dir.join("pulsemuse-logged-in")
    }

    fn pid_path(&self) -> PathBuf {
        self.state_dir.join("tailscaled.pid")
    }

    /// 读取残留 pid 文件；只有确认进程仍是随包内置 tailscaled 时才终止，最后总是删除 pid 文件。
    fn kill_recorded_pid(&self) {
        let pid_path = self.pid_path();
        if let Ok(text) = fs::read_to_string(&pid_path) {
            if let Ok(pid) = text.trim().parse::<u32>() {
                if let Ok((_, daemon)) = resolve_binaries() {
                    if pid_matches_daemon(pid, &daemon, &probe_process_exe) {
                        kill_pid(pid);
                        for _ in 0..20 {
                            if !pid_matches_daemon(pid, &daemon, &probe_process_exe) {
                                break;
                            }
                            std::thread::sleep(Duration::from_millis(100));
                        }
                        if pid_matches_daemon(pid, &daemon, &probe_process_exe) {
                            return;
                        }
                    }
                }
            }
        }
        let _ = fs::remove_file(pid_path);
    }

    fn mark_logged_in(&self) {
        let _ = fs::create_dir_all(&self.state_dir);
        let _ = fs::write(self.marker_path(), b"ok");
    }

    fn run_cli(&self, args: &[&str]) -> Result<String, String> {
        self.run_cli_timeout(args, Duration::from_secs(10))
    }

    fn run_cli_timeout(&self, args: &[&str], timeout: Duration) -> Result<String, String> {
        let (cli, _) = resolve_binaries()?;
        let mut cmd = Command::new(cli);
        cmd.arg(format!("--socket={}", self.socket));
        cmd.args(args);
        cmd.stdin(Stdio::null());
        cmd.stdout(Stdio::piped());
        cmd.stderr(Stdio::piped());
        hide_console(&mut cmd);
        let mut child = cmd
            .spawn()
            .map_err(|e| format!("无法运行内置 Tailscale 客户端：{e}"))?;
        let mut stdout_pipe = child.stdout.take();
        let mut stderr_pipe = child.stderr.take();
        let stdout_reader = std::thread::spawn(move || {
            let mut buf = Vec::new();
            if let Some(pipe) = stdout_pipe.as_mut() {
                let _ = pipe.read_to_end(&mut buf);
            }
            buf
        });
        let stderr_reader = std::thread::spawn(move || {
            let mut buf = Vec::new();
            if let Some(pipe) = stderr_pipe.as_mut() {
                let _ = pipe.read_to_end(&mut buf);
            }
            buf
        });
        let deadline = Instant::now() + timeout;
        let status = loop {
            match child.try_wait() {
                Ok(Some(status)) => break status,
                Ok(None) if Instant::now() < deadline => {
                    std::thread::sleep(Duration::from_millis(50));
                }
                Ok(None) => {
                    let _ = child.kill();
                    let _ = child.wait();
                    let _ = stdout_reader.join();
                    let _ = stderr_reader.join();
                    return Err(format!(
                        "内置 Tailscale 命令超时（{} 秒）",
                        timeout.as_secs()
                    ));
                }
                Err(e) => {
                    let _ = child.kill();
                    let _ = child.wait();
                    let _ = stdout_reader.join();
                    let _ = stderr_reader.join();
                    return Err(format!("等待内置 Tailscale 命令失败：{e}"));
                }
            }
        };
        let stdout = stdout_reader.join().unwrap_or_default();
        let stderr = stderr_reader.join().unwrap_or_default();
        let stdout = String::from_utf8_lossy(&stdout);
        let stderr = String::from_utf8_lossy(&stderr);
        if status.success() {
            Ok(stdout.into_owned())
        } else {
            let detail = stderr.trim();
            let detail = if detail.is_empty() { stdout.trim() } else { detail };
            Err(format!("内置 Tailscale 命令失败：{detail}"))
        }
    }

    fn status_json(&self) -> Result<Value, String> {
        let out = self.run_cli(&["status", "--json"])?;
        serde_json::from_str(&out).map_err(|e| format!("内置 Tailscale 状态不是合法 JSON：{e}"))
    }

    fn resolve_funnel_origin(&self) -> Result<String, FunnelError> {
        if let Some(origin) = self.funnel_origin.lock().unwrap().clone() {
            return Ok(origin);
        }
        let out = self
            .run_cli(&["funnel", "status"])
            .map_err(|e| classify_funnel_error(&e))?;
        extract_funnel_origin(&out)
            .ok_or_else(|| FunnelError::new("无法从内置 Tailscale Funnel 状态中解析公网地址"))
    }

    fn reset_funnel_best_effort(&self) {
        let _ = self.run_cli(&["funnel", "reset"]);
        *self.funnel_origin.lock().unwrap() = None;
    }

    fn backend_state(&self) -> Result<String, String> {
        let status = self.status_json()?;
        Ok(status
            .get("BackendState")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string())
    }

    fn spawn_login_up(&self) -> Result<(), String> {
        let (cli, _) = resolve_binaries()?;
        let mut cmd = Command::new(cli);
        cmd.arg(format!("--socket={}", self.socket)).arg("up");
        cmd.stdin(Stdio::null());
        let log = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(self.state_dir.join("login-up.log"))
            .ok();
        match log {
            Some(file) => {
                let err_file = file.try_clone().ok();
                cmd.stdout(Stdio::from(file));
                if let Some(err_file) = err_file {
                    cmd.stderr(Stdio::from(err_file));
                } else {
                    cmd.stderr(Stdio::null());
                }
            }
            None => {
                cmd.stdout(Stdio::null());
                cmd.stderr(Stdio::null());
            }
        }
        hide_console(&mut cmd);
        if let Some(mut old) = self.login_child.lock().unwrap().take() {
            let _ = old.kill();
            let _ = old.wait();
        }
        let child = cmd
            .spawn()
            .map_err(|e| format!("无法发起 Tailscale 登录：{e}"))?;
        *self.login_child.lock().unwrap() = Some(child);
        Ok(())
    }

    fn ensure_daemon(&self) -> Result<(), String> {
        if !self.owns_instance() {
            return Err("已有另一个 PulseMuse 实例正在使用远程分享状态目录".into());
        }
        let (_, daemon_bin) = resolve_binaries()?;
        let mut guard = self.daemon.lock().unwrap();
        if let Some(child) = guard.as_mut() {
            match child.try_wait() {
                Ok(None) => return Ok(()),
                _ => *guard = None,
            }
        }
        // 复用已经在本机专用管道上响应的实例（例如同一进程重启守护进程前）。
        if self.status_json().is_ok() {
            return Ok(());
        }
        fs::create_dir_all(&self.state_dir)
            .map_err(|e| format!("无法创建 Tailscale 状态目录 {}：{e}", self.state_dir.display()))?;
        let log_path = self.state_dir.join("tailscaled.log");
        let log = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&log_path)
            .ok();
        let logs_dir = self.state_dir.join("logs");
        let _ = fs::create_dir_all(&logs_dir);
        // 用户态实例没有常驻服务，最后一个 CLI 客户端断开时默认会 disconnect Tailscale；
        // UnattendedMode=always 让守护进程保持 WantRunning，登录后状态稳定在 Running。
        let _ = fs::write(
            self.state_dir.join("syspolicy.json"),
            r#"{"UnattendedMode":"always"}"#,
        );
        let mut cmd = Command::new(daemon_bin);
        cmd.args(daemon_args(&self.state_dir, &self.socket))
            .env("TS_LOGS_DIR", &logs_dir)
            .env("TS_NO_LOGS_NO_SUPPORT", "1")
            .stdin(Stdio::null());
        match log {
            Some(file) => {
                let err_file = file.try_clone().ok();
                cmd.stdout(Stdio::from(file));
                if let Some(err_file) = err_file {
                    cmd.stderr(Stdio::from(err_file));
                } else {
                    cmd.stderr(Stdio::null());
                }
            }
            None => {
                cmd.stdout(Stdio::null());
                cmd.stderr(Stdio::null());
            }
        }
        hide_console(&mut cmd);
        let child = cmd
            .spawn()
            .map_err(|e| format!("无法启动内置 Tailscale 守护进程：{e}"))?;
        let _ = fs::write(self.pid_path(), child.id().to_string());
        *guard = Some(child);
        drop(guard);

        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            if self.status_json().is_ok() {
                return Ok(());
            }
            if Instant::now() >= deadline {
                let _ = self.stop();
                return Err("内置 Tailscale 守护进程启动超时".into());
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }

    fn wait_backend_state(&self, wanted: &str, timeout: Duration) -> Result<bool, String> {
        let deadline = Instant::now() + timeout;
        loop {
            let state = self.backend_state()?;
            if state == wanted {
                return Ok(true);
            }
            if Instant::now() >= deadline {
                return Ok(false);
            }
            std::thread::sleep(Duration::from_millis(150));
        }
    }
}

impl Tunnel for RealTunnel {
    fn is_logged_in(&self) -> bool {
        if !self.marker_path().is_file() {
            return false;
        }
        if let Ok(status) = self.status_json() {
            let backend = status
                .get("BackendState")
                .and_then(Value::as_str)
                .unwrap_or("");
            let auth_url = status
                .get("AuthURL")
                .and_then(Value::as_str)
                .unwrap_or("");
            if backend == "NeedsLogin" || !auth_url.is_empty() {
                let _ = fs::remove_file(self.marker_path());
                return false;
            }
        }
        true
    }

    fn start_login(&self) -> Result<Option<String>, String> {
        self.ensure_daemon()?;
        if self.backend_state()? == "Running" {
            self.mark_logged_in();
            return Ok(None);
        }
        self.spawn_login_up()?;
        let deadline = Instant::now() + Duration::from_secs(60);
        loop {
            if let Ok(status) = self.status_json() {
                let backend = status
                    .get("BackendState")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                if backend == "Running" {
                    self.mark_logged_in();
                    return Ok(None);
                }
                if let Some(url) = status
                    .get("AuthURL")
                    .and_then(Value::as_str)
                    .filter(|url| !url.is_empty())
                {
                    return Ok(Some(url.to_string()));
                }
            }
            if Instant::now() >= deadline {
                return Err("等待 Tailscale 登录链接超时，请重试".into());
            }
            std::thread::sleep(Duration::from_millis(200));
        }
    }

    fn poll_login(&self) -> Result<bool, String> {
        if self.is_logged_in() {
            return Ok(true);
        }
        let state = self.backend_state()?;
        if state == "Running" {
            self.mark_logged_in();
            return Ok(true);
        }
        Ok(false)
    }

    fn start(&self, _local_port: u16) -> Result<(), String> {
        self.ensure_daemon()?;
        let status = self.status_json()?;
        let backend = status
            .get("BackendState")
            .and_then(Value::as_str)
            .unwrap_or("");
        let auth_url = status
            .get("AuthURL")
            .and_then(Value::as_str)
            .unwrap_or("");
        if backend != "Running" {
            if backend == "NeedsLogin" || !auth_url.is_empty() {
                let _ = fs::remove_file(self.marker_path());
                return Err("Tailscale 登录已失效，请重试分享以重新登录".into());
            }
            // 已保存登录态时 `up` 只是让实例重新连接，不再需要交互登录。
            self.spawn_login_up()?;
        }
        if self.wait_backend_state("Running", Duration::from_secs(20))? {
            self.mark_logged_in();
            // 清理上次异常退出可能持久化的 Funnel 配置，之后由 enable_funnel 重新开启。
            self.reset_funnel_best_effort();
            Ok(())
        } else {
            Err(format!(
                "内置 Tailscale 实例未进入运行状态（当前：{}）",
                self.backend_state().unwrap_or_else(|e| e)
            ))
        }
    }

    fn enable_funnel(&self, local_port: u16) -> Result<(), FunnelError> {
        self.ensure_daemon().map_err(FunnelError::new)?;
        if self.backend_state().map_err(FunnelError::new)? != "Running" {
            self.spawn_login_up().map_err(FunnelError::new)?;
            if !self
                .wait_backend_state("Running", Duration::from_secs(20))
                .map_err(FunnelError::new)?
            {
                return Err(FunnelError::new(format!(
                    "内置 Tailscale 实例未进入运行状态（当前：{}）",
                    self.backend_state().unwrap_or_else(|e| e)
                )));
            }
            self.mark_logged_in();
        }
        *self.funnel_origin.lock().unwrap() = None;
        let args = funnel_enable_args(local_port);
        let arg_refs: Vec<&str> = args.iter().map(String::as_str).collect();
        let out = self
            .run_cli_timeout(&arg_refs, Duration::from_secs(45))
            .map_err(|e| classify_funnel_error(&e))?;
        let origin = match extract_funnel_origin(&out) {
            Some(origin) => origin,
            None => self.resolve_funnel_origin()?,
        };
        *self.funnel_origin.lock().unwrap() = Some(origin);
        Ok(())
    }

    fn funnel_origin(&self) -> Result<String, FunnelError> {
        self.resolve_funnel_origin()
    }

    fn disable_funnel(&self) -> Result<(), String> {
        if !self.owns_instance() {
            return Ok(());
        }
        *self.funnel_origin.lock().unwrap() = None;
        self.run_cli(&["funnel", "reset"]).map(|_| ())
    }

    fn stop(&self) -> Result<(), String> {
        if !self.owns_instance() {
            return Ok(());
        }
        if self.funnel_origin.lock().unwrap().take().is_some() {
            let _ = self.run_cli(&["funnel", "reset"]);
        }
        if let Some(mut child) = self.login_child.lock().unwrap().take() {
            let _ = child.kill();
            let _ = child.wait();
        }
        let handled = if let Some(mut child) = self.daemon.lock().unwrap().take() {
            let _ = child.kill();
            let _ = child.wait();
            true
        } else {
            false
        };
        if handled {
            let _ = fs::remove_file(self.pid_path());
        } else {
            self.kill_recorded_pid();
        }
        Ok(())
    }

    fn cleanup_orphan(&self) -> Result<(), String> {
        if !self.owns_instance() {
            return Ok(());
        }
        *self.funnel_origin.lock().unwrap() = None;
        // 若上次残留实例仍在响应专用控制管道，先关闭其 Funnel，再终止进程。
        if self.status_json().is_ok() {
            let _ = self.run_cli(&["funnel", "reset"]);
        }
        self.kill_recorded_pid();
        Ok(())
    }
}

impl Drop for RealTunnel {
    fn drop(&mut self) {
        let _ = self.stop();
        if let Some(handle) = self.instance_lock.take() {
            release_instance_lock(handle);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "pulsemuse-tunnel-{tag}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn login_state_persists_in_state_dir() {
        let dir = temp_dir("marker");
        let first = RealTunnel::new(dir.clone());
        assert!(!first.is_logged_in());
        first.mark_logged_in();
        drop(first);

        let restarted = RealTunnel::new(dir.clone());
        assert!(restarted.is_logged_in());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn open_url_rejects_non_http_urls() {
        assert!(open_url("file:///C:/Windows/System32/calc.exe").is_err());
        assert!(open_url("javascript:alert(1)").is_err());
    }

    #[test]
    fn extracts_origin_from_funnel_cli_output() {
        let enable_output = "Available on the internet:\n\nhttps://my-device.tailnet-name.ts.net/\n|-- proxy http://127.0.0.1:3000\n";
        assert_eq!(
            extract_funnel_origin(enable_output).as_deref(),
            Some("https://my-device.tailnet-name.ts.net")
        );
        let status_output = "# Funnel on:\n#\t- https://My-Device.Tailnet.ts.net\n\nhttps://my-device.tailnet.ts.net (Funnel on)\n";
        assert_eq!(
            extract_funnel_origin(status_output).as_deref(),
            Some("https://my-device.tailnet.ts.net")
        );
        let path_output = "Available on the internet:\n\nhttps://my-device.tailnet-name.ts.net/share\n|-- proxy http://127.0.0.1:3000\n";
        assert_eq!(
            extract_funnel_origin(path_output).as_deref(),
            Some("https://my-device.tailnet-name.ts.net")
        );
        assert_eq!(
            normalize_funnel_origin("https://my-device.tailnet.ts.net:443/path").as_deref(),
            None,
            "Funnel public URLs do not carry custom ports"
        );
        assert_eq!(extract_funnel_origin("Available on the internet:\n"), None);
    }

    #[test]
    fn rejects_non_ts_net_funnel_origins() {
        assert_eq!(normalize_funnel_origin("http://host.tailnet.ts.net"), None);
        assert_eq!(
            normalize_funnel_origin("https://host.tailnet.ts.net.evil.example"),
            None
        );
        assert_eq!(normalize_funnel_origin("https://host.example.com"), None);
        assert_eq!(normalize_funnel_origin("https://"), None);
    }

    #[test]
    fn classifies_funnel_preconditions_with_admin_console_links() {
        let https = classify_funnel_error("HTTPS is not enabled in your tailnet");
        assert!(https.message.contains("HTTPS"));
        assert_eq!(https.help_url.as_deref(), Some(TAILSCALE_DNS_ADMIN_URL));

        let magic = classify_funnel_error("MagicDNS is not enabled for this tailnet");
        assert!(magic.message.contains("MagicDNS"));
        assert_eq!(magic.help_url.as_deref(), Some(TAILSCALE_DNS_ADMIN_URL));

        let attr = classify_funnel_error(
            "Funnel is not enabled on your tailnet; missing funnel node attribute in ACL policy",
        );
        assert!(attr.message.contains("Funnel"));
        assert_eq!(attr.help_url.as_deref(), Some(TAILSCALE_ACL_ADMIN_URL));

        let generic = classify_funnel_error("connect to tailscaled failed");
        assert!(generic.message.contains("connect to tailscaled failed"));
        assert_eq!(generic.help_url, None);
    }

    #[test]
    fn control_socket_is_isolated_per_state_dir() {
        let a = temp_dir("socket-a");
        let b = temp_dir("socket-b");
        let socket_a = control_socket(&a);
        assert_eq!(socket_a, control_socket(&a));
        assert_ne!(socket_a, control_socket(&b));
        #[cfg(windows)]
        {
            assert!(socket_a.starts_with(r"\\.\pipe\pulsemuse-tailscale-"));
            assert_ne!(socket_a, r"\\.\pipe\pulsemuse-tailscale");
            assert!(socket_a.len() > r"\\.\pipe\pulsemuse-tailscale-".len());
        }
        let _ = fs::remove_dir_all(&a);
        let _ = fs::remove_dir_all(&b);
    }

    #[test]
    fn daemon_args_use_user_pipe_on_windows() {
        let args = daemon_args(Path::new("state"), r"\\.\pipe\dummy");
        assert!(args.iter().any(|a| a == "--tun=userspace-networking"));
        assert!(args.iter().any(|a| a == "--socket=\\\\.\\pipe\\dummy"));
        assert!(args.iter().any(|a| a.starts_with("--syspolicy-file=")));
        #[cfg(windows)]
        assert!(args.iter().any(|a| a == "--windows-mode=dev"));
        #[cfg(not(windows))]
        assert!(!args.iter().any(|a| a == "--windows-mode=dev"));
    }

    #[test]
    fn funnel_only_mounts_guest_share_path() {
        assert_eq!(SHARE_PATH, "/share");
        assert_eq!(
            funnel_enable_args(8765),
            vec![
                "funnel".to_string(),
                "--bg".to_string(),
                "--yes".to_string(),
                format!("--set-path={SHARE_PATH}"),
                "8765".to_string(),
            ]
        );
    }

    #[test]
    fn classifies_funnel_path_mount_failures() {
        for detail in [
            "flag provided but not defined: -set-path",
            "funnel path /share mount is not supported by this version",
            "invalid path: conflict with existing handler",
        ] {
            let err = classify_funnel_error(detail);
            assert!(err.message.contains("/share"), "{}", err.message);
            assert_eq!(err.help_url, None);
        }
    }

    #[test]
    fn pid_verification_only_accepts_expected_bundled_daemon() {
        let expected = PathBuf::from(r"C:\Program Files\PulseMuse\tailscaled.exe");
        let other = PathBuf::from(r"C:\Windows\System32\notepad.exe");
        let probe_expected = |_pid: u32| Some(expected.clone());
        let probe_other = |_pid: u32| Some(other.clone());
        let probe_none = |_pid: u32| None;
        assert!(pid_matches_daemon(4242, &expected, &probe_expected));
        assert!(!pid_matches_daemon(4242, &expected, &probe_other));
        assert!(!pid_matches_daemon(4242, &expected, &probe_none));
        assert!(!pid_matches_daemon(0, &expected, &probe_expected));
        assert!(!pid_matches_daemon(
            std::process::id(),
            &expected,
            &probe_expected
        ));
    }

    #[test]
    fn fake_tunnel_stop_tears_down_funnel_state_and_origin() {
        let tunnel = FakeTunnel::default();
        tunnel.enable_funnel(8765).unwrap();
        assert!(tunnel.funnel_enabled());
        assert_eq!(tunnel.funnel_ports(), vec![8765]);
        assert!(tunnel.funnel_origin().is_ok());
        tunnel.stop().unwrap();
        assert!(!tunnel.funnel_enabled());
        assert!(tunnel.funnel_ports().is_empty());
        assert!(tunnel.funnel_origin().is_err());
    }

    #[test]
    fn cleanup_removes_stale_pid_file_when_process_is_not_verified() {
        let dir = temp_dir("stale-pid");
        let tunnel = RealTunnel::new(dir.clone());
        fs::write(tunnel.pid_path(), "4000000000").unwrap();
        tunnel.cleanup_orphan().unwrap();
        assert!(!tunnel.pid_path().exists());
        let _ = fs::remove_dir_all(&dir);
    }
}

/// 测试用可替换隧道实现：记录生命周期调用并按需模拟登录/启动/失败/残留。
#[cfg(test)]
#[derive(Clone)]
pub struct FakeTunnel {
    inner: std::sync::Arc<Mutex<FakeState>>,
}

#[cfg(test)]
struct FakeState {
    logged_in: bool,
    login_url: String,
    login_error: Option<String>,
    poll_error: Option<String>,
    start_error: Option<String>,
    funnel_error: Option<FunnelError>,
    funnel_origin_error: Option<FunnelError>,
    funnel_origin: String,
    funnel_enabled: bool,
    login_started: u32,
    start_calls: u32,
    started_ports: Vec<u16>,
    funnel_enable_calls: u32,
    funnel_disable_calls: u32,
    funnel_ports: Vec<u16>,
    funnel_paths: Vec<String>,
    stop_calls: u32,
    cleanup_calls: u32,
    orphan_running: bool,
    orphan_funnel_running: bool,
}

#[cfg(test)]
impl Default for FakeTunnel {
    fn default() -> Self {
        Self {
            inner: std::sync::Arc::new(Mutex::new(FakeState {
                logged_in: true,
                login_url: "https://login.tailscale.com/a/fake-login".into(),
                login_error: None,
                poll_error: None,
                start_error: None,
                funnel_error: None,
                funnel_origin_error: None,
                funnel_origin: "https://node.tailnet.ts.net".into(),
                funnel_enabled: false,
                login_started: 0,
                start_calls: 0,
                started_ports: Vec::new(),
                funnel_enable_calls: 0,
                funnel_disable_calls: 0,
                funnel_ports: Vec::new(),
                funnel_paths: Vec::new(),
                stop_calls: 0,
                cleanup_calls: 0,
                orphan_running: false,
                orphan_funnel_running: false,
            })),
        }
    }
}

#[cfg(test)]
impl FakeTunnel {
    pub fn set_logged_in(&self, logged_in: bool) {
        self.inner.lock().unwrap().logged_in = logged_in;
    }

    pub fn complete_login(&self) {
        self.inner.lock().unwrap().logged_in = true;
    }

    pub fn fail_login(&self, msg: &str) {
        self.inner.lock().unwrap().login_error = Some(msg.into());
    }

    pub fn clear_login_failure(&self) {
        self.inner.lock().unwrap().login_error = None;
    }

    pub fn fail_poll(&self, msg: &str) {
        self.inner.lock().unwrap().poll_error = Some(msg.into());
    }

    pub fn fail_start(&self, msg: &str) {
        self.inner.lock().unwrap().start_error = Some(msg.into());
    }

    pub fn clear_start_failure(&self) {
        self.inner.lock().unwrap().start_error = None;
    }

    pub fn fail_funnel(&self, msg: &str, help_url: Option<&str>) {
        self.inner.lock().unwrap().funnel_error = Some(FunnelError {
            message: msg.into(),
            help_url: help_url.map(str::to_string),
        });
    }

    pub fn clear_funnel_failure(&self) {
        let mut state = self.inner.lock().unwrap();
        state.funnel_error = None;
        state.funnel_origin_error = None;
    }

    pub fn fail_funnel_origin(&self, msg: &str) {
        self.inner.lock().unwrap().funnel_origin_error = Some(FunnelError::new(msg));
    }

    pub fn set_funnel_origin(&self, origin: &str) {
        self.inner.lock().unwrap().funnel_origin = origin.trim_end_matches('/').into();
    }

    pub fn funnel_enabled(&self) -> bool {
        self.inner.lock().unwrap().funnel_enabled
    }

    pub fn funnel_ports(&self) -> Vec<u16> {
        self.inner.lock().unwrap().funnel_ports.clone()
    }

    pub fn funnel_paths(&self) -> Vec<String> {
        self.inner.lock().unwrap().funnel_paths.clone()
    }

    pub fn funnel_enable_calls(&self) -> u32 {
        self.inner.lock().unwrap().funnel_enable_calls
    }

    pub fn funnel_disable_calls(&self) -> u32 {
        self.inner.lock().unwrap().funnel_disable_calls
    }

    pub fn set_orphan(&self, running: bool) {
        self.inner.lock().unwrap().orphan_running = running;
    }

    pub fn set_orphan_funnel(&self, running: bool) {
        self.inner.lock().unwrap().orphan_funnel_running = running;
    }

    pub fn orphan_running(&self) -> bool {
        self.inner.lock().unwrap().orphan_running
    }

    pub fn orphan_funnel_running(&self) -> bool {
        self.inner.lock().unwrap().orphan_funnel_running
    }

    pub fn login_started(&self) -> u32 {
        self.inner.lock().unwrap().login_started
    }

    pub fn start_calls(&self) -> u32 {
        self.inner.lock().unwrap().start_calls
    }

    pub fn started_ports(&self) -> Vec<u16> {
        self.inner.lock().unwrap().started_ports.clone()
    }

    pub fn stop_calls(&self) -> u32 {
        self.inner.lock().unwrap().stop_calls
    }

    pub fn cleanup_calls(&self) -> u32 {
        self.inner.lock().unwrap().cleanup_calls
    }
}

#[cfg(test)]
impl Tunnel for FakeTunnel {
    fn is_logged_in(&self) -> bool {
        self.inner.lock().unwrap().logged_in
    }

    fn start_login(&self) -> Result<Option<String>, String> {
        let mut state = self.inner.lock().unwrap();
        if let Some(err) = state.login_error.clone() {
            return Err(err);
        }
        state.login_started += 1;
        if state.logged_in {
            Ok(None)
        } else {
            Ok(Some(state.login_url.clone()))
        }
    }

    fn poll_login(&self) -> Result<bool, String> {
        let mut state = self.inner.lock().unwrap();
        if let Some(err) = state.poll_error.clone() {
            return Err(err);
        }
        if state.logged_in {
            Ok(true)
        } else {
            let _ = &mut *state;
            Ok(false)
        }
    }

    fn start(&self, local_port: u16) -> Result<(), String> {
        let mut state = self.inner.lock().unwrap();
        state.start_calls += 1;
        state.started_ports.push(local_port);
        if let Some(err) = state.start_error.clone() {
            return Err(err);
        }
        Ok(())
    }

    fn enable_funnel(&self, local_port: u16) -> Result<(), FunnelError> {
        let mut state = self.inner.lock().unwrap();
        state.funnel_enable_calls += 1;
        if let Some(err) = state.funnel_error.clone() {
            state.funnel_enabled = false;
            return Err(err);
        }
        state.funnel_ports.push(local_port);
        state.funnel_paths.push(SHARE_PATH.to_string());
        state.funnel_enabled = true;
        if state.funnel_origin.is_empty() {
            state.funnel_origin = "https://node.tailnet.ts.net".into();
        }
        Ok(())
    }

    fn funnel_origin(&self) -> Result<String, FunnelError> {
        let state = self.inner.lock().unwrap();
        if let Some(err) = state.funnel_origin_error.clone() {
            return Err(err);
        }
        if !state.funnel_enabled {
            return Err(FunnelError::new("Funnel 未开启"));
        }
        Ok(state.funnel_origin.clone())
    }

    fn disable_funnel(&self) -> Result<(), String> {
        let mut state = self.inner.lock().unwrap();
        state.funnel_disable_calls += 1;
        state.funnel_enabled = false;
        state.funnel_ports.clear();
        state.funnel_paths.clear();
        state.funnel_origin = String::new();
        Ok(())
    }

    fn stop(&self) -> Result<(), String> {
        let mut state = self.inner.lock().unwrap();
        state.stop_calls += 1;
        state.funnel_enabled = false;
        state.funnel_ports.clear();
        state.funnel_paths.clear();
        state.funnel_origin = String::new();
        Ok(())
    }

    fn cleanup_orphan(&self) -> Result<(), String> {
        let mut state = self.inner.lock().unwrap();
        state.cleanup_calls += 1;
        state.orphan_running = false;
        state.orphan_funnel_running = false;
        Ok(())
    }
}
