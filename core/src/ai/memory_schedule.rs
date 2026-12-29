use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ScheduleState {
    Idle,
    Pending,
    Running,
    Failed,
}

impl ScheduleState {
    pub(super) fn as_str(self) -> &'static str {
        match self {
            ScheduleState::Idle => "idle",
            ScheduleState::Pending => "pending",
            ScheduleState::Running => "running",
            ScheduleState::Failed => "failed",
        }
    }

    pub(super) fn parse(raw: &str) -> Self {
        match raw {
            "pending" => ScheduleState::Pending,
            "running" => ScheduleState::Running,
            "failed" => ScheduleState::Failed,
            _ => ScheduleState::Idle,
        }
    }
}

enum SyncMemoryMode {
    Retry,
    Manual,
}

#[derive(Clone, Debug)]
pub(super) struct ScheduleSnapshot {
    pub(super) state: ScheduleState,
    pub(super) processed_layers: usize,
    pub(super) last_error: Option<String>,
    pub(super) last_request_id: Option<String>,
    pub(super) last_summary: Option<Value>,
    pub(super) last_updated_at: Option<i64>,
    pub(super) retry_count: u64,
    pub(super) skipped_count: u64,
}

pub(super) struct ScheduleSessionInner {
    pub(super) snapshot: ScheduleSnapshot,
    pub(super) spawned: bool,
    pub(super) deleted: bool,
    pub(super) cancel: Option<Arc<AtomicBool>>,
    pub(super) cancel_reason: Option<String>,
}

pub(super) struct ScheduleSession {
    pub(super) inner: Mutex<ScheduleSessionInner>,
    cv: Condvar,
}

impl ScheduleSession {
    pub(super) fn new(snapshot: ScheduleSnapshot) -> Self {
        ScheduleSession {
            inner: Mutex::new(ScheduleSessionInner {
                snapshot,
                spawned: false,
                deleted: false,
                cancel: None,
                cancel_reason: None,
            }),
            cv: Condvar::new(),
        }
    }

    pub(super) fn notify_all(&self) {
        self.cv.notify_all();
    }
}


impl AiService {
    pub fn memory_schedule_state(&self, session_id: i64) -> Result<Value, String> {
        self.memory_schedule_state_value(session_id)
    }

