use super::*;
use crate::device::ControlSource;

#[derive(Clone, Copy, PartialEq, Eq)]
enum GenerationDone {
    Completed,
    Cancelled,
}

impl AiService {
    /// 估算指定会话下一次主模型请求的上下文用量：返回 used / budget / percent / 分段明细。
    pub fn context_usage(
        &self,
        session_id: i64,
        pending_input: Option<&str>,
    ) -> Result<Value, String> {
        let rows = self.load_messages(session_id)?;
        let mut conversation: Vec<ChatMessage> = rows
            .iter()
            .map(|row| ChatMessage::new(row.role.clone(), row.content.clone()))
            .collect();
        let pending = pending_input.map(str::trim).filter(|text| !text.is_empty());
        if let Some(input) = pending {
            conversation.push(ChatMessage::new("user", input));
        }
        let window = conversation_window(&conversation).to_vec();
        self.build_context_usage_value(session_id, &window, pending)
    }

    pub(super) fn resolve_prompt_parts(
        &self,
        context: &SessionContext,
        shared_skill: &str,
        skill: &str,
    ) -> ResolvedPromptParts {
        let user_name = context.user_card_name.as_deref().unwrap_or("");
        let user_card = substitute_user_placeholders(
            &user_card_prompt(
                context.user_card_name.as_deref(),
                context.user_card.as_deref(),
            ),
            user_name,
        );
        let system_prompt = substitute_user_placeholders(
            &read_system_prompt(&self.inner.config_path),
            user_name,
        );
        let shared_skill = substitute_user_placeholders(shared_skill, user_name);
        let skill = substitute_user_placeholders(skill, user_name);
        let persona = substitute_user_placeholders(&context.persona, user_name);
        let worldbook = context
            .worldbook
            .as_deref()
            .map(|text| substitute_user_placeholders(text, user_name));
        ResolvedPromptParts {
            system_prompt,
            shared_skill,
            skill,
            user_card,
            persona,
            worldbook,
        }
    }

    pub(super) fn build_context_usage_value(
        &self,
        session_id: i64,
        window: &[ChatMessage],
        keyword_input: Option<&str>,
    ) -> Result<Value, String> {
        let session = self.session_context(session_id)?;
        let user_name = session.user_card_name.clone().unwrap_or_default();
        let shared_skill = read_shared_skill(&self.inner.config_path);
        let skill = self.active_device_skill();
        let parts = self.resolve_prompt_parts(&session, &shared_skill, &skill);
        let worldbook = parts.worldbook.as_deref().unwrap_or_default();
        let memory_rules = substitute_user_placeholders(&self.memory_rules_prompt(), &user_name);
        let conflict_rules =
            substitute_user_placeholders(memory::MEMORY_CONFLICT_RULES, &user_name);
        let conversation_text = window
            .iter()
            .map(|message| message.content.as_str())
            .collect::<Vec<_>>()
            .join("\n");
        let mut keyword_context = conversation_text.clone();
        if let Some(input) = keyword_input.map(str::trim).filter(|text| !text.is_empty()) {
            if !keyword_context.is_empty() {
                keyword_context.push('\n');
            }
            keyword_context.push_str(input);
        }
        let memory_injection = {
            let order = read_memory_table_order(&self.inner.config_path);
            let conn = self.inner.conn.lock().unwrap();
            ensure_session_exists(&conn, session_id)?;
            memory::injection_text_for_session(&conn, session_id, &keyword_context, &order)?
        };
        let memory_injection = substitute_user_placeholders(&memory_injection, &user_name);
        let tools = main_tool_definitions(self.control_limits());
        let tools_text = serde_json::to_string(&tools).unwrap_or_default();

        let mut segments = Vec::new();
        let mut push_segment = |key: &str, label: &str, text: &str| {
            segments.push(json!({
                "key": key,
                "label": label,
                "tokens": context::estimate_tokens(text),
                "chars": context::char_count(text),
            }));
        };
        push_segment("system_prompt", "系统提示词", &parts.system_prompt);
        push_segment("shared_skill", "共享控制规则", &parts.shared_skill);
        push_segment("skill", "控制规则(Skill)", &parts.skill);
        push_segment("user_card", "主角卡", &parts.user_card);
        push_segment("persona", "人设", &parts.persona);
        push_segment("worldbook", "世界书", worldbook);
        push_segment("table_rules", "表规则", &memory_rules);
        push_segment("conflict_rules", "记忆表使用说明", &conflict_rules);
        push_segment("memory_injection", "注入记忆表", &memory_injection);
        push_segment("messages", "最近消息", &conversation_text);
        push_segment("tools", "工具定义", &tools_text);

        let used: usize = segments
            .iter()
            .map(|segment| segment["tokens"].as_u64().unwrap_or(0) as usize)
            .sum();
        let budget = read_context_budget(&self.inner.config_path);
        let percent = if budget > 0 {
            ((used as f64 / budget as f64) * 10000.0).round() / 100.0
        } else {
            0.0
        };
        Ok(json!({
            "session_id": session_id,
            "used": used,
            "budget": budget,
            "percent": percent,
            "over_budget": used as u64 > budget,
            "segments": segments,
            "estimator": {
                "cjk_chars_per_token": 1,
                "other_chars_per_token": 4,
                "includes_tool_definitions": true,
            },
        }))
    }

