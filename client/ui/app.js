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
  const serviceHttpToggle = $("serviceHttpToggle");
  const serviceMcpToggle = $("serviceMcpToggle");
  const servicePort = $("servicePort");
  const serviceKey = $("serviceKey");
  const genKeyBtn = $("genKeyBtn");
  const serviceLive = $("serviceLive");
  const serviceUrl = $("serviceUrl");
  const serviceMcpUrl = $("serviceMcpUrl");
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

  const aiMemoryBtn = $("aiMemoryBtn");
  const aiSettingsBtn = $("aiSettingsBtn");
  const aiSessionSelect = $("aiSessionSelect");
  const aiNewSessionBtn = $("aiNewSessionBtn");
  const aiSessionMeta = $("aiSessionMeta");
  const aiPersonaChip = $("aiPersonaChip");
  const aiWorldbookChip = $("aiWorldbookChip");
  const aiRenameSessionBtn = $("aiRenameSessionBtn");
  const aiDeleteSessionBtn = $("aiDeleteSessionBtn");
  const aiPlaceholder = $("aiPlaceholder");
  const aiPlaceholderTitle = $("aiPlaceholderTitle");
  const aiPlaceholderDesc = $("aiPlaceholderDesc");
  const aiChat = $("aiChat");
  const aiMessages = $("aiMessages");
  const aiComposer = $("aiComposer");
  const aiInput = $("aiInput");
  const aiSendBtn = $("aiSendBtn");
  const aiStopBtn = $("aiStopBtn");
  const aiRegenerateBtn = $("aiRegenerateBtn");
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
  const aiMemoryBaseUrl = $("aiMemoryBaseUrl");
  const aiMemoryModel = $("aiMemoryModel");
  const aiMemoryApiKey = $("aiMemoryApiKey");
  const aiMemoryCopyBtn = $("aiMemoryCopyBtn");
  const aiMemorySaveBtn = $("aiMemorySaveBtn");
  const aiMemorySaved = $("aiMemorySaved");
  const aiMemoryBar = $("aiMemoryBar");
  const aiMemoryUpdateBtn = $("aiMemoryUpdateBtn");
  const aiMemoryUpdateStatus = $("aiMemoryUpdateStatus");
  const aiMemoryRetryBtn = $("aiMemoryRetryBtn");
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
  const aiSkill = $("aiSkill");
  const aiSkillSaveBtn = $("aiSkillSaveBtn");
  const aiSkillSaved = $("aiSkillSaved");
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
    http_enabled: false,
    mcp_enabled: false,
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
    memory_model: { base_url: "", model: "", api_key: "" },
    skill: "",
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
  let aiMessagesList = [];
  let aiMessagesToken = 0;
  let aiGenerating = false;
  let aiGeneratingSessionId = null;
  let aiCurrentRequestId = null;
  let aiRequestSeq = 0;
  let aiStreamContent = "";
  let aiStreamBubble = null;
  let aiEventReady = null;
  let aiEventListening = false;
  let aiMemoryBusy = false;
  let aiMemorySessionId = null;
  let aiMemoryRequestId = null;
  const aiMemoryStatusBySession = new Map();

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
  function serviceCheckboxesFromState() {
    const service = state.service || EMPTY_SERVICE;
    const httpEnabled =
      service.http_enabled !== undefined
        ? Boolean(service.http_enabled)
        : Boolean(service.enabled);
    return { http: httpEnabled, mcp: Boolean(service.mcp_enabled) };
  }

  async function applyServiceSwitches() {
    if (!api || serviceBusy) return;
    const wantHttp = serviceHttpToggle.checked;
    const wantMcp = serviceMcpToggle.checked;
    const want = wantHttp || wantMcp;
    const portRaw = servicePort.value.trim();
    const port = /^\d+$/.test(portRaw) ? Number(portRaw) : NaN;
    const key = serviceKey.value;
    serviceLocalError = "";
    const restore = () => {
      const current = serviceCheckboxesFromState();
      serviceHttpToggle.checked = current.http;
      serviceMcpToggle.checked = current.mcp;
    };
    if (want) {
      if (!Number.isInteger(port) || port < 1 || port > 65535) {
        serviceLocalError = "端口需为 1–65535 的整数。";
        restore();
        applyState(state);
        return;
      }
      if (key.length < 8) {
        serviceLocalError = "鉴权密钥至少需要 8 个字符。";
        restore();
        applyState(state);
        return;
      }
      if (/\s/.test(key)) {
        serviceLocalError = "鉴权密钥不能包含空白字符。";
        restore();
        applyState(state);
        return;
      }
    }
    serviceBusy = true;
    serviceHttpToggle.disabled = true;
    serviceMcpToggle.disabled = true;
    try {
      const portArg = Number.isInteger(port) ? port : null;
      const next = await api.set_service(wantHttp, wantMcp, portArg, key);
      if (next) applyState(next);
    } catch (err) {
      serviceLocalError = errText(err);
    } finally {
      serviceBusy = false;
      applyState(state);
    }
  }
  serviceHttpToggle.addEventListener("change", applyServiceSwitches);
  serviceMcpToggle.addEventListener("change", applyServiceSwitches);

  function normalizeAiState(raw) {
    const mm = (raw && raw.main_model) || {};
    const mem = (raw && raw.memory_model) || {};
    const list = (value) => (Array.isArray(value) ? value : []);
    return {
      main_model: {
        base_url: typeof mm.base_url === "string" ? mm.base_url : "",
        model: typeof mm.model === "string" ? mm.model : "",
        api_key: typeof mm.api_key === "string" ? mm.api_key : "",
      },
      memory_model: {
        base_url: typeof mem.base_url === "string" ? mem.base_url : "",
        model: typeof mem.model === "string" ? mem.model : "",
        api_key: typeof mem.api_key === "string" ? mem.api_key : "",
      },
      skill: typeof (raw && raw.skill) === "string" ? raw.skill : "",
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

  function escapeHtml(value) {
    return String(value == null ? "" : value)
      .replace(/&/g, "&amp;")
      .replace(/</g, "&lt;")
      .replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;")
      .replace(/'/g, "&#39;");
  }

  function renderInline(escaped) {
    const codes = [];
    let text = String(escaped).replace(/`([^`\n]+)`/g, (_, code) => {
      codes.push(code);
      return `\u0001${codes.length - 1}\u0001`;
    });
    text = text.replace(
      /\[([^\]\n]+)\]\((https?:\/\/[^\s)]+)\)/g,
      (_, label, url) =>
        `<a href="${url}" target="_blank" rel="noopener noreferrer">${label}</a>`
    );
    text = text.replace(/\*\*([^\n*]+)\*\*/g, "<strong>$1</strong>");
    text = text.replace(/(^|[^*])\*([^*\n]+)\*/g, "$1<em>$2</em>");
    text = text.replace(/(^|[^A-Za-z0-9_])_([^_\n]+)_/g, "$1<em>$2</em>");
    text = text.replace(/\u0001(\d+)\u0001/g, (_, index) => `<code>${codes[Number(index)]}</code>`);
    return text;
  }

  function renderTextBlock(text) {
    if (!text) return "";
    const lines = text.split("\n");
    let html = "";
    let listTag = null;
    let paragraph = [];
    const flushParagraph = () => {
      if (!paragraph.length) return;
      html += `<p>${paragraph.map(renderInline).join("<br>")}</p>`;
      paragraph = [];
    };
    const closeList = () => {
      if (!listTag) return;
      html += `</${listTag}>`;
      listTag = null;
    };
    lines.forEach((line) => {
      const unordered = line.match(/^\s*[-*+]\s+(.*)$/);
      const ordered = line.match(/^\s*\d+[.)]\s+(.*)$/);
      if (unordered || ordered) {
        flushParagraph();
        const tag = unordered ? "ul" : "ol";
        if (listTag !== tag) {
          closeList();
          html += `<${tag}>`;
          listTag = tag;
        }
        html += `<li>${renderInline(escapeHtml((unordered || ordered)[1]))}</li>`;
        return;
      }
      if (line.trim() === "") {
        flushParagraph();
        closeList();
        return;
      }
      closeList();
      paragraph.push(renderInline(escapeHtml(line)));
    });
    flushParagraph();
    closeList();
    return html;
  }

  // 先转义原始 HTML，再做有限的 Markdown 替换；永远不会把未经转义的模型文本写入 innerHTML。
  function renderMarkdown(text) {
    const source = String(text == null ? "" : text)
      .replace(/\r\n?/g, "\n")
      .replace(/[\u0001\u0002]/g, "");
    const segments = source.split("```");
    let html = "";
    segments.forEach((segment, index) => {
      if (index % 2 === 1) {
        let code = segment;
        const firstNewline = code.indexOf("\n");
        if (firstNewline >= 0) {
          // 开围栏后第一行是语言标记（或空行），不进入代码内容。
          code = code.slice(firstNewline + 1);
        }
        html += `<pre><code>${escapeHtml(code)}</code></pre>`;
        return;
      }
      html += renderTextBlock(segment);
    });
    return html;
  }

  function scrollAiToBottom() {
    aiMessages.scrollTop = aiMessages.scrollHeight;
  }

  async function copyText(text, button) {
    let ok = false;
    try {
      if (navigator.clipboard && navigator.clipboard.writeText) {
        await navigator.clipboard.writeText(text);
        ok = true;
      }
    } catch (err) {
      ok = false;
    }
    if (!ok) {
      try {
        const helper = document.createElement("textarea");
        helper.value = text;
        helper.setAttribute("readonly", "");
        helper.style.position = "fixed";
        helper.style.opacity = "0";
        document.body.appendChild(helper);
        helper.select();
        ok = document.execCommand("copy");
        helper.remove();
      } catch (err) {
        ok = false;
      }
    }
    button.textContent = ok ? "已复制" : "复制失败";
    setTimeout(() => {
      if (button.isConnected) button.textContent = "复制";
    }, 1200);
    if (!ok) console.error("复制失败");
  }

  function createMessageNode(message, options = {}) {
    const role = message.role === "user" ? "user" : "assistant";
    const row = document.createElement("div");
    row.className = `ai-msg ${role}`;
    if (message.id != null) row.dataset.id = String(message.id);
    if (options.streaming) row.classList.add("is-streaming");
    const col = document.createElement("div");
    col.className = "ai-bubble-col";
    const bubble = document.createElement("div");
    bubble.className = "ai-bubble";
    const initialContent = typeof message.content === "string" ? message.content : "";
    bubble.innerHTML = renderMarkdown(initialContent);
    const actions = document.createElement("div");
    actions.className = "ai-msg-actions";
    const copyBtn = document.createElement("button");
    copyBtn.type = "button";
    copyBtn.className = "ai-copy-btn";
    copyBtn.textContent = "复制";
    copyBtn.setAttribute("aria-label", role === "user" ? "复制我的消息" : "复制 AI 消息");
    copyBtn.addEventListener("click", () => {
      const content = options.getContent ? options.getContent() : initialContent;
      copyText(content, copyBtn);
    });
    actions.appendChild(copyBtn);
    col.append(bubble, actions);
    row.appendChild(col);
    return { row, bubble, copyBtn };
  }

  function renderAiMessages(messages, emptyText) {
    aiMessagesList = Array.isArray(messages) ? messages.slice() : [];
    aiMessages.replaceChildren();
    if (!aiMessagesList.length) {
      const empty = document.createElement("p");
      empty.className = "ai-chat-empty";
      empty.textContent = emptyText || "还没有消息，发送第一条消息开始角色扮演。";
      aiMessages.appendChild(empty);
    } else {
      aiMessagesList.forEach((message) => {
        aiMessages.appendChild(createMessageNode(message).row);
      });
    }
    scrollAiToBottom();
    updateChatControls();
  }

  function createLocalMessage(role, content, options = {}) {
    const empty = aiMessages.querySelector(".ai-chat-empty");
    if (empty) empty.remove();
    const node = createMessageNode({ role, content }, options);
    aiMessages.appendChild(node.row);
    scrollAiToBottom();
    return node;
  }

  function canRegenerate() {
    const last = aiMessagesList[aiMessagesList.length - 1];
    return Boolean(last && last.role === "assistant");
  }

  function setAiMemoryStatus(sessionId, next) {
    if (sessionId == null) return;
    aiMemoryStatusBySession.set(String(sessionId), next);
  }

  function formatMemorySummary(result) {
    if (!result || typeof result !== "object") return "记忆表更新成功";
    const rounds = Number(result.rounds) || 0;
    const inserted = Number(result.inserted) || 0;
    const updated = Number(result.updated) || 0;
    const deleted = Number(result.deleted) || 0;
    return `记忆表更新成功：${rounds} 轮工具调用，新增 ${inserted} 行，更新 ${updated} 行，删除 ${deleted} 行`;
  }

  function updateMemoryControls() {
    const session = activeAiSession();
    const hasSession = Boolean(session);
    aiMemoryBar.hidden = !hasSession;
    if (!hasSession) {
      aiMemoryUpdateBtn.disabled = true;
      aiMemoryUpdateBtn.textContent = "立即更新记忆表";
      aiMemoryUpdateStatus.textContent = "";
      aiMemoryUpdateStatus.dataset.tone = "";
      aiMemoryRetryBtn.hidden = true;
      return;
    }
    const sessionKey = String(session.id);
    const busyHere =
      aiMemoryBusy && aiMemorySessionId != null && String(aiMemorySessionId) === sessionKey;
    aiMemoryUpdateBtn.disabled = !aiReady || aiMemoryBusy;
    aiMemoryUpdateBtn.textContent = busyHere ? "正在更新记忆表…" : "立即更新记忆表";
    let status = aiMemoryStatusBySession.get(sessionKey);
    if (aiMemoryBusy && !busyHere) {
      status = { tone: "busy", text: "其他会话正在更新记忆表…", retry: false };
    }
    aiMemoryUpdateStatus.dataset.tone = status ? status.tone : "";
    aiMemoryUpdateStatus.textContent = status ? status.text : "";
    aiMemoryRetryBtn.hidden = !(status && status.retry && !aiMemoryBusy);
    aiMemoryRetryBtn.disabled = !aiReady || aiMemoryBusy;
  }

  function updateChatControls() {
    const session = activeAiSession();
    const hasSession = Boolean(session);
    const generatingHere =
      Boolean(aiGenerating) &&
      session != null &&
      (aiGeneratingSessionId == null ||
        String(aiGeneratingSessionId) === String(session.id));
    aiInput.disabled = !aiReady || !hasSession;
    aiSendBtn.disabled = !aiReady || !hasSession || generatingHere;
    aiStopBtn.hidden = !generatingHere;
    aiStopBtn.disabled = !generatingHere;
    aiRegenerateBtn.hidden = !hasSession;
    aiRegenerateBtn.disabled = !aiReady || !hasSession || generatingHere || !canRegenerate();
    updateMemoryControls();
  }

  function aiClearGenerationState() {
    aiGenerating = false;
    aiGeneratingSessionId = null;
    aiCurrentRequestId = null;
    aiStreamContent = "";
    aiStreamBubble = null;
  }

  async function loadAiMessages() {
    if (!api) return;
    const session = activeAiSession();
    const token = ++aiMessagesToken;
    if (!session) {
      aiMessagesList = [];
      aiMessages.replaceChildren();
      updateChatControls();
      return;
    }
    const sessionId = session.id;
    try {
      const snapshot = await api.ai_messages(sessionId);
      if (token !== aiMessagesToken || String(activeAiSessionId) !== String(sessionId)) return;
      renderAiMessages(snapshot && snapshot.messages);
    } catch (err) {
      if (token !== aiMessagesToken || String(activeAiSessionId) !== String(sessionId)) return;
      showAiError(errText(err));
      renderAiMessages([]);
    }
  }

  function nextAiRequestId() {
    aiRequestSeq += 1;
    return `ai-${Date.now().toString(36)}-${aiRequestSeq}`;
  }

  function handleMemoryUpdateEvent(payload) {
    const sessionId = payload.session_id;
    if (sessionId == null) return;
    if (payload.type === "memory_update_started") {
      setAiMemoryStatus(sessionId, { tone: "busy", text: "正在更新记忆表…", retry: false });
    } else if (payload.type === "memory_update_succeeded") {
      setAiMemoryStatus(sessionId, {
        tone: "ok",
        text: formatMemorySummary(payload),
        retry: false,
      });
      if (aiMemoryBusy && payload.request_id === aiMemoryRequestId) {
        aiMemoryBusy = false;
        aiMemorySessionId = null;
        aiMemoryRequestId = null;
      }
    } else if (payload.type === "memory_update_failed") {
      setAiMemoryStatus(sessionId, {
        tone: "error",
        text: `记忆表更新失败：${payload.message || "未知错误"}`,
        retry: true,
      });
      if (aiMemoryBusy && payload.request_id === aiMemoryRequestId) {
        aiMemoryBusy = false;
        aiMemorySessionId = null;
        aiMemoryRequestId = null;
      }
    }
    updateChatControls();
  }

  function handleAiEvent(payload) {
    if (!payload || typeof payload !== "object") return;
    if (
      typeof payload.type === "string" &&
      payload.type.startsWith("memory_update_")
    ) {
      handleMemoryUpdateEvent(payload);
      return;
    }
    if (payload.type !== "delta") return;
    if (!aiGenerating || aiCurrentRequestId == null || !aiStreamBubble) return;
    if (String(payload.session_id) !== String(activeAiSessionId)) return;
    if (String(payload.session_id) !== String(aiGeneratingSessionId)) return;
    if (payload.request_id !== aiCurrentRequestId) return;
    if (typeof payload.content !== "string") return;
    aiStreamContent += payload.content;
    aiStreamBubble.innerHTML = renderMarkdown(aiStreamContent);
    scrollAiToBottom();
  }

  function ensureAiEvents() {
    if (!aiEventReady && window.__TAURI__ && window.__TAURI__.event) {
      aiEventReady = window.__TAURI__.event
        .listen("ai_event", (event) => handleAiEvent(event && event.payload))
        .catch((err) => {
          console.error(err);
          aiEventReady = null;
          return null;
        });
    }
    return aiEventReady || Promise.resolve();
  }

  async function updateAiMemory() {
    if (!api || aiMemoryBusy) return;
    const session = activeAiSession();
    if (!session) return;
    hideAiError();
    const requestId = `mem-${Date.now().toString(36)}-${++aiRequestSeq}`;
    await ensureAiEvents();
    if (aiMemoryBusy) return;
    const current = activeAiSession();
    if (!current || String(current.id) !== String(session.id)) return;
    aiMemoryBusy = true;
    aiMemorySessionId = session.id;
    aiMemoryRequestId = requestId;
    setAiMemoryStatus(session.id, { tone: "busy", text: "正在更新记忆表…", retry: false });
    updateChatControls();
    try {
      const result = await api.ai_update_memory(session.id, requestId);
      if (aiMemoryRequestId === requestId) {
        setAiMemoryStatus(session.id, {
          tone: "ok",
          text: formatMemorySummary(result),
          retry: false,
        });
        aiMemoryBusy = false;
        aiMemorySessionId = null;
        aiMemoryRequestId = null;
      }
    } catch (err) {
      if (aiMemoryRequestId === requestId) {
        setAiMemoryStatus(session.id, {
          tone: "error",
          text: `记忆表更新失败：${errText(err)}`,
          retry: true,
        });
        aiMemoryBusy = false;
        aiMemorySessionId = null;
        aiMemoryRequestId = null;
      }
    } finally {
      updateChatControls();
    }
  }

  async function sendAiMessage() {
    if (!api || aiGenerating) return;
    const session = activeAiSession();
    if (!session) return;
    const raw = aiInput.value;
    const text = raw.trim();
    if (!text) return;
    hideAiError();
    const requestId = nextAiRequestId();
    await ensureAiEvents();
    const current = activeAiSession();
    if (!current || String(current.id) !== String(session.id) || aiGenerating) return;

    aiGenerating = true;
    aiGeneratingSessionId = session.id;
    aiCurrentRequestId = requestId;
    aiStreamContent = "";
    aiInput.value = "";
    createLocalMessage("user", text);
    const streamNode = createLocalMessage("assistant", "", {
      streaming: true,
      getContent: () => aiStreamContent,
    });
    aiStreamBubble = streamNode.bubble;
    updateChatControls();

    try {
      const snapshot = await api.ai_send(session.id, text, requestId);
      if (aiCurrentRequestId !== requestId) return;
      aiClearGenerationState();
      if (snapshot && String(snapshot.session_id) === String(activeAiSessionId)) {
        renderAiMessages(snapshot.messages);
      } else if (String(activeAiSessionId) === String(session.id)) {
        await loadAiMessages();
      } else {
        updateChatControls();
      }
    } catch (err) {
      if (aiCurrentRequestId !== requestId) return;
      aiClearGenerationState();
      showAiError(errText(err));
      if (String(activeAiSessionId) === String(session.id)) {
        aiInput.value = raw;
        await loadAiMessages();
      }
      updateChatControls();
    }
  }

  async function regenerateAiMessage() {
    if (!api || aiGenerating) return;
    const session = activeAiSession();
    if (!session || !canRegenerate()) return;
    hideAiError();
    const requestId = nextAiRequestId();
    await ensureAiEvents();
    const current = activeAiSession();
    if (!current || String(current.id) !== String(session.id) || aiGenerating) return;

    const last = aiMessagesList[aiMessagesList.length - 1];
    const rows = aiMessages.querySelectorAll(".ai-msg");
    const lastRow = rows[rows.length - 1];
    if (lastRow && last && lastRow.dataset.id === String(last.id)) lastRow.remove();

    aiGenerating = true;
    aiGeneratingSessionId = session.id;
    aiCurrentRequestId = requestId;
    aiStreamContent = "";
    const streamNode = createLocalMessage("assistant", "", {
      streaming: true,
      getContent: () => aiStreamContent,
    });
    aiStreamBubble = streamNode.bubble;
    updateChatControls();

    try {
      const snapshot = await api.ai_regenerate(session.id, requestId);
      if (aiCurrentRequestId !== requestId) return;
      aiClearGenerationState();
      if (snapshot && String(snapshot.session_id) === String(activeAiSessionId)) {
        renderAiMessages(snapshot.messages);
      } else if (String(activeAiSessionId) === String(session.id)) {
        await loadAiMessages();
      } else {
        updateChatControls();
      }
    } catch (err) {
      if (aiCurrentRequestId !== requestId) return;
      aiClearGenerationState();
      showAiError(errText(err));
      if (String(activeAiSessionId) === String(session.id)) {
        await loadAiMessages();
      }
      updateChatControls();
    }
  }

  async function stopAiGeneration() {
    if (!api || !aiGenerating) return;
    const sessionId = aiGeneratingSessionId != null ? aiGeneratingSessionId : activeAiSessionId;
    if (sessionId == null) return;
    aiStopBtn.disabled = true;
    try {
      await api.ai_stop(sessionId);
    } catch (err) {
      showAiError(errText(err));
    }
  }

  function renderAiSessionMeta() {
    const session = activeAiSession();
    if (!session) {
      aiSessionMeta.hidden = true;
      aiPlaceholder.hidden = false;
      aiChat.hidden = true;
      aiComposer.hidden = true;
      aiPlaceholderTitle.textContent = "还没有会话";
      aiPlaceholderDesc.textContent = "先在设置中配置主模型并添加人设，然后新建会话。";
      aiRenameSessionBtn.disabled = true;
      aiDeleteSessionBtn.disabled = true;
      aiMemoryBtn.disabled = true;
      updateChatControls();
      return;
    }
    aiSessionMeta.hidden = false;
    aiPlaceholder.hidden = true;
    aiChat.hidden = false;
    aiComposer.hidden = false;
    aiPersonaChip.textContent = `人设：${session.persona_name}`;
    aiPersonaChip.title = session.persona_name || "";
    aiWorldbookChip.textContent = session.worldbook_name
      ? `世界书：${session.worldbook_name}`
      : "无世界书";
    aiWorldbookChip.title = session.worldbook_name || "";
    aiRenameSessionBtn.disabled = false;
    aiDeleteSessionBtn.disabled = false;
    aiMemoryBtn.disabled = !aiReady;
    updateChatControls();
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
    const previousActive = activeAiSessionId;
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
    aiMemoryBtn.disabled = !aiReady || activeAiSessionId == null;
    const sessionChanged =
      (previousActive == null) !== (activeAiSessionId == null) ||
      (previousActive != null &&
        activeAiSessionId != null &&
        String(previousActive) !== String(activeAiSessionId));
    if (sessionChanged) {
      if (aiGenerating) {
        const oldSessionId = aiGeneratingSessionId;
        aiClearGenerationState();
        if (oldSessionId != null && api) {
          api.ai_stop(oldSessionId).catch(() => {});
        }
      }
      updateChatControls();
      if (aiReady) loadAiMessages();
    } else {
      updateChatControls();
    }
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

  function fillMemoryModelForm() {
    aiMemoryBaseUrl.value = aiState.memory_model.base_url || "";
    aiMemoryModel.value = aiState.memory_model.model || "";
    aiMemoryApiKey.value = aiState.memory_model.api_key || "";
    aiMemorySaved.hidden = true;
  }

  function fillSkillForm() {
    aiSkill.value = aiState.skill || "";
    aiSkillSaved.hidden = true;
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

  aiMemoryBtn.addEventListener("click", async () => {
    if (!api || activeAiSessionId == null) return;
    try {
      hideAiError();
      await api.memory_open_window(Number(activeAiSessionId));
    } catch (err) {
      showAiError(errText(err));
    }
  });

  aiSettingsBtn.addEventListener("click", () => {
    if (!api) return;
    fillMainModelForm();
    fillMemoryModelForm();
    fillSkillForm();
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

  [aiMemoryBaseUrl, aiMemoryModel, aiMemoryApiKey].forEach((input) => {
    input.addEventListener("input", () => {
      aiMemorySaved.hidden = true;
      hideAiSettingsError();
    });
  });

  aiMemorySaveBtn.addEventListener("click", async () => {
    if (!api || aiBusy) return;
    aiBusy = true;
    aiMemorySaveBtn.disabled = true;
    hideAiSettingsError();
    try {
      const next = await api.ai_set_memory_model(
        aiMemoryBaseUrl.value,
        aiMemoryModel.value,
        aiMemoryApiKey.value
      );
      if (next) applyAiState(next);
      fillMemoryModelForm();
      aiMemorySaved.hidden = false;
    } catch (err) {
      showAiSettingsError(errText(err));
    } finally {
      aiBusy = false;
      aiMemorySaveBtn.disabled = false;
    }
  });

  aiMemoryCopyBtn.addEventListener("click", async () => {
    if (!api || aiBusy) return;
    aiBusy = true;
    aiMemoryCopyBtn.disabled = true;
    hideAiSettingsError();
    try {
      const next = await api.ai_copy_main_model_to_memory();
      if (next) applyAiState(next);
      fillMemoryModelForm();
      aiMemorySaved.hidden = false;
    } catch (err) {
      showAiSettingsError(errText(err));
    } finally {
      aiBusy = false;
      aiMemoryCopyBtn.disabled = false;
    }
  });

  aiSkill.addEventListener("input", () => {
    aiSkillSaved.hidden = true;
    hideAiSettingsError();
  });

  aiSkillSaveBtn.addEventListener("click", async () => {
    if (!api || aiBusy) return;
    const skill = aiSkill.value.trim();
    if (!skill) {
      showAiSettingsError("控制规则不能为空。");
      return;
    }
    aiBusy = true;
    aiSkillSaveBtn.disabled = true;
    hideAiSettingsError();
    try {
      const next = await api.ai_set_skill(skill);
      if (next) applyAiState(next);
      aiSkill.value = aiState.skill || "";
      aiSkillSaved.hidden = false;
    } catch (err) {
      showAiSettingsError(errText(err));
    } finally {
      aiBusy = false;
      aiSkillSaveBtn.disabled = false;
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
          const newestId = sessions[sessions.length - 1].id;
          if (String(activeAiSessionId) !== String(newestId)) {
            activeAiSessionId = newestId;
            aiSessionSelect.value = String(newestId);
            renderAiSessionMeta();
            await loadAiMessages();
          } else {
            aiSessionSelect.value = String(newestId);
          }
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
    const nextId = aiSessionSelect.value ? Number(aiSessionSelect.value) : null;
    const changed = String(nextId) !== String(activeAiSessionId);
    activeAiSessionId = nextId;
    renderAiSessionMeta();
    if (!changed) return;
    if (aiGenerating) {
      const oldSessionId = aiGeneratingSessionId;
      aiClearGenerationState();
      if (oldSessionId != null && api) {
        api.ai_stop(oldSessionId).catch(() => {});
      }
      renderAiSessionMeta();
    }
    hideAiError();
    loadAiMessages();
  });

  aiSendBtn.addEventListener("click", () => {
    sendAiMessage();
  });
  aiRegenerateBtn.addEventListener("click", () => {
    regenerateAiMessage();
  });
  aiStopBtn.addEventListener("click", () => {
    stopAiGeneration();
  });
  aiMemoryUpdateBtn.addEventListener("click", () => {
    updateAiMemory();
  });
  aiMemoryRetryBtn.addEventListener("click", () => {
    updateAiMemory();
  });
  aiInput.addEventListener("keydown", (event) => {
    if (event.key !== "Enter" || event.shiftKey || event.isComposing) return;
    if (aiGenerating) return;
    event.preventDefault();
    sendAiMessage();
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
    const httpEnabled =
      service.http_enabled !== undefined
        ? Boolean(service.http_enabled)
        : Boolean(service.enabled);
    const mcpEnabled = Boolean(service.mcp_enabled);
    const serviceEnabled = Boolean(service.enabled) || httpEnabled || mcpEnabled;
    tabService.classList.toggle("is-running", serviceEnabled);
    if (!serviceBusy) {
      serviceHttpToggle.checked = httpEnabled;
      serviceMcpToggle.checked = mcpEnabled;
      serviceHttpToggle.disabled = false;
      serviceMcpToggle.disabled = false;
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
      const base = url.replace(/\/$/, "");
      serviceUrl.textContent = base;
      serviceUrl.hidden = !httpEnabled;
      serviceMcpUrl.textContent = `${base}/mcp`;
      serviceMcpUrl.hidden = !mcpEnabled;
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
      set_service: (httpEnabled, mcpEnabled, port, apiKey) =>
        invoke("set_service", { httpEnabled, mcpEnabled, port, apiKey }),
      ai_get_state: () => invoke("ai_get_state"),
      ai_set_main_model: (baseUrl, model, apiKey) =>
        invoke("ai_set_main_model", { baseUrl, model, apiKey }),
      ai_set_memory_model: (baseUrl, model, apiKey) =>
        invoke("ai_set_memory_model", { baseUrl, model, apiKey }),
      ai_copy_main_model_to_memory: () => invoke("ai_copy_main_model_to_memory"),
      ai_set_skill: (skill) => invoke("ai_set_skill", { skill }),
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
      ai_messages: (sessionId) => invoke("ai_messages", { sessionId }),
      ai_send: (sessionId, text, requestId) =>
        invoke("ai_send", { sessionId, text, requestId }),
      ai_stop: (sessionId) => invoke("ai_stop", { sessionId }),
      ai_regenerate: (sessionId, requestId) =>
        invoke("ai_regenerate", { sessionId, requestId }),
      memory_open_window: (sessionId) => invoke("memory_open_window", { sessionId }),
      ai_update_memory: (sessionId, requestId) =>
        invoke("ai_update_memory", { sessionId, requestId }),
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
    ensureAiEvents();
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
