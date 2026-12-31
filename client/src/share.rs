use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use rand::distributions::Alphanumeric;
use rand::Rng;

use crate::service::constant_time_eq;
use crate::tunnel::Tunnel;

pub const SHARE_COOKIE: &str = "tfrock_share_session";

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

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShareStatus {
    pub phase: SharePhase,
    pub login_url: Option<String>,
    pub error: Option<String>,
    pub help_url: Option<String>,
    pub origin: Option<String>,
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

struct Lifecycle {
    phase: SharePhase,
    login_url: Option<String>,
    error: Option<String>,
    help_url: Option<String>,
    origin: Option<String>,
}

struct ControlInner {
    tickets: Arc<ShareState>,
    tunnel: Arc<dyn Tunnel>,
    poll_interval: Duration,
    op: Mutex<()>,
    lifecycle: Mutex<Lifecycle>,
    cancel: Mutex<Option<Arc<AtomicBool>>>,
}

/// 分享控制生命周期：关闭 → 等待登录 → 启动隧道 → 运行中；失败进入错误态并可重试。
#[derive(Clone)]
pub struct ShareControl {
    inner: Arc<ControlInner>,
}

impl ShareControl {
    pub fn new(tickets: Arc<ShareState>, tunnel: Arc<dyn Tunnel>, poll_interval: Duration) -> Self {
        Self {
            inner: Arc::new(ControlInner {
                tickets,
                tunnel,
                poll_interval,
                op: Mutex::new(()),
                lifecycle: Mutex::new(Lifecycle {
                    phase: SharePhase::Off,
                    login_url: None,
                    error: None,
                    help_url: None,
                    origin: None,
                }),
                cancel: Mutex::new(None),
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

    fn set_phase(
        &self,
        phase: SharePhase,
        login_url: Option<String>,
        error: Option<String>,
        help_url: Option<String>,
        origin: Option<String>,
    ) {
        let mut lifecycle = self.inner.lifecycle.lock().unwrap();
        lifecycle.phase = phase;
        lifecycle.login_url = login_url;
        lifecycle.error = error;
        lifecycle.help_url = help_url;
        lifecycle.origin = origin;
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
        let status = self.status();
        if status.phase == SharePhase::Running && self.inner.tickets.active() {
            return;
        }
        self.inner.tickets.stop();
        if self.inner.tunnel.is_logged_in() {
            self.start_tunnel_locked(local_port);
            return;
        }
        match self.inner.tunnel.start_login() {
            Ok(Some(url)) => {
                self.set_phase(SharePhase::WaitingLogin, Some(url), None, None, None);
                let cancel = Arc::new(AtomicBool::new(false));
                *self.inner.cancel.lock().unwrap() = Some(cancel.clone());
                let control = self.clone();
                let _ = thread::Builder::new()
                    .name("pulsemuse-share-login".into())
                    .spawn(move || control.poll_login_until_done(local_port, cancel));
            }
            Ok(None) => self.start_tunnel_locked(local_port),
            Err(e) => self.set_phase(SharePhase::Error, None, Some(e), None, None),
        }
    }

    /// 从错误态或等待登录态重试当前分享。
    pub fn retry(&self, local_port: u16) {
        self.enable(local_port);
    }

    /// 关闭分享：取消登录轮询、终止隧道实例并作废票据与访客会话。
    pub fn disable(&self) {
        let _guard = self.inner.op.lock().unwrap();
        self.cancel_poll_locked();
        let _ = self.inner.tunnel.disable_funnel();
        let _ = self.inner.tunnel.stop();
        self.inner.tickets.stop();
        self.set_phase(SharePhase::Off, None, None, None, None);
    }

    fn set_funnel_error(&self, error: crate::tunnel::FunnelError) {
        self.inner.tickets.stop();
        self.set_phase(
            SharePhase::Error,
            None,
            Some(error.message),
            error.help_url,
            None,
        );
    }

    fn start_tunnel_locked(&self, local_port: u16) {
        self.set_phase(SharePhase::Starting, None, None, None, None);
        if let Err(e) = self.inner.tunnel.start(local_port) {
            self.inner.tickets.stop();
            self.set_phase(SharePhase::Error, None, Some(e), None, None);
            return;
        }
        if let Err(e) = self.inner.tunnel.enable_funnel(local_port) {
            let _ = self.inner.tunnel.disable_funnel();
            self.set_funnel_error(e);
            return;
        }
        match self.inner.tunnel.funnel_origin() {
            Ok(origin) => {
                let origin = origin.trim_end_matches('/').to_string();
                if !origin.starts_with("https://") || origin.len() <= "https://".len() {
                    let _ = self.inner.tunnel.disable_funnel();
                    self.set_funnel_error(crate::tunnel::FunnelError::new(
                        "Tailscale Funnel 未返回有效的公网 HTTPS 地址",
                    ));
                    return;
                }
                self.inner.tickets.start();
                self.set_phase(SharePhase::Running, None, None, None, Some(origin));
            }
            Err(e) => {
                let _ = self.inner.tunnel.disable_funnel();
                self.set_funnel_error(e);
            }
        }
    }

    fn poll_login_until_done(&self, local_port: u16, cancel: Arc<AtomicBool>) {
        loop {
            if cancel.load(Ordering::SeqCst) {
                return;
            }
            match self.inner.tunnel.poll_login() {
                Ok(true) => {
                    let _guard = self.inner.op.lock().unwrap();
                    if cancel.load(Ordering::SeqCst) {
                        return;
                    }
                    if self.status().phase != SharePhase::WaitingLogin {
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
                    self.start_tunnel_locked(local_port);
                    return;
                }
                Ok(false) => thread::sleep(self.inner.poll_interval),
                Err(e) => {
                    let _guard = self.inner.op.lock().unwrap();
                    if cancel.load(Ordering::SeqCst) {
                        return;
                    }
                    if self.status().phase == SharePhase::WaitingLogin {
                        self.set_phase(SharePhase::Error, None, Some(e), None, None);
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