    fn emit_generation_error(&self, session_id: i64, request_id: &str, message: &str) {
        self.inner.events.emit(AiEvent::Error {
            session_id,
            request_id: request_id.to_string(),
            message: message.to_string(),
        });
    }

    fn emit_generation_done(
        &self,
        session_id: i64,
        request_id: &str,
        content: String,
        outcome: GenerationDone,
        message_id: Option<i64>,
    ) {
        self.inner.events.emit(AiEvent::Done {
            session_id,
            request_id: request_id.to_string(),
            content,
            cancelled: outcome == GenerationDone::Cancelled,
            message_id,
        });
    }

    pub(super) fn begin_generation(
        &self,
        session_id: i64,
        request_id: &str,
        cancel: Arc<AtomicBool>,
    ) -> Result<u64, String> {
        self.clear_pending_controls(session_id);
        let mut active = self.inner.active.lock().unwrap();
        if active.contains_key(&session_id) {
            return Err("该会话正在生成回复，请先停止生成".into());
        }
        let token = self.inner.next_generation.fetch_add(1, Ordering::SeqCst);
        active.insert(
            session_id,
            ActiveGeneration {
                cancel,
                request_id: request_id.to_string(),
                token,
            },
        );
        Ok(token)
    }

    pub(super) fn end_generation(&self, session_id: i64, token: u64) {
        let mut active = self.inner.active.lock().unwrap();
        if active.get(&session_id).map(|generation| generation.token) == Some(token) {
            active.remove(&session_id);
        }
    }

    pub(super) fn clear_pending_controls(&self, session_id: i64) {
        self.inner.pending_controls.lock().unwrap().remove(&session_id);
    }

    pub(super) fn store_pending_controls(
        &self,
        session_id: i64,
        request_id: &str,
        actions: Vec<PendingControl>,
    ) {
        let mut pending = self.inner.pending_controls.lock().unwrap();
        if actions.is_empty() {
            pending.remove(&session_id);
        } else {
            pending.insert(
                session_id,
                PendingControls {
                    request_id: request_id.to_string(),
                    actions,
                },
            );
        }
    }

    pub(super) fn build_request(
        &self,
        role: &RoleModelConfig,
        context: &SessionContext,
        history: &[MessageRow],
        skill: &str,
        memory_injection: &str,
    ) -> ChatRequest {
        let cfg = &role.config;
        let shared_skill = read_shared_skill(&self.inner.config_path);
        let parts = self.resolve_prompt_parts(context, &shared_skill, skill);
        let user_name = context.user_card_name.clone().unwrap_or_default();
        let memory_rules = substitute_user_placeholders(&self.memory_rules_prompt(), &user_name);
        let memory_injection = substitute_user_placeholders(memory_injection, &user_name);
        let conflict_rules =
            substitute_user_placeholders(memory::MEMORY_CONFLICT_RULES, &user_name);
        let mut messages = vec![ChatMessage::system(build_system_prompt(
            &SystemPromptParts {
                system_prompt: Some(&parts.system_prompt),
                shared_skill: Some(&parts.shared_skill),
                skill: Some(&parts.skill),
                user_card: Some(&parts.user_card),
                persona: &parts.persona,
                worldbook: parts.worldbook.as_deref(),
                memory_rules: Some(&memory_rules),
                memory_injection: Some(&memory_injection),
                memory_conflict_rules: Some(&conflict_rules),
            },
        ))];
        let conversation: Vec<ChatMessage> = history
            .iter()
            .map(|row| ChatMessage::new(row.role.clone(), row.content.clone()))
            .collect();
        messages.extend(conversation_window(&conversation).iter().cloned());
        ChatRequest {
            base_url: cfg.base_url.clone(),
            model: cfg.model.clone(),
            api_key: cfg.api_key.clone(),
            messages,
            tools: main_tool_definitions(self.control_limits()),
            reasoning_effort: role.reasoning_effort.clone(),
        }
    }

