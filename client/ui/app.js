(() => {
  "use strict";

  const $ = (id) => document.getElementById(id);
  const REMOVE_SVG =
    '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" aria-hidden="true"><path d="M6 6l12 12M18 6L6 18"/></svg>';

  const levelSlider = $("levelSlider");
  const levelValue = $("levelValue");
  const applyBtn = $("applyBtn");
  const stopBtn = $("stopBtn");
  const heatToggle = $("heatToggle");
  const modeButtons = [];
  const modes = $("modes");
  const waveLoop = $("waveLoop");
  const waveStepsEl = $("waveSteps");
  const wavePreview = $("wavePreview");
  const addStepBtn = $("addStepBtn");
  const wavePlayBtn = $("wavePlayBtn");
  const waveStatus = $("waveStatus");
  const waveAlert = $("waveAlert");
  const waveError = $("waveError");
  const tabWave = $("tab-wave");
  const tabSound = $("tab-sound");
  const tabService = $("tab-service");
  const serviceToggle = $("serviceToggle");
  const servicePort = $("servicePort");
  const serviceKey = $("serviceKey");
  const genKeyBtn = $("genKeyBtn");
  const serviceLive = $("serviceLive");
  const serviceUrl = $("serviceUrl");
  const serviceAlert = $("serviceAlert");
  const serviceError = $("serviceError");
  const tabs = Array.from(document.querySelectorAll('[role="tab"]'));
  const panels = tabs.map((tab) =>
    document.getElementById(tab.getAttribute("aria-controls"))
  );
  const soundToggle = $("soundToggle");
  const sensSlider = $("sensSlider");
  const sensValue = $("sensValue");
  const deviceName = $("deviceName");
  const volValue = $("volValue");
  const outValue = $("outValue");
  const meterFill = $("meterFill");
  const meter = $("meter");
  const statusPill = $("statusPill");
  const statusText = $("statusText");
  const connAlert = $("connAlert");
  const connError = $("connError");
  const retryBtn = $("retryBtn");
  const soundAlert = $("soundAlert");
  const soundError = $("soundError");

  const aiSettingsBtn = $("aiSettingsBtn");
  const aiSessionSelect = $("aiSessionSelect");
  const aiNewSessionBtn = $("aiNewSessionBtn");
  const aiSessionMeta = $("aiSessionMeta");
  const aiPersonaChip = $("aiPersonaChip");
  const aiWorldbookChip = $("aiWorldbookChip");
  const aiRenameSessionBtn = $("aiRenameSessionBtn");
  const aiDeleteSessionBtn = $("aiDeleteSessionBtn");
  const aiPlaceholderTitle = $("aiPlaceholderTitle");
  const aiPlaceholderDesc = $("aiPlaceholderDesc");
  const aiAlert = $("aiAlert");
  const aiError = $("aiError");
  const aiSettingsModal = $("aiSettingsModal");
  const aiSettingsClose = $("aiSettingsClose");
  const aiSettingsAlert = $("aiSettingsAlert");
  const aiSettingsError = $("aiSettingsError");
  const aiSettingsTabs = Array.from(document.querySelectorAll("[data-ai-settings-tab]"));
  const aiSettingsPanels = Array.from(document.querySelectorAll("[data-ai-settings-panel]"));
  const aiBaseUrl = $("aiBaseUrl");
  const aiModel = $("aiModel");
  const aiApiKey = $("aiApiKey");
  const aiModelSaved = $("aiModelSaved");
  const aiModelSaveBtn = $("aiModelSaveBtn");
  const aiPersonaList = $("aiPersonaList");
  const aiPersonaAdd = $("aiPersonaAdd");
  const aiPersonaEditor = $("aiPersonaEditor");
  const aiPersonaName = $("aiPersonaName");
  const aiPersonaContent = $("aiPersonaContent");
  const aiPersonaSave = $("aiPersonaSave");
  const aiPersonaCancel = $("aiPersonaCancel");
  const aiWorldbookList = $("aiWorldbookList");
  const aiWorldbookAdd = $("aiWorldbookAdd");
  const aiWorldbookEditor = $("aiWorldbookEditor");
  const aiWorldbookName = $("aiWorldbookName");
  const aiWorldbookContent = $("aiWorldbookContent");
  const aiWorldbookSave = $("aiWorldbookSave");
  const aiWorldbookCancel = $("aiWorldbookCancel");
  const newSessionModal = $("newSessionModal");
  const newSessionClose = $("newSessionClose");
  const newSessionPersona = $("newSessionPersona");
  const newSessionWorldbook = $("newSessionWorldbook");
  const newSessionName = $("newSessionName");
  const newSessionHint = $("newSessionHint");
  const newSessionAlert = $("newSessionAlert");
  const newSessionError = $("newSessionError");
  const newSessionCancel = $("newSessionCancel");
  const newSessionCreate = $("newSessionCreate");
  const renameSessionModal = $("renameSessionModal");
  const renameSessionClose = $("renameSessionClose");
  const renameSessionInput = $("renameSessionInput");
  const renameSessionAlert = $("renameSessionAlert");
  const renameSessionError = $("renameSessionError");
  const renameSessionCancel = $("renameSessionCancel");
  const renameSessionSave = $("renameSessionSave");
  const confirmModal = $("confirmModal");
  const confirmTitle = $("confirmTitle");
  const confirmText = $("confirmText");
  const confirmCancel = $("confirmCancel");
  const confirmOk = $("confirmOk");

  const EMPTY_WAVE = {
    active: false,
    loop: false,
    index: 0,
    total: 0,
    strength: 0,
    remaining: 0,
  };
  const EMPTY_SERVICE = {
    enabled: false,
    port: 8765,
    key: "",
    error: null,
    urls: [],
  };

  let api = null;
  let ready = false;
  let soundBusy = false;
  let waveBusy = false;
  let serviceBusy = false;
  let serviceLocalError = "";
  let serviceFormInit = false;
  let waveSteps = [
    { strength: 30, seconds: 5 },
    { strength: 50, seconds: 10 },
    { strength: 10, seconds: 20 },
  ];
  let state = {
    phase: "connecting",
    error: null,
    battery: null,
    running: null,
    wave: { ...EMPTY_WAVE },
    service: { ...EMPTY_SERVICE },
    sound_on: false,
    sound_error: null,
    level: 0,
    db: -120,
    device: "",
    sound_running: false,
  };

  const EMPTY_AI_STATE = {
    main_model: { base_url: "", model: "", api_key: "" },
    personas: [],
    worldbooks: [],
    sessions: [],
  };
  let aiState = EMPTY_AI_STATE;
  let aiReady = false;
  let aiBusy = false;
  let aiEditingPersonaId = null;
  let aiEditingWorldbookId = null;
  let activeAiSessionId = null;
  let confirmAction = null;

  for (let m = 1; m <= 10; m++) {
    const btn = document.createElement("button");
    btn.type = "button";
    btn.className = "mode-btn";
    btn.textContent = String(m);
    btn.dataset.mode = String(m);
    btn.disabled = true;
    btn.setAttribute("aria-label", `预设模式 ${m}`);
    btn.addEventListener("click", () => send(() => api.set_mode(m)));
    modes.appendChild(btn);
    modeButtons.push(btn);
  }

  function paintRange(el, name) {
    const min = Number(el.min);
    const max = Number(el.max);
    const pct = ((Number(el.value) - min) / (max - min)) * 100;
    el.style.setProperty("--fill", `${pct.toFixed(1)}%`);
    if (name === "level") {
      levelValue.textContent = `${el.value} / ${max}`;
    } else if (name === "sens") {
      sensValue.textContent = el.value;
    }
  }

  function errText(err) {
    if (err && typeof err === "object" && "message" in err) {
      return String(err.message);
    }
    return String(err);
  }

  function showWaveError(message) {
    waveError.textContent = message;
    waveAlert.hidden = false;
  }

  function hideWaveError() {
    waveAlert.hidden = true;
  }

  levelSlider.addEventListener("input", () => paintRange(levelSlider, "level"));
  sensSlider.addEventListener("input", () => {
    paintRange(sensSlider, "sens");
    if (api) {
      api.set_sensitivity(Number(sensSlider.value)).catch((err) => console.error(err));
    }
  });

  applyBtn.addEventListener("click", () => {
    send(() => api.vibrate(Math.round(Number(levelSlider.value))));
  });
  stopBtn.addEventListener("click", () => send(() => api.stop()));
  heatToggle.addEventListener("change", () => {
    send(() => api.set_heat(heatToggle.checked));
  });
  retryBtn.addEventListener("click", () => {
    connAlert.hidden = true;
    send(() => api.reconnect());
  });

  function makeNumberWrap(value, unitText, ariaLabel, className) {
    const wrap = document.createElement("label");
    wrap.className = "input-wrap";
    const input = document.createElement("input");
    input.type = "number";
    input.className = className;
    input.min = "0";
    if (className === "step-strength") {
      input.max = "100";
      input.step = "1";
    } else {
      input.step = "0.5";
    }
    input.value = Number.isFinite(value) ? String(value) : "";
    input.setAttribute("inputmode", "decimal");
    input.setAttribute("aria-label", ariaLabel);
    const unit = document.createElement("span");
    unit.className = "unit";
    unit.textContent = unitText;
    wrap.append(input, unit);
    return wrap;
  }

  function renderWavePreview() {
    wavePreview.replaceChildren();
    waveSteps.forEach((step, i) => {
      const seg = document.createElement("span");
      seg.className = "wave-seg";
      const seconds =
        Number.isFinite(step.seconds) && step.seconds > 0 ? step.seconds : 1;
      const strength = Number.isFinite(step.strength)
        ? Math.max(0, Math.min(100, step.strength))
        : 0;
      seg.style.flexGrow = String(seconds);
      seg.style.background = `rgba(37, 99, 235, ${(
        0.22 +
        0.78 * (strength / 100)
      ).toFixed(2)})`;
      seg.title = `第 ${i + 1} 步 · ${Math.round(strength)}% · ${seconds} 秒`;
      wavePreview.appendChild(seg);
    });
  }

  function renderWaveSteps() {
    waveStepsEl.replaceChildren();
    waveSteps.forEach((step, i) => {
      const row = document.createElement("div");
      row.className = "step-row";
      row.dataset.index = String(i);

      const no = document.createElement("span");
      no.className = "step-no";
      no.textContent = String(i + 1);

      const sWrap = makeNumberWrap(
        step.strength,
        "%",
        `第 ${i + 1} 步强度（%）`,
        "step-strength"
      );
      const sInput = sWrap.querySelector("input");
      sInput.addEventListener("input", () => {
        waveSteps[i].strength = sInput.valueAsNumber;
        hideWaveError();
      });

      const tWrap = makeNumberWrap(
        step.seconds,
        "秒",
        `第 ${i + 1} 步时长（秒）`,
        "step-seconds"
      );
      const tInput = tWrap.querySelector("input");
      tInput.addEventListener("input", () => {
        waveSteps[i].seconds = tInput.valueAsNumber;
        hideWaveError();
        renderWavePreview();
      });

      const remove = document.createElement("button");
      remove.type = "button";
      remove.className = "icon-btn remove-step";
      remove.setAttribute("aria-label", `删除第 ${i + 1} 步`);
      remove.innerHTML = REMOVE_SVG;
      remove.addEventListener("click", () => {
        if (waveSteps.length <= 1) return;
        waveSteps.splice(i, 1);
        renderWaveSteps();
      });

      row.append(no, sWrap, tWrap, remove);
      waveStepsEl.appendChild(row);
    });
    renderWavePreview();
    applyState(state);
  }

  function selectTab(index, focus = false) {
    tabs.forEach((tab, i) => {
      const selected = i === index;
      tab.setAttribute("aria-selected", selected ? "true" : "false");
      tab.tabIndex = selected ? 0 : -1;
      panels[i].hidden = !selected;
    });
    if (focus) tabs[index].focus();
  }

  tabs.forEach((tab, i) => {
    tab.addEventListener("click", () => selectTab(i));
    tab.addEventListener("keydown", (event) => {
      let next = null;
      if (event.key === "ArrowRight") next = (i + 1) % tabs.length;
      else if (event.key === "ArrowLeft") next = (i - 1 + tabs.length) % tabs.length;
      else if (event.key === "Home") next = 0;
      else if (event.key === "End") next = tabs.length - 1;
      if (next !== null) {
        event.preventDefault();
        selectTab(next, true);
      }
    });
  });

  addStepBtn.addEventListener("click", () => {
    waveSteps.push({ strength: 30, seconds: 5 });
    renderWaveSteps();
  });

  wavePlayBtn.addEventListener("click", async () => {
    if (!api || waveBusy) return;
    if (state.wave && state.wave.active) {
      waveBusy = true;
      wavePlayBtn.disabled = true;
      try {
        const next = await api.stop_wave();
        if (next) applyState(next);
      } catch (err) {
        console.error(err);
      } finally {
        waveBusy = false;
        applyState(state);
      }
      return;
    }

    const payload = [];
    for (let i = 0; i < waveSteps.length; i++) {
      const step = waveSteps[i];
      if (!Number.isFinite(step.strength) || step.strength < 0 || step.strength > 100) {
        showWaveError(`第 ${i + 1} 步的强度需为 0–100 的数字。`);
        return;
      }
      if (!Number.isFinite(step.seconds) || step.seconds <= 0) {
        showWaveError(`第 ${i + 1} 步的时长需为大于 0 的数字（秒）。`);
        return;
      }
      payload.push({ strength: step.strength, seconds: step.seconds });
    }
    hideWaveError();
    waveBusy = true;
    wavePlayBtn.disabled = true;
    try {
      const next = await api.start_wave(payload, waveLoop.checked);
      if (next) applyState(next);
    } catch (err) {
      showWaveError(`波形参数无效：${errText(err)}`);
    } finally {
      waveBusy = false;
      applyState(state);
    }
  });

  soundToggle.addEventListener("change", async () => {
    if (!api) return;
    const want = soundToggle.checked;
    soundBusy = true;
    soundToggle.disabled = true;
    try {
      const next = await api.set_sound(want);
      if (next) applyState(next);
    } catch (err) {
      console.error(err);
    } finally {
      soundBusy = false;
      soundToggle.disabled = false;
      soundToggle.checked = state.sound_on;
    }
  });

  function generateKey() {
    const alphabet =
      "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    const bytes = new Uint8Array(24);
    crypto.getRandomValues(bytes);
    return Array.from(bytes, (b) => alphabet[b % 64]).join("");
  }

  servicePort.addEventListener("input", () => {
    serviceLocalError = "";
    applyState(state);
  });
  serviceKey.addEventListener("input", () => {
    serviceLocalError = "";
    applyState(state);
  });
  genKeyBtn.addEventListener("click", () => {
    serviceKey.value = generateKey();
    serviceLocalError = "";
    applyState(state);
  });
  serviceToggle.addEventListener("change", async () => {
    if (!api || serviceBusy) return;
    const want = serviceToggle.checked;
    const portRaw = servicePort.value.trim();
    const port = /^\d+$/.test(portRaw) ? Number(portRaw) : NaN;
    const key = serviceKey.value;
    serviceLocalError = "";
    if (want) {
      if (!Number.isInteger(port) || port < 1 || port > 65535) {
        serviceLocalError = "端口需为 1–65535 的整数。";
        serviceToggle.checked = Boolean(state.service && state.service.enabled);
        applyState(state);
        return;
      }
      if (key.length < 8) {
        serviceLocalError = "鉴权密钥至少需要 8 个字符。";
        serviceToggle.checked = Boolean(state.service && state.service.enabled);
        applyState(state);
        return;
      }
      if (/\s/.test(key)) {
        serviceLocalError = "鉴权密钥不能包含空白字符。";
        serviceToggle.checked = Boolean(state.service && state.service.enabled);
        applyState(state);
        return;
      }
    }
    serviceBusy = true;
    serviceToggle.disabled = true;
    try {
      const portArg = Number.isInteger(port) ? port : null;
      const next = await api.set_service(want, portArg, key);
      if (next) applyState(next);
    } catch (err) {
      serviceLocalError = errText(err);
    } finally {
      serviceBusy = false;
      applyState(state);
    }
  });

  function normalizeAiState(raw) {
    const mm = (raw && raw.main_model) || {};
    const list = (value) => (Array.isArray(value) ? value : []);
    return {
      main_model: {
        base_url: typeof mm.base_url === "string" ? mm.base_url : "",
        model: typeof mm.model === "string" ? mm.model : "",
        api_key: typeof mm.api_key === "string" ? mm.api_key : "",
      },
      personas: list(raw && raw.personas),
      worldbooks: list(raw && raw.worldbooks),
      sessions: list(raw && raw.sessions),
    };
  }

  function showAiError(message) {
    aiAlert.hidden = false;
    aiError.textContent = message;
  }

  function hideAiError() {
    aiAlert.hidden = true;
    aiError.textContent = "";
  }

  function showAiSettingsError(message) {
    aiSettingsAlert.hidden = false;
    aiSettingsError.textContent = message;
  }

  function hideAiSettingsError() {
    aiSettingsAlert.hidden = true;
    aiSettingsError.textContent = "";
  }

  function showNewSessionError(message) {
    newSessionAlert.hidden = false;
    newSessionError.textContent = message;
  }

  function hideNewSessionError() {
    newSessionAlert.hidden = true;
    newSessionError.textContent = "";
  }

  function showRenameError(message) {
    renameSessionAlert.hidden = false;
    renameSessionError.textContent = message;
  }

  function hideRenameError() {
    renameSessionAlert.hidden = true;
    renameSessionError.textContent = "";
  }

  function openModal(modal, focusEl) {
    modal.hidden = false;
    if (focusEl) setTimeout(() => focusEl.focus(), 0);
  }

  function closeModal(modal) {
    modal.hidden = true;
  }

  function closeConfirm() {
    confirmAction = null;
    confirmModal.hidden = true;
  }

  function askConfirm(title, text, action) {
    confirmTitle.textContent = title;
    confirmText.textContent = text;
    confirmAction = action;
    openModal(confirmModal, confirmCancel);
  }

  function activeAiSession() {
    if (activeAiSessionId == null) return null;
    return (
      aiState.sessions.find((session) => String(session.id) === String(activeAiSessionId)) || null
    );
  }

  function renderAiSessionMeta() {
    const session = activeAiSession();
    if (!session) {
      aiSessionMeta.hidden = true;
      aiPlaceholderTitle.textContent = "还没有会话";
      aiPlaceholderDesc.textContent = "先在设置中配置主模型并添加人设，然后新建会话。";
      aiRenameSessionBtn.disabled = true;
      aiDeleteSessionBtn.disabled = true;
      return;
    }
    aiSessionMeta.hidden = false;
    aiPersonaChip.textContent = `人设：${session.persona_name}`;
    aiPersonaChip.title = session.persona_name || "";
    aiWorldbookChip.textContent = session.worldbook_name
      ? `世界书：${session.worldbook_name}`
      : "无世界书";
    aiWorldbookChip.title = session.worldbook_name || "";
    aiPlaceholderTitle.textContent = "暂无消息";
    aiPlaceholderDesc.textContent = "当前会话已就绪。";
    aiRenameSessionBtn.disabled = false;
    aiDeleteSessionBtn.disabled = false;
  }

  function renderAiManageList(container, items, emptyText, onEdit, onDelete) {
    container.replaceChildren();
    if (!items.length) {
      const empty = document.createElement("p");
      empty.className = "ai-manage-empty";
      empty.textContent = emptyText;
      container.appendChild(empty);
      return;
    }
    items.forEach((item) => {
      const row = document.createElement("div");
      row.className = "ai-manage-item";
      const info = document.createElement("div");
      info.className = "ai-manage-info";
      const name = document.createElement("span");
      name.className = "ai-manage-name";
      name.textContent = item.name;
      const preview = document.createElement("span");
      preview.className = "ai-manage-preview";
      preview.textContent = item.content.replace(/\s+/g, " ");
      info.append(name, preview);
      const actions = document.createElement("div");
      actions.className = "ai-manage-actions";
      const edit = document.createElement("button");
      edit.type = "button";
      edit.className = "link-btn";
      edit.textContent = "编辑";
      edit.addEventListener("click", () => onEdit(item));
      const del = document.createElement("button");
      del.type = "button";
      del.className = "link-btn danger";
      del.textContent = "删除";
      del.addEventListener("click", () => onDelete(item));
      actions.append(edit, del);
      row.append(info, actions);
      container.appendChild(row);
    });
  }

  function renderPersonaList() {
    renderAiManageList(
      aiPersonaList,
      aiState.personas,
      "还没有人设。",
      (persona) => openPersonaEditor(persona),
      (persona) => confirmDeletePersona(persona)
    );
  }

  function renderWorldbookList() {
    renderAiManageList(
      aiWorldbookList,
      aiState.worldbooks,
      "还没有世界书。",
      (worldbook) => openWorldbookEditor(worldbook),
      (worldbook) => confirmDeleteWorldbook(worldbook)
    );
  }

  function applyAiState(raw, options = {}) {
    aiState = normalizeAiState(raw);
    const sessions = aiState.sessions;
    const preferred =
      options.preferSessionId != null
        ? String(options.preferSessionId)
        : activeAiSessionId != null
        ? String(activeAiSessionId)
        : null;

    aiSessionSelect.replaceChildren();
    if (!sessions.length) {
      const option = document.createElement("option");
      option.value = "";
      option.textContent = "暂无会话";
      aiSessionSelect.appendChild(option);
      aiSessionSelect.disabled = true;
      activeAiSessionId = null;
    } else {
      sessions.forEach((session) => {
        const option = document.createElement("option");
        option.value = String(session.id);
        option.textContent = session.name;
        aiSessionSelect.appendChild(option);
      });
      const chosen =
        sessions.find((session) => String(session.id) === preferred) ||
        sessions[sessions.length - 1];
      activeAiSessionId = chosen.id;
      aiSessionSelect.value = String(chosen.id);
      aiSessionSelect.disabled = !aiReady;
    }
    renderAiSessionMeta();
    renderPersonaList();
    renderWorldbookList();
    aiSettingsBtn.disabled = !aiReady;
    aiNewSessionBtn.disabled = !aiReady;
  }

  async function refreshAi() {
    if (!api) return;
    try {
      const next = await api.ai_get_state();
      aiReady = true;
      hideAiError();
      if (next) applyAiState(next);
    } catch (err) {
      showAiError(errText(err));
    }
  }

  function fillMainModelForm() {
    aiBaseUrl.value = aiState.main_model.base_url || "";
    aiModel.value = aiState.main_model.model || "";
    aiApiKey.value = aiState.main_model.api_key || "";
    aiModelSaved.hidden = true;
  }

  function switchAiSettingsTab(name) {
    aiSettingsTabs.forEach((button) => {
      button.setAttribute(
        "aria-pressed",
        button.dataset.aiSettingsTab === name ? "true" : "false"
      );
    });
    aiSettingsPanels.forEach((panel) => {
      panel.hidden = panel.dataset.aiSettingsPanel !== name;
    });
    hideAiSettingsError();
  }

  function openPersonaEditor(persona) {
    if (!api || aiBusy) return;
    aiEditingPersonaId = persona ? persona.id : null;
    aiPersonaName.value = persona ? persona.name : "";
    aiPersonaContent.value = persona ? persona.content : "";
    aiPersonaEditor.hidden = false;
    aiPersonaAdd.hidden = true;
    hideAiSettingsError();
    setTimeout(() => aiPersonaName.focus(), 0);
  }

  function closePersonaEditor() {
    aiEditingPersonaId = null;
    aiPersonaEditor.hidden = true;
    aiPersonaAdd.hidden = false;
    aiPersonaName.value = "";
    aiPersonaContent.value = "";
  }

  function openWorldbookEditor(worldbook) {
    if (!api || aiBusy) return;
    aiEditingWorldbookId = worldbook ? worldbook.id : null;
    aiWorldbookName.value = worldbook ? worldbook.name : "";
    aiWorldbookContent.value = worldbook ? worldbook.content : "";
    aiWorldbookEditor.hidden = false;
    aiWorldbookAdd.hidden = true;
    hideAiSettingsError();
    setTimeout(() => aiWorldbookName.focus(), 0);
  }

  function closeWorldbookEditor() {
    aiEditingWorldbookId = null;
    aiWorldbookEditor.hidden = true;
    aiWorldbookAdd.hidden = false;
    aiWorldbookName.value = "";
    aiWorldbookContent.value = "";
  }

  function confirmDeletePersona(persona) {
    if (!api || aiBusy) return;
    askConfirm(
      "删除人设",
      `确定删除人设「${persona.name}」吗？正被会话引用的人设无法删除。`,
      async () => {
        if (!api || aiBusy) return;
        aiBusy = true;
        try {
          const next = await api.persona_delete(persona.id);
          if (aiEditingPersonaId === persona.id) closePersonaEditor();
          if (next) applyAiState(next);
          hideAiSettingsError();
        } catch (err) {
          showAiSettingsError(errText(err));
        } finally {
          aiBusy = false;
        }
      }
    );
  }

  function confirmDeleteWorldbook(worldbook) {
    if (!api || aiBusy) return;
    askConfirm(
      "删除世界书",
      `确定删除世界书「${worldbook.name}」吗？正被会话引用的世界书无法删除。`,
      async () => {
        if (!api || aiBusy) return;
        aiBusy = true;
        try {
          const next = await api.worldbook_delete(worldbook.id);
          if (aiEditingWorldbookId === worldbook.id) closeWorldbookEditor();
          if (next) applyAiState(next);
          hideAiSettingsError();
        } catch (err) {
          showAiSettingsError(errText(err));
        } finally {
          aiBusy = false;
        }
      }
    );
  }

  aiSettingsBtn.addEventListener("click", () => {
    if (!api) return;
    fillMainModelForm();
    closePersonaEditor();
    closeWorldbookEditor();
    switchAiSettingsTab("model");
    openModal(aiSettingsModal, aiBaseUrl);
  });

  aiSettingsTabs.forEach((button) => {
    button.addEventListener("click", () => switchAiSettingsTab(button.dataset.aiSettingsTab));
  });

  [aiBaseUrl, aiModel, aiApiKey].forEach((input) => {
    input.addEventListener("input", () => {
      aiModelSaved.hidden = true;
      hideAiSettingsError();
    });
  });

  aiModelSaveBtn.addEventListener("click", async () => {
    if (!api || aiBusy) return;
    aiBusy = true;
    aiModelSaveBtn.disabled = true;
    hideAiSettingsError();
    try {
      const next = await api.ai_set_main_model(
        aiBaseUrl.value,
        aiModel.value,
        aiApiKey.value
      );
      if (next) applyAiState(next);
      aiModelSaved.hidden = false;
    } catch (err) {
      showAiSettingsError(errText(err));
    } finally {
      aiBusy = false;
      aiModelSaveBtn.disabled = false;
    }
  });

  aiPersonaAdd.addEventListener("click", () => openPersonaEditor(null));
  aiPersonaCancel.addEventListener("click", () => {
    closePersonaEditor();
    hideAiSettingsError();
  });
  aiPersonaSave.addEventListener("click", async () => {
    if (!api || aiBusy) return;
    const name = aiPersonaName.value.trim();
    const content = aiPersonaContent.value.trim();
    if (!name) {
      showAiSettingsError("人设名称不能为空。");
      return;
    }
    if (!content) {
      showAiSettingsError("人设内容不能为空。");
      return;
    }
    aiBusy = true;
    aiPersonaSave.disabled = true;
    hideAiSettingsError();
    try {
      const next =
        aiEditingPersonaId == null
          ? await api.persona_create(name, content)
          : await api.persona_update(aiEditingPersonaId, name, content);
      if (next) applyAiState(next);
      closePersonaEditor();
    } catch (err) {
      showAiSettingsError(errText(err));
    } finally {
      aiBusy = false;
      aiPersonaSave.disabled = false;
    }
  });

  aiWorldbookAdd.addEventListener("click", () => openWorldbookEditor(null));
  aiWorldbookCancel.addEventListener("click", () => {
    closeWorldbookEditor();
    hideAiSettingsError();
  });
  aiWorldbookSave.addEventListener("click", async () => {
    if (!api || aiBusy) return;
    const name = aiWorldbookName.value.trim();
    const content = aiWorldbookContent.value.trim();
    if (!name) {
      showAiSettingsError("世界书名称不能为空。");
      return;
    }
    if (!content) {
      showAiSettingsError("世界书内容不能为空。");
      return;
    }
    aiBusy = true;
    aiWorldbookSave.disabled = true;
    hideAiSettingsError();
    try {
      const next =
        aiEditingWorldbookId == null
          ? await api.worldbook_create(name, content)
          : await api.worldbook_update(aiEditingWorldbookId, name, content);
      if (next) applyAiState(next);
      closeWorldbookEditor();
    } catch (err) {
      showAiSettingsError(errText(err));
    } finally {
      aiBusy = false;
      aiWorldbookSave.disabled = false;
    }
  });

  function openNewSessionModal() {
    if (!api || aiBusy) return;
    hideNewSessionError();
    newSessionPersona.replaceChildren();
    aiState.personas.forEach((persona) => {
      const option = document.createElement("option");
      option.value = String(persona.id);
      option.textContent = persona.name;
      newSessionPersona.appendChild(option);
    });
    newSessionWorldbook.replaceChildren();
    const none = document.createElement("option");
    none.value = "";
    none.textContent = "无";
    newSessionWorldbook.appendChild(none);
    aiState.worldbooks.forEach((worldbook) => {
      const option = document.createElement("option");
      option.value = String(worldbook.id);
      option.textContent = worldbook.name;
      newSessionWorldbook.appendChild(option);
    });
    newSessionName.value = "";
    const hasPersona = aiState.personas.length > 0;
    if (!hasPersona) {
      const option = document.createElement("option");
      option.value = "";
      option.textContent = "请先添加人设";
      newSessionPersona.appendChild(option);
    }
    newSessionPersona.disabled = !hasPersona;
    newSessionWorldbook.disabled = !hasPersona;
    newSessionHint.hidden = hasPersona;
    newSessionCreate.disabled = !hasPersona;
    openModal(newSessionModal, hasPersona ? newSessionPersona : newSessionCancel);
  }

  aiNewSessionBtn.addEventListener("click", openNewSessionModal);
  newSessionCreate.addEventListener("click", async () => {
    if (!api || aiBusy || newSessionCreate.disabled) return;
    const personaRaw = newSessionPersona.value;
    if (!personaRaw) {
      showNewSessionError("请选择人设。");
      return;
    }
    const worldbookRaw = newSessionWorldbook.value;
    aiBusy = true;
    newSessionCreate.disabled = true;
    hideNewSessionError();
    try {
      const next = await api.session_create(
        newSessionName.value.trim() || null,
        Number(personaRaw),
        worldbookRaw ? Number(worldbookRaw) : null
      );
      if (next) {
        applyAiState(next);
        const sessions = aiState.sessions;
        if (sessions.length) {
          activeAiSessionId = sessions[sessions.length - 1].id;
          aiSessionSelect.value = String(activeAiSessionId);
          renderAiSessionMeta();
        }
      }
      closeModal(newSessionModal);
      hideAiError();
    } catch (err) {
      showNewSessionError(errText(err));
    } finally {
      aiBusy = false;
      newSessionCreate.disabled = !aiState.personas.length;
    }
  });

  aiSessionSelect.addEventListener("change", () => {
    activeAiSessionId = aiSessionSelect.value ? Number(aiSessionSelect.value) : null;
    renderAiSessionMeta();
  });

  aiRenameSessionBtn.addEventListener("click", () => {
    const session = activeAiSession();
    if (!session) return;
    hideRenameError();
    renameSessionInput.value = session.name;
    openModal(renameSessionModal, renameSessionInput);
  });

  renameSessionSave.addEventListener("click", async () => {
    const session = activeAiSession();
    if (!api || aiBusy || !session) return;
    const name = renameSessionInput.value.trim();
    if (!name) {
      showRenameError("会话名称不能为空。");
      return;
    }
    aiBusy = true;
    renameSessionSave.disabled = true;
    hideRenameError();
    try {
      const next = await api.session_rename(session.id, name);
      if (next) applyAiState(next);
      closeModal(renameSessionModal);
    } catch (err) {
      showRenameError(errText(err));
    } finally {
      aiBusy = false;
      renameSessionSave.disabled = false;
    }
  });

  aiDeleteSessionBtn.addEventListener("click", () => {
    const session = activeAiSession();
    if (!session || !api || aiBusy) return;
    askConfirm(
      "删除会话",
      `确定删除会话「${session.name}」吗？该会话的消息与记忆表数据将一并删除。`,
      async () => {
        if (!api || aiBusy) return;
        aiBusy = true;
        try {
          const next = await api.session_delete(session.id);
          if (next) applyAiState(next);
          hideAiError();
        } catch (err) {
          showAiError(errText(err));
        } finally {
          aiBusy = false;
        }
      }
    );
  });

  confirmOk.addEventListener("click", async () => {
    const action = confirmAction;
    closeConfirm();
    if (action) await action();
  });
  confirmCancel.addEventListener("click", closeConfirm);
  aiSettingsClose.addEventListener("click", () => closeModal(aiSettingsModal));
  newSessionClose.addEventListener("click", () => closeModal(newSessionModal));
  newSessionCancel.addEventListener("click", () => closeModal(newSessionModal));
  renameSessionClose.addEventListener("click", () => closeModal(renameSessionModal));
  renameSessionCancel.addEventListener("click", () => closeModal(renameSessionModal));

  [aiSettingsModal, newSessionModal, renameSessionModal, confirmModal].forEach((modal) => {
    modal.addEventListener("mousedown", (event) => {
      if (event.target !== modal) return;
      if (modal === confirmModal) closeConfirm();
      else closeModal(modal);
    });
  });

  document.addEventListener("keydown", (event) => {
    if (event.key !== "Escape") return;
    if (!confirmModal.hidden) {
      closeConfirm();
    } else if (!renameSessionModal.hidden) {
      closeModal(renameSessionModal);
    } else if (!newSessionModal.hidden) {
      closeModal(newSessionModal);
    } else if (!aiSettingsModal.hidden) {
      closeModal(aiSettingsModal);
    }
  });

  async function send(fn) {
    if (!api) return;
    try {
      const next = await fn();
      if (next) applyState(next);
    } catch (err) {
      console.error(err);
    }
  }

  function applyState(s) {
    state = s;

    let tone = "disconnected";
    let label = "未连接";
    if (s.phase === "connecting") {
      tone = "connecting";
      label = "正在连接…";
    } else if (s.phase === "connected") {
      tone = "connected";
      const parts = ["已连接"];
      if (s.battery !== null && s.battery !== undefined) {
        parts.push(`${s.battery}%`);
      }
      if (s.running !== null && s.running !== undefined) {
        parts.push(s.running ? "运行中" : "已停止");
      }
      label = parts.join(" · ");
    } else if (s.error) {
      tone = "error";
      label = "连接失败";
    }
    statusPill.dataset.tone = tone;
    statusText.textContent = label;
    statusPill.title = label;

    if (s.phase === "disconnected" && s.error) {
      connError.textContent = s.error;
      connAlert.hidden = false;
    } else {
      connAlert.hidden = true;
    }

    const connected = s.phase === "connected";
    const soundOn = Boolean(s.sound_on);
    const wave = s.wave || EMPTY_WAVE;
    const waveActive = Boolean(wave.active);
    const manualEnabled = connected && !soundOn && !waveActive;
    tabWave.classList.toggle("is-running", waveActive);
    tabSound.classList.toggle("is-running", soundOn);

    levelSlider.disabled = !manualEnabled;
    applyBtn.disabled = !manualEnabled;
    heatToggle.disabled = !manualEnabled;
    for (const btn of modeButtons) {
      btn.disabled = !manualEnabled;
    }
    stopBtn.disabled = !connected;

    if (!soundBusy) {
      soundToggle.checked = soundOn;
      soundToggle.disabled = waveActive;
    }
    deviceName.textContent = soundOn
      ? s.device || "正在打开音频源…"
      : "系统默认扬声器";

    if (soundOn && s.sound_running) {
      volValue.textContent = s.db <= -70 ? "静音" : `${Number(s.db).toFixed(1)} dB`;
      outValue.textContent = `${s.level} / 50`;
    } else {
      volValue.textContent = "—";
      outValue.textContent = "—";
    }
    const level = soundOn && s.sound_running ? Number(s.level) : 0;
    meterFill.style.width = `${(Math.max(0, Math.min(50, level)) / 50) * 100}%`;
    meter.setAttribute("aria-valuenow", String(level));

    if (s.sound_error) {
      soundError.textContent = s.sound_error;
      soundAlert.hidden = false;
    } else {
      soundAlert.hidden = true;
    }

    // 接口服务
    const service = s.service || EMPTY_SERVICE;
    if (!serviceFormInit && service.key) {
      servicePort.value = String(service.port);
      serviceKey.value = service.key;
      serviceFormInit = true;
    }
    const serviceEnabled = Boolean(service.enabled);
    tabService.classList.toggle("is-running", serviceEnabled);
    if (!serviceBusy) {
      serviceToggle.checked = serviceEnabled;
      serviceToggle.disabled = false;
    }
    servicePort.disabled = serviceEnabled;
    serviceKey.disabled = serviceEnabled;
    genKeyBtn.disabled = serviceEnabled;
    serviceLive.hidden = !serviceEnabled;
    if (serviceEnabled) {
      const url =
        service.urls && service.urls.length
          ? service.urls[0]
          : `http://127.0.0.1:${service.port}`;
      serviceUrl.textContent = url;
    }
    const serviceMessage = serviceLocalError || service.error || "";
    serviceAlert.hidden = !serviceMessage;
    serviceError.textContent = serviceMessage;

    // 波形区域
    const rows = waveStepsEl.querySelectorAll(".step-row");
    rows.forEach((row, i) => {
      row.classList.toggle("is-active", waveActive && wave.index - 1 === i);
      for (const input of row.querySelectorAll("input")) {
        input.disabled = waveActive;
      }
      const remove = row.querySelector(".remove-step");
      if (remove) {
        remove.disabled = waveActive || waveSteps.length <= 1;
      }
    });
    waveLoop.disabled = waveActive;
    addStepBtn.disabled = waveActive;
    if (waveBusy) {
      wavePlayBtn.disabled = true;
    } else if (waveActive) {
      wavePlayBtn.disabled = !connected;
      wavePlayBtn.textContent = "停止播放";
      wavePlayBtn.classList.remove("btn-primary");
    } else {
      wavePlayBtn.disabled = !connected || soundOn;
      wavePlayBtn.textContent = "播放波形";
      wavePlayBtn.classList.add("btn-primary");
    }
    if (waveActive) {
      const prefix = wave.loop ? "循环 · " : "";
      const remaining = Math.max(0, Number(wave.remaining) || 0);
      waveStatus.textContent = `${prefix}第 ${wave.index} / ${wave.total} 步 · ${Math.round(
        wave.strength
      )}% · 剩余 ${remaining.toFixed(1)} 秒`;
      waveStatus.classList.add("is-active");
    } else {
      waveStatus.textContent = "未播放";
      waveStatus.classList.remove("is-active");
    }
  }

  async function poll() {
    if (!ready || !api) return;
    try {
      const next = await api.get_state();
      if (next) applyState(next);
    } catch (err) {
      console.error(err);
    }
  }

  function tauriApi() {
    if (!window.__TAURI__ || !window.__TAURI__.core) return null;
    const invoke = window.__TAURI__.core.invoke;
    return {
      get_state: () => invoke("get_state"),
      vibrate: (level) => invoke("vibrate", { level }),
      stop: () => invoke("stop"),
      set_mode: (mode) => invoke("set_mode", { mode }),
      set_heat: (on) => invoke("set_heat", { on }),
      reconnect: () => invoke("reconnect"),
      set_sound: (on) => invoke("set_sound", { on }),
      set_sensitivity: (value) => invoke("set_sensitivity", { value }),
      start_wave: (steps, loop) => invoke("start_wave", { steps, loopFlag: loop }),
      stop_wave: () => invoke("stop_wave"),
      set_service: (enabled, port, apiKey) =>
        invoke("set_service", { enabled, port, apiKey }),
      ai_get_state: () => invoke("ai_get_state"),
      ai_set_main_model: (baseUrl, model, apiKey) =>
        invoke("ai_set_main_model", { baseUrl, model, apiKey }),
      persona_create: (name, content) => invoke("persona_create", { name, content }),
      persona_update: (id, name, content) =>
        invoke("persona_update", { id, name, content }),
      persona_delete: (id) => invoke("persona_delete", { id }),
      worldbook_create: (name, content) =>
        invoke("worldbook_create", { name, content }),
      worldbook_update: (id, name, content) =>
        invoke("worldbook_update", { id, name, content }),
      worldbook_delete: (id) => invoke("worldbook_delete", { id }),
      session_create: (name, personaId, worldbookId) =>
        invoke("session_create", { name, personaId, worldbookId }),
      session_rename: (id, name) => invoke("session_rename", { id, name }),
      session_delete: (id) => invoke("session_delete", { id }),
    };
  }

  function init() {
    if (ready) return;
    const bridge = tauriApi();
    if (!bridge) return;
    ready = true;
    api = bridge;
    applyState(state);
    poll();
    refreshAi();
    setInterval(poll, 100);
  }

  paintRange(levelSlider, "level");
  paintRange(sensSlider, "sens");
  renderWaveSteps();
  init();
  const bridgeWait = setInterval(() => {
    if (ready) {
      clearInterval(bridgeWait);
    } else {
      init();
    }
  }, 50);
})();
