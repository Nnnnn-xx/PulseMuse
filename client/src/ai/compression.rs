use super::*;

#[derive(Default)]
pub(super) struct CompressionChunkResult {
    rounds: usize,
    tool_calls: usize,
    inserted: usize,
    updated: usize,
    deleted: usize,
    merged_rows: usize,
    deleted_rows: usize,
}

#[derive(Default)]
pub(super) struct CompressionAttemptResult {
    chunks: usize,
    rounds: usize,
    tool_calls: usize,
    inserted: usize,
    updated: usize,
    deleted: usize,
    merged_rows: usize,
    deleted_rows: usize,
}

#[derive(Default)]
struct CompressionChunk {
    rows: Vec<String>,
    dialogue: Vec<String>,
}

struct CompressionChunkBuilder {
    limit: usize,
    chars: usize,
    current: CompressionChunk,
    chunks: Vec<CompressionChunk>,
}

impl CompressionChunkBuilder {
    pub(super) fn new(limit: usize) -> Self {
        CompressionChunkBuilder {
            limit: limit.max(1),
            chars: 0,
            current: CompressionChunk::default(),
            chunks: Vec::new(),
        }
    }

    pub(super) fn is_empty_current(&self) -> bool {
        self.current.rows.is_empty() && self.current.dialogue.is_empty()
    }

    pub(super) fn flush(&mut self) {
        if !self.is_empty_current() {
            let chunk = std::mem::take(&mut self.current);
            self.chunks.push(chunk);
            self.chars = 0;
        }
    }

    pub(super) fn push_item(&mut self, item: &str, is_row: bool) {
        let item_chars = context::char_count(item);
        if !self.is_empty_current() {
            let separator = 1usize;
            if item_chars > self.limit || self.chars + separator + item_chars > self.limit {
                self.flush();
            }
        }
        if !self.is_empty_current() {
            self.chars += 1;
        }
        if is_row {
            self.current.rows.push(item.to_string());
        } else {
            self.current.dialogue.push(item.to_string());
        }
        self.chars += item_chars;
        if item_chars > self.limit {
            self.flush();
        }
    }

    pub(super) fn push_row(&mut self, item: &str) {
        self.push_item(item, true);
    }

    pub(super) fn push_dialogue(&mut self, item: &str) {
        let mut buffer = String::new();
        let mut count = 0usize;
        for ch in item.chars() {
            buffer.push(ch);
            count += 1;
            if count == self.limit {
                self.push_item(&buffer, false);
                buffer.clear();
                count = 0;
            }
        }
        if count > 0 {
            self.push_item(&buffer, false);
        }
    }

    pub(super) fn finish(mut self) -> Vec<CompressionChunk> {
        self.flush();
        self.chunks
    }
}

/// 每会话自动记忆整理调度状态（持久化到 `memory_schedule_state`）。

impl AiService {
    pub(super) fn emit_compression_started(&self, session_id: i64, request_id: &str, attempt: usize) {
        self.inner.events.emit(AiEvent::CompressionStarted {
            session_id,
            request_id: request_id.to_string(),
            attempt,
        });
    }

    pub(super) fn emit_compression_succeeded(
        &self,
        session_id: i64,
        request_id: &str,
        attempt: usize,
        summary: &Value,
    ) {
        let number = |key: &str| {
            summary
                .get(key)
                .and_then(Value::as_u64)
                .unwrap_or(0) as usize
        };
        self.inner.events.emit(AiEvent::CompressionSucceeded {
            session_id,
            request_id: request_id.to_string(),
            attempt,
            summary: summary.clone(),
            merged_rows: number("merged_rows"),
            deleted_rows: number("deleted_rows"),
            tokens_before: number("tokens_before"),
            tokens_after: number("tokens_after"),
            tokens_reduced: number("tokens_reduced"),
        });
    }

    pub(super) fn emit_compression_failed(
        &self,
        session_id: i64,
        request_id: &str,
        attempt: usize,
        message: &str,
    ) {
        self.inner.events.emit(AiEvent::CompressionFailed {
            session_id,
            request_id: request_id.to_string(),
            attempt,
            message: message.to_string(),
        });
    }

    /// 压缩成功后同步推进 #8 调度基线，避免后台自动整理重复处理同一批消息。
    pub(super) fn mark_compression_baseline(&self, session_id: i64) -> Result<(), String> {
        let total = self.count_layers(session_id)?;
        let schedule = self.schedule_session_arc(session_id)?;
        let snap = {
            let mut inner = schedule.inner.lock().unwrap();
            if inner.deleted {
                return Err("会话不存在".into());
            }
            inner.snapshot.state = "idle".into();
            inner.snapshot.processed_layers = total;
            inner.snapshot.last_error = None;
            inner.cancel = None;
            inner.cancel_reason = None;
            inner.spawned = false;
            inner.snapshot.last_updated_at = Some(now_ts());
            inner.snapshot.clone()
        };
        self.persist_schedule_snapshot(session_id, &snap);
        schedule.notify_all();
        Ok(())
    }