    pub(super) fn stream_request(
        &self,
        session_id: i64,
        request_id: &str,
        request: ChatRequest,
        cancel: Arc<AtomicBool>,
    ) -> Result<ChatResult, String> {
        let sink = &self.inner.events;
        let mut on_event = |event: StreamEvent| match event {
            StreamEvent::ContentDelta(content) => sink.emit(AiEvent::Delta {
                session_id,
                request_id: request_id.to_string(),
                content,
            }),
        };
        self.inner.model.chat_stream(request, cancel, &mut on_event)
    }

    /// 把模型返回的工具调用交给共享工具层执行；任何失败都转成模型可读的工具结果文本。
    ///
    /// 控制工具（vibrate/wave/stop）在触发它们的剧情段之后立即执行并发出 `ControlApplied`，
    /// 不等待整条回复结束；只读记忆表工具与 get_status 同样立即执行，便于模型继续推理。
    pub(super) fn execute_tool_call(
        &self,
        session_id: i64,
        request_id: &str,
        call: &ToolCall,
        controls: &mut Vec<Value>,
    ) -> String {
        let result = parse_tool_arguments(&call.function.arguments).and_then(|args| {
            if memory::is_memory_read_tool(&call.function.name) {
                let conn = self.inner.conn.lock().unwrap();
                memory::execute_memory_read_tool(&conn, session_id, &call.function.name, &args)
            } else if is_control_tool(&call.function.name) {
                let value = execute_toy_tool_with_limits(
                    self.inner.device.as_ref(),
                    &call.function.name,
                    &args,
                    self.control_limits(),
                    ControlSource::Ai,
                )?;
                if call.function.name != "stop" {
                    controls.push(value.clone());
                }
                self.inner.events.emit(AiEvent::ControlApplied {
                    session_id,
                    request_id: request_id.to_string(),
                    action: call.function.name.clone(),
                    result: value.clone(),
                });
                Ok(value)
            } else {
                execute_toy_tool_with_limits(
                    self.inner.device.as_ref(),
                    &call.function.name,
                    &args,
                    self.control_limits(),
                    ControlSource::Ai,
                )
            }
        });
        match result {
            Ok(value) => value.to_string(),
            Err(err) => json!({ "ok": false, "error": err }).to_string(),
        }
    }