    pub(super) fn memory_schedule_state_value(&self, session_id: i64) -> Result<Value, String> {
        let total = {
            let conn = self.inner.conn.lock().unwrap();
            ensure_session_exists(&conn, session_id)?;
            let count: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM messages WHERE session_id = ?1 AND is_opening = 0",
                    [session_id],
                    |row| row.get(0),
                )
                .map_err(|e| format!("读取消息层数失败：{e}"))?;
            count.max(0) as usize
        };
        let schedule = self.schedule_session_arc(session_id)?;
        let snap = {
            let inner = schedule.inner.lock().unwrap();
            if inner.deleted {
                return Err("会话不存在".into());
            }
            inner.snapshot.clone()
        };
        Ok(json!({
            "session_id": session_id,
            "state": snap.state.as_str(),
            "pending": snap.state != ScheduleState::Idle,
            "processed_layers": snap.processed_layers,
            "total_layers": total,
            "unprocessed_layers": total.saturating_sub(snap.processed_layers),
            "auto_interval_layers": read_auto_interval_layers_raw(&self.inner.config_path),
            "auto_ref_layers": read_auto_ref_layers_raw(&self.inner.config_path),
            "last_error": snap.last_error,
            "last_request_id": snap.last_request_id,
            "last_summary": snap.last_summary,
            "last_updated_at": snap.last_updated_at,
            "retry_count": snap.retry_count,
            "skipped_count": snap.skipped_count,
        }))
    }

    pub(super) fn count_layers(&self, session_id: i64) -> Result<usize, String> {
        let conn = self.inner.conn.lock().unwrap();
        ensure_session_exists(&conn, session_id)?;
        let count: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM messages WHERE session_id = ?1 AND is_opening = 0",
                [session_id],
                |row| row.get(0),
            )
            .map_err(|e| format!("读取消息层数失败：{e}"))?;
        Ok(count.max(0) as usize)
    }

    pub(super) fn schedule_session_arc(&self, session_id: i64) -> Result<Arc<ScheduleSession>, String> {
        if let Some(schedule) = self.inner.schedules.lock().unwrap().get(&session_id).cloned() {
            return Ok(schedule);
        }
        let snapshot = {
            let conn = self.inner.conn.lock().unwrap();
            ensure_session_exists(&conn, session_id)?;
            init_schedule_row_for_session(&conn, session_id)?;
            load_schedule_snapshot(&conn, session_id)?
        };
        let schedule = Arc::new(ScheduleSession::new(snapshot));
        let mut map = self.inner.schedules.lock().unwrap();
        Ok(map.entry(session_id).or_insert(schedule).clone())
    }

    pub(super) fn schedule_arc_opt(&self, session_id: i64) -> Option<Arc<ScheduleSession>> {
        self.inner.schedules.lock().unwrap().get(&session_id).cloned()
    }

    pub(super) fn register_schedule_runtime(&self, session_id: i64) -> Result<(), String> {
        let mut map = self.inner.schedules.lock().unwrap();
        map.entry(session_id).or_insert_with(|| {
            Arc::new(ScheduleSession::new(ScheduleSnapshot {
                state: ScheduleState::Idle,
                processed_layers: 0,
                last_error: None,
                last_request_id: None,
                last_summary: None,
                last_updated_at: None,
                retry_count: 0,
                skipped_count: 0,
            }))
        });
        Ok(())
    }

    pub(super) fn cancel_schedule_for_delete(&self, session_id: i64) {
        let schedule = self.inner.schedules.lock().unwrap().remove(&session_id);
        if let Some(schedule) = schedule {
            let mut inner = schedule.inner.lock().unwrap();
            inner.deleted = true;
            if let Some(cancel) = inner.cancel.take() {
                cancel.store(true, Ordering::SeqCst);
            }
            inner.cancel_reason = Some("deleted".into());
            inner.spawned = false;
            drop(inner);
            schedule.notify_all();
        }
    }

    pub(super) fn memory_gate(&self, session_id: i64) -> Arc<Mutex<()>> {
        let mut gates = self.inner.memory_gates.lock().unwrap();
        gates
            .entry(session_id)
            .or_insert_with(|| Arc::new(Mutex::new(())))
            .clone()
    }

    pub(super) fn next_auto_request_id(&self, session_id: i64) -> String {
        let seq = self.inner.next_auto_request.fetch_add(1, Ordering::SeqCst);
        format!("{AUTO_REQUEST_PREFIX}{session_id}-{seq}")
    }

    pub(super) fn persist_schedule_snapshot(&self, session_id: i64, snap: &ScheduleSnapshot) {
        let summary_text = snap.last_summary.as_ref().map(|value| value.to_string());
        let conn = self.inner.conn.lock().unwrap();
        let _ = conn.execute(
            "UPDATE memory_schedule_state
             SET state = ?1, processed_layers = ?2, last_error = ?3, last_request_id = ?4,
                 last_summary = ?5, last_updated_at = ?6, retry_count = ?7, skipped_count = ?8
             WHERE session_id = ?9",
            rusqlite::params![
                snap.state.as_str(),
                snap.processed_layers as i64,
                snap.last_error.as_deref(),
                snap.last_request_id.as_deref(),
                summary_text.as_deref(),
                snap.last_updated_at,
                snap.retry_count as i64,
                snap.skipped_count as i64,
                session_id,
            ],
        );
    }

    pub(super) fn emit_memory_update_started(&self, session_id: i64, request_id: &str) {
        self.inner.events.emit(AiEvent::MemoryUpdateStarted {
            session_id,
            request_id: request_id.to_string(),
        });
    }

    pub(super) fn emit_memory_update_succeeded(&self, session_id: i64, request_id: &str, summary: &Value) {
        self.inner.events.emit(AiEvent::MemoryUpdateSucceeded {
            session_id,
            request_id: request_id.to_string(),
            summary: summary.clone(),
            rounds: summary_count(summary, "rounds"),
            tool_calls: summary_count(summary, "tool_calls"),
            inserted: summary_count(summary, "inserted"),
            updated: summary_count(summary, "updated"),
            deleted: summary_count(summary, "deleted"),
        });
    }

    pub(super) fn emit_memory_update_failed(&self, session_id: i64, request_id: &str, message: &str) {
        self.inner.events.emit(AiEvent::MemoryUpdateFailed {
            session_id,
            request_id: request_id.to_string(),
            message: message.to_string(),
        });
    }

    pub(super) fn mark_memory_update_succeeded(
        &self,
        session_id: i64,
        request_id: &str,
        layers_at_start: usize,
        summary: &Value,
    ) -> bool {
        let Some(schedule) = self.schedule_arc_opt(session_id) else {
            return false;
        };
        let snap = {
            let mut inner = schedule.inner.lock().unwrap();
            if inner.deleted
                || inner.snapshot.state != ScheduleState::Running
                || inner.snapshot.last_request_id.as_deref() != Some(request_id)
            {
                return false;
            }
            inner.snapshot.state = ScheduleState::Idle;
            inner.snapshot.processed_layers = layers_at_start;
            inner.snapshot.last_error = None;
            inner.snapshot.last_summary = Some(summary.clone());
            inner.snapshot.last_updated_at = Some(now_ts());
            inner.cancel = None;
            inner.cancel_reason = None;
            inner.spawned = false;
            inner.snapshot.clone()
        };
        self.persist_schedule_snapshot(session_id, &snap);
        schedule.notify_all();
        true
    }

    pub(super) fn mark_memory_update_failed(
        &self,
        session_id: i64,
        request_id: &str,
        message: &str,
        keep_failed_state: bool,
    ) -> bool {
        let Some(schedule) = self.schedule_arc_opt(session_id) else {
            return false;
        };
        let snap = {
            let mut inner = schedule.inner.lock().unwrap();
            if inner.deleted
                || inner.snapshot.last_request_id.as_deref() != Some(request_id)
                || !matches!(inner.snapshot.state, ScheduleState::Pending | ScheduleState::Running)
            {
                return false;
            }
            inner.snapshot.state = if keep_failed_state {
                ScheduleState::Failed
            } else {
                ScheduleState::Idle
            };
            inner.snapshot.last_error = Some(message.to_string());
            inner.snapshot.last_updated_at = Some(now_ts());
            inner.cancel = None;
            inner.cancel_reason = None;
            inner.spawned = false;
            inner.snapshot.clone()
        };
        self.persist_schedule_snapshot(session_id, &snap);
        schedule.notify_all();
        true
    }

    /// 启动已标记为 pending 的后台自动整理任务（恢复后或刚触发时调用）。
    pub(super) fn start_pending_runner(&self, session_id: i64) -> Result<(), String> {
        let schedule = self.schedule_session_arc(session_id)?;
        let request_id = {
            let mut inner = schedule.inner.lock().unwrap();
            if inner.deleted {
                return Err("会话不存在".into());
            }
            if inner.snapshot.state != ScheduleState::Pending || inner.spawned {
                return Ok(());
            }
            inner.spawned = true;
            let request_id = inner
                .snapshot
                .last_request_id
                .clone()
                .unwrap_or_else(|| self.next_auto_request_id(session_id));
            inner.snapshot.last_request_id = Some(request_id.clone());
            if inner.cancel.is_none() {
                inner.cancel = Some(Arc::new(AtomicBool::new(false)));
            }
            inner.cancel_reason = None;
            request_id
        };
        let snap = schedule.inner.lock().unwrap().snapshot.clone();
        self.persist_schedule_snapshot(session_id, &snap);
        let svc = self.clone();
        let request_for_error = request_id.clone();
        let spawn_result = std::thread::Builder::new()
            .name(format!("tfrock-memory-{session_id}"))
            .spawn(move || svc.run_auto_memory_update(session_id, request_id));
        if let Err(err) = spawn_result {
            let message = format!("无法启动记忆整理任务：{err}");
            let failed =
                self.mark_memory_update_failed(session_id, &request_for_error, &message, true);
            if failed {
                self.emit_memory_update_failed(session_id, &request_for_error, &message);
            }
            return Err(message);
        }
        Ok(())
    }

    /// 后台自动整理线程主体：状态 running → 执行共享整理管线 → idle/failed，并通知等待中的发送。
    pub(super) fn run_auto_memory_update(&self, session_id: i64, request_id: String) {
        let Ok(schedule) = self.schedule_session_arc(session_id) else {
            return;
        };
        let cancel = {
            let mut inner = schedule.inner.lock().unwrap();
            if inner.deleted {
                return;
            }
            if inner.snapshot.state != ScheduleState::Pending || inner.cancel_reason.is_some() {
                inner.spawned = false;
                return;
            }
            inner.snapshot.state = ScheduleState::Running;
            inner.snapshot.last_request_id = Some(request_id.clone());
            inner.snapshot.last_updated_at = Some(now_ts());
            inner.spawned = true;
            if inner.cancel.is_none() {
                inner.cancel = Some(Arc::new(AtomicBool::new(false)));
            }
            inner.cancel.clone().unwrap()
        };
        let snap = schedule.inner.lock().unwrap().snapshot.clone();
        self.persist_schedule_snapshot(session_id, &snap);
        self.emit_memory_update_started(session_id, &request_id);

        let gate = self.memory_gate(session_id);
        let _guard = gate.lock().unwrap();
        {
            let inner = schedule.inner.lock().unwrap();
            if inner.deleted
                || inner.cancel_reason.is_some()
                || inner.snapshot.last_request_id.as_deref() != Some(request_id.as_str())
            {
                drop(inner);
                schedule.notify_all();
                return;
            }
        }
        let layers_at_start = match self.count_layers(session_id) {
            Ok(layers) => layers,
            Err(message) => {
                if self.mark_memory_update_failed(session_id, &request_id, &message, true) {
                    self.emit_memory_update_failed(session_id, &request_id, &message);
                }
                schedule.notify_all();
                return;
            }
        };
        let result = self.run_memory_update_guarded(session_id, &request_id, cancel);
        {
            let inner = schedule.inner.lock().unwrap();
            if inner.deleted
                || inner.cancel_reason.is_some()
                || inner.snapshot.state != ScheduleState::Running
                || inner.snapshot.last_request_id.as_deref() != Some(request_id.as_str())
            {
                drop(inner);
                schedule.notify_all();
                return;
            }
        }
        match result {
            Ok(summary) => {
                if self.mark_memory_update_succeeded(
                    session_id,
                    &request_id,
                    layers_at_start,
                    &summary,
                ) {
                    self.emit_memory_update_succeeded(session_id, &request_id, &summary);
                }
            }
            Err(message) => {
                if self.mark_memory_update_failed(session_id, &request_id, &message, true) {
                    self.emit_memory_update_failed(session_id, &request_id, &message);
                }
            }
        }
        schedule.notify_all();
    }

    fn last_message_is_assistant(&self, session_id: i64) -> bool {
        let Ok(messages) = self.load_messages(session_id) else {
            return false;
        };
        matches!(
            messages.last(),
            Some(row) if row.role == "assistant" && !row.is_opening
        )
    }

    /// AI 回复持久化后检查累计层数是否达到自动整理间隔并触发后台整理。
    pub(super) fn maybe_schedule_auto_update(&self, session_id: i64) {
        if require_role_model_config(&self.inner.config_path, AiRole::Memory).is_err() {
            return;
        }
        if !self.last_message_is_assistant(session_id) {
            return;
        }
        let interval = read_auto_interval_layers(&self.inner.config_path);
        let total = match self.count_layers(session_id) {
            Ok(total) => total,
            Err(_) => return,
        };
        let schedule = match self.schedule_session_arc(session_id) {
            Ok(schedule) => schedule,
            Err(_) => return,
        };
        let snap = {
            let mut inner = schedule.inner.lock().unwrap();
            if inner.deleted || inner.snapshot.state != ScheduleState::Idle {
                return;
            }
            let unprocessed = total.saturating_sub(inner.snapshot.processed_layers);
            if unprocessed < interval {
                return;
            }
            let request_id = self.next_auto_request_id(session_id);
            inner.snapshot.state = ScheduleState::Pending;
            inner.snapshot.last_request_id = Some(request_id);
            inner.snapshot.last_error = None;
            inner.snapshot.last_updated_at = Some(now_ts());
            inner.cancel = Some(Arc::new(AtomicBool::new(false)));
            inner.cancel_reason = None;
            inner.spawned = false;
            inner.snapshot.clone()
        };
        self.persist_schedule_snapshot(session_id, &snap);
        let _ = self.start_pending_runner(session_id);
    }

    /// 重新生成成功后把最后 1 个来回（用户 + AI，共 2 层）重新视为未整理并按间隔检查。
    pub(super) fn maybe_schedule_after_regenerate(&self, session_id: i64) {
        if require_role_model_config(&self.inner.config_path, AiRole::Memory).is_err() {
            return;
        }
        let total = match self.count_layers(session_id) {
            Ok(total) => total,
            Err(_) => return,
        };
        let schedule = match self.schedule_session_arc(session_id) {
            Ok(schedule) => schedule,
            Err(_) => return,
        };
        let changed = {
            let mut inner = schedule.inner.lock().unwrap();
            if inner.deleted || inner.snapshot.state != ScheduleState::Idle {
                return;
            }
            let next = inner
                .snapshot
                .processed_layers
                .min(total.saturating_sub(2));
            let changed = next != inner.snapshot.processed_layers;
            if changed {
                inner.snapshot.processed_layers = next;
                inner.snapshot.last_updated_at = Some(now_ts());
            }
            changed
        };
        if changed {
            let snap = schedule.inner.lock().unwrap().snapshot.clone();
            self.persist_schedule_snapshot(session_id, &snap);
        }
        self.maybe_schedule_auto_update(session_id);
    }

    /// 发送前等待自动/手动整理完成；失败或超时返回可重试/可跳过的错误状态。
    pub(super) fn wait_for_memory_update_before_send(
        &self,
        session_id: i64,
        request_id: &str,
        cancel: &Arc<AtomicBool>,
        block_on_failed: bool,
    ) -> Result<(), String> {
        let schedule = self.schedule_session_arc(session_id)?;
        let deadline = Instant::now() + self.inner.memory_wait_timeout;
        loop {
            if cancel.load(Ordering::SeqCst) {
                return Err("已停止生成".into());
            }
            let (state, last_error, need_spawn, deleted) = {
                let inner = schedule.inner.lock().unwrap();
                (
                    inner.snapshot.state.clone(),
                    inner.snapshot.last_error.clone(),
                    inner.snapshot.state == ScheduleState::Pending && !inner.spawned,
                    inner.deleted,
                )
            };
            if deleted {
                return Err("会话不存在".into());
            }
            match state {
                ScheduleState::Idle => return Ok(()),
                ScheduleState::Failed => {
                    if block_on_failed {
                        let detail = last_error.unwrap_or_else(|| "未知错误".into());
                        return Err(format!("记忆整理失败：{detail}"));
                    }
                    return Ok(());
                }
                ScheduleState::Pending => {
                    if need_spawn {
                        self.start_pending_runner(session_id)?;
                        continue;
                    }
                }
                ScheduleState::Running => {}
            }
            let mut inner = schedule.inner.lock().unwrap();
            if inner.deleted {
                return Err("会话不存在".into());
            }
            let now = Instant::now();
            if now >= deadline {
                if matches!(inner.snapshot.state, ScheduleState::Pending | ScheduleState::Running) {
                    let timeout_msg = "等待记忆整理超时，请重试更新或跳过本次整理".to_string();
                    let req_id = inner
                        .snapshot
                        .last_request_id
                        .clone()
                        .unwrap_or_else(|| request_id.to_string());
                    inner.snapshot.state = ScheduleState::Failed;
                    inner.snapshot.last_error = Some(timeout_msg.clone());
                    inner.snapshot.last_updated_at = Some(now_ts());
                    inner.cancel_reason = Some("timeout".into());
                    inner.spawned = false;
                    if let Some(flag) = &inner.cancel {
                        flag.store(true, Ordering::SeqCst);
                    }
                    let snap = inner.snapshot.clone();
                    drop(inner);
                    self.persist_schedule_snapshot(session_id, &snap);
                    self.emit_memory_update_failed(session_id, &req_id, &timeout_msg);
                    schedule.notify_all();
                    return Err(format!("记忆整理失败：{timeout_msg}"));
                }
                drop(inner);
                continue;
            }
            let wait_duration = std::cmp::min(
                deadline.saturating_duration_since(now),
                Duration::from_millis(50),
            );
            let (guard, _) = schedule.cv.wait_timeout(inner, wait_duration).unwrap();
            drop(guard);
        }
    }

    /// 跳过当前待处理/失败的记忆整理：推进层基线，不再立即重试旧整理，也不阻塞下次发送。
    pub fn skip_pending_memory_update(&self, session_id: i64) -> Result<Value, String> {
        let schedule = self.schedule_session_arc(session_id)?;
        let total = self.count_layers(session_id)?;
        let snap = {
            let mut inner = schedule.inner.lock().unwrap();
            if inner.deleted {
                return Err("会话不存在".into());
            }
            match inner.snapshot.state {
                ScheduleState::Running => return Err("记忆整理正在进行，无法跳过".into()),
                ScheduleState::Failed | ScheduleState::Pending => {
                    if let Some(flag) = inner.cancel.take() {
                        flag.store(true, Ordering::SeqCst);
                    }
                    inner.cancel_reason = Some("skipped".into());
                    inner.snapshot.state = ScheduleState::Idle;
                    inner.snapshot.processed_layers = total;
                    inner.snapshot.last_error = None;
                    inner.snapshot.last_summary = None;
                    inner.snapshot.last_updated_at = Some(now_ts());
                    inner.snapshot.skipped_count += 1;
                    inner.spawned = false;
                    Some(inner.snapshot.clone())
                }
                ScheduleState::Idle => None,
            }
        };
        if let Some(snap) = snap {
            self.persist_schedule_snapshot(session_id, &snap);
            schedule.notify_all();
        }
        self.memory_schedule_state_value(session_id)
    }

    /// 重试失败的自动整理（同步执行；成功后更新层基线并清除失败状态）。
    pub fn retry_memory_update(&self, session_id: i64, request_id: &str) -> Result<Value, String> {
        let request_id = required(request_id, "请求标识不能为空")?;
        self.run_synchronous_memory_update(session_id, &request_id, SyncMemoryMode::Retry)
    }

    /// 立即用记忆模型整理某会话的记忆表（手动按钮；与自动整理共用同一管线与互斥）。
    ///
    /// 输入：10 张表清理规则 + 按参考窗口关键词生成的注入快照 + 最近 N 条消息
    /// （`ai.auto_ref_layers`，默认 3）；记忆模型可通过工具继续读取更多表。
    /// 成功后同步推进层基线，避免与自动整理重复处理同一批消息。
    pub fn update_memory_now(&self, session_id: i64, request_id: &str) -> Result<Value, String> {
        let request_id = required(request_id, "请求标识不能为空")?;
        self.run_synchronous_memory_update(session_id, &request_id, SyncMemoryMode::Manual)
    }

    fn run_synchronous_memory_update(
        &self,
        session_id: i64,
        request_id: &str,
        mode: SyncMemoryMode,
    ) -> Result<Value, String> {
        let schedule = self.schedule_session_arc(session_id)?;
        // 先取得记忆整理互斥锁，再写入新的运行状态，避免旧后台线程的结果覆盖本次更新。
        let gate = self.memory_gate(session_id);
        let _guard = gate.lock().unwrap();
        let (keep_failed_on_error, cancel) = {
            let mut inner = schedule.inner.lock().unwrap();
            if inner.deleted {
                return Err("会话不存在".into());
            }
            if inner.snapshot.state == ScheduleState::Running
                || (matches!(mode, SyncMemoryMode::Manual)
                    && inner.snapshot.state == ScheduleState::Pending)
            {
                return Err("该会话正在整理记忆，请稍候再试".into());
            }
            let keep_failed_on_error = match mode {
                SyncMemoryMode::Retry => {
                    if inner.snapshot.state == ScheduleState::Idle {
                        return Err("当前没有待重试的记忆整理".into());
                    }
                    inner.snapshot.retry_count += 1;
                    inner.snapshot.last_error = None;
                    true
                }
                SyncMemoryMode::Manual => inner.snapshot.state == ScheduleState::Failed,
            };
            let cancel = Arc::new(AtomicBool::new(false));
            inner.snapshot.state = ScheduleState::Running;
            inner.snapshot.last_request_id = Some(request_id.to_string());
            inner.snapshot.last_updated_at = Some(now_ts());
            inner.cancel = Some(cancel.clone());
            inner.cancel_reason = None;
            inner.spawned = true;
            (keep_failed_on_error, cancel)
        };
        let snap = schedule.inner.lock().unwrap().snapshot.clone();
        self.persist_schedule_snapshot(session_id, &snap);
        self.emit_memory_update_started(session_id, request_id);

        let owned = {
            let inner = schedule.inner.lock().unwrap();
            !inner.deleted
                && inner.cancel_reason.is_none()
                && inner.snapshot.last_request_id.as_deref() == Some(request_id)
        };
        let (result, layers_at_start) = if owned {
            match self.count_layers(session_id) {
                Ok(layers) => (
                    self.run_memory_update_guarded(session_id, request_id, cancel),
                    layers,
                ),
                Err(err) => (Err(err), 0usize),
            }
        } else {
            (Err("会话不存在".into()), 0usize)
        };
        match &result {
            Ok(summary) => {
                if !self.mark_memory_update_succeeded(
                    session_id,
                    request_id,
                    layers_at_start,
                    summary,
                ) {
                    return Err("会话不存在".into());
                }
                self.emit_memory_update_succeeded(session_id, request_id, summary);
                Ok(summary.clone())
            }
            Err(message) => {
                if !self.mark_memory_update_failed(
                    session_id,
                    request_id,
                    message,
                    keep_failed_on_error,
                ) {
                    return Err("会话不存在".into());
                }
                self.emit_memory_update_failed(session_id, request_id, message);
                Err(message.clone())
            }
        }
    }

    pub(super) fn run_memory_update_guarded(
        &self,
        session_id: i64,
        request_id: &str,
        cancel: Arc<AtomicBool>,
    ) -> Result<Value, String> {
        match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            self.run_memory_update(session_id, request_id, cancel)
        })) {
            Ok(result) => result,
            Err(_) => Err("记忆整理任务异常中止，请重试".into()),
        }
    }

    pub(super) fn run_memory_update(
        &self,
        session_id: i64,
        request_id: &str,
        cancel: Arc<AtomicBool>,
    ) -> Result<Value, String> {
        let role = require_role_model_config(&self.inner.config_path, AiRole::Memory)?;
        ensure_session_exists(&self.inner.conn.lock().unwrap(), session_id)?;
        let layers = read_auto_ref_layers(&self.inner.config_path);
        let all_messages = self.load_messages(session_id)?;
        let layer_messages: Vec<&MessageRow> = all_messages
            .iter()
            .filter(|message| !message.is_opening)
            .collect();
        if layer_messages.is_empty() {
            return Err("当前会话还没有消息，无法整理记忆表".into());
        }
        let start = layer_messages.len().saturating_sub(layers);
        let recent = &layer_messages[start..];
        let keyword_context = recent
            .iter()
            .map(|row| row.content.as_str())
            .collect::<Vec<_>>()
            .join("\n");
        let snapshot = {
            let order = read_memory_table_order(&self.inner.config_path);
            let conn = self.inner.conn.lock().unwrap();
            memory::injection_text_for_session(&conn, session_id, &keyword_context, &order)?
        };
        let recent_text = recent
            .iter()
            .map(|row| {
                let speaker = if row.role == "assistant" { "AI" } else { "用户" };
                format!("{speaker}：{}", row.content)
            })
            .collect::<Vec<_>>()
            .join("\n");
        let memory_rules = self.memory_rules_prompt();
        let (system, user) = build_memory_update_prompt(
            &memory_rules,
            &snapshot,
            &recent_text,
        );
        self.run_memory_model_loop(session_id, request_id, &role, system, user, cancel)
    }

    /// 记忆模型的工具调用循环：最多 `MAX_TOOL_ROUNDS` 轮，工具错误作为结果返回给模型继续。
    pub(super) fn run_memory_model_loop(
        &self,
        session_id: i64,
        request_id: &str,
        role: &RoleModelConfig,
        system_prompt: String,
        user_prompt: String,
        cancel: Arc<AtomicBool>,
    ) -> Result<Value, String> {
        let cfg = &role.config;
        let tools = memory::memory_all_tool_definitions();
        let mut messages = vec![
            ChatMessage::system(system_prompt),
            ChatMessage::new("user", user_prompt),
        ];
        let mut rounds = 0usize;
        let mut tool_calls = 0usize;
        let mut inserted = 0usize;
        let mut updated = 0usize;
        let mut deleted = 0usize;
        let mut model_content = String::new();
        loop {
            if cancel.load(Ordering::SeqCst) {
                return Err("记忆整理已取消".into());
            }
            let request = ChatRequest {
                base_url: cfg.base_url.clone(),
                model: cfg.model.clone(),
                api_key: cfg.api_key.clone(),
                messages: messages.clone(),
                tools: tools.clone(),
                reasoning_effort: role.reasoning_effort.clone(),
            };
            let result = self
                .inner
                .model
                .chat_stream(request, cancel.clone(), &mut |_event| {})?;
            if result.cancelled {
                return Err("记忆整理已取消".into());
            }
            if !result.content.trim().is_empty() {
                model_content = result.content.clone();
            }
            if result.tool_calls.is_empty() {
                return Ok(json!({
                    "ok": true,
                    "session_id": session_id,
                    "request_id": request_id,
                    "rounds": rounds,
                    "tool_calls": tool_calls,
                    "upserted": inserted + updated,
                    "inserted": inserted,
                    "updated": updated,
                    "deleted": deleted,
                    "summary": model_content.trim(),
                }));
            }
            rounds += 1;
            if rounds > MAX_TOOL_ROUNDS {
                return Err(format!(
                    "记忆整理工具调用已超过 {MAX_TOOL_ROUNDS} 轮上限，已停止；请检查模型是否正确结束工具调用。"
                ));
            }
            messages.push(ChatMessage {
                role: "assistant".into(),
                content: result.content.clone(),
                tool_calls: result.tool_calls.clone(),
                tool_call_id: None,
            });
            for call in &result.tool_calls {
                tool_calls += 1;
                let content = self.execute_memory_tool_call(session_id, call);
                if let Ok(value) = serde_json::from_str::<Value>(&content) {
                    if value.get("ok").and_then(Value::as_bool) == Some(true) {
                        if call.function.name == memory::TOOL_TABLE_UPSERT {
                            if let Some(rows) = value.get("rows").and_then(Value::as_array) {
                                for row in rows {
                                    if row.get("action").and_then(Value::as_str) == Some("updated") {
                                        updated += 1;
                                    } else {
                                        inserted += 1;
                                    }
                                }
                            }
                        } else if call.function.name == memory::TOOL_TABLE_DELETE {
                            deleted += value
                                .get("deleted")
                                .and_then(Value::as_array)
                                .map(Vec::len)
                                .unwrap_or(0);
                        }
                    }
                }
                messages.push(ChatMessage {
                    role: "tool".into(),
                    content,
                    tool_calls: Vec::new(),
                    tool_call_id: Some(call.id.clone()),
                });
            }
        }
    }

    /// 执行记忆模型工具：只读工具 + 写工具（权限模式由管线内部传入，模型无法选择）。
    pub(super) fn execute_memory_tool_call_mode(
        &self,
        session_id: i64,
        call: &ToolCall,
        mode: MemoryWriteMode,
    ) -> String {
        let result = parse_tool_arguments(&call.function.arguments).and_then(|args| {
            let conn = self.inner.conn.lock().unwrap();
            ensure_session_exists(&conn, session_id)?;
            if memory::is_memory_read_tool(&call.function.name) {
                memory::execute_memory_read_tool(&conn, session_id, &call.function.name, &args)
            } else if memory::is_memory_write_tool(&call.function.name) {
                memory::execute_memory_write_tool(
                    &conn,
                    session_id,
                    &call.function.name,
                    &args,
                    mode,
                )
            } else {
                Err(format!(
                    "未知工具：{}；记忆模型可用工具：table_list、table_describe、table_read、table_upsert、table_delete",
                    call.function.name
                ))
            }
        });
        match result {
            Ok(value) => value.to_string(),
            Err(err) => json!({ "ok": false, "error": err }).to_string(),
        }
    }

    /// 执行普通整理模式下的记忆模型工具。
    pub(super) fn execute_memory_tool_call(&self, session_id: i64, call: &ToolCall) -> String {
        self.execute_memory_tool_call_mode(session_id, call, MemoryWriteMode::AiNormal)
    }
}