    /// 单次压缩尝试：按 9 张表逐表分块读取当前行；纪要/恋爱日记表额外携带窗口外旧对话。
    pub(super) fn run_compression_attempt(
        &self,
        session_id: i64,
        cancel: Arc<AtomicBool>,
    ) -> Result<CompressionAttemptResult, String> {
        let cfg = require_model_config(&self.inner.config_path, "memory_model", "记忆模型")?;
        let all_messages = self.load_messages(session_id)?;
        let old_end = all_messages.len().saturating_sub(RECENT_MESSAGE_LIMIT);
        let old_dialogue: Vec<String> = all_messages[..old_end]
            .iter()
            .map(|row| {
                let speaker = if row.role == "assistant" { "AI" } else { "用户" };
                format!("[消息 #{} {}] {}", row.id, speaker, row.content)
            })
            .collect();
        let tools_chars = serde_json::to_string(&memory::memory_compression_tool_definitions())
            .map(|text| context::char_count(&text))
            .unwrap_or(0);
        let fixed_chars = context::char_count(MEMORY_COMPRESSION_FIXED_RULES);
        let mut total = CompressionAttemptResult::default();

        for def in memory::tables() {
            let rows = {
                let conn = self.inner.conn.lock().unwrap();
                ensure_session_exists(&conn, session_id)?;
                memory::load_rows(&conn, session_id, def.id)?
            };
            let is_merge_table = matches!(def.id, "romance_diary" | "chronicle");
            let row_items: Vec<String> = rows.iter().map(|row| row.to_json().to_string()).collect();
            let dialogue_items: Vec<String> = if is_merge_table {
                old_dialogue.clone()
            } else {
                Vec::new()
            };
            if row_items.is_empty() && dialogue_items.is_empty() {
                continue;
            }
            let fixed_overhead =
                fixed_chars + context::char_count(def.rules) + tools_chars + 2500;
            let payload_limit = COMPRESSION_CHUNK_MAX_CHARS.min(
                COMPRESSION_REQUEST_MAX_CHARS
                    .saturating_sub(fixed_overhead)
                    .max(1000),
            );
            let mut builder = CompressionChunkBuilder::new(payload_limit);
            for item in &row_items {
                builder.push_row(item);
            }
            for item in &dialogue_items {
                builder.push_dialogue(item);
            }
            let chunks = builder.finish();
            let chunk_total = chunks.len();
            for (index, chunk) in chunks.into_iter().enumerate() {
                if cancel.load(Ordering::SeqCst) {
                    return Err("压缩记忆表已取消".into());
                }
                let rows_text = chunk.rows.join("\n");
                let dialogue_text = if chunk.dialogue.is_empty() {
                    None
                } else {
                    Some(chunk.dialogue.join("\n"))
                };
                let (system, user) = build_memory_compression_prompt(
                    def.name,
                    def.id,
                    def.rules,
                    &rows_text,
                    dialogue_text.as_deref(),
                    index + 1,
                    chunk_total,
                );
                let result =
                    self.run_compression_chunk(session_id, &cfg, system, user, cancel.clone())?;
                total.chunks += 1;
                total.rounds += result.rounds;
                total.tool_calls += result.tool_calls;
                total.inserted += result.inserted;
                total.updated += result.updated;
                total.deleted += result.deleted;
                total.merged_rows += result.merged_rows;
                total.deleted_rows += result.deleted_rows;
            }
        }
        Ok(total)
    }