    /// 流式工具调用循环：累加所有轮次的正文，最多执行 `MAX_TOOL_ROUNDS` 轮工具调用。
    pub(super) fn run_tool_loop(
        &self,
        session_id: i64,
        request_id: &str,
        role: &RoleModelConfig,
        context: &SessionContext,
        history: &[MessageRow],
        current_input: &str,
        cancel: Arc<AtomicBool>,
    ) -> Result<ToolLoopOutcome, String> {
        let cfg = &role.config;
        let skill = self.active_device_skill();
        let conversation: Vec<ChatMessage> = history
            .iter()
            .map(|row| ChatMessage::new(row.role.clone(), row.content.clone()))
            .collect();
        let window = conversation_window(&conversation);
        let mut keyword_context = window
            .iter()
            .map(|message| message.content.as_str())
            .collect::<Vec<_>>()
            .join("\n");
        let trimmed_input = current_input.trim();
        if !trimmed_input.is_empty() {
            keyword_context.push('\n');
            keyword_context.push_str(trimmed_input);
        }
        let memory_injection = self.memory_injection_text(session_id, &keyword_context)?;
        let base = self.build_request(role, context, history, &skill, &memory_injection);
        let tools = base.tools;
        let reasoning_effort = base.reasoning_effort;
        let mut messages = base.messages;
        let mut accumulated = String::new();
        let mut rounds = 0usize;
        let mut controls: Vec<Value> = Vec::new();

        loop {
            if cancel.load(Ordering::SeqCst) {
                return Ok(ToolLoopOutcome {
                    result: ChatResult {
                        content: accumulated,
                        cancelled: true,
                        ..Default::default()
                    },
                    pending_controls: Vec::new(),
                    control_triggered: !controls.is_empty(),
                    controls: controls.clone(),
                });
            }
            let request = ChatRequest {
                base_url: cfg.base_url.clone(),
                model: cfg.model.clone(),
                api_key: cfg.api_key.clone(),
                messages: messages.clone(),
                tools: tools.clone(),
                reasoning_effort: reasoning_effort.clone(),
            };
            let result = self.stream_request(session_id, request_id, request, cancel.clone())?;
            accumulated.push_str(&result.content);
            if result.cancelled {
                // 中断时不提交不完整的工具调用，也不执行已排队的设备控制。
                return Ok(ToolLoopOutcome {
                    result: ChatResult {
                        content: accumulated,
                        cancelled: true,
                        finish_reason: result.finish_reason,
                        tool_calls: Vec::new(),
                    },
                    pending_controls: Vec::new(),
                    control_triggered: !controls.is_empty(),
                    controls: controls.clone(),
                });
            }
            if result.tool_calls.is_empty() {
                return Ok(ToolLoopOutcome {
                    result: ChatResult {
                        content: accumulated,
                        cancelled: false,
                        finish_reason: result.finish_reason,
                        tool_calls: Vec::new(),
                    },
                    pending_controls: Vec::new(),
                    control_triggered: !controls.is_empty(),
                    controls: controls.clone(),
                });
            }
            rounds += 1;
            if rounds > MAX_TOOL_ROUNDS {
                return Err(format!(
                    "工具调用已超过 {MAX_TOOL_ROUNDS} 轮上限，已停止生成；请检查模型是否正确结束工具调用。"
                ));
            }
            if cancel.load(Ordering::SeqCst) {
                return Ok(ToolLoopOutcome {
                    result: ChatResult {
                        content: accumulated,
                        cancelled: true,
                        ..Default::default()
                    },
                    pending_controls: Vec::new(),
                    control_triggered: !controls.is_empty(),
                    controls: controls.clone(),
                });
            }
            messages.push(ChatMessage {
                role: "assistant".into(),
                content: result.content.clone(),
                tool_calls: result.tool_calls.clone(),
                tool_call_id: None,
            });
            for call in &result.tool_calls {
                if cancel.load(Ordering::SeqCst) {
                    return Ok(ToolLoopOutcome {
                        result: ChatResult {
                            content: accumulated,
                            cancelled: true,
                            ..Default::default()
                        },
                        pending_controls: Vec::new(),
                        control_triggered: !controls.is_empty(),
                        controls: controls.clone(),
                    });
                }
                let tool_content =
                    self.execute_tool_call(session_id, request_id, call, &mut controls);
                messages.push(ChatMessage {
                    role: "tool".into(),
                    content: tool_content,
                    tool_calls: Vec::new(),
                    tool_call_id: Some(call.id.clone()),
                });
            }
        }
    }

