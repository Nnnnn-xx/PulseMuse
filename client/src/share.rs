use std::sync::Mutex;

use rand::distributions::Alphanumeric;
use rand::Rng;

use crate::service::constant_time_eq;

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