    /// 单个压缩分块的记忆模型工具循环：最多 20 轮，写工具固定使用 Compression 权限。
    pub(super) fn run_compression_chunk(
        &self,
        session_id: i64,
        cfg: &ModelConfig,
        system_prompt: String,
        user_prompt: String,
        cancel: Arc<AtomicBool>,
    ) -> Result<CompressionChunkResult, String> {
        let tools = memory::memory_compression_tool_definitions();
        let mut messages = vec![
            ChatMessage::system(system_prompt),
            ChatMessage::new("user", user_prompt),
        ];
        let mut result = CompressionChunkResult::default();
        let mut rounds = 0usize;
        loop {
            if cancel.load(Ordering::SeqCst) {
                return Err("压缩记忆表已取消".into());
            }
            let request = ChatRequest {
                base_url: cfg.base_url.clone(),
                model: cfg.model.clone(),
                api_key: cfg.api_key.clone(),
                messages: messages.clone(),
                tools: tools.clone(),
                reasoning_effort: None,
            };
            let response = self
                .inner
                .model
                .chat_stream(request, cancel.clone(), &mut |_event| {})?;
            if response.cancelled {
                return Err("压缩记忆表已取消".into());
            }
            if response.tool_calls.is_empty() {
                result.rounds = rounds;
                return Ok(result);
            }
            rounds += 1;
            if rounds > MAX_TOOL_ROUNDS {
                return Err(format!(
                    "压缩记忆表工具调用已超过 {MAX_TOOL_ROUNDS} 轮上限，已停止；请检查模型是否正确结束工具调用。"
                ));
            }
            messages.push(ChatMessage {
                role: "assistant".into(),
                content: response.content.clone(),
                tool_calls: response.tool_calls.clone(),
                tool_call_id: None,
            });
            for call in &response.tool_calls {
                result.tool_calls += 1;
                let content = self.execute_memory_tool_call_mode(
                    session_id,
                    call,
                    MemoryWriteMode::Compression,
                );
                if let Ok(value) = serde_json::from_str::<Value>(&content) {
                    if value.get("ok").and_then(Value::as_bool) == Some(true) {
                        let table = value
                            .get("table")
                            .and_then(Value::as_str)
                            .unwrap_or_default();
                        if call.function.name == memory::TOOL_TABLE_UPSERT {
                            if let Some(rows) = value.get("rows").and_then(Value::as_array) {
                                for row in rows {
                                    if row.get("action").and_then(Value::as_str)
                                        == Some("updated")
                                    {
                                        result.updated += 1;
                                    } else {
                                        result.inserted += 1;
                                    }
                                }
                            }
                        } else if call.function.name == memory::TOOL_TABLE_DELETE {
                            let deleted = value
                                .get("deleted")
                                .and_then(Value::as_array)
                                .map(Vec::len)
                                .unwrap_or(0);
                            result.deleted += deleted;
                            if matches!(table, "romance_diary" | "chronicle") {
                                result.merged_rows += deleted;
                            } else {
                                result.deleted_rows += deleted;
                            }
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

    /// 发送/重新生成前的预算检查：超预算不截断，先运行记忆模型压缩；最多压缩两次，
    /// 仍超则返回包含分段明细的可读错误并阻止主模型请求。
    pub(super) fn ensure_context_budget(
        &self,
        session_id: i64,
        request_id: &str,
        window: &[ChatMessage],
        keyword_input: Option<&str>,
        cancel: &Arc<AtomicBool>,
    ) -> Result<Value, String> {
        let mut usage = self.build_context_usage_value(session_id, window, keyword_input)?;
        if usage.get("over_budget").and_then(Value::as_bool) != Some(true) {
            return Ok(usage);
        }
        for attempt in 1..=2 {
            if cancel.load(Ordering::SeqCst) {
                return Err("已停止生成".into());
            }
            let before_tokens = usage["used"].as_u64().unwrap_or(0) as usize;
            self.emit_compression_started(session_id, request_id, attempt);
            let gate = self.memory_gate(session_id);
            let result = {
                let _guard = gate.lock().unwrap();
                let result = self.run_compression_attempt(session_id, cancel.clone());
                if result.is_ok() {
                    let _ = self.mark_compression_baseline(session_id);
                }
                result
            };
            match result {
                Ok(result) => {
                    usage = self.build_context_usage_value(session_id, window, keyword_input)?;
                    let after_tokens = usage["used"].as_u64().unwrap_or(0) as usize;
                    let summary = json!({
                        "ok": true,
                        "attempt": attempt,
                        "chunks": result.chunks,
                        "rounds": result.rounds,
                        "tool_calls": result.tool_calls,
                        "inserted": result.inserted,
                        "updated": result.updated,
                        "deleted": result.deleted,
                        "merged_rows": result.merged_rows,
                        "deleted_rows": result.deleted_rows,
                        "tokens_before": before_tokens,
                        "tokens_after": after_tokens,
                        "tokens_reduced": before_tokens.saturating_sub(after_tokens),
                    });
                    self.emit_compression_succeeded(session_id, request_id, attempt, &summary);
                    if usage.get("over_budget").and_then(Value::as_bool) != Some(true) {
                        return Ok(usage);
                    }
                }
                Err(err) => {
                    let message = format!("压缩记忆表失败：{err}");
                    self.emit_compression_failed(session_id, request_id, attempt, &message);
                    let used = usage["used"].as_u64().unwrap_or(0);
                    let budget = usage["budget"].as_u64().unwrap_or(0);
                    return Err(format!(
                        "{message}（当前已用 {used} / 预算 {budget} tokens）。请检查记忆模型配置或网络后重试，或在 AI 设置中调整上下文预算；本次未发送，输入已保留。"
                    ));
                }
            }
        }
        Err(context_budget_exceeded_message(&usage))
    }
}

pub(super) fn context_budget_exceeded_message(usage: &Value) -> String {
    let used = usage["used"].as_u64().unwrap_or(0);
    let budget = usage["budget"].as_u64().unwrap_or(0);
    let percent = usage["percent"].as_f64().unwrap_or(0.0);
    let breakdown = usage["segments"]
        .as_array()
        .map(|segments| {
            segments
                .iter()
                .map(|segment| {
                    format!(
                        "{} {} tokens",
                        segment["label"].as_str().unwrap_or("分段"),
                        segment["tokens"].as_u64().unwrap_or(0)
                    )
                })
                .collect::<Vec<_>>()
                .join("、")
        })
        .unwrap_or_default();
    format!(
        "上下文超过预算，压缩 2 次后仍超出：已用 {used} / 预算 {budget} tokens（{percent}%）。分段占用：{breakdown}。本次未发送，输入已保留；请调高上下文预算或精简记忆表内容。"
    )
}
