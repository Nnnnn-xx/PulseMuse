use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use rand::distributions::Alphanumeric;
use rand::Rng;
use serde_json::{json, Value};

use crate::service::constant_time_eq;
use crate::tunnel::{FunnelError, Tunnel};

pub const SHARE_COOKIE: &str = "tfrock_share_session";
/// 访客页面与 Funnel 公网挂载共用的路径前缀。
pub const SHARE_PATH: &str = "/share";

/// 由 Funnel 公网源站与分享票据拼出固定格式的分享链接。
pub fn share_link(origin: &str, ticket: &str) -> String {
    format!("{}{SHARE_PATH}#t={ticket}", origin.trim_end_matches('/'))
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ShareSnapshot {
    pub active: bool,
    pub ticket: Option<String>,
    pub guest_online: bool,
}

#[derive(Debug, PartialEq, Eq)]
pub enum ExchangeOutcome {
    Session(String),
    Busy,
    Invalid,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SharePhase {
    Off,
    WaitingLogin,
    Starting,
    Running,
    Error,
}

impl SharePhase {
    pub fn as_str(self) -> &'static str {
        match self {
            SharePhase::Off => "off",
            SharePhase::WaitingLogin => "waiting_login",
            SharePhase::Starting => "starting",
            SharePhase::Running => "running",
            SharePhase::Error => "error",
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ShareStatus {
    pub phase: SharePhase,
    pub login_url: Option<String>,
    pub error: Option<String>,
    pub help_url: Option<String>,
    pub origin: Option<String>,
}

impl Default for SharePhase {
    fn default() -> Self {
        SharePhase::Off
    }
}

/// 控制器展示用的分享状态投影与分享链接。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShareInfo {
    pub active: bool,
    pub link: Option<String>,
    pub guest_online: bool,
    pub state: &'static str,
    pub login_url: Option<String>,
    pub error: Option<String>,
    pub help_url: Option<String>,
}

impl ShareInfo {
    pub fn to_json(&self) -> Value {
        json!({
            "active": self.active,
            "link": self.link,
            "guest_online": self.guest_online,
            "state": self.state,
            "login_url": self.login_url,
            "error": self.error,
            "help_url": self.help_url,
        })
    }
}

#[derive(Default)]
struct Inner {
    ticket: Option<String>,
    session: Option<String>,
}

fn random_token(len: usize) -> String {
    rand::thread_rng()
        .sample_iter(&Alphanumeric)
        .take(len)
        .map(char::from)
        .collect()
}

/// 易失的分享控制状态：同一时间最多一个有效分享票据与一名访客会话。
#[derive(Default)]
pub struct ShareState {
    inner: Mutex<Inner>,
}

impl ShareState {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn start(&self) -> ShareSnapshot {
        let mut inner = self.inner.lock().unwrap();
        inner.ticket = Some(random_token(48));
        inner.session = None;
        drop(inner);
        self.snapshot()
    }

    pub fn stop(&self) {
        let mut inner = self.inner.lock().unwrap();
        inner.ticket = None;
        inner.session = None;
    }

    pub fn snapshot(&self) -> ShareSnapshot {
        let inner = self.inner.lock().unwrap();
        ShareSnapshot {
            active: inner.ticket.is_some(),
            ticket: inner.ticket.clone(),
            guest_online: inner.session.is_some(),
        }
    }

    pub fn active(&self) -> bool {
        self.inner.lock().unwrap().ticket.is_some()
    }

    pub fn disconnect_guest(&self) {
        self.inner.lock().unwrap().session = None;
    }

    /// 用分享票据换取访客会话。已持有同一会话时复用名额，否则在已有访客时拒绝。
    pub fn exchange(&self, ticket: &str, presented_session: Option<&str>) -> ExchangeOutcome {
        let mut inner = self.inner.lock().unwrap();
        let Some(current_ticket) = inner.ticket.as_deref() else {
            return ExchangeOutcome::Invalid;
        };
        if !constant_time_eq(ticket.as_bytes(), current_ticket.as_bytes()) {
            return ExchangeOutcome::Invalid;
        }
        if let Some(current_session) = inner.session.clone() {
            if let Some(presented) = presented_session {
                if constant_time_eq(presented.as_bytes(), current_session.as_bytes()) {
                    return ExchangeOutcome::Session(current_session);
                }
            }
            return ExchangeOutcome::Busy;
        }
        let session = random_token(48);
        inner.session = Some(session.clone());
        ExchangeOutcome::Session(session)
    }

    pub fn validate_session(&self, token: &str) -> bool {
        let inner = self.inner.lock().unwrap();
        if inner.ticket.is_none() {
            return false;
        }
        inner
            .session
            .as_deref()
            .map(|session| constant_time_eq(session.as_bytes(), token.as_bytes()))
            .unwrap_or(false)
    }
}

#[derive(Default)]
struct Lifecycle {
    epoch: u64,
    phase: SharePhase,
    login_url: Option<String>,
    error: Option<String>,
    help_url: Option<String>,
    origin: Option<String>,
}

impl Lifecycle {
    fn with_epoch(mut self, epoch: u64) -> Self {
        self.epoch = epoch;
        self
    }

    fn off() -> Self {
        Self::default()
    }

    fn waiting_login(url: String) -> Self {
        Self {
            phase: SharePhase::WaitingLogin,
            login_url: Some(url),
            ..Self::default()
        }
    }

    fn starting() -> Self {
        Self {
            phase: SharePhase::Starting,
            ..Self::default()
        }
    }

    fn running(origin: String) -> Self {
        Self {
            phase: SharePhase::Running,
            origin: Some(origin),
            ..Self::default()
        }
    }

    fn error(message: String, help_url: Option<String>) -> Self {
        Self {
            phase: SharePhase::Error,
            error: Some(message),
            help_url,
            ..Self::default()
        }
    }

    fn funnel_error(error: FunnelError) -> Self {
        Self::error(error.message, error.help_url)
    }
}

struct ControlInner {
    tickets: Arc<ShareState>,
    tunnel: Arc<dyn Tunnel>,
    poll_interval: Duration,
    op: Mutex<()>,
    lifecycle: Mutex<Lifecycle>,
    cancel: Mutex<Option<Arc<AtomicBool>>>,
    epoch: AtomicU64,
    cleanup_thread: Mutex<Option<thread::JoinHandle<()>>>,
}

/// 分享控制生命周期：关闭 → 等待登录 → 启动隧道 → 运行中；失败进入错误态并可重试。
#[derive(Clone)]
pub struct ShareControl {
    inner: Arc<ControlInner>,
}

impl ShareControl {
    pub fn new(tickets: Arc<ShareState>, tunnel: Arc<dyn Tunnel>, poll_interval: Duration) -> Self {
        let cleanup_handle = {
            let tunnel = tunnel.clone();
            thread::Builder::new()
                .name("pulsemuse-share-cleanup".into())
                .spawn(move || {
                    let _ = tunnel.cleanup_orphan();
                })
                .ok()
        };
        Self {
            inner: Arc::new(ControlInner {
                tickets,
                tunnel,
                poll_interval,
                op: Mutex::new(()),
                lifecycle: Mutex::new(Lifecycle::off()),
                cancel: Mutex::new(None),
                epoch: AtomicU64::new(0),
                cleanup_thread: Mutex::new(cleanup_handle),
            }),
        }
    }

    pub fn status(&self) -> ShareStatus {
        let lifecycle = self.inner.lifecycle.lock().unwrap();
        ShareStatus {
            phase: lifecycle.phase,
            login_url: lifecycle.login_url.clone(),
            error: lifecycle.error.clone(),
            help_url: lifecycle.help_url.clone(),
            origin: lifecycle.origin.clone(),
        }
    }

    fn replace_lifecycle(&self, next: Lifecycle) {
        *self.inner.lifecycle.lock().unwrap() = next;
    }

    fn next_epoch(&self) -> u64 {
        self.inner.epoch.fetch_add(1, Ordering::SeqCst) + 1
    }

    fn transition(&self, epoch: u64, next: Lifecycle) -> bool {
        let mut lifecycle = self.inner.lifecycle.lock().unwrap();
        if lifecycle.epoch != epoch {
            return false;
        }
        *lifecycle = next.with_epoch(epoch);
        true
    }

    /// 当前分享的展示信息：把生命周期状态、公网源站与票据投影成控制器返回的 `share` 对象。
    pub fn info(&self) -> ShareInfo {
        let snapshot = self.inner.tickets.snapshot();
        let status = self.status();
        let link = if status.phase == SharePhase::Running && snapshot.active {
            snapshot
                .ticket
                .as_deref()
                .zip(status.origin.as_deref())
                .map(|(ticket, origin)| share_link(origin, ticket))
        } else {
            None
        };
        ShareInfo {
            active: link.is_some(),
            link,
            guest_online: snapshot.guest_online,
            state: status.phase.as_str(),
            login_url: status.login_url,
            error: status.error,
            help_url: status.help_url,
        }
    }

    fn cancel_poll_locked(&self) {
        if let Some(flag) = self.inner.cancel.lock().unwrap().take() {
            flag.store(true, Ordering::SeqCst);
        }
    }

    /// 开启分享；若内置隧道尚未登录则先进入等待登录并自动轮询。
    pub fn enable(&self, local_port: u16) {
        let _guard = self.inner.op.lock().unwrap();
        self.cancel_poll_locked();
        if let Some(handle) = self.inner.cleanup_thread.lock().unwrap().take() {
            let _ = handle.join();
        }
        let status = self.status();
        if status.phase == SharePhase::Running && self.inner.tickets.active() {
            return;
        }
        self.inner.tickets.stop();
        let epoch = self.next_epoch();
        self.replace_lifecycle(Lifecycle::starting().with_epoch(epoch));
        if self.inner.tunnel.is_logged_in() {
            self.start_tunnel_epoch(local_port, epoch);
            return;
        }
        match self.inner.tunnel.start_login() {
            Ok(Some(url)) => {
                if !self.transition(epoch, Lifecycle::waiting_login(url)) {
                    return;
                }
                let cancel = Arc::new(AtomicBool::new(false));
                *self.inner.cancel.lock().unwrap() = Some(cancel.clone());
                let control = self.clone();
                match thread::Builder::new()
                    .name("pulsemuse-share-login".into())
                    .spawn(move || control.poll_login_until_done(local_port, cancel, epoch))
                {
                    Ok(_) => {}
                    Err(e) => {
                        self.inner.cancel.lock().unwrap().take();
                        self.transition(
                            epoch,
                            Lifecycle::error(format!("无法启动登录轮询线程：{e}"), None),
                        );
                    }
                }
            }
            Ok(None) => {
                if self.transition(epoch, Lifecycle::starting()) {
                    self.start_tunnel_epoch(local_port, epoch);
                }
            }
            Err(e) => {
                self.transition(epoch, Lifecycle::error(e, None));
            }
        }
    }

    /// 关闭分享：立即作废票据与访客会话，再在后台/当前线程终止隧道实例。
    pub fn disable(&self) {
        let phase = self.status().phase;
        let has_work = phase != SharePhase::Off
            || self.inner.tickets.active()
            || self.inner.cancel.lock().unwrap().is_some();
        if !has_work {
            return;
        }
        let epoch = self.next_epoch();
        self.cancel_poll_locked();
        self.inner.tickets.stop();
        self.replace_lifecycle(Lifecycle::off().with_epoch(epoch));
        match self.inner.op.try_lock() {
            Ok(_guard) => self.teardown_if_epoch(epoch),
            Err(_) => {
                let control = self.clone();
                let _ = thread::Builder::new()
                    .name("pulsemuse-share-teardown".into())
                    .spawn(move || {
                        let _guard = control.inner.op.lock().unwrap();
                        control.teardown_if_epoch(epoch);
                    });
            }
        }
    }

    fn teardown_if_epoch(&self, epoch: u64) {
        // 如果等待锁期间已经重新开启分享（epoch 被新的 enable 推进），
        // 不能把新隧道/新 Funnel 关掉。
        if self.inner.lifecycle.lock().unwrap().epoch != epoch {
            return;
        }
        let _ = self.inner.tunnel.disable_funnel();
        let _ = self.inner.tunnel.stop();
    }

    fn set_funnel_error(&self, epoch: u64, error: crate::tunnel::FunnelError) {
        if self.transition(epoch, Lifecycle::funnel_error(error)) {
            self.inner.tickets.stop();
        }
    }

    fn start_tunnel_epoch(&self, local_port: u16, epoch: u64) {
        if !self.transition(epoch, Lifecycle::starting()) {
            return;
        }
        if let Err(e) = self.inner.tunnel.start(local_port) {
            if self.transition(epoch, Lifecycle::error(e, None)) {
                self.inner.tickets.stop();
            }
            return;
        }
        if !self.inner.lifecycle.lock().unwrap().epoch.eq(&epoch) {
            return;
        }
        if let Err(e) = self.inner.tunnel.enable_funnel(local_port) {
            let _ = self.inner.tunnel.disable_funnel();
            self.set_funnel_error(epoch, e);
            return;
        }
        if self.inner.lifecycle.lock().unwrap().epoch != epoch {
            return;
        }
        match self.inner.tunnel.funnel_origin() {
            Ok(origin) => {
                let origin = origin.trim_end_matches('/').to_string();
                if !origin.starts_with("https://") || origin.len() <= "https://".len() {
                    let _ = self.inner.tunnel.disable_funnel();
                    self.set_funnel_error(
                        epoch,
                        crate::tunnel::FunnelError::new(
                            "Tailscale Funnel 未返回有效的公网 HTTPS 地址",
                        ),
                    );
                    return;
                }
                if self.transition(epoch, Lifecycle::running(origin)) {
                    self.inner.tickets.start();
                }
            }
            Err(e) => {
                let _ = self.inner.tunnel.disable_funnel();
                self.set_funnel_error(epoch, e);
            }
        }
    }

    fn poll_login_until_done(&self, local_port: u16, cancel: Arc<AtomicBool>, epoch: u64) {
        loop {
            if cancel.load(Ordering::SeqCst) {
                return;
            }
            match self.inner.tunnel.poll_login() {
                Ok(true) => {
                    let _guard = self.inner.op.lock().unwrap();
                    if cancel.load(Ordering::SeqCst)
                        || self.inner.lifecycle.lock().unwrap().phase != SharePhase::WaitingLogin
                    {
                        return;
                    }
                    {
                        let mut slot = self.inner.cancel.lock().unwrap();
                        if slot
                            .as_ref()
                            .map(|current| Arc::ptr_eq(current, &cancel))
                            .unwrap_or(false)
                        {
                            *slot = None;
                        }
                    }
                    self.start_tunnel_epoch(local_port, epoch);
                    return;
                }
                Ok(false) => thread::sleep(self.inner.poll_interval),
                Err(e) => {
                    let _guard = self.inner.op.lock().unwrap();
                    if cancel.load(Ordering::SeqCst) {
                        return;
                    }
                    if self.inner.lifecycle.lock().unwrap().phase == SharePhase::WaitingLogin {
                        self.transition(epoch, Lifecycle::error(e, None));
                    }
                    return;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn share_ticket_is_single_use_for_one_guest_and_reused_by_same_session() {
        let state = ShareState::new();
        assert!(!state.active());

        let started = state.start();
        assert!(started.active);
        let ticket = started.ticket.unwrap();
        assert!(ticket.len() >= 32);
        assert!(!state.validate_session("unknown"));

        let session = match state.exchange(&ticket, None) {
            ExchangeOutcome::Session(token) => token,
            other => panic!("expected session, got {other:?}"),
        };
        assert!(state.snapshot().guest_online);
        assert!(state.validate_session(&session));

        // 同一会话刷新/重连复用名额。
        assert_eq!(
            state.exchange(&ticket, Some(&session)),
            ExchangeOutcome::Session(session.clone())
        );
        // 第二名访客被拒绝。
        assert_eq!(state.exchange(&ticket, None), ExchangeOutcome::Busy);
        // 错误票据被拒绝。
        assert_eq!(state.exchange("wrong", None), ExchangeOutcome::Invalid);
    }

    #[test]
    fn share_link_uses_guest_path_and_ticket_fragment() {
        assert_eq!(
            share_link("https://node.tailnet.ts.net/", "abc123"),
            "https://node.tailnet.ts.net/share#t=abc123"
        );
        assert_eq!(
            share_link("https://node.tailnet.ts.net", "abc123"),
            "https://node.tailnet.ts.net/share#t=abc123"
        );
    }

    #[test]
    fn stale_disable_teardown_does_not_stop_a_newer_enable() {
        let tickets = Arc::new(ShareState::new());
        tickets.start();
        let tunnel = Arc::new(crate::tunnel::FakeTunnel::default());
        let control = ShareControl::new(tickets, tunnel.clone(), Duration::from_millis(5));
        control.enable(1234);
        assert!(tunnel.funnel_enabled());

        // 模拟 disable 捕获旧 epoch 后，teardown 执行前已重新开启分享并推进 epoch。
        let stale_epoch = control.next_epoch();
        let newer = control.next_epoch();
        control.replace_lifecycle(Lifecycle::starting().with_epoch(newer));
        control.teardown_if_epoch(stale_epoch);

        assert!(
            tunnel.funnel_enabled(),
            "stale disable teardown must not close tunnel of a newer enable"
        );
        assert_eq!(tunnel.funnel_disable_calls(), 0);
        assert_eq!(tunnel.stop_calls(), 0);
    }

    #[test]
    fn share_info_projects_status_and_running_link() {
        let tickets = Arc::new(ShareState::new());
        let tunnel = Arc::new(crate::tunnel::FakeTunnel::default());
        let control = ShareControl::new(tickets, tunnel, Duration::from_millis(5));

        let info = control.info();
        assert!(!info.active);
        assert_eq!(info.state, "off");
        assert!(info.link.is_none());
        assert_eq!(info.to_json()["active"], false);

        control.enable(1234);
        let info = control.info();
        assert!(info.active);
        assert_eq!(info.state, "running");
        assert!(info
            .link
            .as_deref()
            .unwrap()
            .starts_with("https://node.tailnet.ts.net/share#t="));
        let json = info.to_json();
        assert_eq!(json["active"], true);
        assert!(json["link"].as_str().unwrap().contains("/share#t="));

        control.disable();
        let info = control.info();
        assert!(!info.active);
        assert_eq!(info.state, "off");
        assert!(info.link.is_none());
    }

    #[test]
    fn disconnect_frees_slot_and_stop_invalidates_ticket_and_sessions() {
        let state = ShareState::new();
        let ticket = state.start().ticket.unwrap();
        let session = match state.exchange(&ticket, None) {
            ExchangeOutcome::Session(token) => token,
            other => panic!("expected session, got {other:?}"),
        };
        state.disconnect_guest();
        assert!(!state.validate_session(&session));
        assert!(!state.snapshot().guest_online);
        assert!(matches!(
            state.exchange(&ticket, None),
            ExchangeOutcome::Session(token) if token != session
        ));

        state.stop();
        assert!(!state.active());
        assert!(!state.validate_session(&session));
        assert_eq!(state.exchange(&ticket, None), ExchangeOutcome::Invalid);
    }
}