pub(crate) fn init_schedule_schema(conn: &Connection) -> Result<(), String> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS memory_schedule_state (
             session_id INTEGER PRIMARY KEY REFERENCES sessions(id) ON DELETE CASCADE,
             state TEXT NOT NULL DEFAULT 'idle',
             processed_layers INTEGER NOT NULL DEFAULT 0,
             last_error TEXT,
             last_request_id TEXT,
             last_summary TEXT,
             last_updated_at INTEGER,
             retry_count INTEGER NOT NULL DEFAULT 0,
             skipped_count INTEGER NOT NULL DEFAULT 0
         );",
    )
    .map_err(|e| format!("初始化记忆整理调度表失败：{e}"))
}

pub(super) fn init_schedule_row_for_session(conn: &Connection, session_id: i64) -> Result<(), String> {
    conn.execute(
        "INSERT OR IGNORE INTO memory_schedule_state (session_id, state, processed_layers)
         VALUES (?1, 'idle', 0)",
        [session_id],
    )
    .map_err(|e| format!("初始化会话记忆调度状态失败：{e}"))?;
    Ok(())
}

struct SnapshotColumns {
    state: usize,
    processed_layers: usize,
    last_error: usize,
    last_request_id: usize,
    last_summary: usize,
    last_updated_at: usize,
    retry_count: usize,
    skipped_count: usize,
}