    /// 发送一条用户消息并流式获取 AI 回复，完成后返回最新消息快照。
    pub fn send_message(
        &self,
        session_id: i64,
        text: &str,
        request_id: &str,
    ) -> Result<Value, String> {
        let content = required(text, "消息不能为空")?;
        let request_id = required(request_id, "请求标识不能为空")?;
        let context = self.session_context(session_id)?;
        let role = require_role_model_config(&self.inner.config_path, AiRole::Chat)?;
        let cancel = Arc::new(AtomicBool::new(false));
        let token = self.begin_generation(session_id, &request_id, cancel.clone())?;

        if let Err(err) =
            self.wait_for_memory_update_before_send(session_id, &request_id, &cancel, true)
        {
            self.end_generation(session_id, token);
            self.emit_generation_error(session_id, &request_id, &err);
            return Err(err);
        }
        if cancel.load(Ordering::SeqCst) {
            self.end_generation(session_id, token);
            let err = "已停止生成".to_string();
            self.emit_generation_error(session_id, &request_id, &err);
            return Err(err);
        }

        let pre_history = match self.load_messages(session_id) {
            Ok(rows) => rows,
            Err(err) => {
                self.end_generation(session_id, token);
                self.emit_generation_error(session_id, &request_id, &err);
                return Err(err);
            }
        };
        let mut pre_conversation: Vec<ChatMessage> = pre_history
            .iter()
            .map(|row| ChatMessage::new(row.role.clone(), row.content.clone()))
            .collect();
        pre_conversation.push(ChatMessage::new("user", content.clone()));
        let pre_window = conversation_window(&pre_conversation).to_vec();
        if let Err(err) = self.ensure_context_budget(
            session_id,
            &request_id,
            &pre_window,
            Some(&content),
            &cancel,
        ) {
            self.end_generation(session_id, token);
            self.emit_generation_error(session_id, &request_id, &err);
            return Err(err);
        }

        let user_message_id = match self.insert_message(session_id, "user", &content) {
            Ok(id) => id,
            Err(err) => {
                self.end_generation(session_id, token);
                return Err(err);
            }
        };

        let finish_error = |err: String| -> Result<Value, String> {
            let rollback = self.delete_message(user_message_id);
            self.end_generation(session_id, token);
            let message = match rollback {
                Ok(()) => err,
                Err(rollback_err) => format!("{err}（{rollback_err}）"),
            };
            self.emit_generation_error(session_id, &request_id, &message);
            Err(message)
        };

        let history = match self.load_messages(session_id) {
            Ok(rows) => rows,
            Err(err) => return finish_error(err),
        };
        let outcome = self.run_tool_loop(
            session_id,
            &request_id,
            &role,
            &context,
            &history,
            &content,
            cancel,
        );
        match outcome {
            Ok(outcome) if outcome.result.cancelled => {
                let partial = outcome.result.content;
                let assistant_id = if partial.is_empty() {
                    None
                } else {
                    match self.insert_message_with_control(
                        session_id,
                        "assistant",
                        &partial,
                        outcome.control_triggered,
                        &outcome.controls,
                    ) {
                        Ok(id) => Some(id),
                        Err(err) => return finish_error(err),
                    }
                };
                self.end_generation(session_id, token);
                self.emit_generation_done(
                    session_id,
                    &request_id,
                    partial,
                    GenerationDone::Cancelled,
                    assistant_id,
                );
                if assistant_id.is_some() {
                    self.maybe_schedule_auto_update(session_id);
                }
                self.messages(session_id)
            }
            Ok(outcome) => {
                let result = outcome.result;
                let assistant_id = match self.insert_message_with_control(
                    session_id,
                    "assistant",
                    &result.content,
                    outcome.control_triggered,
                    &outcome.controls,
                ) {
                    Ok(id) => id,
                    Err(err) => return finish_error(err),
                };
                self.store_pending_controls(session_id, &request_id, outcome.pending_controls);
                self.end_generation(session_id, token);
                self.emit_generation_done(
                    session_id,
                    &request_id,
                    result.content,
                    GenerationDone::Completed,
                    Some(assistant_id),
                );
                self.maybe_schedule_auto_update(session_id);
                self.messages(session_id)
            }
            Err(err) => finish_error(err),
        }
    }

    /// 重新生成最后一条 AI 回复；失败时保留原回复。
    pub fn regenerate_last(&self, session_id: i64, request_id: &str) -> Result<Value, String> {
        let request_id = required(request_id, "请求标识不能为空")?;
        let context = self.session_context(session_id)?;
        let role = require_role_model_config(&self.inner.config_path, AiRole::Chat)?;
        let history = self.load_messages(session_id)?;
        let old_message = match history.last() {
            Some(row) if row.role == "assistant" && !row.is_opening => row,
            _ => return Err("没有可重新生成的 AI 回复".into()),
        };
        let cancel = Arc::new(AtomicBool::new(false));
        let token = self.begin_generation(session_id, &request_id, cancel.clone())?;

        let finish_error = |err: String| -> Result<Value, String> {
            self.end_generation(session_id, token);
            self.emit_generation_error(session_id, &request_id, &err);
            Err(err)
        };
        if let Err(err) =
            self.wait_for_memory_update_before_send(session_id, &request_id, &cancel, true)
        {
            return finish_error(err);
        }
        if cancel.load(Ordering::SeqCst) {
            return finish_error("已停止生成".into());
        }

        let prior_history = &history[..history.len() - 1];
        let current_input = prior_history
            .iter()
            .rev()
            .find(|row| row.role == "user")
            .map(|row| row.content.clone())
            .unwrap_or_default();
        let pre_conversation: Vec<ChatMessage> = prior_history
            .iter()
            .map(|row| ChatMessage::new(row.role.clone(), row.content.clone()))
            .collect();
        let pre_window = conversation_window(&pre_conversation).to_vec();
        if let Err(err) = self.ensure_context_budget(
            session_id,
            &request_id,
            &pre_window,
            Some(&current_input),
            &cancel,
        ) {
            return finish_error(err);
        }
        let outcome = self.run_tool_loop(
            session_id,
            &request_id,
            &role,
            &context,
            prior_history,
            &current_input,
            cancel,
        );
        match outcome {
            Ok(outcome) if outcome.result.cancelled => {
                let partial = outcome.result.content;
                if partial.is_empty() {
                    self.end_generation(session_id, token);
                    self.emit_generation_done(
                        session_id,
                        &request_id,
                        old_message.content.clone(),
                        GenerationDone::Cancelled,
                        Some(old_message.id),
                    );
                    return self.messages(session_id);
                }
                if let Err(err) = self.update_message_content(old_message.id, &partial) {
                    return finish_error(err);
                }
                if let Err(err) = self.update_message_control(
                    old_message.id,
                    outcome.control_triggered,
                    &outcome.controls,
                ) {
                    return finish_error(err);
                }
                self.end_generation(session_id, token);
                self.emit_generation_done(
                    session_id,
                    &request_id,
                    partial,
                    GenerationDone::Cancelled,
                    Some(old_message.id),
                );
                self.maybe_schedule_after_regenerate(session_id);
                self.messages(session_id)
            }
            Ok(outcome) => {
                let result = outcome.result;
                if let Err(err) = self.update_message_content(old_message.id, &result.content) {
                    return finish_error(err);
                }
                if let Err(err) = self.update_message_control(
                    old_message.id,
                    outcome.control_triggered,
                    &outcome.controls,
                ) {
                    return finish_error(err);
                }
                self.store_pending_controls(session_id, &request_id, outcome.pending_controls);
                self.end_generation(session_id, token);
                self.emit_generation_done(
                    session_id,
                    &request_id,
                    result.content,
                    GenerationDone::Completed,
                    Some(old_message.id),
                );
                self.maybe_schedule_after_regenerate(session_id);
                self.messages(session_id)
            }
            Err(err) => finish_error(err),
        }
    }

    /// 在最终回复已显示后，执行主模型排队等待的设备控制工具。
    pub fn apply_pending_controls(
        &self,
        session_id: i64,
        request_id: &str,
    ) -> Result<Value, String> {
        let request_id = required(request_id, "请求标识不能为空")?;
        let pending = {
            let mut map = self.inner.pending_controls.lock().unwrap();
            match map.get(&session_id) {
                Some(item) if item.request_id == request_id => map.remove(&session_id).unwrap(),
                _ => return Ok(json!({"ok": true, "applied": 0, "results": []})),
            }
        };
        let mut results = Vec::new();
        for action in pending.actions {
            let result = execute_toy_tool_with_limits(
                self.inner.device.as_ref(),
                &action.name,
                &action.args,
                self.control_limits(),
                ControlSource::Ai,
            );
            let value = match result {
                Ok(value) => value,
                Err(err) => json!({"ok": false, "error": err}),
            };
            self.inner.events.emit(AiEvent::ControlApplied {
                session_id,
                request_id: request_id.clone(),
                action: action.name,
                result: value.clone(),
            });
            results.push(value);
        }
        Ok(json!({"ok": true, "applied": results.len(), "results": results}))
    }

    /// 请求中止当前生成；已生成的部分由发送流程保留。没有生成时安全返回。
    pub fn stop_generation(&self, session_id: i64) -> Result<Value, String> {
        self.clear_pending_controls(session_id);
        let stopped = {
            let active = self.inner.active.lock().unwrap();
            match active.get(&session_id) {
                Some(generation) => {
                    generation.cancel.store(true, Ordering::SeqCst);
                    Some(generation.request_id.clone())
                }
                None => None,
            }
        };
        Ok(json!({
            "session_id": session_id,
            "stopped": stopped.is_some(),
            "request_id": stopped,
        }))
    }
}

impl AiService {
    fn control_limits(&self) -> crate::tools::ControlLimits {
        crate::tools::ControlLimits {
            min_level: crate::config::read_min_vibrate_level(&self.inner.config_path),
            min_seconds: crate::config::read_min_vibrate_seconds(&self.inner.config_path),
        }
    }
}

pub(super) fn main_tool_definitions(limits: crate::tools::ControlLimits) -> Vec<Value> {
    let mut definitions = toy_tool_definitions_with_limits(limits);
    definitions.extend(memory::memory_tool_definitions());
    definitions
}