const SNAPSHOT_COLUMNS: SnapshotColumns = SnapshotColumns {
    state: 0,
    processed_layers: 1,
    last_error: 2,
    last_request_id: 3,
    last_summary: 4,
    last_updated_at: 5,
    retry_count: 6,
    skipped_count: 7,
};

const SNAPSHOT_COLUMNS_WITH_SESSION: SnapshotColumns = SnapshotColumns {
    state: 1,
    processed_layers: 2,
    last_error: 3,
    last_request_id: 4,
    last_summary: 5,
    last_updated_at: 6,
    retry_count: 7,
    skipped_count: 8,
};

fn snapshot_from_row(
    row: &rusqlite::Row<'_>,
    cols: SnapshotColumns,
) -> rusqlite::Result<ScheduleSnapshot> {
    let summary_text: Option<String> = row.get(cols.last_summary)?;
    Ok(ScheduleSnapshot {
        state: ScheduleState::parse(&row.get::<_, String>(cols.state)?),
        processed_layers: row.get::<_, i64>(cols.processed_layers)?.max(0) as usize,
        last_error: row.get(cols.last_error)?,
        last_request_id: row.get(cols.last_request_id)?,
        last_summary: summary_text.and_then(|text| serde_json::from_str(&text).ok()),
        last_updated_at: row.get(cols.last_updated_at)?,
        retry_count: row.get::<_, i64>(cols.retry_count)?.max(0) as u64,
        skipped_count: row.get::<_, i64>(cols.skipped_count)?.max(0) as u64,
    })
}

pub(super) fn load_schedule_snapshot(conn: &Connection, session_id: i64) -> Result<ScheduleSnapshot, String> {
    conn.query_row(
        "SELECT state, processed_layers, last_error, last_request_id, last_summary,
                last_updated_at, retry_count, skipped_count
         FROM memory_schedule_state WHERE session_id = ?1",
        [session_id],
        |row| snapshot_from_row(row, SNAPSHOT_COLUMNS),
    )
    .optional()
    .map_err(|e| format!("读取会话记忆调度状态失败：{e}"))?
    .ok_or_else(|| "会话不存在".into())
}

pub(super) fn recover_schedule_rows(conn: &Connection, config_path: &Path) -> Result<(), String> {
    conn.execute(
        "INSERT OR IGNORE INTO memory_schedule_state (session_id, state, processed_layers)
         SELECT id, 'idle', 0 FROM sessions",
        [],
    )
    .map_err(|e| format!("初始化会话记忆调度状态失败：{e}"))?;
    // 重启时把未完成的 running 状态降级为 pending（可在下次发送前重新执行）。
    conn.execute(
        "UPDATE memory_schedule_state
         SET state = 'pending', last_updated_at = ?1
         WHERE state = 'running'",
        [now_ts()],
    )
    .map_err(|e| format!("恢复记忆整理调度状态失败：{e}"))?;
    // 仅在记忆模型已配置时，把重启前漏触发且累计层数已达间隔的空闲会话标为 pending。
    if require_role_model_config(config_path, AiRole::Memory).is_ok() {
        let interval = read_auto_interval_layers(config_path) as i64;
        let eligible: Vec<i64> = {
            let mut stmt = conn
                .prepare(
                    "SELECT s.id FROM sessions s
                     JOIN memory_schedule_state ms ON ms.session_id = s.id
                     WHERE ms.state = 'idle'
                       AND (
                         (SELECT role FROM messages m WHERE m.session_id = s.id AND m.is_opening = 0 ORDER BY m.id DESC LIMIT 1) = 'assistant'
                       )
                       AND (
                         (SELECT COUNT(*) FROM messages m WHERE m.session_id = s.id AND m.is_opening = 0)
                         - ms.processed_layers
                       ) >= ?1",
                )
                .map_err(|e| format!("检查记忆整理调度状态失败：{e}"))?;
            let rows = stmt
                .query_map([interval], |row| row.get::<_, i64>(0))
                .map_err(|e| format!("检查记忆整理调度状态失败：{e}"))?;
            rows.collect::<rusqlite::Result<Vec<_>>>()
                .map_err(|e| format!("检查记忆整理调度状态失败：{e}"))?
        };
        for session_id in eligible {
            conn.execute(
                "UPDATE memory_schedule_state
                 SET state = 'pending', last_error = NULL, last_request_id = NULL, last_updated_at = ?1
                 WHERE session_id = ?2 AND state = 'idle'",
                rusqlite::params![now_ts(), session_id],
            )
            .map_err(|e| format!("恢复记忆整理调度状态失败：{e}"))?;
        }
    }
    Ok(())
}

pub(super) fn load_schedule_runtimes(
    conn: &Connection,
) -> Result<HashMap<i64, Arc<ScheduleSession>>, String> {
    let mut stmt = conn
        .prepare(
            "SELECT session_id, state, processed_layers, last_error, last_request_id, last_summary,
                    last_updated_at, retry_count, skipped_count
             FROM memory_schedule_state",
        )
        .map_err(|e| format!("读取会话记忆调度状态失败：{e}"))?;
    let rows = stmt
        .query_map([], |row| {
            let session_id: i64 = row.get(0)?;
            Ok((session_id, snapshot_from_row(row, SNAPSHOT_COLUMNS_WITH_SESSION)?))
        })
        .map_err(|e| format!("读取会话记忆调度状态失败：{e}"))?;
    let mut map = HashMap::new();
    for row in rows {
        let (session_id, snapshot) =
            row.map_err(|e| format!("读取会话记忆调度状态失败：{e}"))?;
        map.insert(session_id, Arc::new(ScheduleSession::new(snapshot)));
    }
    Ok(map)
}
