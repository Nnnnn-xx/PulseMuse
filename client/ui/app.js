(() => {
  "use strict";

  const $ = (id) => document.getElementById(id);
  const appRoot = $("appRoot");
  const aiWorkspace = document.querySelector(".ai-workspace");
  const aiSidebarResizer = $("aiSidebarResizer");
  const aiHudResizer = $("aiHudResizer");
  const REMOVE_SVG =
    '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" aria-hidden="true"><path d="M6 6l12 12M18 6L6 18"/></svg>';

  const levelSlider = $("levelSlider");
  const levelValue = $("levelValue");
  const singleIntensitySection = $("singleIntensitySection");
  const presetModesSection = $("presetModesSection");
  const multiLevels = $("multiLevels");
  const stretchSlider = $("stretchSlider");
  const stretchValue = $("stretchValue");
  const vibrationASlider = $("vibrationASlider");
  const vibrationAValue = $("vibrationAValue");
  const vibrationBSlider = $("vibrationBSlider");
  const vibrationBValue = $("vibrationBValue");
  const dragPad = $("dragPad");
  const dragLevelValue = $("dragLevelValue");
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
  const tabControl = $("tab-control");
  const tabService = $("tab-service");
  const deviceKind = $("deviceKind");
  const deviceScanBtn = $("deviceScanBtn");
  const deviceList = $("deviceList");
  const deviceScanHint = $("deviceScanHint");
  const deviceConnectBtn = $("deviceConnectBtn");
  const deviceSelectedSummary = $("deviceSelectedSummary");
  const toastEl = $("toast");
  const deviceConnectView = $("deviceConnectView");
  const deviceDashboardView = $("deviceDashboardView");
  const deviceZone = document.querySelector(".device-zone");
  const dashTitle = $("dashTitle");
  const dashSummary = $("dashSummary");
  const dashWaveCanvas = $("dashWaveCanvas");
  const dashLevel = $("dashLevel");
  const dashRemaining = $("dashRemaining");
  const dashMode = $("dashMode");
  const dashLoop = $("dashLoop");
  const dashProgress = $("dashProgress");
  const dashStopBtn = $("dashStopBtn");
  const dashDisconnectBtn = $("dashDisconnectBtn");
  const dashDeviceName = $("dashDeviceName");
  const dashDeviceAddress = $("dashDeviceAddress");
  const dashBattery = $("dashBattery");
  const consoleModes = Array.from(document.querySelectorAll("[data-control-pane]"));
  const controlPanes = {
    intensity: $("controlPaneIntensity"),
    wave: $("controlPaneWave"),
    sound: $("controlPaneSound"),
    drag: $("controlPaneDrag"),
  };
  const waveStepCount = $("waveStepCount");
  const waveTotalDuration = $("waveTotalDuration");
  const serviceToggle = $("serviceToggle");
  const servicePort = $("servicePort");
  const serviceListen = $("serviceListen");
  const serviceKey = $("serviceKey");
  const serviceKeyCopyBtn = $("serviceKeyCopyBtn");
  const genKeyBtn = $("genKeyBtn");
  const serviceLive = $("serviceLive");
  const serviceUrl = $("serviceUrl");
  const serviceMcpUrl = $("serviceMcpUrl");
  const serviceAlert = $("serviceAlert");
  const serviceError = $("serviceError");
  const servicePromptText = $("servicePromptText");
  const servicePromptCopyBtn = $("servicePromptCopyBtn");
  const servicePromptCopied = $("servicePromptCopied");
  const shareToggle = $("shareToggle");
  const shareSwitch = $("shareSwitch");
  const shareLoading = $("shareLoading");
  const shareLoadingText = $("shareLoadingText");
  const shareDisabledHint = $("shareDisabledHint");
  const shareLive = $("shareLive");
  const shareLink = $("shareLink");
  const shareCopyBtn = $("shareCopyBtn");
  const shareGuestDot = $("shareGuestDot");
  const shareGuestStatus = $("shareGuestStatus");
  const shareDisconnectBtn = $("shareDisconnectBtn");
  const shareStopBtn = $("shareStopBtn");
  const shareEndBtn = $("shareEndBtn");
  const shareAlert = $("shareAlert");
  const shareError = $("shareError");
  const shareLogin = $("shareLogin");
  const shareLoginUrl = $("shareLoginUrl");
  const shareOpenLoginBtn = $("shareOpenLoginBtn");
  const shareCopyLoginBtn = $("shareCopyLoginBtn");
  const shareLoginStatus = $("shareLoginStatus");
  const shareRetryBtn = $("shareRetryBtn");
  const shareHelp = $("shareHelp");
  const shareHelpUrl = $("shareHelpUrl");
  const shareHelpBtn = $("shareHelpBtn");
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
  const soundAlert = $("soundAlert");
  const soundError = $("soundError");

  const globalSettingsBtn = $("globalSettingsBtn");
  const aiMemoryBtn = $("aiMemoryBtn");
  const aiSettingsBtn = $("aiSettingsBtn");
  const aiSessionSelect = $("aiSessionSelect");
  const aiSessionSidebarList = $("aiSessionSidebarList");
  const aiSessionTitle = $("aiSessionTitle");
  const aiSessionListBtn = $("aiSessionListBtn");
  const aiSessionListModal = $("aiSessionListModal");
  const aiSessionListClose = $("aiSessionListClose");
  const aiSessionList = $("aiSessionList");
  const aiNewSessionBtn = $("aiNewSessionBtn");
  const aiSessionMeta = $("aiSessionMeta");
  const aiPersonaChip = $("aiPersonaChip");
  const aiUserCardChip = $("aiUserCardChip");
  const aiWorldbookChip = $("aiWorldbookChip");
  const sessionContextMenu = $("sessionContextMenu");
  const sessionMenuRename = $("sessionMenuRename");
  const sessionMenuDelete = $("sessionMenuDelete");
  const aiPlaceholder = $("aiPlaceholder");
  const aiPlaceholderTitle = $("aiPlaceholderTitle");
  const aiPlaceholderDesc = $("aiPlaceholderDesc");
  const aiChat = $("aiChat");
  const aiMessages = $("aiMessages");
  const aiComposer = $("aiComposer");
  const aiInput = $("aiInput");
  const aiReasoningEffort = $("aiReasoningEffort");
  const aiThemeSelect = $("aiThemeSelect");
  const accentPicker = document.querySelector(".accent-picker");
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
  const aiProviderList = $("aiProviderList");
  const aiProviderAdd = $("aiProviderAdd");
  const aiProviderEditor = $("aiProviderEditor");
  const aiProviderName = $("aiProviderName");
  const aiProviderBaseUrl = $("aiProviderBaseUrl");
  const aiProviderApiKey = $("aiProviderApiKey");
  const aiProviderSaved = $("aiProviderSaved");
  const aiProviderCancel = $("aiProviderCancel");
  const aiProviderSave = $("aiProviderSave");
  const aiProviderFetch = $("aiProviderFetch");
  const aiProviderFetchHint = $("aiProviderFetchHint");
  const aiProviderModelSearchWrap = $("aiProviderModelSearchWrap");
  const aiProviderModelSearch = $("aiProviderModelSearch");
  const aiProviderModelEmpty = $("aiProviderModelEmpty");
  const aiProviderModels = $("aiProviderModels");
  const aiModelList = $("aiModelList");
  const aiGoRolesBtn = $("aiGoRolesBtn");
  const aiRoleChatModel = $("aiRoleChatModel");
  const aiRoleChatEffort = $("aiRoleChatEffort");
  const aiRoleChatDot = $("aiRoleChatDot");
  const aiRoleMemoryModel = $("aiRoleMemoryModel");
  const aiRoleMemoryEffort = $("aiRoleMemoryEffort");
  const aiRoleMemoryDot = $("aiRoleMemoryDot");
  const aiRoleAssistModel = $("aiRoleAssistModel");
  const aiRoleAssistEffort = $("aiRoleAssistEffort");
  const aiRoleAssistDot = $("aiRoleAssistDot");
  const aiRolesSave = $("aiRolesSave");
  const aiRolesSaved = $("aiRolesSaved");
  const aiMemoryBar = $("aiMemoryBar");
  const aiMemoryUpdateBtn = $("aiMemoryUpdateBtn");
  const aiMemoryUpdateStatus = $("aiMemoryUpdateStatus");
  const aiMemoryRetryBtn = $("aiMemoryRetryBtn");
  const aiMemorySkipBtn = $("aiMemorySkipBtn");
  const aiMemoryIntervalLayers = $("aiMemoryIntervalLayers");
  const aiMemoryRefLayers = $("aiMemoryRefLayers");
  const aiMemoryScheduleSaveBtn = $("aiMemoryScheduleSaveBtn");
  const aiMemoryScheduleSaved = $("aiMemoryScheduleSaved");
  const aiUsage = $("aiUsage");
  const aiUsageToggle = $("aiUsageToggle");
  const aiUsageNumbers = $("aiUsageNumbers");
  const aiUsagePercent = $("aiUsagePercent");
  const aiUsageToggleHint = $("aiUsageToggleHint");
  const aiUsageBar = $("aiUsageBar");
  const aiUsageFill = $("aiUsageFill");
  const aiUsageDetail = $("aiUsageDetail");
  const aiUsageSegments = $("aiUsageSegments");
  const aiCompressionBar = $("aiCompressionBar");
  const aiCompressionStatus = $("aiCompressionStatus");
  const aiHud = $("aiHud");
  const aiHudPanel = $("aiHudPanel");
  const aiHudTitle = $("aiHudTitle");
  const aiHudStopBtn = $("aiHudStopBtn");
  const aiHudCanvas = $("aiHudCanvas");
  const aiHudContext = $("aiHudContext");
  const aiHudProgress = $("aiHudProgress");
  const aiHudLevel = $("aiHudLevel");
  const aiHudRemaining = $("aiHudRemaining");
  const aiHudMode = $("aiHudMode");
  const aiHudLoop = $("aiHudLoop");
  const aiHudMemoryMeta = $("aiHudMemoryMeta");
  const aiHudMemoryActions = $("aiHudMemoryActions");
  const aiHudCollapseAllBtn = $("aiHudCollapseAllBtn");
  const aiHudExpandAllBtn = $("aiHudExpandAllBtn");
  const aiHudCollapsed = new Set();
  const aiHudExpanded = new Set();

  function aiHudRowCollapsed(key) {
    return aiHudMemory.rows.length > 5 ? !aiHudExpanded.has(key) : aiHudCollapsed.has(key);
  }
  const aiHudTables = $("aiHudTables");
  const aiHudRows = $("aiHudRows");
  const aiContextBudget = $("aiContextBudget");
  const aiContextBudgetSaveBtn = $("aiContextBudgetSaveBtn");
  const aiContextBudgetSaved = $("aiContextBudgetSaved");
  const aiUserCardList = $("aiUserCardList");
  const aiUserCardAdd = $("aiUserCardAdd");
  const aiUserCardEditor = $("aiUserCardEditor");
  const aiUserCardName = $("aiUserCardName");
  const aiUserCardContent = $("aiUserCardContent");
  const aiUserCardSave = $("aiUserCardSave");
  const aiUserCardCancel = $("aiUserCardCancel");
  const aiAssistKind = $("aiAssistKind");
  const aiAssistPrompt = $("aiAssistPrompt");
  const aiAssistGenerateBtn = $("aiAssistGenerateBtn");
  const aiAssistSaved = $("aiAssistSaved");
  const aiAssistResult = $("aiAssistResult");
  const aiAssistName = $("aiAssistName");
  const aiAssistContent = $("aiAssistContent");
  const aiAssistSaveBtn = $("aiAssistSaveBtn");
  const aiPersonaList = $("aiPersonaList");
  const aiPersonaAdd = $("aiPersonaAdd");
  const aiPersonaEditor = $("aiPersonaEditor");
  const aiPersonaName = $("aiPersonaName");
  const aiPersonaContent = $("aiPersonaContent");
  const aiPersonaOpening = $("aiPersonaOpening");
  const aiPersonaSave = $("aiPersonaSave");
  const aiPersonaCancel = $("aiPersonaCancel");
  const aiWorldbookList = $("aiWorldbookList");
  const aiWorldbookAdd = $("aiWorldbookAdd");
  const aiWorldbookEditor = $("aiWorldbookEditor");
  const aiWorldbookName = $("aiWorldbookName");
  const aiWorldbookContent = $("aiWorldbookContent");
  const aiWorldbookSave = $("aiWorldbookSave");
  const aiWorldbookCancel = $("aiWorldbookCancel");
  const aiSystemPrompt = $("aiSystemPrompt");
  const aiSystemPromptSaveBtn = $("aiSystemPromptSaveBtn");
  const aiSystemPromptResetBtn = $("aiSystemPromptResetBtn");
  const aiSystemPromptSaved = $("aiSystemPromptSaved");
  const aiSharedSkill = $("aiSharedSkill");
  const aiSharedSkillSaveBtn = $("aiSharedSkillSaveBtn");
  const aiSharedSkillResetBtn = $("aiSharedSkillResetBtn");
  const aiSharedSkillSaved = $("aiSharedSkillSaved");
  const aiSkill = $("aiSkill");
  const aiSkillSaveBtn = $("aiSkillSaveBtn");
  const aiSkillResetBtn = $("aiSkillResetBtn");
  const aiSkillSaved = $("aiSkillSaved");
  const aiSkillDevicePicker = $("aiSkillDevicePicker");
  const aiSkillDeviceTrigger = $("aiSkillDeviceTrigger");
  const aiSkillDeviceName = $("aiSkillDeviceName");
  const aiSkillDeviceMenu = $("aiSkillDeviceMenu");
  const aiSkillDeviceSearch = $("aiSkillDeviceSearch");
  const aiSkillDeviceOptions = $("aiSkillDeviceOptions");
  const aiMinVibrateLevel = $("aiMinVibrateLevel");
  const aiMinVibrateSeconds = $("aiMinVibrateSeconds");
  const aiHeartbeatLevel = $("aiHeartbeatLevel");
  const aiControlLimitsSaveBtn = $("aiControlLimitsSaveBtn");
  const aiControlLimitsSaved = $("aiControlLimitsSaved");
  const aiHeartbeatBtn = $("aiHeartbeatBtn");
  const aiSyncUrl = $("aiSyncUrl");
  const aiSyncUsername = $("aiSyncUsername");
  const aiSyncAppPassword = $("aiSyncAppPassword");
  const aiSyncPassword = $("aiSyncPassword");
  const aiSyncTestBtn = $("aiSyncTestBtn");
  const aiSyncTestStatus = $("aiSyncTestStatus");
  const aiSyncSkill = $("aiSyncSkill");
  const aiSyncSystemPrompt = $("aiSyncSystemPrompt");
  const aiSyncPersonas = $("aiSyncPersonas");
  const aiSyncWorldbooks = $("aiSyncWorldbooks");
  const aiSyncUserCards = $("aiSyncUserCards");
  const aiSyncSessions = $("aiSyncSessions");
  const aiSyncModelConfig = $("aiSyncModelConfig");
  const aiSyncSaveBtn = $("aiSyncSaveBtn");
  const aiSyncNowBtn = $("aiSyncNowBtn");
  const aiSyncUploadBtn = $("aiSyncUploadBtn");
  const aiSyncDownloadBtn = $("aiSyncDownloadBtn");
  const aiSyncStatus = $("aiSyncStatus");
  const newSessionModal = $("newSessionModal");
  const newSessionClose = $("newSessionClose");
  const newSessionPersona = $("newSessionPersona");
  const newSessionUserCard = $("newSessionUserCard");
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
  const aiControlModal = $("aiControlModal");
  const aiControlClose = $("aiControlClose");
  const aiControlList = $("aiControlList");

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
    listen: "127.0.0.1",
    key: "",
    error: null,
    urls: [],
  };
  const EMPTY_SHARE = {
    active: false,
    link: null,
    guest_online: false,
    state: "off",
    login_url: null,
    error: null,
    help_url: null,
  };

  let api = null;
  let ready = false;
  let soundBusy = false;
  let waveBusy = false;
  let serviceBusy = false;
  let serviceLocalError = "";
  let serviceFormInit = false;
  let shareBusy = false;
  let shareLocalError = "";
  let deviceScanning = false;
  let discoveredDevices = [];
  let selectedDiscoveredAddress = null;
  let wasDeviceConnected = false;
  let unexpectedDisconnectError = null;
  let lastWaveMulti = false;
  let toastTimer = 0;

  function showToast(message) {
    if (!toastEl) return;
    toastEl.textContent = message;
    toastEl.hidden = false;
    clearTimeout(toastTimer);
    toastTimer = setTimeout(() => {
      toastEl.hidden = true;
    }, 4000);
  }
  let waveSteps = [
    { strength: 30, seconds: 5 },
    { strength: 50, seconds: 10 },
    { strength: 10, seconds: 20 },
  ];

  const CHANNEL_COLORS = ["#f472b6", "#60a5fa", "#fbbf24"];

  function clamp01(value) {
    const n = Number(value);
    if (!Number.isFinite(n)) return 0;
    return Math.max(0, Math.min(1, n));
  }

  function deviceCapabilities(s) {
    const caps = (s && s.capabilities) || {};
    return {
      vibration: caps.vibration !== false,
      stretch: Boolean(caps.stretch),
      vibrationChannels: Number(caps.vibration_channels || (caps.stretch ? 2 : 1)),
      presets: caps.presets !== false,
      heat: caps.heat !== false,
      wave: caps.wave !== false,
      soundMapping: caps.sound_mapping !== false,
    };
  }

  function stateLevels(s) {
    const raw = s && Array.isArray(s.levels) ? s.levels : null;
    if (raw && raw.length >= 3) {
      return {
        stretch: Number(raw[0]) || 0,
        vibration_a: Number(raw[1]) || 0,
        vibration_b: Number(raw[2]) || 0,
      };
    }
    const intensity = Number(s && s.intensity);
    return {
      stretch: 0,
      vibration_a: Number.isFinite(intensity) ? intensity : 0,
      vibration_b: 0,
    };
  }
  let lastDeviceError = "";
  let state = {
    phase: "connecting",
    error: null,
    battery: null,
    running: null,
    wave: { ...EMPTY_WAVE },
    service: { ...EMPTY_SERVICE },
    share: { ...EMPTY_SHARE },
    sound_on: false,
    sound_error: null,
    level: 0,
    db: -120,
    device: "",
    sound_running: false,
  };

  const EMPTY_AI_STATE = {
    providers: [],
    models: [],
    roles: {
      chat: { model_id: null, reasoning_effort: "low" },
      memory: { model_id: null, reasoning_effort: "none" },
      assist: { model_id: null, reasoning_effort: "low" },
    },
    system_prompt: "",
    default_system_prompt: "",
    reasoning_effort: "low",
    theme: "system",
    accent: "pink",
    shared_skill: "",
    skill: "",
    default_skill: "",
    active_device_kind: "",
    device_skills: [],
    auto_interval_layers: 2,
    auto_ref_layers: 3,
    context_budget: 500000,
    min_vibrate_level: 15,
    min_vibrate_seconds: 30,
    heartbeat_level: 25,
    personas: [],
    worldbooks: [],
    user_cards: [],
    sessions: [],
  };
  let aiState = EMPTY_AI_STATE;
  let aiSkillDeviceKind = "";
  let currentThemePreference = "system";
  let currentAccentPreference = "pink";

  const ACCENT_SWATCHES = {
    pink: { light: ["#b51f55", "#e7c1d1", "#f0c9b8"], dark: ["#d59cb5", "#e9c8d7", "#e8c4b2"] },
    blue: { light: ["#2563eb", "#b9cdf7", "#d6c9f2"], dark: ["#6ea8ff", "#b9d2ff", "#cdbaf5"] },
  };

  function swatchGradient(colors) {
    const [main, ...aux] = colors;
    const stops = [];
    if (aux.length) {
      const step = 50 / aux.length;
      aux.forEach((color, index) => {
        stops.push(`${color} ${index * step}% ${(index + 1) * step}%`);
      });
    }
    stops.push(`${main} 50% 100%`);
    return `conic-gradient(${stops.join(", ")})`;
  }

  function renderAccentSwatches() {
    if (!accentPicker) return;
    const dark = document.documentElement.dataset.theme === "dark";
    accentPicker.querySelectorAll("[data-accent-choice]").forEach((button) => {
      const key = button.dataset.accentChoice === "blue" ? "blue" : "pink";
      const palette = ACCENT_SWATCHES[key];
      button.style.background = swatchGradient(dark ? palette.dark : palette.light);
    });
  }

  let micaReady = null;

  async function syncWindowBackdrop() {
    if (!api?.window_set_backdrop) return;
    const dark = document.documentElement.dataset.theme === "dark";
    if (micaReady == null) {
      try {
        micaReady = Boolean(await api.window_set_backdrop({ dark }));
      } catch {
        micaReady = false;
        return;
      }
      if (micaReady) document.documentElement.dataset.mica = "on";
      return;
    }
    if (micaReady) {
      api.window_set_backdrop({ dark }).catch(() => {});
    }
  }

  function applyTheme(theme) {
    currentThemePreference = window.PulseMuseTheme.apply(theme);
    renderAccentSwatches();
    syncWindowBackdrop();
  }

  function applyAccent(accent) {
    currentAccentPreference = window.PulseMuseTheme.applyAccent(accent);
  }

  applyTheme("system");
  applyAccent("pink");
  window.PulseMuseTheme.onChange(() => {
    renderAccentSwatches();
    syncWindowBackdrop();
    if (aiHudCanvas) renderAiControlStatus(state);
    if (!controlPanes.drag.hidden) ensureDragLoop();
  });
  window.addEventListener("resize", () => {
    if (!controlPanes.drag.hidden) ensureDragLoop();
  });

  let aiReady = false;
  let aiBusy = false;
  let aiEditingProviderId = null;
  let aiFetchedModels = [];
  let aiFetchedProviderId = null;
  let aiEditingPersonaId = null;
  let aiEditingWorldbookId = null;
  let aiEditingUserCardId = null;
  let activeAiSessionId = null;
  let renameSessionTargetId = null;
  let confirmAction = null;
  let aiMessagesList = [];
  let aiMessagesToken = 0;
  let aiMessageWindow = 10;
  let aiEmptyText = "还没有消息，发送第一条消息开始角色扮演。";
  let aiGenerating = false;
  let aiGeneratingSessionId = null;
  let aiCurrentRequestId = null;
  let aiRequestSeq = 0;
  let aiStreamContent = "";
  let aiStreamBubble = null;
  let aiStreamControls = [];
  let aiControlModalControls = null;
  let aiEventReady = null;
  let aiEventListening = false;
  let aiMemoryBusy = false;
  let aiMemorySessionId = null;
  let aiMemoryRequestId = null;
  let aiMemoryRetryRequestId = null;
  let aiMemorySkipBusy = false;
  let aiPendingSendText = null;
  let aiPendingSendSessionId = null;
  let aiUsageToken = 0;
  let aiUsageExpanded = false;
  let aiUsageInputTimer = null;
  let hudWaveHistory = [];
  let hudWaveHistoryLast = 0;

  function resetWaveHistory() {
    hudWaveHistory = [];
    hudWaveHistoryLast = 0;
  }
  let aiHudGlobal = {
    sessionId: null,
    location: "",
    curTime: "",
    elapsed: "",
    isLewd: "",
  };
  let aiHudGlobalLoading = false;
  let aiHudGlobalLastFetch = 0;
  let aiHudMemory = { sessionId: null, tables: [], selectedId: null, rows: [] };
  const pendingControlRequests = new Map();
  let aiHudMemoryRequestSeq = 0;
  const aiMemoryStatusBySession = new Map();
  const aiCompressionStatusBySession = new Map();
  let aiSyncSettings = {
    url: "",
    username: "",
    app_password: "",
    items: {
      skill: true,
      system_prompt: true,
      personas: false,
      worldbooks: false,
      user_cards: false,
      sessions: false,
      model_config: false,
    },
  };
  let aiSyncPasswordSet = false;
  let aiSyncReady = false;
  let aiSyncBusy = false;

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

  let sliderSendAt = 0;
  let sliderSendTimer = null;
  function manualOutputAllowed() {
    const connected = state && state.phase === "connected";
    const soundOn = Boolean(state && state.sound_on);
    const waveActive = Boolean(state && state.wave && state.wave.active);
    return connected && !soundOn && !waveActive && deviceVibrationState(state).active;
  }
  function sendLevelSliderNow() {
    sliderSendAt = performance.now();
    send(() => api.vibrate(Math.round(Number(levelSlider.value) / 2)));
  }
  levelSlider.addEventListener("input", () => {
    paintRange(levelSlider, "level");
    if (!manualOutputAllowed()) return;
    const now = performance.now();
    const wait = 60 - (now - sliderSendAt);
    if (wait <= 0) {
      if (sliderSendTimer) {
        clearTimeout(sliderSendTimer);
        sliderSendTimer = null;
      }
      sendLevelSliderNow();
    } else if (!sliderSendTimer) {
      sliderSendTimer = setTimeout(() => {
        sliderSendTimer = null;
        if (manualOutputAllowed()) sendLevelSliderNow();
      }, wait);
    }
  });

  let lastMultiLevels = [0, 0, 0];

  function multiSliderValues() {
    const values = [
      Math.round(Number(stretchSlider.value) || 0),
      Math.round(Number(vibrationASlider.value) || 0),
      Math.round(Number(vibrationBSlider.value) || 0),
    ];
    if (values.some((value) => value > 0)) lastMultiLevels = values;
    return values;
  }

  function paintChannelSliders() {
    stretchValue.textContent = `${stretchSlider.value} / 100`;
    vibrationAValue.textContent = `${vibrationASlider.value} / 100`;
    vibrationBValue.textContent = `${vibrationBSlider.value} / 100`;
    for (const slider of [stretchSlider, vibrationASlider, vibrationBSlider]) {
      paintRange(slider);
    }
  }

  let multiSendAt = 0;
  let multiSendTimer = null;
  function sendMultiNow() {
    multiSendAt = performance.now();
    const [s, a, b] = multiSliderValues();
    send(() => api.set_levels(s, a, b));
  }
  function onChannelSliderInput() {
    paintChannelSliders();
    const connected = state && state.phase === "connected";
    const soundOn = Boolean(state && state.sound_on);
    const waveActive = Boolean(state && state.wave && state.wave.active);
    if (!(connected && !soundOn && !waveActive)) return;
    const now = performance.now();
    const wait = 60 - (now - multiSendAt);
    if (wait <= 0) {
      if (multiSendTimer) {
        clearTimeout(multiSendTimer);
        multiSendTimer = null;
      }
      sendMultiNow();
    } else if (!multiSendTimer) {
      multiSendTimer = setTimeout(() => {
        multiSendTimer = null;
        const stillConnected = state && state.phase === "connected";
        const stillSound = Boolean(state && state.sound_on);
        const stillWave = Boolean(state && state.wave && state.wave.active);
        if (stillConnected && !stillSound && !stillWave) sendMultiNow();
      }, wait);
    }
  }
  stretchSlider.addEventListener("input", onChannelSliderInput);
  vibrationASlider.addEventListener("input", onChannelSliderInput);
  vibrationBSlider.addEventListener("input", onChannelSliderInput);
  sensSlider.addEventListener("input", () => {
    paintRange(sensSlider, "sens");
    if (api) {
      api.set_sensitivity(Number(sensSlider.value)).catch((err) => console.error(err));
    }
  });

  function startManualOutput() {
    if (deviceCapabilities(state).stretch) {
      let [s, a, b] = multiSliderValues();
      if (s === 0 && a === 0 && b === 0) {
        // 空闲时滑块会被同步为 0：启动按钮沿用上次强度，否则给震动 1 一个默认档。
        const target = lastMultiLevels.some((value) => value > 0)
          ? lastMultiLevels
          : [0, 30, 0];
        [s, a, b] = target;
        stretchSlider.value = String(s);
        vibrationASlider.value = String(a);
        vibrationBSlider.value = String(b);
        paintChannelSliders();
      }
      send(() => api.set_levels(s, a, b));
    } else {
      send(() => api.vibrate(Math.round(Number(levelSlider.value) / 2)));
    }
  }
  function clearSliderSendTimers() {
    if (sliderSendTimer) {
      clearTimeout(sliderSendTimer);
      sliderSendTimer = null;
    }
    if (multiSendTimer) {
      clearTimeout(multiSendTimer);
      multiSendTimer = null;
    }
  }
  function stopDeviceOutput() {
    // 停止优先于任何尚未触发的尾发送，避免刚按停止又被定时器重新启动。
    clearSliderSendTimers();
    stopHeartbeat(false);
    resetWaveHistory();
    finishDragControl();
    send(() => api.stop());
  }
  dashStopBtn.addEventListener("click", () => {
    if (dragDragging || deviceVibrationState(state).active) {
      stopDeviceOutput();
    } else if (state && !state.sound_on && !(state.wave && state.wave.active)) {
      startManualOutput();
    }
  });
  heatToggle.addEventListener("change", async () => {
    const desired = heatToggle.checked;
    const ok = await send(() => api.set_heat(desired));
    if (!ok) {
      heatToggle.checked = !desired;
    }
  });

  let dragDragging = false;
  let dragPointerId = null;
  let dragEnabled = false;
  let dragValue = 0;
  let dragSamples = [];
  let dragLastSampleAt = 0;
  let dragLastSendAt = 0;
  let dragSendPending = false;
  let dragLoop = 0;
  const DRAG_WINDOW_MS = 6000;

  function ensureDragLoop() {
    if (dragLoop || controlPanes.drag.hidden) return;
    dragLoop = requestAnimationFrame(dragFrame);
  }

  function controlPanelVisible() {
    const panel = $("panel-control");
    return !controlPanes.drag.hidden && (!panel || !panel.hidden);
  }

  function pruneDragSamples(now) {
    const cutoff = now - DRAG_WINDOW_MS - 1000;
    while (dragSamples.length && dragSamples[0].t < cutoff) dragSamples.shift();
  }

  function dragFrame(now) {
    dragLoop = 0;
    if (!controlPanelVisible()) return;
    pruneDragSamples(now);
    if (dragDragging) {
      if (now - dragLastSampleAt >= 50) recordDragSample(now, dragValue);
      flushDragLevel(now);
    }
    drawDragPad(now);
    if (dragDragging || dragSamples.length) {
      dragLoop = requestAnimationFrame(dragFrame);
    }
  }

  function recordDragSample(now, level) {
    dragSamples.push({ t: now, level });
    const cutoff = now - DRAG_WINDOW_MS - 1000;
    while (dragSamples.length && dragSamples[0].t < cutoff) dragSamples.shift();
    dragLastSampleAt = now;
  }

  function dragLevelFromY(clientY) {
    const rect = dragPad.getBoundingClientRect();
    if (rect.height <= 0) return 0;
    const ratio = 1 - (clientY - rect.top) / rect.height;
    return Math.round(Math.max(0, Math.min(1, ratio)) * 100);
  }

  function setDragLevel(level) {
    dragValue = Math.max(0, Math.min(100, Math.round(level)));
    dragLevelValue.textContent = `${dragValue} / 100`;
  }

  function flushDragLevel(now) {
    if (!api || !dragEnabled) return;
    if (!dragSendPending) return;
    if (now - dragLastSendAt < 45) {
      dragSendPending = true;
      return;
    }
    dragSendPending = false;
    dragLastSendAt = now;
    send(() => api.vibrate(Math.round(dragValue / 2)));
  }

  function sendDragLevel() {
    dragSendPending = true;
    flushDragLevel(performance.now());
  }

  function finishDragControl(stop = false) {
    const wasDragging = dragDragging;
    if (dragPointerId !== null) {
      try {
        if (dragPad.hasPointerCapture(dragPointerId)) {
          dragPad.releasePointerCapture(dragPointerId);
        }
      } catch (_) {}
    }
    dragDragging = false;
    dragPointerId = null;
    dragSendPending = false;
    if (wasDragging) {
      recordDragSample(performance.now(), 0);
      if (dashStopBtn) dashStopBtn.textContent = "启动";
      if (stop && api) {
        stopHeartbeat(false);
        resetWaveHistory();
        send(() => api.stop());
      }
    }
  }

  function setDragEnabled(enabled) {
    const next = Boolean(enabled);
    if (dragEnabled === next) return;
    dragEnabled = next;
    dragPad.classList.toggle("is-disabled", !dragEnabled);
    dragPad.setAttribute("aria-disabled", dragEnabled ? "false" : "true");
    if (!dragEnabled) finishDragControl(false);
    ensureDragLoop();
  }

  function onDragDown(event) {
    if (!dragEnabled || (event.pointerType === "mouse" && event.button !== 0)) return;
    event.preventDefault();
    dragPointerId = event.pointerId;
    dragDragging = true;
    if (dashStopBtn) dashStopBtn.textContent = "停止";
    try {
      dragPad.setPointerCapture(event.pointerId);
    } catch (_) {}
    const now = performance.now();
    setDragLevel(dragLevelFromY(event.clientY));
    dragLastSendAt = 0;
    sendDragLevel();
    recordDragSample(now, dragValue);
    ensureDragLoop();
  }

  function onDragMove(event) {
    if (!dragDragging || event.pointerId !== dragPointerId) return;
    event.preventDefault();
    setDragLevel(dragLevelFromY(event.clientY));
    const now = performance.now();
    if (now - dragLastSampleAt >= 40) recordDragSample(now, dragValue);
    sendDragLevel();
  }

  function onDragUp(event) {
    if (!dragDragging || (event && event.pointerId !== dragPointerId)) return;
    finishDragControl(true);
    ensureDragLoop();
  }

  function drawDragPad(now) {
    pruneDragSamples(now);
    const rect = dragPad.getBoundingClientRect();
    if (rect.width <= 0 || rect.height <= 0) return;
    const dpr = window.devicePixelRatio || 1;
    const width = Math.max(1, Math.floor(rect.width * dpr));
    const height = Math.max(1, Math.floor(rect.height * dpr));
    if (dragPad.width !== width || dragPad.height !== height) {
      dragPad.width = width;
      dragPad.height = height;
    }
    const ctx = dragPad.getContext("2d");
    if (!ctx) return;
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    const w = rect.width;
    const h = rect.height;
    ctx.clearRect(0, 0, w, h);

    const padL = 12;
    const padR = 12;
    const padT = 14;
    const padB = 26;
    const plotW = Math.max(1, w - padL - padR);
    const plotH = Math.max(1, h - padT - padB);
    const cutoff = now - DRAG_WINDOW_MS;
    while (dragSamples.length && dragSamples[0].t < cutoff) dragSamples.shift();

    drawHudGraphGrid(ctx, w, h, padL, padR, padT, padB);

    const points = [];
    for (const item of dragSamples) {
      const x = padL + ((item.t - cutoff) / DRAG_WINDOW_MS) * plotW;
      const y = padT + plotH - (item.level / 100) * plotH;
      points.push([x, y]);
    }
    const currentX = padL + plotW;
    const currentY = padT + plotH - (dragValue / 100) * plotH;
    if (dragDragging) {
      if (!points.length || points[points.length - 1][0] < currentX - 1) {
        points.push([currentX, currentY]);
      }
    }
    if (points.length) {
      drawHudWavePath(ctx, w, h, points, dragDragging, padT + plotH, padT);
    } else {
      ctx.fillStyle = hudColor("--muted", "#6f6878");
      ctx.font = "13px 'Segoe UI Variable Text', 'Microsoft YaHei UI', sans-serif";
      ctx.textAlign = "center";
      ctx.textBaseline = "middle";
      ctx.fillText(dragEnabled ? "按住并上下滑动" : "连接设备后可用", w / 2, h / 2);
    }
    if (dragDragging) {
      const lineColor = hudColor("--hud-wave-line", "#b51f55");
      ctx.save();
      ctx.globalAlpha = 0.45;
      ctx.strokeStyle = lineColor;
      ctx.lineWidth = 1;
      ctx.setLineDash([4, 4]);
      ctx.beginPath();
      ctx.moveTo(padL, currentY);
      ctx.lineTo(currentX, currentY);
      ctx.stroke();
      ctx.restore();
      ctx.fillStyle = lineColor;
      ctx.beginPath();
      ctx.arc(currentX, currentY, 3.5, 0, Math.PI * 2);
      ctx.fill();
    }
    ctx.fillStyle = hudColor("--muted", "#6f6878");
    ctx.font = "11px 'Segoe UI Variable Text', 'Microsoft YaHei UI', sans-serif";
    ctx.textBaseline = "alphabetic";
    ctx.textAlign = "left";
    ctx.fillText("-6s", padL, h - 8);
    ctx.textAlign = "right";
    ctx.fillText("现在", padL + plotW, h - 8);
  }

  dragPad.addEventListener("pointerdown", onDragDown);
  dragPad.addEventListener("pointermove", onDragMove);
  dragPad.addEventListener("pointerup", onDragUp);
  dragPad.addEventListener("pointercancel", onDragUp);
  dragPad.addEventListener("lostpointercapture", () => {
    if (dragDragging) finishDragControl(true);
  });
  window.addEventListener("blur", () => {
    if (dragDragging) finishDragControl(true);
  });
  document.addEventListener("visibilitychange", () => {
    if (document.hidden && dragDragging) finishDragControl(true);
  });
  dragPad.addEventListener("keydown", (event) => {
    if (!dragEnabled) return;
    let next = null;
    if (event.key === "ArrowUp") next = dragValue + 5;
    else if (event.key === "ArrowDown") next = dragValue - 5;
    else if (event.key === "Home") next = 0;
    else if (event.key === "End") next = 100;
    if (next === null) return;
    event.preventDefault();
    if (!dragDragging) {
      dragDragging = true;
      if (dashStopBtn) dashStopBtn.textContent = "停止";
      dragLastSampleAt = performance.now();
      ensureDragLoop();
    }
    setDragLevel(next);
    recordDragSample(performance.now(), dragValue);
    sendDragLevel();
  });
  dragPad.addEventListener("keyup", (event) => {
    if (!dragDragging) return;
    if (event.key === "ArrowUp" || event.key === "ArrowDown" || event.key === "Home" || event.key === "End") {
      finishDragControl(true);
    }
  });
  dragPad.addEventListener("blur", () => {
    if (dragDragging) finishDragControl(true);
  });
  statusPill.addEventListener("click", () => selectTab(0));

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

  function stepFieldNumber(step, key) {
    const raw = step[key];
    if (raw === undefined || raw === null) return undefined;
    if (typeof raw === "string" && raw.trim() === "") return NaN;
    return Number(raw);
  }

  function waveStepChannels(step) {
    const strength = stepFieldNumber(step, "strength");
    // 旧式 strength 简写会铺到所有通道，与 core 的 parse_steps 保持一致；
    // 明确传入但非法的值（如清空输入得到的 NaN）原样保留，交给校验拒绝。
    const uniform = Number.isFinite(strength) ? strength : 0;
    const vibrationA = stepFieldNumber(step, "vibration_a");
    return {
      stretch: stepFieldNumber(step, "stretch") ?? uniform,
      vibration_a: vibrationA ?? (Number.isFinite(strength) ? strength : 0),
      vibration_b: stepFieldNumber(step, "vibration_b") ?? uniform,
    };
  }

  function renderWavePreview() {
    wavePreview.replaceChildren();
    const multi = deviceCapabilities(state).stretch;
    waveSteps.forEach((step, i) => {
      const seg = document.createElement("span");
      seg.className = "wave-seg";
      const seconds =
        Number.isFinite(step.seconds) && step.seconds > 0 ? step.seconds : 1;
      const channels = waveStepChannels(step);
      const clampChannel = (value) =>
        Number.isFinite(Number(value)) ? Math.max(0, Math.min(100, Number(value))) : 0;
      const strength = Number.isFinite(Number(step.strength))
        ? clampChannel(step.strength)
        : Math.max(
            clampChannel(channels.stretch),
            clampChannel(channels.vibration_a),
            clampChannel(channels.vibration_b)
          );
      seg.style.flexGrow = String(seconds);
      if (multi) {
        seg.classList.add("is-multi");
        ["stretch", "vibration_a", "vibration_b"].forEach((key, ch) => {
          const bar = document.createElement("span");
          bar.className = "wave-seg-channel";
          const value = clampChannel(channels[key]);
          bar.style.height = `${Math.max(6, value)}%`;
          bar.style.background = CHANNEL_COLORS[ch];
          seg.appendChild(bar);
        });
        seg.title = `第 ${i + 1} 步 · 伸缩 ${Math.round(clampChannel(channels.stretch))}% · 震动 ${Math.round(
          clampChannel(channels.vibration_a)
        )}%/${Math.round(clampChannel(channels.vibration_b))}% · ${seconds} 秒`;
      } else {
        seg.style.setProperty(
          "--wave-alpha",
          (0.22 + 0.78 * (strength / 100)).toFixed(2)
        );
        seg.title = `第 ${i + 1} 步 · ${Math.round(strength)}% · ${seconds} 秒`;
      }
      wavePreview.appendChild(seg);
    });
    if (waveStepCount) waveStepCount.textContent = String(waveSteps.length);
    if (waveTotalDuration) {
      const total = waveSteps.reduce((sum, step) => {
        const seconds = Number(step.seconds);
        return sum + (Number.isFinite(seconds) && seconds > 0 ? seconds : 0);
      }, 0);
      const rounded = Math.round(total * 10) / 10;
      waveTotalDuration.textContent = `${rounded} 秒`;
    }
  }

  function renderWaveSteps() {
    waveStepsEl.replaceChildren();
    const multi = deviceCapabilities(state).stretch;
    waveSteps.forEach((step, i) => {
      const row = document.createElement("div");
      row.className = "step-row";
      row.dataset.index = String(i);

      const no = document.createElement("span");
      no.className = "step-no";
      no.textContent = String(i + 1);

      const extra = [];
      if (multi) {
        const channels = waveStepChannels(step);
        const fields = [
          ["stretch", channels.stretch, `第 ${i + 1} 步伸缩（%）`, "step-stretch"],
          ["vibration_a", channels.vibration_a, `第 ${i + 1} 步震动 1（%）`, "step-strength"],
          ["vibration_b", channels.vibration_b, `第 ${i + 1} 步震动 2（%）`, "step-vibration-b"],
        ];
        for (const [key, value, aria, className] of fields) {
          const wrap = makeNumberWrap(value, "%", aria, className);
          const input = wrap.querySelector("input");
          input.addEventListener("input", () => {
            waveSteps[i][key] = input.valueAsNumber;
            waveSteps[i].strength = undefined;
            hideWaveError();
            renderWavePreview();
          });
          extra.push(wrap);
        }
      } else {
        const sWrap = makeNumberWrap(
          waveStepChannels(step).vibration_a,
          "%",
          `第 ${i + 1} 步强度（%）`,
          "step-strength"
        );
        const sInput = sWrap.querySelector("input");
        sInput.addEventListener("input", () => {
          waveSteps[i].strength = sInput.valueAsNumber;
          // 旧的多通道字段会盖过 strength，单通道编辑时清掉，避免发出旧强度。
          delete waveSteps[i].stretch;
          delete waveSteps[i].vibration_a;
          delete waveSteps[i].vibration_b;
          hideWaveError();
          renderWavePreview();
        });
        extra.push(sWrap);
      }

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

      row.append(no, ...extra, tWrap, remove);
      if (multi) row.classList.add("is-multi");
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
    if (index === 0) {
      ensureDragLoop();
    } else {
      if (dragDragging) finishDragControl(true);
      if (dragLoop) {
        cancelAnimationFrame(dragLoop);
        dragLoop = 0;
      }
    }
    if (index === 1) {
      requestAnimationFrame(() => scrollAiToBottom());
    }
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

  function selectControlPane(name, focus = false) {
    consoleModes.forEach((btn) => {
      const active = btn.dataset.controlPane === name;
      btn.setAttribute("aria-pressed", active ? "true" : "false");
      if (active && focus) btn.focus();
    });
    Object.entries(controlPanes).forEach(([paneName, pane]) => {
      pane.hidden = paneName !== name;
    });
    if (name === "drag") {
      ensureDragLoop();
    } else if (dragDragging) {
      finishDragControl(true);
    }
  }

  consoleModes.forEach((btn, i) => {
    btn.addEventListener("click", () => selectControlPane(btn.dataset.controlPane));
    btn.addEventListener("keydown", (event) => {
      let next = null;
      if (event.key === "ArrowRight") next = (i + 1) % consoleModes.length;
      else if (event.key === "ArrowLeft") {
        next = (i - 1 + consoleModes.length) % consoleModes.length;
      } else if (event.key === "Home") next = 0;
      else if (event.key === "End") next = consoleModes.length - 1;
      if (next !== null) {
        event.preventDefault();
        selectControlPane(consoleModes[next].dataset.controlPane, true);
      }
    });
  });

  function renderDevicePanel(s) {
    const connected = s.phase === "connected";
    deviceConnectView.hidden = connected;
    deviceDashboardView.hidden = !connected;
    const selected = s.selected_device || {};
    if (connected) {
      dashDeviceName.textContent = selected.name || "TF-ROCK";
      dashDeviceAddress.textContent = selected.address || "--";
      dashBattery.textContent =
        s.battery !== null && s.battery !== undefined ? `${s.battery}%` : "--";
    }
    if (!connected) {
      deviceDashboardView.classList.remove("is-live");
      deviceZone.classList.remove("is-live");
    }
  }

  dashDisconnectBtn.addEventListener("click", async () => {
    if (!api) return;
    stopHeartbeat(false);
    resetWaveHistory();
    try {
      const next = await api.disconnect();
      if (next) applyState(next);
    } catch (err) {
      console.error(err);
    }
  });

  addStepBtn.addEventListener("click", () => {
    if (deviceCapabilities(state).stretch) {
      waveSteps.push({ stretch: 0, vibration_a: 30, vibration_b: 0, seconds: 5 });
    } else {
      waveSteps.push({ strength: 30, seconds: 5 });
    }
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
    const multiWave = deviceCapabilities(state).stretch;
    for (let i = 0; i < waveSteps.length; i++) {
      const step = waveSteps[i];
      if (!Number.isFinite(step.seconds) || step.seconds <= 0) {
        showWaveError(`第 ${i + 1} 步的时长需为大于 0 的数字（秒）。`);
        return;
      }
      if (multiWave) {
        const channels = waveStepChannels(step);
        const labels = [
          ["伸缩", channels.stretch],
          ["震动 1", channels.vibration_a],
          ["震动 2", channels.vibration_b],
        ];
        for (const [label, value] of labels) {
          if (!Number.isFinite(value) || value < 0 || value > 100) {
            showWaveError(`第 ${i + 1} 步的${label}强度需为 0–100 的数字。`);
            return;
          }
        }
        payload.push({
          stretch: channels.stretch,
          vibration_a: channels.vibration_a,
          vibration_b: channels.vibration_b,
          seconds: step.seconds,
        });
      } else {
        const strength = waveStepChannels(step).vibration_a;
        if (!Number.isFinite(strength) || strength < 0 || strength > 100) {
          showWaveError(`第 ${i + 1} 步的强度需为 0–100 的数字。`);
          return;
        }
        payload.push({ strength, seconds: step.seconds });
      }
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
  const serviceListenButtons = Array.from(serviceListen.querySelectorAll(".segment"));
  let serviceListenChoice = "127.0.0.1";
  function setServiceListenChoice(value) {
    serviceListenChoice = value === "0.0.0.0" ? "0.0.0.0" : "127.0.0.1";
    serviceListenButtons.forEach((btn) => {
      const selected = btn.dataset.value === serviceListenChoice;
      btn.classList.toggle("is-selected", selected);
      btn.setAttribute("aria-checked", selected ? "true" : "false");
      btn.tabIndex = selected ? 0 : -1;
    });
  }
  function setServiceListenDisabled(disabled) {
    serviceListenButtons.forEach((btn) => {
      btn.disabled = disabled;
    });
  }
  function selectServiceListen(value) {
    if (serviceListenChoice === value) return;
    setServiceListenChoice(value);
    serviceLocalError = "";
    applyState(state);
  }
  serviceListenButtons.forEach((btn, index) => {
    btn.tabIndex = btn.dataset.value === serviceListenChoice ? 0 : -1;
    btn.addEventListener("click", () => {
      if (btn.disabled) return;
      selectServiceListen(btn.dataset.value);
    });
    btn.addEventListener("keydown", (event) => {
      if (btn.disabled) return;
      const key = event.key;
      let next = -1;
      if (key === "ArrowRight" || key === "ArrowDown") next = (index + 1) % serviceListenButtons.length;
      else if (key === "ArrowLeft" || key === "ArrowUp") next = (index - 1 + serviceListenButtons.length) % serviceListenButtons.length;
      else if (key === "Home") next = 0;
      else if (key === "End") next = serviceListenButtons.length - 1;
      if (next < 0) return;
      event.preventDefault();
      const target = serviceListenButtons[next];
      selectServiceListen(target.dataset.value);
      target.focus();
    });
  });
  genKeyBtn.addEventListener("click", () => {
    serviceKey.value = generateKey();
    serviceLocalError = "";
    applyState(state);
  });
  serviceKeyCopyBtn.addEventListener("click", () => {
    const key = serviceKey.value || (state.service && state.service.key) || "";
    if (!key) return;
    void copyText(key, serviceKeyCopyBtn, "复制密钥");
  });
  async function applyServiceSwitches() {
    if (!api || serviceBusy) return;
    const want = serviceToggle.checked;
    const portRaw = servicePort.value.trim();
    const port = /^\d+$/.test(portRaw) ? Number(portRaw) : NaN;
    const key = serviceKey.value;
    serviceLocalError = "";
    const restore = () => {
      serviceToggle.checked = Boolean((state.service || EMPTY_SERVICE).enabled);
    };
    if (want) {
      if (!Number.isInteger(port) || port < 1 || port > 65535) {
        serviceLocalError = "端口需为 1–65535 的整数。";
        restore();
        applyState(state);
        return;
      }
      if (key.length < 16) {
        serviceLocalError = "鉴权密钥至少需要 16 个字符。";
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
    serviceToggle.disabled = true;
    try {
      const portArg = Number.isInteger(port) ? port : null;
      const listenArg = serviceListenChoice === "0.0.0.0" ? "0.0.0.0" : "127.0.0.1";
      const next = await api.set_service(want, portArg, key, listenArg);
      if (next) applyState(next);
    } catch (err) {
      serviceLocalError = errText(err);
    } finally {
      serviceBusy = false;
      applyState(state);
    }
  }
  serviceToggle.addEventListener("change", applyServiceSwitches);

  async function applyShareToggle() {
    if (!api || shareBusy) return;
    const want = shareToggle.checked;
    const serviceEnabled = Boolean((state.service || EMPTY_SERVICE).enabled);
    if (want && !serviceEnabled) {
      shareToggle.checked = false;
      applyState(state);
      return;
    }
    shareBusy = true;
    shareLocalError = "";
    shareToggle.disabled = true;
    applyState(state);
    try {
      const next = await api.set_share(want);
      if (next) applyState(next);
    } catch (err) {
      shareLocalError = errText(err);
    } finally {
      shareBusy = false;
      applyState(state);
    }
  }
  shareToggle.addEventListener("change", applyShareToggle);

  async function runShareAction(action) {
    if (!api || shareBusy) return;
    shareBusy = true;
    shareLocalError = "";
    shareDisconnectBtn.disabled = true;
    shareStopBtn.disabled = true;
    shareEndBtn.disabled = true;
    shareRetryBtn.disabled = true;
    shareHelpBtn.disabled = true;
    try {
      const next = await action();
      if (next) {
        shareLocalError = "";
        applyState(next);
      }
    } catch (err) {
      shareLocalError = errText(err);
    } finally {
      shareBusy = false;
      applyState(state);
    }
  }
  shareDisconnectBtn.addEventListener("click", () =>
    runShareAction(() => api.disconnect_guest())
  );
  shareStopBtn.addEventListener("click", () => runShareAction(() => api.stop()));
  shareEndBtn.addEventListener("click", () =>
    runShareAction(() => api.set_share(false))
  );
  async function runShareLocalAction(action) {
    if (!api || shareBusy) return;
    shareLocalError = "";
    try {
      await action();
      shareLocalError = "";
    } catch (err) {
      shareLocalError = errText(err);
    }
    applyState(state);
  }
  shareCopyBtn.addEventListener("click", () => {
    const link = shareLink.textContent || "";
    if (!link) return;
    runShareLocalAction(() => copyText(link, shareCopyBtn, "复制链接"));
  });
  shareRetryBtn.addEventListener("click", () =>
    runShareAction(() => api.retry_share())
  );
  shareHelpBtn.addEventListener("click", () =>
    runShareLocalAction(() => api.open_share_help())
  );
  shareOpenLoginBtn.addEventListener("click", () =>
    runShareLocalAction(() => api.open_share_login())
  );
  shareCopyLoginBtn.addEventListener("click", () => {
    const url = shareLoginUrl.textContent || "";
    if (!url) return;
    runShareLocalAction(() => copyText(url, shareCopyLoginBtn, "复制链接"));
  });

  function renderDeviceList() {
    deviceList.innerHTML = "";
    if (!discoveredDevices.length) {
      deviceList.hidden = true;
      deviceConnectBtn.disabled = true;
      return;
    }
    deviceList.hidden = false;
    for (const device of discoveredDevices) {
      const button = document.createElement("button");
      button.type = "button";
      button.dataset.address = device.address;
      button.className =
        "device-item" + (device.address === selectedDiscoveredAddress ? " is-selected" : "");
      const name = document.createElement("span");
      name.className = "device-item-name";
      name.textContent = device.name;
      const meta = document.createElement("span");
      meta.className = "device-item-meta";
      meta.textContent = `${device.address}${device.rssi != null ? ` · ${device.rssi} dBm` : ""}`;
      button.append(name, meta);
      button.addEventListener("click", () => {
        selectedDiscoveredAddress = device.address;
        for (const item of deviceList.children) {
          item.classList.toggle("is-selected", item.dataset.address === device.address);
        }
        deviceConnectBtn.disabled = !selectedDiscoveredAddress;
      });
      deviceList.appendChild(button);
    }
    deviceConnectBtn.disabled = !selectedDiscoveredAddress;
  }

  async function scanDevices() {
    if (!api || deviceScanning) return;
    deviceScanning = true;
    deviceScanBtn.disabled = true;
    deviceScanBtn.textContent = "正在扫描…";
    deviceConnectBtn.disabled = true;
    deviceScanHint.textContent = "";
    discoveredDevices = [];
    selectedDiscoveredAddress = null;
    renderDeviceList();
    try {
      const list = await api.scan_devices(deviceKind.value, 10);
      discoveredDevices = Array.isArray(list) ? list : [];
      deviceScanHint.textContent = discoveredDevices.length
        ? `发现 ${discoveredDevices.length} 个设备`
        : "未发现设备";
      renderDeviceList();
    } catch (err) {
      deviceScanHint.textContent = errText(err);
    } finally {
      deviceScanning = false;
      deviceScanBtn.disabled = false;
      deviceScanBtn.textContent =
        state.phase === "connected" ? "重新扫描" : "扫描设备";
    }
  }

  async function connectSelectedDevice() {
    if (!api || !selectedDiscoveredAddress) return;
    const device = discoveredDevices.find((item) => item.address === selectedDiscoveredAddress);
    if (!device) return;
    deviceConnectBtn.disabled = true;
    deviceScanHint.textContent = "正在连接…";
    try {
      const next = await api.connect_device(device.address, device.name, deviceKind.value);
      if (next) applyState(next);
      discoveredDevices = [];
      selectedDiscoveredAddress = null;
      renderDeviceList();
      deviceScanHint.textContent = "已选择设备，正在连接";
    } catch (err) {
      deviceScanHint.textContent = errText(err);
    } finally {
      deviceConnectBtn.disabled = !selectedDiscoveredAddress;
    }
  }

  let deviceKindTouched = false;
  deviceScanBtn.addEventListener("click", scanDevices);
  deviceConnectBtn.addEventListener("click", connectSelectedDevice);
  deviceKind.addEventListener("change", () => {
    deviceKindTouched = true;
    discoveredDevices = [];
    selectedDiscoveredAddress = null;
    deviceScanHint.textContent = "";
    renderDeviceList();
    // 未连接也立即切换控制区布局（能力由核心按设备类型给出）。
    if (api) {
      send(() => api.set_device_kind(deviceKind.value)).then((ok) => {
        if (!ok) renderWaveSteps();
      });
    } else {
      renderWaveSteps();
    }
  });

  function buildServicePrompt() {
    const service = state.service || EMPTY_SERVICE;
    const port = Number(servicePort.value) || service.port || 8765;
    const key = serviceKey.value || service.key || "<鉴权密钥>";
    const url =
      service.urls && service.urls.length
        ? service.urls[0]
        : `http://127.0.0.1:${port}`;
    const base = url.replace(/\/$/, "");
    return [
      "你正在配置 PulseMuse 的本地接口服务。",
      "",
      `基础地址：${base}`,
      `鉴权：所有请求携带请求头 X-API-Key: ${key}（兼容 Authorization: Bearer ${key}）`,
      "",
      "普通接口（与 MCP 共用同一端口）：",
      "- GET /status",
      '- POST /vibrate  {"level":25-100,"seconds":可选>=30}',
      '- POST /mode  {"mode":1-10}',
      '- POST /wave  {"steps":[{"strength":0-100,"seconds":>0}],"loop":false}',
      "- POST /stop",
      '- POST /heat  {"on":true}',
      "",
      "MCP 接口（同一端口）：",
      "- POST /mcp（Streamable HTTP，JSON-RPC 2.0）",
      "- 工具：vibrate(level, seconds?)、wave(steps, loop?)、stop()、get_status()",
      "",
      "请根据以上信息配置你的 HTTP/MCP 客户端。控制震动时单次持续至少 30 秒，避免用户还没读完回复就结束。",
    ].join("\n");
  }

  servicePromptCopyBtn.addEventListener("click", async () => {
    const ok = await copyText(servicePromptText.value, servicePromptCopyBtn);
    servicePromptCopied.textContent = ok ? "已复制" : "复制失败";
    servicePromptCopied.hidden = false;
    window.setTimeout(() => {
      servicePromptCopied.hidden = true;
    }, 1800);
  });

  function normalizeAiState(raw) {
    const list = (value) => (Array.isArray(value) ? value : []);
    const positiveInt = (value, fallback) => {
      const n = Number(value);
      return Number.isInteger(n) && n >= 1 ? n : fallback;
    };
    const effort = (value, fallback) =>
      typeof value === "string" && ["none", "low", "medium", "high"].includes(value)
        ? value
        : fallback;
    const providers = list(raw && raw.providers).map((provider) => ({
      id: Number(provider.id),
      name: typeof provider.name === "string" ? provider.name : "",
      base_url: typeof provider.base_url === "string" ? provider.base_url : "",
      api_key: typeof provider.api_key === "string" ? provider.api_key : "",
    }));
    const models = list(raw && raw.models).map((model) => ({
      id: Number(model.id),
      provider_id: Number(model.provider_id),
      provider_name: typeof model.provider_name === "string" ? model.provider_name : "",
      model: typeof model.model === "string" ? model.model : "",
    }));
    const rawRoles = (raw && raw.roles) || {};
    const role = (key, fallbackEffort) => {
      const value = rawRoles[key] || {};
      const modelId = Number(value.model_id);
      return {
        model_id: Number.isInteger(modelId) && modelId > 0 ? modelId : null,
        reasoning_effort: effort(value.reasoning_effort, fallbackEffort),
      };
    };
    return {
      providers,
      models,
      roles: {
        chat: role("chat", "low"),
        memory: role("memory", "none"),
        assist: role("assist", "low"),
      },
      system_prompt: typeof (raw && raw.system_prompt) === "string" ? raw.system_prompt : "",
      default_system_prompt:
        typeof (raw && raw.default_system_prompt) === "string" ? raw.default_system_prompt : "",
      reasoning_effort:
        typeof (raw && raw.reasoning_effort) === "string" && raw.reasoning_effort
          ? raw.reasoning_effort
          : "low",
      theme:
        typeof (raw && raw.theme) === "string" && ["light", "dark", "system"].includes(raw.theme)
          ? raw.theme
          : "system",
      accent:
        typeof (raw && raw.accent) === "string" && ["pink", "blue"].includes(raw.accent)
          ? raw.accent
          : "pink",
      shared_skill: typeof (raw && raw.shared_skill) === "string" ? raw.shared_skill : "",
      skill: typeof (raw && raw.skill) === "string" ? raw.skill : "",
      default_skill: typeof (raw && raw.default_skill) === "string" ? raw.default_skill : "",
      active_device_kind:
        typeof (raw && raw.active_device_kind) === "string" ? raw.active_device_kind : "",
      device_skills: list(raw && raw.device_skills)
        .map((device) => ({
          kind: typeof (device && device.kind) === "string" ? device.kind : "",
          name: typeof (device && device.name) === "string" ? device.name : "",
          active: Boolean(device && device.active),
          skill: typeof (device && device.skill) === "string" ? device.skill : "",
          default_skill:
            typeof (device && device.default_skill) === "string" ? device.default_skill : "",
        }))
        .filter((device) => device.kind),
      auto_interval_layers: positiveInt(raw && raw.auto_interval_layers, 2),
      auto_ref_layers: positiveInt(raw && raw.auto_ref_layers, 3),
      context_budget: positiveInt(raw && raw.context_budget, 500000),
      min_vibrate_level: Number.isFinite(Number(raw && raw.min_vibrate_level))
        ? Number(raw.min_vibrate_level)
        : 15,
      min_vibrate_seconds: Number.isFinite(Number(raw && raw.min_vibrate_seconds))
        ? Number(raw.min_vibrate_seconds)
        : 30,
      heartbeat_level: Number.isFinite(Number(raw && raw.heartbeat_level))
        ? Number(raw.heartbeat_level)
        : 25,
      personas: list(raw && raw.personas),
      worldbooks: list(raw && raw.worldbooks),
      user_cards: list(raw && raw.user_cards),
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
    const links = [];
    let text = String(escaped).replace(/`([^`\n]+)`/g, (_, code) => {
      codes.push(code);
      return `\u0001${codes.length - 1}\u0001`;
    });
    // 链接先生成占位符，避免后续粗体/斜体替换改写 href、属性或标签文本中的下划线/星号。
    text = text.replace(
      /\[([^\]\n]+)\]\((https?:\/\/[^\s)]+)\)/g,
      (_, label, url) => {
        links.push(`<a href="${url}" target="_blank" rel="noopener noreferrer">${label}</a>`);
        return `\u0002${links.length - 1}\u0002`;
      }
    );
    text = text.replace(/\*\*([^\n*]+)\*\*/g, "<strong>$1</strong>");
    text = text.replace(/(^|[^*])\*([^*\n]+)\*/g, "$1<em>$2</em>");
    text = text.replace(/(^|[^A-Za-z0-9_])_([^_\n]+)_/g, "$1<em>$2</em>");
    const allowedMarks = new Set([
      "emphasis",
      "censored",
      "strikethrough",
      "highlight",
      "underline",
      "handwritten",
      "messy",
    ]);
    text = text.replace(
      /&lt;span class=(?:&quot;|&#39;|')([a-z]+)(?:&quot;|&#39;|')&gt;/g,
      (match, cls) =>
        allowedMarks.has(cls) ? `<span class="ai-mark ai-mark-${cls}">` : match
    );
    if (text.includes('class="ai-mark')) {
      text = text.replace(/&lt;\/span&gt;/g, "</span>");
    }
    text = text.replace(/&lt;br\s*\/?&gt;/g, "<br>");
    text = text.replace(
      /(&quot;|“)([\s\S]*?)(&quot;|”)/g,
      '<span class="ai-dialogue">$1$2$3</span>'
    );
    text = text.replace(/\[([^\]\n]+?)\]/g, '<span class="ai-action">[$1]</span>');
    text = text.replace(/\(([^)\n]+?)\)/g, '<span class="ai-action">($1)</span>');
    text = text.replace(/【([^】\n]+?)】/g, '<span class="ai-action">【$1】</span>');
    text = text.replace(/&lt;([\s\S]*?)&gt;/g, '<span class="ai-action">&lt;$1&gt;</span>');
    text = text.replace(/\u0001(\d+)\u0001/g, (_, index) => `<code>${codes[Number(index)]}</code>`);
    text = text.replace(/\u0002(\d+)\u0002/g, (_, index) => links[Number(index)]);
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
      html += `<p>${paragraph.join("<br>")}</p>`;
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

  async function copyText(text, button, restoreLabel = "复制") {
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
      if (button.isConnected) button.textContent = restoreLabel;
    }, 1200);
    if (!ok) console.error("复制失败");
  }

  function createMessageNode(message, options = {}) {
    const role = message.role === "user" ? "user" : "assistant";
    const row = document.createElement("div");
    row.className = `ai-msg ${role}`;
    if (message.id != null) row.dataset.id = String(message.id);
    if (options.streaming) row.classList.add("is-streaming");
    const rawControls = Array.isArray(message.control) ? message.control : [];
    const visibleControls = rawControls.filter(
      (entry) => entry && typeof entry === "object" && entry.action !== "stop"
    );
    const showControlFlag =
      message.has_control && (visibleControls.length > 0 || rawControls.length === 0);
    if (showControlFlag) row.classList.add("is-control");
    const col = document.createElement("div");
    col.className = "ai-bubble-col";
    if (Number.isInteger(options.layer)) {
      const layer = document.createElement("span");
      layer.className = "ai-layer";
      layer.textContent = `#${options.layer}`;
      layer.title = `第 ${options.layer} 层`;
      col.appendChild(layer);
    }
    if (showControlFlag) {
      col.appendChild(buildControlFlag(visibleControls));
    }
    const bubble = document.createElement("div");
    bubble.className = "ai-bubble";
    const initialContent = typeof message.content === "string" ? message.content : "";
    bubble.innerHTML = renderMarkdown(initialContent);
    col.appendChild(bubble);
    row.appendChild(col);
    return { row, bubble };
  }

  function formatControlSeconds(value) {
    const n = Number(value);
    if (!Number.isFinite(n) || n <= 0) return "--";
    return Number.isInteger(n) ? String(n) : n.toFixed(1).replace(/\.0$/, "");
  }

  function buildControlFlag(controls) {
    const flag = document.createElement("button");
    flag.type = "button";
    flag.className = "ai-control-flag";
    flag.setAttribute("aria-haspopup", "dialog");
    flag.setAttribute("aria-label", "已触发设备控制，点击查看控制指令");
    flag.innerHTML =
      '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="7.5" y="5" width="9" height="14" rx="2"/><path d="M4.5 9.5c-.8 1.6-.8 3.4 0 5M19.5 9.5c.8 1.6.8 3.4 0 5M2.5 7.5c-1.2 2.8-1.2 6.2 0 9M21.5 7.5c1.2 2.8 1.2 6.2 0 9"/></svg><span>已触发设备控制</span><svg class="ai-control-chevron" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M9 6l6 6-6 6"/></svg>';
    flag.addEventListener("click", () => openAiControlModal(controls));
    return flag;
  }

  function markMessageControl(row, controls = []) {
    if (!row || !row.classList.contains("ai-msg") || row.classList.contains("user")) return;
    row.classList.add("is-control");
    const col = row.querySelector(".ai-bubble-col");
    if (!col) return;
    const flag = buildControlFlag(controls);
    const existing = col.querySelector(".ai-control-flag");
    if (existing) {
      existing.replaceWith(flag);
      return;
    }
    const bubble = col.querySelector(".ai-bubble");
    if (bubble) col.insertBefore(flag, bubble);
    else col.appendChild(flag);
  }

  function controlItemElement(entry) {
    const item = document.createElement("section");
    item.className = "ai-control-item";
    const head = document.createElement("div");
    head.className = "ai-control-item-head";
    const title = document.createElement("strong");
    title.className = "ai-control-title";
    const badge = document.createElement("span");
    badge.className = "ai-control-badge";
    head.append(title, badge);
    item.appendChild(head);

    const metrics = document.createElement("div");
    metrics.className = "ai-control-metrics";
    const addMetric = (label, value) => {
      const box = document.createElement("div");
      box.className = "ai-control-metric";
      const labelEl = document.createElement("span");
      labelEl.textContent = label;
      const valueEl = document.createElement("strong");
      valueEl.textContent = value;
      box.append(labelEl, valueEl);
      metrics.appendChild(box);
    };
    const desc = document.createElement("p");
    desc.className = "ai-control-desc";

    const action = typeof entry.action === "string" ? entry.action : "";
    if (action === "vibrate") {
      const level = Number(entry.level);
      const seconds = Number(entry.seconds);
      const timed = Number.isFinite(seconds) && seconds > 0;
      title.textContent = "震动";
      badge.textContent = timed ? "定时" : "持续";
      addMetric("强度", `${Number.isFinite(level) ? Math.round(level) : "--"} / 100`);
      addMetric("时长", timed ? `${formatControlSeconds(seconds)} 秒` : "持续");
      desc.textContent = timed
        ? "按该强度持续指定时长，结束后自动停止。"
        : "按该强度持续输出，直到收到下一次控制指令或手动停止。";
      item.append(metrics, desc);
    } else if (action === "wave") {
      const steps = Array.isArray(entry.step_list) ? entry.step_list : [];
      const loop = Boolean(entry.loop);
      const total = steps.reduce((sum, step) => {
        const seconds = Number(step && step.seconds);
        return sum + (Number.isFinite(seconds) && seconds > 0 ? seconds : 0);
      }, 0);
      title.textContent = "波形序列";
      badge.textContent = loop ? "循环" : "单次";
      addMetric("步数", `${steps.length} 步`);
      addMetric("总时长", `${formatControlSeconds(total)} 秒`);
      desc.textContent = loop
        ? "按顺序循环播放每一段，直到收到停止指令。"
        : "按顺序播放一次每一段，全部结束后自动停止。";
      item.append(metrics, desc);
      if (steps.length) {
        const list = document.createElement("ol");
        list.className = "ai-control-steps";
        steps.forEach((step, index) => {
          const strength = Math.max(0, Math.min(100, Number(step && step.strength) || 0));
          const seconds = Number(step && step.seconds);
          const li = document.createElement("li");
          li.className = "ai-control-step";
          const no = document.createElement("span");
          no.className = "ai-control-step-no";
          no.textContent = String(index + 1);
          const track = document.createElement("span");
          track.className = "ai-control-step-bar";
          const fill = document.createElement("span");
          fill.className = "ai-control-step-fill";
          fill.style.width = `${strength}%`;
          track.appendChild(fill);
          const text = document.createElement("span");
          text.className = "ai-control-step-text";
          text.textContent = `强度 ${Math.round(strength)}% · ${formatControlSeconds(seconds)} 秒`;
          li.append(no, track, text);
          list.appendChild(li);
        });
        item.appendChild(list);
      }
    } else {
      title.textContent = "设备控制";
      badge.textContent = "未知";
      desc.textContent =
        typeof entry.error === "string" && entry.error
          ? `执行失败：${entry.error}`
          : "未识别的控制指令。";
      item.appendChild(desc);
    }
    return item;
  }

  function renderAiControlModal(controls) {
    const entries = Array.isArray(controls)
      ? controls.filter(
          (entry) => entry && typeof entry === "object" && entry.action !== "stop"
        )
      : [];
    aiControlList.replaceChildren();
    if (!entries.length) {
      const empty = document.createElement("p");
      empty.className = "ai-control-desc";
      empty.textContent = "未记录具体控制参数。";
      aiControlList.appendChild(empty);
    } else {
      entries.forEach((entry) => aiControlList.appendChild(controlItemElement(entry)));
    }
  }

  function openAiControlModal(controls) {
    aiControlModalControls = Array.isArray(controls) ? controls : null;
    renderAiControlModal(aiControlModalControls);
    openModal(aiControlModal, aiControlClose);
  }

  function renderAiMessageWindow(preserveScroll = false) {
    const oldHeight = aiMessages.scrollHeight;
    const oldTop = aiMessages.scrollTop;
    aiMessages.replaceChildren();
    if (!aiMessagesList.length) {
      const empty = document.createElement("p");
      empty.className = "ai-chat-empty";
      empty.textContent = aiEmptyText;
      aiMessages.appendChild(empty);
      return;
    }
    const start = Math.max(0, aiMessagesList.length - aiMessageWindow);
    let layer = aiMessagesList
      .slice(0, start)
      .filter((message) => !message.is_opening).length;
    aiMessagesList.slice(start).forEach((message) => {
      const messageLayer = message.is_opening ? 0 : ++layer;
      aiMessages.appendChild(createMessageNode(message, { layer: messageLayer }).row);
    });
    if (preserveScroll) {
      aiMessages.scrollTop = oldTop + (aiMessages.scrollHeight - oldHeight);
    }
  }

  function renderAiMessages(messages, emptyText) {
    aiMessagesList = Array.isArray(messages) ? messages.slice() : [];
    aiEmptyText = emptyText || "还没有消息，发送第一条消息开始角色扮演。";
    aiMessageWindow = 10;
    renderAiMessageWindow();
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
    return Boolean(last && last.role === "assistant" && !last.is_opening);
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

  function formatCompressionSummary(payload) {
    const merged = Number(payload && payload.merged_rows) || 0;
    const deleted = Number(payload && payload.deleted_rows) || 0;
    const reduced = Number(payload && payload.tokens_reduced) || 0;
    const attempt = Number(payload && payload.attempt) || 1;
    return `第 ${attempt} 次压缩完成：合并/删除 ${merged + deleted} 行，缩减 ${reduced} tokens`;
  }

  function renderUsage(usage) {
    if (!usage || typeof usage !== "object") {
      aiUsage.hidden = true;
      aiUsageSegments.replaceChildren();
      return;
    }
    aiUsage.hidden = false;
    const used = Math.max(0, Number(usage.used) || 0);
    const budget = Math.max(1, Number(usage.budget) || 500000);
    const percent = Math.max(0, Number(usage.percent) || 0);
    aiUsageNumbers.textContent = `${used.toLocaleString("en-US")} / ${budget.toLocaleString("en-US")} tokens`;
    aiUsagePercent.textContent = `${percent.toFixed(2)}%`;
    const clamped = Math.min(100, percent);
    aiUsageFill.style.width = `${clamped}%`;
    aiUsageBar.setAttribute("aria-valuenow", String(clamped));
    const tone = used > budget ? "over" : percent >= 80 ? "warn" : "ok";
    aiUsageBar.dataset.tone = tone;
    aiUsagePercent.dataset.tone = tone;
    aiUsageSegments.replaceChildren();
    const segments = Array.isArray(usage.segments) ? usage.segments : [];
    segments.forEach((segment) => {
      const tokens = Math.max(0, Number(segment && segment.tokens) || 0);
      const row = document.createElement("div");
      row.className = "ai-usage-segment";
      const label = document.createElement("span");
      label.className = "ai-usage-segment-label";
      label.textContent = (segment && (segment.label || segment.key)) || "分段";
      const value = document.createElement("span");
      value.className = "ai-usage-segment-tokens";
      value.textContent = `${tokens.toLocaleString("en-US")} tokens`;
      const bar = document.createElement("span");
      bar.className = "ai-usage-segment-bar";
      const fill = document.createElement("span");
      fill.className = "ai-usage-segment-fill";
      fill.style.width = `${used > 0 ? Math.min(100, (tokens / used) * 100) : 0}%`;
      bar.appendChild(fill);
      row.append(label, value, bar);
      aiUsageSegments.appendChild(row);
    });
    aiUsageDetail.hidden = !aiUsageExpanded;
    aiUsageToggle.setAttribute("aria-expanded", aiUsageExpanded ? "true" : "false");
    aiUsageToggleHint.textContent = aiUsageExpanded ? "收起明细分段" : "展开明细分段";
  }

  async function refreshUsage(pendingOverride) {
    if (!api) return;
    const session = activeAiSession();
    if (!session) {
      aiUsageToken += 1;
      renderUsage(null);
      updateCompressionControls();
      return;
    }
    const sessionId = session.id;
    const pending =
      typeof pendingOverride === "string" ? pendingOverride : aiInput.value || "";
    const token = ++aiUsageToken;
    try {
      const usage = await api.ai_context_usage(
        sessionId,
        pending.trim() ? pending : null
      );
      if (token !== aiUsageToken || String(activeAiSessionId) !== String(sessionId)) return;
      renderUsage(usage);
    } catch (err) {
      if (token !== aiUsageToken || String(activeAiSessionId) !== String(sessionId)) return;
      renderUsage(null);
    }
  }

  function formatHudTime(seconds) {
    const total = Math.max(0, Math.ceil(Number(seconds) || 0));
    const minutes = Math.floor(total / 60);
    const rest = total % 60;
    return `${String(minutes).padStart(2, "0")}:${String(rest).padStart(2, "0")}`;
  }

  function hudColor(name, fallback) {
    const value = getComputedStyle(document.documentElement).getPropertyValue(name).trim();
    return value || fallback;
  }

  function drawHudGraphGrid(ctx, w, h, padL, padR, padT, padB) {
    const plotW = w - padL - padR;
    const plotH = h - padT - padB;
    ctx.strokeStyle = hudColor("--hud-grid", "rgba(37, 99, 235, 0.10)");
    ctx.lineWidth = 1;
    for (let i = 1; i <= 3; i += 1) {
      const y = padT + (plotH * i) / 4;
      ctx.beginPath();
      ctx.moveTo(padL, y);
      ctx.lineTo(padL + plotW, y);
      ctx.stroke();
    }
  }

  function traceHudSmoothPath(ctx, points) {
    if (!points.length) return;
    ctx.moveTo(points[0][0], points[0][1]);
    for (let i = 1; i < points.length - 1; i += 1) {
      const xc = (points[i][0] + points[i + 1][0]) / 2;
      const yc = (points[i][1] + points[i + 1][1]) / 2;
      ctx.quadraticCurveTo(points[i][0], points[i][1], xc, yc);
    }
    const last = points[points.length - 1];
    ctx.lineTo(last[0], last[1]);
  }

  function drawHudWavePath(ctx, w, h, points, active, baselineY, plotTop, color) {
    const bottom = baselineY == null ? h : baselineY;
    const top = plotTop == null ? 0 : plotTop;
    if (!points.length) return;

    ctx.beginPath();
    ctx.moveTo(points[0][0], bottom);
    ctx.lineTo(points[0][0], points[0][1]);
    for (let i = 1; i < points.length - 1; i += 1) {
      const xc = (points[i][0] + points[i + 1][0]) / 2;
      const yc = (points[i][1] + points[i + 1][1]) / 2;
      ctx.quadraticCurveTo(points[i][0], points[i][1], xc, yc);
    }
    const last = points[points.length - 1];
    ctx.lineTo(last[0], last[1]);
    ctx.lineTo(last[0], bottom);
    ctx.closePath();
    const lineColor = color
      ? color
      : active
        ? hudColor("--hud-wave-line", "#2563eb")
        : hudColor("--hud-muted", "rgba(37, 99, 235, 0.45)");
    const topY = points.reduce((minY, [, y]) => Math.min(minY, y), bottom);
    const gradient = ctx.createLinearGradient(0, topY, 0, bottom);
    gradient.addColorStop(0, lineColor);
    gradient.addColorStop(0.55, lineColor);
    gradient.addColorStop(1, "transparent");
    ctx.save();
    ctx.globalAlpha = active ? 0.22 : 0.1;
    ctx.fillStyle = gradient;
    ctx.fill();
    ctx.restore();

    ctx.save();
    ctx.beginPath();
    traceHudSmoothPath(ctx, points);
    ctx.lineJoin = "round";
    ctx.lineCap = "round";
    if (active) {
      ctx.globalAlpha = 0.14;
      ctx.strokeStyle = lineColor;
      ctx.lineWidth = 6;
      ctx.stroke();
    }
    ctx.globalAlpha = 1;
    ctx.strokeStyle = lineColor;
    ctx.lineWidth = 1.75;
    ctx.stroke();
    ctx.restore();
  }

  function drawAiHudWave(deviceState) {
    if (!aiHudCanvas || aiHudPanel.hidden) return;
    drawWaveChart(aiHudCanvas, deviceVibrationState(deviceState));
  }

  function drawDashWave(deviceState) {
    if (!dashWaveCanvas || deviceDashboardView.hidden) return;
    drawWaveChart(dashWaveCanvas, deviceVibrationState(deviceState));
  }

  function drawWaveChart(canvas, current) {
    const rect = canvas.getBoundingClientRect();
    if (rect.width <= 0 || rect.height <= 0) return;
    const dpr = window.devicePixelRatio || 1;
    const width = Math.max(1, Math.floor(rect.width * dpr));
    const height = Math.max(1, Math.floor(rect.height * dpr));
    if (canvas.width !== width || canvas.height !== height) {
      canvas.width = width;
      canvas.height = height;
    }
    const ctx = canvas.getContext("2d");
    if (!ctx) return;
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    const w = rect.width;
    const h = rect.height;
    ctx.clearRect(0, 0, w, h);

    const padL = 8;
    const padR = 8;
    const padT = 10;
    const padB = 22;
    const plotW = Math.max(1, w - padL - padR);
    const plotH = Math.max(1, h - padT - padB);
    const windowMs = 30000;
    const sampleMs = 100;
    const now = performance.now();
    const multi = Boolean(current.multiChannel);
    const channels =
      Array.isArray(current.channels) && current.channels.length === 3
        ? current.channels
        : [0, current.strength, 0];

    if (!hudWaveHistory.length) {
      const count = Math.round(windowMs / sampleMs);
      for (let i = 0; i < count; i += 1) {
        hudWaveHistory.push({
          t: now - (count - i) * sampleMs,
          channels: [0, 0, 0],
          active: false,
        });
      }
      hudWaveHistoryLast = now - sampleMs;
    }
    if (now - hudWaveHistoryLast >= sampleMs) {
      hudWaveHistory.push({ t: now, channels, active: current.active });
      hudWaveHistoryLast = now;
    }
    const cutoff = now - windowMs;
    while (hudWaveHistory.length && hudWaveHistory[0].t < cutoff) hudWaveHistory.shift();

    drawHudGraphGrid(ctx, w, h, padL, padR, padT, padB);

    const currentX = padL + plotW;
    const recentActive =
      current.active || hudWaveHistory.some((item) => item.active && item.t >= now - 2000);
    const fallbackColor = recentActive
      ? hudColor("--hud-wave-line", "#2563eb")
      : hudColor("--hud-muted", "rgba(37, 99, 235, 0.45)");
    const series = multi
      ? [0, 1, 2].map((ch) => ({
          index: ch,
          color: CHANNEL_COLORS[ch],
          value: channels[ch],
        }))
      : [{ index: 1, color: fallbackColor, value: current.strength }];

    for (const line of series) {
      const points = [];
      for (const item of hudWaveHistory) {
        if (item.t < cutoff) continue;
        const value = Array.isArray(item.channels)
          ? item.channels[line.index] || 0
          : line.index === 1
            ? item.value || 0
            : 0;
        const x = padL + ((item.t - cutoff) / windowMs) * plotW;
        const oscillation = item.active
          ? Math.sin((item.t / 1000) * 6 + x * 0.05) * (0.02 + 0.04 * value)
          : 0;
        const shaped = Math.max(0, Math.min(1, value + oscillation));
        points.push([x, padT + plotH - shaped * plotH]);
      }
      const currentOscillation = current.active
        ? Math.sin((now / 1000) * 6 + currentX * 0.05) * (0.02 + 0.04 * line.value)
        : 0;
      const currentValue = Math.max(0, Math.min(1, line.value + currentOscillation));
      const currentY = padT + plotH - currentValue * plotH;
      if (!points.length || points[points.length - 1][0] < currentX - 1) {
        points.push([currentX, currentY]);
      }
      drawHudWavePath(
        ctx,
        w,
        h,
        points,
        recentActive,
        padT + plotH,
        padT,
        multi ? line.color : undefined
      );

      ctx.fillStyle = line.color;
      if (recentActive) {
        const pulse = (Math.sin(now / 300) + 1) / 2;
        ctx.save();
        ctx.globalAlpha = 0.28 * (1 - pulse * 0.5);
        ctx.beginPath();
        ctx.arc(currentX, currentY, 7 + pulse * 4, 0, Math.PI * 2);
        ctx.fill();
        ctx.restore();
      }
      ctx.beginPath();
      ctx.arc(currentX, currentY, 3.5, 0, Math.PI * 2);
      ctx.fill();
      ctx.save();
      ctx.globalAlpha = 0.9;
      ctx.fillStyle = hudColor("--hud-wave-bg", "#ffffff");
      ctx.beginPath();
      ctx.arc(currentX, currentY, 1.4, 0, Math.PI * 2);
      ctx.fill();
      ctx.restore();
    }

    ctx.fillStyle = hudColor("--hud-muted", "rgba(37, 99, 235, 0.55)");
    ctx.font = '10px "Segoe UI", "Noto Sans SC", sans-serif';
    ctx.textBaseline = "top";
    const labels = [
      { x: padL, text: "-30s", align: "left" },
      { x: padL + plotW / 3, text: "-20s", align: "center" },
      { x: padL + (plotW * 2) / 3, text: "-10s", align: "center" },
      { x: padL + plotW, text: "现在", align: "right" },
    ];
    for (const label of labels) {
      ctx.textAlign = label.align;
      ctx.fillText(label.text, label.x, padT + plotH + 6);
    }
  }

  function deviceVibrationState(deviceState) {
    const caps = deviceCapabilities(deviceState);
    const idle = { strength: 0, active: false, channels: [0, 0, 0], multiChannel: caps.stretch };
    if (!deviceState || deviceState.phase !== "connected") return idle;
    if (deviceState.sound_on) {
      const level = Math.max(0, Math.min(1, Number(deviceState.level) / 50));
      return {
        strength: level,
        active: Boolean(deviceState.sound_running) || level > 0,
        channels: [level, level, level],
        multiChannel: caps.stretch,
      };
    }
    const wave = deviceState.wave || EMPTY_WAVE;
    if (wave.active) {
      const channels = [
        clamp01(Number(wave.stretch) / 100),
        clamp01(Number(wave.vibration_a) / 100),
        clamp01(Number(wave.vibration_b) / 100),
      ];
      return {
        strength: clamp01(Number(wave.strength) / 100),
        active: true,
        channels,
        multiChannel: caps.stretch,
      };
    }
    if (deviceState.running) {
      const levels = stateLevels(deviceState);
      const channels = [
        clamp01(levels.stretch / 100),
        clamp01(levels.vibration_a / 100),
        clamp01(levels.vibration_b / 100),
      ];
      const strength = Math.max(...channels);
      return { strength, active: true, channels, multiChannel: caps.stretch };
    }
    return idle;
  }

  function presetModeLabel(value) {
    const n = Number(value);
    return Number.isInteger(n) && n >= 1 && n <= 10 ? `模式 ${n}` : "待机";
  }

  function controlSourceLabel(deviceState) {
    if (deviceState && deviceState.ai_controlled) {
      return { title: "AI 控制中", summaryPrefix: "AI " };
    }
    if (deviceState && deviceState.interface_controlled) {
      return { title: "接口控制中", summaryPrefix: "接口" };
    }
    return null;
  }

  function deriveControlDashboard(deviceState) {
    const connected = Boolean(deviceState && deviceState.phase === "connected");
    const wave = (deviceState && deviceState.wave) || EMPTY_WAVE;
    const view = {
      tone: "idle",
      title: "设备待机",
      summary: connected ? "已连接，等待控制指令" : "等待连接设备",
      mode: "待机",
      levelText: "--",
      durationText: "--",
      loopText: "关",
      countdown: "--",
    };
    if (!connected) {
      return {
        ...view,
        title: "设备未连接",
        summary:
          deviceState && deviceState.phase === "connecting"
            ? "正在连接设备…"
            : "连接设备后可开始控制",
      };
    }
    if (deviceState && deviceState.sound_on) {
      const level = Math.round((Number(deviceState.level) || 0) * 2);
      const active = Boolean(deviceState.sound_running) || level > 0;
      return {
        ...view,
        tone: active ? "ok" : "idle",
        title: active ? "声音共鸣中" : "声音共鸣",
        summary: active ? `按系统音量实时输出 · 强度 ${level} / 100` : "已开启，等待音频",
        mode: "共鸣",
        levelText: `${level} / 100`,
        durationText: active ? "∞" : "--",
        countdown: active ? "∞" : "--",
      };
    }
    if (wave.active) {
      const remaining = Math.max(0, Math.ceil(Number(wave.remaining) || 0));
      const strength = Math.round(Number(wave.strength) || 0);
      const controller = controlSourceLabel(deviceState);
      const waveDetail = deviceCapabilities(deviceState).stretch
        ? `伸缩 ${Math.round(Number(wave.stretch) || 0)}% · 震动 ${Math.round(
            Number(wave.vibration_a) || 0
          )}%/${Math.round(Number(wave.vibration_b) || 0)}%`
        : `强度 ${strength}%`;
      return {
        ...view,
        tone: "ok",
        title: controller ? controller.title : "波形播放中",
        summary: `第 ${wave.index}/${wave.total} 步 · ${waveDetail} · 剩余 ${remaining} 秒${wave.loop ? " · 循环" : ""}`,
        mode: "序列",
        levelText: `${strength}%`,
        durationText: wave.loop
          ? `${Math.floor(Number(wave.elapsed) || 0)}/∞`
          : `${Math.floor(Number(wave.elapsed) || 0)}/${Math.round(Number(wave.duration) || 0)}`,
        loopText: wave.loop ? "开" : "关",
        countdown: formatHudTime(remaining),
      };
    }
    if (dragDragging) {
      return {
        ...view,
        tone: "ok",
        title: "指滑遥控中",
        summary: `强度 ${dragValue} / 100`,
        mode: "指滑",
        levelText: `${dragValue} / 100`,
        durationText: "∞",
        countdown: "∞",
      };
    }
    if (deviceState && deviceState.running) {
      const caps = deviceCapabilities(deviceState);
      const intensity = Number(deviceState.intensity);
      let levelText = Number.isFinite(intensity) ? `${Math.round(intensity)} / 100` : "--";
      const preset =
        caps.presets &&
        Number.isInteger(deviceState.mode) &&
        deviceState.mode >= 1 &&
        deviceState.mode <= 10;
      const mode = preset ? presetModeLabel(deviceState.mode) : "恒定";
      const controller = controlSourceLabel(deviceState);
      if (caps.stretch) {
        const levels = stateLevels(deviceState);
        const strength = Math.round(
          Math.max(levels.stretch, levels.vibration_a, levels.vibration_b)
        );
        levelText = `${strength} / 100`;
        const detail = `伸缩 ${Math.round(levels.stretch)}% · 震动 ${Math.round(
          levels.vibration_a
        )}%/${Math.round(levels.vibration_b)}%`;
        return {
          ...view,
          tone: "ok",
          title: controller ? controller.title : "震动中",
          summary: controller
            ? `${controller.summaryPrefix}正在控制设备 · ${detail}`
            : `恒定输出中 · ${detail}`,
          mode,
          levelText,
          durationText: "∞",
          countdown: "∞",
        };
      }
      if (controller) {
        return {
          ...view,
          tone: "ok",
          title: controller.title,
          summary: `${controller.summaryPrefix}正在控制设备 · 强度 ${levelText}`,
          mode,
          levelText,
          durationText: "∞",
          countdown: "∞",
        };
      }
      if (preset) {
        return {
          ...view,
          tone: "ok",
          title: "预设模式中",
          summary: `${mode}输出中`,
          mode,
          levelText,
          durationText: "∞",
          countdown: "∞",
        };
      }
      return {
        ...view,
        tone: "ok",
        title: "震动中",
        summary: `恒定输出中 · 强度 ${levelText}`,
        mode,
        levelText,
        durationText: "∞",
        countdown: "∞",
      };
    }
    return view;
  }

  /** 把共享的 HUD 派生结果写进任意一组字段元素（控制页 / AI 页共用）。 */
  function applyHudView(view, elements) {
    if (elements.title) elements.title.textContent = view.title;
    if (elements.summary) elements.summary.textContent = view.summary;
    if (elements.level) elements.level.textContent = view.levelText;
    if (elements.remaining) elements.remaining.textContent = view.countdown;
    if (elements.mode) elements.mode.textContent = view.mode;
    if (elements.loop) elements.loop.textContent = view.loopText;
    if (elements.progress) elements.progress.textContent = view.durationText;
  }

  function renderControlDashboard(s) {
    if (!deviceDashboardView || deviceDashboardView.hidden) return;
    const view = deriveControlDashboard(s);
    applyHudView(view, {
      title: dashTitle,
      summary: dashSummary,
      level: dashLevel,
      remaining: dashRemaining,
      mode: dashMode,
      loop: dashLoop,
      progress: dashProgress,
    });
    const live = view.tone === "ok";
    deviceDashboardView.classList.toggle("is-live", live);
    deviceZone.classList.toggle("is-live", live);
    const connected = s.phase === "connected";
    const active = connected && (dragDragging || deviceVibrationState(s).active);
    const canStart = connected && !s.sound_on && !(s.wave && s.wave.active);
    dashStopBtn.disabled = !connected || (!active && !canStart);
    dashStopBtn.textContent = active ? "停止" : "启动";
    drawDashWave(s);
  }

  function renderAiHudContext() {
    if (!aiHudContext) return;
    const location = (aiHudGlobal.location || "").trim();
    const curTime = (aiHudGlobal.curTime || "").trim();
    const parts = [];
    parts.push(location ? `地点 ${location}` : "地点 --");
    parts.push(curTime ? `时间 ${curTime}` : "时间 --");
    aiHudContext.textContent = parts.join("\n");
  }

  async function loadAiHudGlobalData(force = false) {
    if (!api || activeAiSessionId == null) {
      aiHudGlobal = {
        sessionId: null,
        location: "",
        curTime: "",
        elapsed: "",
        isLewd: "",
      };
      aiHudGlobalLastFetch = 0;
      renderAiHudContext();
      return;
    }
    const sid = Number(activeAiSessionId);
    if (!force && aiHudGlobalLoading) return;
    if (!force && aiHudGlobal.sessionId === sid && Date.now() - aiHudGlobalLastFetch < 5000) {
      return;
    }
    aiHudGlobalLoading = true;
    try {
      const data = await api.memory_table_rows(sid, "global_data");
      if (Number(activeAiSessionId) !== sid) return;
      const row = Array.isArray(data && data.rows) ? data.rows[0] : null;
      aiHudGlobal = {
        sessionId: sid,
        location: row && typeof row["当前详细地点"] === "string" ? row["当前详细地点"] : "",
        curTime: row && typeof row["当前时间"] === "string" ? row["当前时间"] : "",
        elapsed: row && typeof row["经过的时间"] === "string" ? row["经过的时间"] : "",
        isLewd: row && typeof row["是否色色"] === "string" ? row["是否色色"] : "",
      };
      aiHudGlobalLastFetch = Date.now();
      renderAiHudContext();
    } catch (err) {
      if (Number(activeAiSessionId) === sid) {
        aiHudGlobal = {
          sessionId: sid,
          location: "",
          curTime: "",
          elapsed: "",
          isLewd: "",
        };
        aiHudGlobalLastFetch = Date.now();
        renderAiHudContext();
      }
    } finally {
      aiHudGlobalLoading = false;
    }
  }

  function renderAiControlStatus(deviceState) {
    const session = activeAiSession();
    if (!session) {
      aiHud.hidden = true;
      aiHudStopBtn.disabled = true;
      renderAiHudContext();
      return;
    }
    aiHud.hidden = false;
    renderAiHudContext();
    if (aiHudGlobal.sessionId !== session.id) {
      aiHudGlobal = {
        sessionId: null,
        location: "",
        curTime: "",
        elapsed: "",
        isLewd: "",
      };
      aiHudGlobalLastFetch = 0;
    }
    void loadAiHudGlobalData();
    const view = deriveControlDashboard(deviceState);
    applyHudView(view, {
      title: aiHudTitle,
      mode: aiHudMode,
      level: aiHudLevel,
      remaining: aiHudRemaining,
      loop: aiHudLoop,
      progress: aiHudProgress,
    });
    aiHudStopBtn.disabled = !deviceVibrationState(deviceState).active;
    drawAiHudWave(deviceState);
  }

  async function loadAiHudRows(tableId) {
    if (!api || activeAiSessionId == null) return;
    const sid = Number(activeAiSessionId);
    try {
      const data = await api.memory_table_rows(sid, tableId);
      if (Number(activeAiSessionId) !== sid || aiHudMemory.selectedId !== tableId) return;
      aiHudMemory.rows = Array.isArray(data.rows) ? data.rows : [];
      renderAiHudMemory();
    } catch (err) {
      if (Number(activeAiSessionId) !== sid) return;
      aiHudMemory.rows = [];
      renderAiHudMemory();
    }
  }

  function renderAiHudMemory() {
    const tables = aiHudMemory.tables || [];
    const selected = tables.find((table) => table.id === aiHudMemory.selectedId);
    aiHudMemoryMeta.textContent = tables.length
      ? `${tables.length} 张表${selected ? ` · ${selected.name}` : ""}`
      : "";
    aiHudTables.replaceChildren();
    aiHudRows.replaceChildren();
    if (!tables.length) {
      const empty = document.createElement("span");
      empty.className = "ai-hud-empty";
      empty.textContent = "当前会话暂无记忆表";
      aiHudTables.appendChild(empty);
      return;
    }
    for (const table of tables) {
      const button = document.createElement("button");
      button.type = "button";
      button.className = `ai-hud-table${table.id === aiHudMemory.selectedId ? " is-active" : ""}`;
      button.innerHTML = `${escapeHtml(table.name)} <b>${Number(table.row_count) || 0}</b>`;
      button.addEventListener("click", () => {
        aiHudMemory.selectedId = table.id;
        aiHudMemory.rows = [];
        renderAiHudMemory();
        void loadAiHudRows(table.id);
      });
      aiHudTables.appendChild(button);
    }
    if (!aiHudMemory.selectedId) return;
    aiHudMemoryActions.hidden = aiHudMemory.rows.length <= 1;
    if (!aiHudMemory.rows.length) {
      const empty = document.createElement("div");
      empty.className = "ai-hud-empty";
      empty.textContent = "这张表还没有数据";
      aiHudRows.appendChild(empty);
      return;
    }
    const columnOrder = selected && Array.isArray(selected.columns)
      ? selected.columns.map((column) => column.name)
      : [];
    for (const row of aiHudMemory.rows) {
      const rowKey = `${aiHudMemory.selectedId}:${row.row_id}`;
      const initiallyCollapsed = aiHudRowCollapsed(rowKey);
      const div = document.createElement("div");
      div.className = initiallyCollapsed ? "ai-hud-row is-collapsed" : "ai-hud-row";
      const entries = [];
      const seen = new Set();
      for (const name of columnOrder) {
        const value = row[name];
        if (value != null && String(value).trim() !== "") {
          entries.push([name, value]);
          seen.add(name);
        }
      }
      for (const [key, value] of Object.entries(row)) {
        if (key === "row_id" || key === "updated_at" || seen.has(key)) continue;
        if (value != null && String(value).trim() !== "") entries.push([key, value]);
      }
      const head = document.createElement("button");
      head.type = "button";
      head.className = "ai-hud-row-head";
      head.setAttribute("aria-expanded", String(!initiallyCollapsed));
      const chevron = document.createElement("span");
      chevron.className = "ai-hud-row-chevron";
      chevron.innerHTML =
        '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M9 6l6 6-6 6"/></svg>';
      const idSpan = document.createElement("span");
      idSpan.className = "ai-hud-row-id";
      idSpan.textContent = `#${row.row_id}`;
      const summary = document.createElement("span");
      summary.className = "ai-hud-row-summary";
      const summaryParts = entries
        .filter(([, value]) => {
          const text = String(value).trim();
          return text.length <= 24 && !text.includes("\n");
        })
        .slice(0, 2)
        .map(([key, value]) => `${key}：${String(value).trim()}`);
      summary.textContent = summaryParts.join(" · ") || "（空行）";
      head.append(chevron, idSpan, summary);
      head.addEventListener("click", () => {
        const collapsed = div.classList.toggle("is-collapsed");
        head.setAttribute("aria-expanded", String(!collapsed));
        if (collapsed) {
          aiHudCollapsed.add(rowKey);
          aiHudExpanded.delete(rowKey);
        } else {
          aiHudCollapsed.delete(rowKey);
          aiHudExpanded.add(rowKey);
        }
      });
      div.appendChild(head);
      if (entries.length) {
        const fields = document.createElement("div");
        fields.className = "ai-hud-row-fields";
        for (const [key, value] of entries) {
          const field = document.createElement("div");
          field.className = "ai-hud-row-field";
          const label = document.createElement("b");
          label.textContent = key;
          const text = document.createElement("span");
          text.textContent = String(value);
          field.append(label, text);
          fields.appendChild(field);
        }
        div.appendChild(fields);
      }
      aiHudRows.appendChild(div);
    }
  }

  async function loadAiHudMemory(force = false) {
    if (!api || activeAiSessionId == null) return;
    const sid = Number(activeAiSessionId);
    if (!force && aiHudMemory.sessionId === sid && aiHudMemory.tables.length) {
      renderAiHudMemory();
      return;
    }
    const seq = ++aiHudMemoryRequestSeq;
    try {
      const list = await api.memory_list_tables(sid);
      if (seq !== aiHudMemoryRequestSeq || Number(activeAiSessionId) !== sid) return;
      const tables = Array.isArray(list.tables) ? list.tables : [];
      let selectedId = aiHudMemory.sessionId === sid ? aiHudMemory.selectedId : null;
      if (!selectedId || !tables.some((table) => table.id === selectedId)) {
        selectedId = tables.length ? tables[0].id : null;
      }
      aiHudMemory = { sessionId: sid, tables, selectedId, rows: [] };
      renderAiHudMemory();
      if (selectedId) await loadAiHudRows(selectedId);
    } catch (err) {
      if (seq === aiHudMemoryRequestSeq) aiHudMemoryMeta.textContent = "读取失败";
    }
  }

  function handleControlApplied(payload) {
    const result = (payload && payload.result) || {};
    const ok = result.ok !== false;
    if (!ok) {
      showToast(result.error || "设备控制失败");
    } else {
      const action = result.action || payload.action;
      if (action !== "stop") {
        aiStreamControls.push({ ...result, action });
      }
    }
    if (
      ok &&
      aiStreamControls.length > 0 &&
      aiStreamBubble &&
      payload &&
      String(payload.session_id) === String(activeAiSessionId) &&
      String(payload.session_id) === String(aiGeneratingSessionId) &&
      payload.request_id === aiCurrentRequestId
    ) {
      markMessageControl(aiStreamBubble.closest(".ai-msg"), aiStreamControls);
    }
    if (!aiControlModal.hidden && aiControlModalControls === aiStreamControls) {
      renderAiControlModal(aiStreamControls);
    }
    renderAiControlStatus(state);
  }

  function setAiCompressionStatus(sessionId, next) {
    if (sessionId == null) return;
    const key = String(sessionId);
    if (next == null) aiCompressionStatusBySession.delete(key);
    else aiCompressionStatusBySession.set(key, next);
    updateCompressionControls();
  }

  function updateCompressionControls() {
    const session = activeAiSession();
    const status = session
      ? aiCompressionStatusBySession.get(String(session.id)) || null
      : null;
    aiCompressionBar.hidden = !(session && status);
    if (!session || !status) {
      aiCompressionStatus.textContent = "";
      aiCompressionStatus.dataset.tone = "";
      return;
    }
    aiCompressionStatus.dataset.tone = status.tone || "";
    aiCompressionStatus.textContent = status.text || "";
  }

  function handleCompressionEvent(payload) {
    const sessionId = payload.session_id;
    if (sessionId == null) return;
    if (payload.type === "compression_started") {
      const attempt = Number(payload.attempt) || 1;
      setAiCompressionStatus(sessionId, {
        tone: "busy",
        text: `正在压缩记忆表…（第 ${attempt}/2 次）`,
      });
    } else if (payload.type === "compression_succeeded") {
      setAiCompressionStatus(sessionId, {
        tone: "ok",
        text: formatCompressionSummary(payload),
      });
      if (String(activeAiSessionId) === String(sessionId)) void refreshUsage();
    } else if (payload.type === "compression_failed") {
      setAiCompressionStatus(sessionId, {
        tone: "error",
        text: payload.message || "压缩记忆表失败",
      });
      if (String(activeAiSessionId) === String(sessionId)) void refreshUsage();
    }
    updateChatControls();
  }

  function activeMemoryStatus() {
    const session = activeAiSession();
    if (!session) return null;
    return aiMemoryStatusBySession.get(String(session.id)) || null;
  }

  function statusFromMemoryState(ms) {
    if (!ms || typeof ms !== "object") return null;
    const lastError = typeof ms.last_error === "string" ? ms.last_error : "";
    if (ms.state === "running") {
      return {
        tone: "busy",
        text: "正在整理记忆…",
        retry: false,
        skip: false,
        auto: true,
        autoFailure: false,
      };
    }
    if (ms.state === "pending") {
      const unprocessed = Number(ms.unprocessed_layers) || 0;
      return {
        tone: "pending",
        text:
          unprocessed > 0
            ? `有 ${unprocessed} 层对话待整理`
            : "有对话待整理",
        retry: false,
        skip: false,
        auto: true,
        autoFailure: false,
      };
    }
    if (ms.state === "failed") {
      return {
        tone: "error",
        text: lastError.startsWith("记忆整理失败")
          ? lastError
          : `记忆整理失败：${lastError || "未知错误"}`,
        retry: true,
        skip: true,
        auto: true,
        autoFailure: true,
      };
    }
    if (lastError) {
      return {
        tone: "error",
        text: lastError.startsWith("记忆表更新失败")
          ? lastError
          : `记忆表更新失败：${lastError}`,
        retry: true,
        skip: false,
        auto: false,
        autoFailure: false,
      };
    }
    if (ms.last_summary && typeof ms.last_summary === "object") {
      return {
        tone: "ok",
        text: formatMemorySummary(ms.last_summary),
        retry: false,
        skip: false,
        auto: true,
        autoFailure: false,
      };
    }
    return null;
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
      aiMemorySkipBtn.hidden = true;
      return;
    }
    const sessionKey = String(session.id);
    const busyHere =
      aiMemoryBusy && aiMemorySessionId != null && String(aiMemorySessionId) === sessionKey;
    const status = aiMemoryStatusBySession.get(sessionKey);
    const busy = aiMemoryBusy || aiMemorySkipBusy;
    const statusBusy = Boolean(status && status.tone === "busy");
    aiMemoryUpdateBtn.disabled = !aiReady || busy || statusBusy;
    aiMemoryUpdateBtn.textContent = busyHere ? "正在更新记忆表…" : "立即更新记忆表";
    if (aiMemorySkipBusy) {
      aiMemoryUpdateStatus.dataset.tone = "busy";
      aiMemoryUpdateStatus.textContent = "正在跳过并继续发送…";
    } else if (aiMemoryBusy && !busyHere) {
      aiMemoryUpdateStatus.dataset.tone = "busy";
      aiMemoryUpdateStatus.textContent = "其他会话正在整理记忆…";
    } else {
      aiMemoryUpdateStatus.dataset.tone = status ? status.tone : "";
      aiMemoryUpdateStatus.textContent = status ? status.text : "";
    }
    aiMemoryRetryBtn.textContent = status && status.autoFailure ? "重试更新" : "重试";
    aiMemoryRetryBtn.hidden = !(status && status.retry && !busy);
    aiMemoryRetryBtn.disabled = !aiReady || busy;
    aiMemorySkipBtn.hidden = !(status && status.skip && status.autoFailure && !busy);
    aiMemorySkipBtn.disabled = !aiReady || busy;
  }

  function updateChatControls() {
    const session = activeAiSession();
    const hasSession = Boolean(session);
    const generatingHere =
      Boolean(aiGenerating) &&
      session != null &&
      (aiGeneratingSessionId == null ||
        String(aiGeneratingSessionId) === String(session.id));
    const memoryStatus = session
      ? aiMemoryStatusBySession.get(String(session.id))
      : null;
    const memoryBusyHere =
      (Boolean(aiMemoryBusy) &&
        session != null &&
        aiMemorySessionId != null &&
        String(aiMemorySessionId) === String(session.id)) ||
      Boolean(memoryStatus && memoryStatus.tone === "busy");
    aiInput.disabled = !aiReady || !hasSession;
    aiReasoningEffort.disabled = !aiReady || !hasSession || generatingHere;
    aiSendBtn.disabled =
      !aiReady || !hasSession || generatingHere || memoryBusyHere || !aiInput.value.trim();
    aiStopBtn.hidden = !generatingHere;
    aiStopBtn.disabled = !generatingHere;
    aiRegenerateBtn.hidden = !hasSession;
    aiRegenerateBtn.disabled = !aiReady || !hasSession || generatingHere || !canRegenerate();
    updateMemoryControls();
    updateCompressionControls();
  }

  function aiClearGenerationState() {
    aiGenerating = false;
    aiGeneratingSessionId = null;
    aiCurrentRequestId = null;
    aiStreamContent = "";
    aiStreamBubble = null;
    aiStreamControls = [];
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
    const requestId = typeof payload.request_id === "string" ? payload.request_id : "";
    const isAuto = requestId.startsWith("auto-");
    const isRetry = Boolean(aiMemoryRetryRequestId && requestId === aiMemoryRetryRequestId);
    const autoLike = isAuto || isRetry;
    if (payload.type === "memory_update_started") {
      if (isAuto) {
        setAiMemoryStatus(sessionId, {
          tone: "busy",
          text: "正在整理记忆…",
          retry: false,
          skip: false,
          auto: true,
          autoFailure: false,
        });
      } else if (isRetry) {
        setAiMemoryStatus(sessionId, {
          tone: "busy",
          text: "正在重试整理记忆…",
          retry: false,
          skip: false,
          auto: true,
          autoFailure: true,
        });
      } else {
        setAiMemoryStatus(sessionId, {
          tone: "busy",
          text: "正在更新记忆表…",
          retry: false,
          skip: false,
          auto: false,
          autoFailure: false,
        });
      }
    } else if (payload.type === "memory_update_succeeded") {
      setAiMemoryStatus(sessionId, {
        tone: "ok",
        text: formatMemorySummary(payload),
        retry: false,
        skip: false,
        auto: autoLike,
        autoFailure: false,
      });
    } else if (payload.type === "memory_update_failed") {
      const message = payload.message || "未知错误";
      setAiMemoryStatus(sessionId, {
        tone: "error",
        text: autoLike
          ? String(message).startsWith("记忆整理失败")
            ? message
            : `记忆整理失败：${message}`
          : `记忆表更新失败：${message}`,
        retry: true,
        skip: autoLike,
        auto: autoLike,
        autoFailure: autoLike,
      });
    }
    if (
      (payload.type === "memory_update_succeeded" ||
        payload.type === "memory_update_failed") &&
      String(activeAiSessionId) === String(sessionId)
    ) {
      void refreshUsage();
      void loadAiHudGlobalData(true);
      void loadAiHudMemory(true);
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
    if (typeof payload.type === "string" && payload.type.startsWith("compression_")) {
      handleCompressionEvent(payload);
      return;
    }
    if (payload.type === "control_applied") {
      handleControlApplied(payload);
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
      aiEventReady = Promise.all([
        window.__TAURI__.event.listen("ai_event", (event) =>
          handleAiEvent(event && event.payload)
        ),
        window.__TAURI__.event.listen("memory_tables_changed", (event) => {
          const payload = event && event.payload;
          const sessionId = payload && payload.session_id;
          if (
            sessionId != null &&
            String(sessionId) === String(activeAiSessionId)
          ) {
            void refreshUsage();
            void loadAiHudMemory(true);
          }
        }),
      ]).catch((err) => {
        console.error(err);
        aiEventReady = null;
        return null;
      });
    }
    return aiEventReady || Promise.resolve();
  }

  async function updateAiMemory() {
    if (!api || aiMemoryBusy || aiMemorySkipBusy) return;
    const session = activeAiSession();
    if (!session) return;
    const currentStatus = aiMemoryStatusBySession.get(String(session.id));
    if (currentStatus && currentStatus.tone === "busy") return;
    hideAiError();
    const requestId = `mem-${Date.now().toString(36)}-${++aiRequestSeq}`;
    await ensureAiEvents();
    if (aiMemoryBusy || aiMemorySkipBusy) return;
    const current = activeAiSession();
    if (!current || String(current.id) !== String(session.id)) return;
    aiMemoryBusy = true;
    aiMemorySessionId = session.id;
    aiMemoryRequestId = requestId;
    setAiMemoryStatus(session.id, {
      tone: "busy",
      text: "正在更新记忆表…",
      retry: false,
      skip: false,
      auto: false,
      autoFailure: false,
    });
    updateChatControls();
    try {
      const result = await api.ai_update_memory(session.id, requestId);
      if (aiMemoryRequestId === requestId) {
        setAiMemoryStatus(session.id, {
          tone: "ok",
          text: formatMemorySummary(result),
          retry: false,
          skip: false,
          auto: false,
          autoFailure: false,
        });
        aiMemoryBusy = false;
        aiMemorySessionId = null;
        aiMemoryRequestId = null;
      }
    } catch (err) {
      if (aiMemoryRequestId === requestId) {
        const message = errText(err);
        setAiMemoryStatus(session.id, {
          tone: "error",
          text: message.startsWith("记忆表更新失败")
            ? message
            : `记忆表更新失败：${message}`,
          retry: true,
          skip: false,
          auto: false,
          autoFailure: false,
        });
        aiMemoryBusy = false;
        aiMemorySessionId = null;
        aiMemoryRequestId = null;
      }
    } finally {
      if (String(activeAiSessionId) === String(session.id)) void refreshUsage();
      updateChatControls();
    }
  }

  function memoryFailureText(message) {
    const text = String(message || "未知错误");
    return text.startsWith("记忆整理失败") ? text : `记忆整理失败：${text}`;
  }

  async function retryAiMemoryUpdate() {
    if (!api || aiMemoryBusy || aiMemorySkipBusy) return;
    const session = activeAiSession();
    if (!session) return;
    const sessionKey = String(session.id);
    const status = aiMemoryStatusBySession.get(sessionKey);
    if (!status || !status.retry) return;
    hideAiError();
    const requestId = `mem-${Date.now().toString(36)}-${++aiRequestSeq}`;
    await ensureAiEvents();
    if (aiMemoryBusy || aiMemorySkipBusy) return;
    const current = activeAiSession();
    if (!current || String(current.id) !== sessionKey) return;
    aiMemoryRetryRequestId = requestId;
    aiMemoryBusy = true;
    aiMemorySessionId = session.id;
    aiMemoryRequestId = requestId;
    setAiMemoryStatus(session.id, {
      tone: "busy",
      text: "正在重试整理记忆…",
      retry: false,
      skip: false,
      auto: true,
      autoFailure: true,
    });
    updateChatControls();
    try {
      const result = await api.ai_retry_memory(session.id, requestId);
      if (aiMemoryRequestId === requestId) {
        setAiMemoryStatus(session.id, {
          tone: "ok",
          text: formatMemorySummary(result),
          retry: false,
          skip: false,
          auto: true,
          autoFailure: false,
        });
        aiMemoryBusy = false;
        aiMemorySessionId = null;
        aiMemoryRequestId = null;
        aiMemoryRetryRequestId = null;
      }
    } catch (err) {
      if (aiMemoryRequestId === requestId) {
        const message = errText(err);
        setAiMemoryStatus(session.id, {
          tone: "error",
          text: memoryFailureText(message),
          retry: true,
          skip: true,
          auto: true,
          autoFailure: true,
        });
        aiMemoryBusy = false;
        aiMemorySessionId = null;
        aiMemoryRequestId = null;
        aiMemoryRetryRequestId = null;
        showAiError(message);
      }
    } finally {
      if (String(activeAiSessionId) === String(session.id)) void refreshUsage();
      updateChatControls();
    }
  }

  async function skipAiMemoryUpdate() {
    if (!api || aiMemorySkipBusy || aiMemoryBusy) return;
    const session = activeAiSession();
    if (!session) return;
    const sessionKey = String(session.id);
    const status = aiMemoryStatusBySession.get(sessionKey);
    if (!status || !status.skip) return;
    const pendingForSession =
      aiPendingSendSessionId != null &&
      String(aiPendingSendSessionId) === sessionKey &&
      typeof aiPendingSendText === "string"
        ? aiPendingSendText
        : "";
    const queuedRaw = pendingForSession || aiInput.value;
    const queuedText = queuedRaw && queuedRaw.trim() ? queuedRaw : null;
    hideAiError();
    aiMemorySkipBusy = true;
    updateChatControls();
    try {
      await api.ai_skip_memory(session.id);
      if (String(activeAiSessionId) === sessionKey) {
        setAiMemoryStatus(session.id, {
          tone: "ok",
          text: "已跳过本次记忆整理",
          retry: false,
          skip: false,
          auto: true,
          autoFailure: false,
        });
      }
      if (aiPendingSendSessionId != null && String(aiPendingSendSessionId) === sessionKey) {
        aiPendingSendText = null;
        aiPendingSendSessionId = null;
      }
    } catch (err) {
      if (String(activeAiSessionId) === sessionKey) {
        setAiMemoryStatus(session.id, {
          tone: "error",
          text: memoryFailureText(errText(err)),
          retry: true,
          skip: true,
          auto: true,
          autoFailure: true,
        });
        showAiError(errText(err));
      }
      aiMemorySkipBusy = false;
      updateChatControls();
      return;
    }
    aiMemorySkipBusy = false;
    updateChatControls();
    if (queuedText && String(activeAiSessionId) === sessionKey) {
      await sendAiText(queuedText);
    }
  }

  function applyPendingControls(sessionIdArg, requestId) {
    if (!api) return;
    void api.ai_apply_pending_controls(sessionIdArg, requestId).catch((err) => {
      console.error(err);
    });
  }

  async function sendAiText(rawInput) {
    if (!api || aiGenerating) return false;
    const session = activeAiSession();
    if (!session) return false;
    const memoryStatus = aiMemoryStatusBySession.get(String(session.id));
    if (
      (aiMemoryBusy &&
        aiMemorySessionId != null &&
        String(aiMemorySessionId) === String(session.id)) ||
      (memoryStatus && memoryStatus.tone === "busy")
    ) {
      return false;
    }
    const raw = typeof rawInput === "string" ? rawInput : aiInput.value;
    const text = raw.trim();
    if (!text) return false;
    hideAiError();
    const requestId = nextAiRequestId();
    await ensureAiEvents();
    const current = activeAiSession();
    if (!current || String(current.id) !== String(session.id) || aiGenerating) return false;

    if (
      aiPendingSendSessionId != null &&
      String(aiPendingSendSessionId) === String(session.id)
    ) {
      aiPendingSendText = null;
      aiPendingSendSessionId = null;
    }
    const beforeStatus = aiMemoryStatusBySession.get(String(session.id));
    if (beforeStatus && beforeStatus.tone === "busy") {
      setAiMemoryStatus(session.id, {
        ...beforeStatus,
        text: "正在整理记忆…",
      });
    }
    aiCompressionStatusBySession.delete(String(session.id));
    updateCompressionControls();
    aiGenerating = true;
    aiGeneratingSessionId = session.id;
    aiCurrentRequestId = requestId;
    aiStreamContent = "";
    aiStreamControls = [];
    aiInput.value = "";
    const baseLayer = aiMessagesList.filter((message) => !message.is_opening).length;
    createLocalMessage("user", text, { layer: baseLayer + 1 });
    const streamNode = createLocalMessage("assistant", "", {
      layer: baseLayer + 2,
      streaming: true,
      getContent: () => aiStreamContent,
    });
    aiStreamBubble = streamNode.bubble;
    updateChatControls();

    try {
      const snapshot = await api.ai_send(session.id, text, requestId);
      if (aiCurrentRequestId !== requestId) return false;
      aiClearGenerationState();
      if (!snapshot || String(snapshot.session_id) !== String(activeAiSessionId)) {
        if (String(activeAiSessionId) === String(session.id)) {
          await loadAiMessages();
          void refreshUsage();
          applyPendingControls(session.id, requestId);
        } else {
          pendingControlRequests.set(String(session.id), requestId);
          updateChatControls();
        }
        return true;
      }
      renderAiMessages(snapshot.messages);
      void refreshUsage();
      applyPendingControls(session.id, requestId);
      return true;
    } catch (err) {
      if (aiCurrentRequestId !== requestId) return false;
      aiClearGenerationState();
      const message = errText(err);
      const statusAfter = aiMemoryStatusBySession.get(String(session.id));
      const memoryBlocked =
        message.startsWith("记忆整理失败") ||
        Boolean(statusAfter && statusAfter.autoFailure);
      const contextBlocked =
        message.startsWith("上下文超过预算") ||
        message.startsWith("压缩记忆表失败");
      showAiError(message);
      if (String(activeAiSessionId) === String(session.id)) {
        aiInput.value = raw;
        if (contextBlocked) {
          aiUsageExpanded = true;
        }
        if (message.startsWith("上下文超过预算")) {
          setAiCompressionStatus(session.id, {
            tone: "error",
            text: "压缩 2 次后仍超预算，已阻止发送",
          });
        }
        if (memoryBlocked) {
          aiPendingSendText = raw;
          aiPendingSendSessionId = session.id;
          const failureText = message.startsWith("记忆整理失败")
            ? message
            : statusAfter && statusAfter.autoFailure && statusAfter.text
            ? statusAfter.text
            : memoryFailureText(message);
          setAiMemoryStatus(session.id, {
            tone: "error",
            text: failureText,
            retry: true,
            skip: true,
            auto: true,
            autoFailure: true,
          });
        }
        await loadAiMessages();
        void refreshUsage();
      }
      updateChatControls();
      return false;
    }
  }

  function sendAiMessage() {
    return sendAiText(aiInput.value);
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

    aiCompressionStatusBySession.delete(String(session.id));
    updateCompressionControls();
    aiGenerating = true;
    aiGeneratingSessionId = session.id;
    aiCurrentRequestId = requestId;
    aiStreamContent = "";
    aiStreamControls = [];
    const streamNode = createLocalMessage("assistant", "", {
      layer: aiMessagesList.filter((message) => !message.is_opening).length,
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
        applyPendingControls(session.id, requestId);
      } else if (String(activeAiSessionId) === String(session.id)) {
        await loadAiMessages();
        applyPendingControls(session.id, requestId);
      } else {
        pendingControlRequests.set(String(session.id), requestId);
        updateChatControls();
      }
      void refreshUsage();
    } catch (err) {
      if (aiCurrentRequestId !== requestId) return;
      aiClearGenerationState();
      const message = errText(err);
      if (message.startsWith("上下文超过预算") || message.startsWith("压缩记忆表失败")) {
        aiUsageExpanded = true;
      }
      if (message.startsWith("上下文超过预算")) {
        setAiCompressionStatus(session.id, {
          tone: "error",
          text: "压缩 2 次后仍超预算，已阻止发送",
        });
      }
      showAiError(message);
      if (String(activeAiSessionId) === String(session.id)) {
        await loadAiMessages();
        void refreshUsage();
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
      aiSessionTitle.textContent = "未选择会话";
      aiPlaceholder.hidden = false;
      aiChat.hidden = true;
      aiComposer.hidden = true;
      renderUsage(null);
      aiPlaceholderTitle.textContent = "还没有会话";
      aiPlaceholderDesc.textContent = "先在设置中配置模型与角色并添加人设，然后新建会话。";
      aiMemoryBtn.disabled = true;
      updateChatControls();
      return;
    }
    aiSessionTitle.textContent = session.name;
    aiSessionMeta.hidden = false;
    aiPlaceholder.hidden = true;
    aiChat.hidden = false;
    aiComposer.hidden = false;
    aiPersonaChip.textContent = `人设：${session.persona_name}`;
    aiPersonaChip.title = "点击查看或编辑人设";
    aiUserCardChip.textContent = session.user_card_name
      ? `主角：${session.user_card_name}`
      : "主角：未选择";
    aiUserCardChip.title = "点击查看或编辑主角卡";
    aiWorldbookChip.textContent = session.worldbook_name
      ? `世界书：${session.worldbook_name}`
      : "无世界书";
    aiWorldbookChip.title = "点击查看或编辑世界书";
    aiMemoryBtn.disabled = !aiReady;
    updateChatControls();
  }

  function switchAiSession(nextId) {
    const changed = String(nextId) !== String(activeAiSessionId);
    activeAiSessionId = nextId;
    if (aiSessionSelect) {
      aiSessionSelect.value = nextId == null ? "" : String(nextId);
    }
    renderAiSessionMeta();
    if (!changed) return;
    resetWaveHistory();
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
    void refreshUsage();
  }

  function renderAiSessionItems(container, closeOnClick) {
    container.replaceChildren();
    if (!aiState.sessions.length) {
      const empty = document.createElement("p");
      empty.className = "ai-manage-empty";
      empty.textContent = "还没有会话。";
      container.appendChild(empty);
      return;
    }
    aiState.sessions.forEach((session) => {
      const item = document.createElement("div");
      item.className =
        "ai-session-list-item" +
        (String(session.id) === String(activeAiSessionId) ? " is-active" : "");
      item.setAttribute("role", "button");
      item.tabIndex = 0;
      item.dataset.sessionId = String(session.id);
      const top = document.createElement("span");
      top.className = "ai-session-list-top";
      const name = document.createElement("span");
      name.className = "ai-session-list-name";
      name.textContent = session.name;
      top.appendChild(name);
      if (String(session.id) === String(activeAiSessionId)) {
        const current = document.createElement("span");
        current.className = "ai-session-list-current";
        current.textContent = "当前";
        top.appendChild(current);
      }
      const meta = document.createElement("span");
      meta.className = "ai-session-list-meta";
      const parts = [`人设：${session.persona_name || "—"}`];
      parts.push(`主角：${session.user_card_name || "—"}`);
      if (session.worldbook_name) parts.push(`世界书：${session.worldbook_name}`);
      meta.textContent = parts.join(" · ");
      const more = document.createElement("button");
      more.type = "button";
      more.className = "ai-session-more";
      more.setAttribute("aria-label", `会话 ${session.name} 操作`);
      more.textContent = "⋯";
      more.addEventListener("click", (event) => {
        event.stopPropagation();
        openSessionMenu(session, event.clientX, event.clientY);
      });
      item.append(top, meta, more);
      item.addEventListener("click", (event) => {
        if (event.target.closest(".ai-session-more")) return;
        switchAiSession(session.id);
        if (closeOnClick) closeModal(aiSessionListModal);
      });
      item.addEventListener("contextmenu", (event) => {
        event.preventDefault();
        openSessionMenu(session, event.clientX, event.clientY);
      });
      item.addEventListener("keydown", (event) => {
        if (event.key === "Enter" || event.key === " ") {
          event.preventDefault();
          switchAiSession(session.id);
          if (closeOnClick) closeModal(aiSessionListModal);
        } else if (event.key === "ContextMenu" || (event.shiftKey && event.key === "F10")) {
          event.preventDefault();
          const rect = item.getBoundingClientRect();
          openSessionMenu(session, rect.left + 16, rect.bottom - 4);
        }
      });
      container.appendChild(item);
    });
  }

  function renderAiSessionList() {
    renderAiSessionItems(aiSessionList, true);
    renderAiSessionItems(aiSessionSidebarList, false);
  }

  function openSessionMenu(session, x, y) {
    if (!sessionContextMenu) return;
    sessionContextMenu.dataset.sessionId = String(session.id);
    sessionContextMenu.hidden = false;
    const rect = sessionContextMenu.getBoundingClientRect();
    const left = Math.max(8, Math.min(x, window.innerWidth - rect.width - 8));
    const top = Math.max(8, Math.min(y, window.innerHeight - rect.height - 8));
    sessionContextMenu.style.left = `${left}px`;
    sessionContextMenu.style.top = `${top}px`;
  }

  function closeSessionMenu() {
    if (sessionContextMenu) sessionContextMenu.hidden = true;
  }

  function openRenameSession(session) {
    if (!session) return;
    renameSessionTargetId = session.id;
    hideRenameError();
    renameSessionInput.value = session.name;
    openModal(renameSessionModal, renameSessionInput);
  }

  function confirmDeleteSession(session) {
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

  function renderUserCardList() {
    renderAiManageList(
      aiUserCardList,
      aiState.user_cards,
      "还没有主角卡。",
      (card) => openUserCardEditor(card),
      (card) => confirmDeleteUserCard(card)
    );
  }

  function renderProviderList() {
    aiProviderList.replaceChildren();
    if (!aiState.providers.length) {
      const empty = document.createElement("p");
      empty.className = "ai-manage-empty";
      empty.textContent = "还没有供应商。";
      aiProviderList.appendChild(empty);
      return;
    }
    aiState.providers.forEach((provider) => {
      const count = aiState.models.filter((model) => model.provider_id === provider.id).length;
      const row = document.createElement("div");
      row.className = "ai-manage-item";
      const info = document.createElement("div");
      info.className = "ai-manage-info";
      const name = document.createElement("span");
      name.className = "ai-manage-name";
      name.textContent = provider.name;
      const preview = document.createElement("span");
      preview.className = "ai-manage-preview";
      preview.textContent = `${provider.base_url} · ${count} 个模型`;
      info.append(name, preview);
      const actions = document.createElement("div");
      actions.className = "ai-manage-actions";
      const edit = document.createElement("button");
      edit.type = "button";
      edit.className = "link-btn";
      edit.textContent = "编辑";
      edit.addEventListener("click", () => openProviderEditor(provider));
      const del = document.createElement("button");
      del.type = "button";
      del.className = "link-btn danger";
      del.textContent = "删除";
      del.addEventListener("click", () => confirmDeleteProvider(provider));
      actions.append(edit, del);
      row.append(info, actions);
      aiProviderList.appendChild(row);
    });
  }

  function renderModelList() {
    aiModelList.replaceChildren();
    if (!aiState.models.length) {
      const empty = document.createElement("p");
      empty.className = "ai-manage-empty";
      empty.textContent = "还没有模型。请先在供应商页签获取并添加模型。";
      aiModelList.appendChild(empty);
      return;
    }
    aiState.models.forEach((model) => {
      const row = document.createElement("div");
      row.className = "ai-manage-item";
      const info = document.createElement("div");
      info.className = "ai-manage-info";
      const name = document.createElement("span");
      name.className = "ai-manage-name";
      name.textContent = model.model;
      const preview = document.createElement("span");
      preview.className = "ai-manage-preview";
      preview.textContent = `供应商：${model.provider_name || "未知"}`;
      info.append(name, preview);
      const actions = document.createElement("div");
      actions.className = "ai-manage-actions";
      const del = document.createElement("button");
      del.type = "button";
      del.className = "link-btn danger";
      del.textContent = "删除";
      del.addEventListener("click", () => confirmDeleteModel(model));
      actions.append(del);
      row.append(info, actions);
      aiModelList.appendChild(row);
    });
  }

  function fillRoleModelSelect(select, selectedId) {
    select.replaceChildren();
    const none = document.createElement("option");
    none.value = "";
    none.textContent = "未选择";
    select.appendChild(none);
    aiState.models.forEach((model) => {
      const option = document.createElement("option");
      option.value = String(model.id);
      option.textContent = `${model.provider_name || "未知供应商"} / ${model.model}`;
      select.appendChild(option);
    });
    select.value =
      selectedId != null && aiState.models.some((model) => model.id === selectedId)
        ? String(selectedId)
        : "";
  }

  function renderRoleSelects() {
    fillRoleModelSelect(aiRoleChatModel, aiState.roles.chat.model_id);
    fillRoleModelSelect(aiRoleMemoryModel, aiState.roles.memory.model_id);
    fillRoleModelSelect(aiRoleAssistModel, aiState.roles.assist.model_id);
    aiRoleChatEffort.value = aiState.roles.chat.reasoning_effort || "low";
    aiRoleMemoryEffort.value = aiState.roles.memory.reasoning_effort || "none";
    aiRoleAssistEffort.value = aiState.roles.assist.reasoning_effort || "low";
    aiRoleChatDot.classList.toggle("is-configured", Boolean(aiRoleChatModel.value));
    aiRoleMemoryDot.classList.toggle("is-configured", Boolean(aiRoleMemoryModel.value));
    aiRoleAssistDot.classList.toggle("is-configured", Boolean(aiRoleAssistModel.value));
  }

  function applyAiState(raw, options = {}) {
    const previousActive = activeAiSessionId;
    aiState = normalizeAiState(raw);
    if (aiHeartbeatOn) updateHeartbeatUi();
    aiReasoningEffort.value = aiState.reasoning_effort || "low";
    aiThemeSelect.value = aiState.theme || "system";
    applyTheme(aiState.theme || "system");
    const accent = aiState.accent === "blue" ? "blue" : "pink";
    applyAccent(accent);
    accentPicker?.querySelectorAll("[data-accent-choice]").forEach((button) => {
      button.setAttribute("aria-checked", String(button.dataset.accentChoice === accent));
    });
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
    const sessionKeys = new Set(sessions.map((session) => String(session.id)));
    for (const key of Array.from(aiMemoryStatusBySession.keys())) {
      if (!sessionKeys.has(key)) aiMemoryStatusBySession.delete(key);
    }
    for (const key of Array.from(aiCompressionStatusBySession.keys())) {
      if (!sessionKeys.has(key)) aiCompressionStatusBySession.delete(key);
    }
    sessions.forEach((session) => {
      const status = statusFromMemoryState(session.memory_state);
      if (status) setAiMemoryStatus(session.id, status);
    });
    renderAiSessionMeta();
    renderAiSessionList();
    void loadAiHudMemory(true);
    renderProviderList();
    renderModelList();
    renderRoleSelects();
    renderPersonaList();
    renderWorldbookList();
    renderUserCardList();
    aiSettingsBtn.disabled = !aiReady;
    aiSessionListBtn.disabled = !aiReady;
    aiSessionListBtn.textContent = sessions.length
      ? `会话列表 (${sessions.length})`
      : "会话列表";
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
      aiHudMemory = { sessionId: null, tables: [], selectedId: null, rows: [] };
      renderAiHudMemory();
      renderAiControlStatus(state);
      void loadAiHudMemory(true);
      if (aiReady) {
        const targetSid = activeAiSessionId;
        const pendingRequestId = pendingControlRequests.get(String(targetSid));
        if (pendingRequestId) {
          void loadAiMessages()
            .then(() => {
              if (String(activeAiSessionId) === String(targetSid)) {
                pendingControlRequests.delete(String(targetSid));
                applyPendingControls(targetSid, pendingRequestId);
              }
            })
            .catch((err) => {
              console.error(err);
            });
        } else {
          loadAiMessages();
        }
      }
    } else {
      updateChatControls();
    }
    updateCompressionControls();
    void refreshUsage();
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

  function fillModelSettings() {
    aiContextBudget.value = String(aiState.context_budget || 500000);
    aiContextBudgetSaved.hidden = true;
    aiMemoryIntervalLayers.value = String(aiState.auto_interval_layers || 2);
    aiMemoryRefLayers.value = String(aiState.auto_ref_layers || 3);
    aiMemoryScheduleSaved.hidden = true;
    aiRolesSaved.hidden = true;
    closeProviderEditor();
    renderProviderList();
    renderModelList();
    renderRoleSelects();
  }

  function resetProviderFetch() {
    aiFetchedModels = [];
    aiFetchedProviderId = null;
    aiProviderModels.replaceChildren();
    aiProviderModels.hidden = true;
    aiProviderModelSearch.value = "";
    aiProviderModelSearchWrap.hidden = true;
    aiProviderModelEmpty.hidden = true;
    aiProviderFetchHint.textContent = "填写 Base URL 和 API Key 后获取模型";
    updateProviderSaveLabel();
  }

  function openProviderEditor(provider) {
    if (!api || aiBusy) return;
    aiEditingProviderId = provider ? provider.id : null;
    aiProviderName.value = provider ? provider.name : "";
    aiProviderBaseUrl.value = provider ? provider.base_url : "";
    aiProviderApiKey.value = provider ? provider.api_key : "";
    aiProviderSaved.hidden = true;
    aiProviderSaved.textContent = "已保存";
    resetProviderFetch();
    aiProviderEditor.hidden = false;
    aiProviderAdd.hidden = true;
    hideAiSettingsError();
    setTimeout(() => aiProviderName.focus(), 0);
  }

  function closeProviderEditor() {
    aiEditingProviderId = null;
    aiProviderEditor.hidden = true;
    aiProviderAdd.hidden = false;
    aiProviderName.value = "";
    aiProviderBaseUrl.value = "";
    aiProviderApiKey.value = "";
    aiProviderSaved.hidden = true;
    resetProviderFetch();
  }

  function updateProviderSaveLabel() {
    const selected = aiProviderModels.querySelectorAll(
      "input[type=checkbox]:checked:not(:disabled)"
    ).length;
    aiProviderSave.textContent =
      selected > 0 ? `保存供应商并添加 ${selected} 个模型` : "保存供应商";
  }

  function applyProviderModelFilter() {
    const query = aiProviderModelSearch.value.trim().toLowerCase();
    let visible = 0;
    aiProviderModels.querySelectorAll("label").forEach((label) => {
      const match = !query || (label.dataset.model || "").toLowerCase().includes(query);
      label.hidden = !match;
      if (match) visible += 1;
    });
    aiProviderModelEmpty.hidden = visible > 0 || aiFetchedModels.length === 0;
  }

  function renderFetchedProviderModels() {
    aiProviderModels.replaceChildren();
    const existing = new Set(
      aiState.models
        .filter((model) => model.provider_id === aiEditingProviderId)
        .map((model) => model.model)
    );
    aiFetchedModels.forEach((name) => {
      const added = existing.has(name);
      const label = document.createElement("label");
      label.dataset.model = name;
      if (added) label.classList.add("is-added");
      const input = document.createElement("input");
      input.type = "checkbox";
      input.value = name;
      input.checked = added;
      input.disabled = added;
      input.addEventListener("change", updateProviderSaveLabel);
      const text = document.createElement("span");
      text.textContent = added ? `${name}（已添加）` : name;
      label.append(input, text);
      aiProviderModels.appendChild(label);
    });
    aiProviderModels.hidden = aiFetchedModels.length === 0;
    aiProviderModelSearchWrap.hidden = aiFetchedModels.length === 0;
    applyProviderModelFilter();
    updateProviderSaveLabel();
  }

  async function saveProviderFromForm() {
    const name = aiProviderName.value.trim();
    const baseUrl = aiProviderBaseUrl.value.trim();
    const apiKey = aiProviderApiKey.value.trim();
    const selected = Array.from(
      aiProviderModels.querySelectorAll("input[type=checkbox]:checked:not(:disabled)")
    ).map((input) => input.value);
    const next = await api.ai_provider_save(
      aiEditingProviderId,
      name,
      baseUrl,
      apiKey,
      selected
    );
    if (next) applyAiState(next);
    if (aiEditingProviderId == null) {
      const saved = [...aiState.providers]
        .reverse()
        .find(
          (provider) =>
            provider.name === name &&
            provider.base_url === baseUrl &&
            provider.api_key === apiKey
        );
      if (saved) aiEditingProviderId = saved.id;
    }
    aiProviderSaved.textContent = selected.length
      ? "已保存，模型已加入模型列表"
      : "已保存";
    aiProviderSaved.hidden = false;
    renderFetchedProviderModels();
    return aiEditingProviderId;
  }

  async function fetchProviderModels() {
    if (!api || aiBusy) return;
    const baseUrl = aiProviderBaseUrl.value.trim();
    if (!baseUrl) {
      showAiSettingsError("请先填写 Base URL。");
      return;
    }
    aiBusy = true;
    aiProviderFetch.disabled = true;
    hideAiSettingsError();
    try {
      aiProviderFetchHint.textContent = "正在获取模型…";
      const models = await api.ai_fetch_models(baseUrl, aiProviderApiKey.value.trim());
      aiFetchedModels = Array.isArray(models) ? models : [];
      aiFetchedProviderId = aiEditingProviderId;
      renderFetchedProviderModels();
      aiProviderFetchHint.textContent = `获取到 ${aiFetchedModels.length} 个模型，勾选后保存供应商即可加入模型列表`;
    } catch (err) {
      showAiSettingsError(errText(err));
      aiProviderFetchHint.textContent = "获取模型失败";
    } finally {
      aiBusy = false;
      aiProviderFetch.disabled = false;
    }
  }

  function confirmDeleteAiItem(title, message, action) {
    if (!api || aiBusy) return;
    askConfirm(title, message, async () => {
      if (!api || aiBusy) return;
      aiBusy = true;
      try {
        const next = await action();
        if (next) applyAiState(next);
        hideAiSettingsError();
      } catch (err) {
        showAiSettingsError(errText(err));
      } finally {
        aiBusy = false;
      }
    });
  }

  function confirmDeleteProvider(provider) {
    confirmDeleteAiItem(
      "删除供应商",
      `确定删除供应商「${provider.name}」吗？其模型会一并移除，引用这些模型的角色会被清空。`,
      async () => {
        const next = await api.ai_provider_delete(provider.id);
        if (aiEditingProviderId === provider.id) closeProviderEditor();
        return next;
      }
    );
  }

  function confirmDeleteModel(model) {
    confirmDeleteAiItem(
      "删除模型",
      `确定删除模型「${model.model}」吗？引用它的角色会被清空。`,
      () => api.ai_model_remove(model.id)
    );
  }

  function fillSystemPromptForm() {
    aiSystemPrompt.value = aiState.system_prompt || aiState.default_system_prompt || "";
    aiSystemPromptSaved.hidden = true;
  }

  function skillDevices() {
    const devices = Array.isArray(aiState.device_skills) ? aiState.device_skills : [];
    if (devices.length) return devices;
    const kind = aiState.active_device_kind || "tfrock";
    return [
      {
        kind,
        name: kind === "tfrock" ? "TF-ROCK" : kind,
        active: true,
        skill: aiState.skill || "",
        default_skill: aiState.default_skill || "",
      },
    ];
  }

  function selectedSkillDevice() {
    const devices = skillDevices();
    return (
      devices.find((device) => device.kind === aiSkillDeviceKind) ||
      devices.find((device) => device.active) ||
      devices[0] ||
      null
    );
  }

  function renderSkillDeviceOptions() {
    const query = (aiSkillDeviceSearch.value || "").trim().toLowerCase();
    const devices = skillDevices().filter((device) => {
      if (!query) return true;
      return `${device.name} ${device.kind}`.toLowerCase().includes(query);
    });
    aiSkillDeviceOptions.replaceChildren();
    if (!devices.length) {
      const empty = document.createElement("p");
      empty.className = "device-skill-empty";
      empty.textContent = "没有匹配的设备";
      aiSkillDeviceOptions.appendChild(empty);
      return;
    }
    for (const device of devices) {
      const button = document.createElement("button");
      button.type = "button";
      button.className = `device-skill-option${device.kind === aiSkillDeviceKind ? " is-selected" : ""}`;
      button.setAttribute("role", "option");
      button.setAttribute("aria-selected", device.kind === aiSkillDeviceKind ? "true" : "false");
      const name = document.createElement("span");
      name.className = "device-skill-option-name";
      name.textContent = device.name || device.kind;
      const kind = document.createElement("span");
      kind.className = "device-skill-option-kind";
      kind.textContent = device.kind;
      button.append(name, kind);
      if (device.active) {
        const active = document.createElement("span");
        active.className = "device-skill-option-active";
        active.textContent = "当前设备";
        button.appendChild(active);
      }
      button.addEventListener("click", () => selectSkillDevice(device.kind));
      aiSkillDeviceOptions.appendChild(button);
    }
  }

  function renderSkillDevicePicker() {
    const device = selectedSkillDevice();
    if (!device) return;
    aiSkillDeviceKind = device.kind;
    aiSkillDeviceName.textContent = device.name || device.kind;
    renderSkillDeviceOptions();
  }

  function openSkillDeviceMenu() {
    aiSkillDeviceMenu.hidden = false;
    aiSkillDeviceTrigger.setAttribute("aria-expanded", "true");
    aiSkillDeviceSearch.value = "";
    renderSkillDeviceOptions();
    setTimeout(() => aiSkillDeviceSearch.focus(), 0);
  }

  function closeSkillDeviceMenu() {
    if (!aiSkillDeviceMenu) return;
    aiSkillDeviceMenu.hidden = true;
    aiSkillDeviceTrigger.setAttribute("aria-expanded", "false");
  }

  function selectSkillDevice(kind) {
    const device = skillDevices().find((item) => item.kind === kind);
    if (!device) return;
    aiSkillDeviceKind = kind;
    aiSkill.value = device.skill || "";
    aiSkillSaved.hidden = true;
    hideAiSettingsError();
    closeSkillDeviceMenu();
    renderSkillDevicePicker();
  }

  function fillSkillForm() {
    aiSharedSkill.value = aiState.shared_skill || "";
    aiSharedSkillSaved.hidden = true;
    const devices = skillDevices();
    if (!devices.some((device) => device.kind === aiSkillDeviceKind)) {
      aiSkillDeviceKind =
        aiState.active_device_kind || (devices[0] && devices[0].kind) || "";
    }
    const selected = selectedSkillDevice();
    aiSkill.value = selected ? selected.skill || "" : aiState.skill || "";
    aiSkillSaved.hidden = true;
    closeSkillDeviceMenu();
    renderSkillDevicePicker();
    aiMinVibrateLevel.value = String(aiState.min_vibrate_level ?? 15);
    aiMinVibrateSeconds.value = String(aiState.min_vibrate_seconds ?? 30);
    aiHeartbeatLevel.value = String(aiState.heartbeat_level ?? 25);
    aiControlLimitsSaved.hidden = true;
  }

  function syncItemsFromForm() {
    return {
      skill: aiSyncSkill.checked,
      system_prompt: aiSyncSystemPrompt.checked,
      personas: aiSyncPersonas.checked,
      worldbooks: aiSyncWorldbooks.checked,
      user_cards: aiSyncUserCards.checked,
      sessions: aiSyncSessions.checked,
      model_config: aiSyncModelConfig.checked,
    };
  }

  function fillSyncForm() {
    const items = aiSyncSettings.items || {};
    aiSyncUrl.value = aiSyncSettings.url || "";
    aiSyncUsername.value = aiSyncSettings.username || "";
    aiSyncAppPassword.value = aiSyncSettings.app_password || "";
    aiSyncPassword.value = "";
    aiSyncPassword.placeholder = aiSyncPasswordSet ? "已设置，留空则不变" : "尚未设置";
    aiSyncSkill.checked = items.skill !== false;
    aiSyncSystemPrompt.checked = items.system_prompt !== false;
    aiSyncPersonas.checked = Boolean(items.personas);
    aiSyncWorldbooks.checked = Boolean(items.worldbooks);
    aiSyncUserCards.checked = Boolean(items.user_cards);
    aiSyncSessions.checked = Boolean(items.sessions);
    aiSyncModelConfig.checked = Boolean(items.model_config);
    aiSyncTestStatus.textContent = "";
    aiSyncStatus.textContent = "";
  }

  async function loadSyncState() {
    if (!api) return;
    try {
      const [settings, hasPassword] = await Promise.all([
        api.sync_get_settings(),
        api.sync_get_password(),
      ]);
      aiSyncSettings = settings || aiSyncSettings;
      aiSyncPasswordSet = Boolean(hasPassword);
      fillSyncForm();
      aiSyncReady = true;
    } catch (err) {
      showAiSettingsError(errText(err));
    }
  }

  async function saveSyncForm() {
    const settings = {
      url: aiSyncUrl.value.trim(),
      username: aiSyncUsername.value.trim(),
      app_password: aiSyncAppPassword.value.trim(),
      items: syncItemsFromForm(),
    };
    await api.sync_save_settings(settings);
    const password = aiSyncPassword.value.trim();
    if (password) {
      await api.sync_set_password(password);
      aiSyncPasswordSet = true;
    }
    aiSyncSettings = settings;
    aiSyncPassword.value = "";
    aiSyncPassword.placeholder = aiSyncPasswordSet ? "已设置，留空则不变" : "尚未设置";
    aiSyncStatus.textContent = "已保存";
    hideAiSettingsError();
  }

  async function runSync(saveForm, mode = "sync") {
    if (!api || aiSyncBusy) return;
    if (saveForm) {
      try {
        await saveSyncForm();
      } catch (err) {
        showAiSettingsError(errText(err));
        return;
      }
    }
    if (!aiSyncSettings.url.trim()) {
      showAiSettingsError("请先配置 WebDAV 地址");
      return;
    }
    if (!aiSyncPasswordSet && !aiSyncPassword.value.trim()) {
      showAiSettingsError("请先设置同步密码");
      return;
    }
    aiSyncBusy = true;
    aiSyncNowBtn.disabled = true;
    aiSyncUploadBtn.disabled = true;
    aiSyncDownloadBtn.disabled = true;
    aiSyncStatus.textContent = mode === "upload" ? "上传中…" : mode === "download" ? "下载中…" : "同步中…";
    hideAiSettingsError();
    try {
      const passwordArg = aiSyncPassword.value.trim() || null;
      const result = mode === "upload"
        ? await api.sync_upload(passwordArg)
        : mode === "download"
          ? await api.sync_download(passwordArg)
          : await api.sync_now(passwordArg);
      aiSyncStatus.textContent = (result && result.message) || "完成";
      await refreshAi();
    } catch (err) {
      aiSyncStatus.textContent = "";
      showAiSettingsError(errText(err));
    } finally {
      aiSyncBusy = false;
      aiSyncNowBtn.disabled = false;
      aiSyncUploadBtn.disabled = false;
      aiSyncDownloadBtn.disabled = false;
    }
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
    if (name !== "skill") closeSkillDeviceMenu();
    hideAiSettingsError();
  }

  function openPersonaEditor(persona) {
    if (!api || aiBusy) return;
    aiEditingPersonaId = persona ? persona.id : null;
    aiPersonaName.value = persona ? persona.name : "";
    aiPersonaContent.value = persona ? persona.content : "";
    aiPersonaOpening.value = persona ? persona.opening || "" : "";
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
    aiPersonaOpening.value = "";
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

  function openUserCardEditor(card) {
    if (!api || aiBusy) return;
    aiEditingUserCardId = card ? card.id : null;
    aiUserCardName.value = card ? card.name : "";
    aiUserCardContent.value = card ? card.content : "";
    aiUserCardEditor.hidden = false;
    aiUserCardAdd.hidden = true;
    hideAiSettingsError();
    setTimeout(() => aiUserCardName.focus(), 0);
  }

  function closeUserCardEditor() {
    aiEditingUserCardId = null;
    aiUserCardEditor.hidden = true;
    aiUserCardAdd.hidden = false;
    aiUserCardName.value = "";
    aiUserCardContent.value = "";
  }

  function confirmDeleteUserCard(card) {
    if (!api || aiBusy) return;
    askConfirm(
      "删除主角卡",
      `确定删除主角卡「${card.name}」吗？正被会话引用的主角卡无法删除。`,
      async () => {
        if (!api || aiBusy) return;
        aiBusy = true;
        try {
          const next = await api.user_card_delete(card.id);
          if (aiEditingUserCardId === card.id) closeUserCardEditor();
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


  aiHudCollapseAllBtn.addEventListener("click", () => {
    if (!aiHudMemory.selectedId) return;
    for (const row of aiHudMemory.rows) {
      const key = `${aiHudMemory.selectedId}:${row.row_id}`;
      aiHudCollapsed.add(key);
      aiHudExpanded.delete(key);
    }
    renderAiHudMemory();
  });
  aiHudExpandAllBtn.addEventListener("click", () => {
    if (!aiHudMemory.selectedId) return;
    for (const row of aiHudMemory.rows) {
      const key = `${aiHudMemory.selectedId}:${row.row_id}`;
      aiHudCollapsed.delete(key);
      aiHudExpanded.add(key);
    }
    renderAiHudMemory();
  });
  aiHudStopBtn.addEventListener("click", async () => {
    if (!api) return;
    aiHudStopBtn.disabled = true;
    try {
      hideAiError();
      stopHeartbeat(false);
      await api.stop();
      resetWaveHistory();
      renderAiControlStatus(state);
      renderControlDashboard(state);
    } catch (err) {
      showAiError(errText(err));
    } finally {
      aiHudStopBtn.disabled = false;
    }
  });

  function openAiSettingsModal(tab = "providers") {
    if (!api) return;
    fillModelSettings();
    fillSystemPromptForm();
    fillSkillForm();
    fillSyncForm();
    closePersonaEditor();
    closeWorldbookEditor();
    closeUserCardEditor();
    updateAiAssistSaveLabel();
    switchAiSettingsTab(tab);
    openModal(aiSettingsModal, aiProviderAdd);
  }

  globalSettingsBtn.addEventListener("click", () => openAiSettingsModal("appearance"));
  aiSettingsBtn.addEventListener("click", () => openAiSettingsModal("providers"));

  aiSessionListBtn.addEventListener("click", () => {
    if (!api) return;
    renderAiSessionList();
    openModal(aiSessionListModal, aiSessionListClose);
  });
  aiSessionListClose.addEventListener("click", () => closeModal(aiSessionListModal));

  aiPersonaChip.addEventListener("click", () => {
    const session = activeAiSession();
    if (!session) return;
    const persona = aiState.personas.find((item) => item.id === session.persona_id);
    openAiSettingsModal("personas");
    if (persona) openPersonaEditor(persona);
  });

  aiUserCardChip.addEventListener("click", () => {
    const session = activeAiSession();
    if (!session) return;
    const card = aiState.user_cards.find((item) => item.id === session.user_card_id);
    openAiSettingsModal("userCards");
    if (card) openUserCardEditor(card);
  });

  aiWorldbookChip.addEventListener("click", () => {
    const session = activeAiSession();
    if (!session) return;
    const worldbook = aiState.worldbooks.find((item) => item.id === session.worldbook_id);
    openAiSettingsModal("worldbooks");
    if (worldbook) openWorldbookEditor(worldbook);
  });

  aiSettingsTabs.forEach((button) => {
    button.addEventListener("click", () => switchAiSettingsTab(button.dataset.aiSettingsTab));
  });

  aiSyncTestBtn.addEventListener("click", async () => {
    if (!api || aiSyncBusy) return;
    aiSyncTestBtn.disabled = true;
    aiSyncTestStatus.textContent = "测试中…";
    hideAiSettingsError();
    try {
      const message = await api.sync_test_connection(
        aiSyncUrl.value.trim(),
        aiSyncUsername.value.trim(),
        aiSyncAppPassword.value.trim()
      );
      aiSyncTestStatus.textContent = message || "连接成功";
    } catch (err) {
      aiSyncTestStatus.textContent = "";
      showAiSettingsError(errText(err));
    } finally {
      aiSyncTestBtn.disabled = false;
    }
  });

  aiSyncSaveBtn.addEventListener("click", async () => {
    if (!api || aiSyncBusy) return;
    aiSyncSaveBtn.disabled = true;
    try {
      await saveSyncForm();
    } catch (err) {
      showAiSettingsError(errText(err));
    } finally {
      aiSyncSaveBtn.disabled = false;
    }
  });

  aiSyncNowBtn.addEventListener("click", () => {
    void runSync(true, "sync");
  });

  aiSyncUploadBtn.addEventListener("click", () => {
    void runSync(true, "upload");
  });

  aiSyncDownloadBtn.addEventListener("click", () => {
    void runSync(true, "download");
  });

  aiProviderAdd.addEventListener("click", () => openProviderEditor(null));
  aiProviderCancel.addEventListener("click", closeProviderEditor);

  [aiProviderName, aiProviderBaseUrl, aiProviderApiKey].forEach((input) => {
    input.addEventListener("input", () => {
      aiProviderSaved.hidden = true;
      resetProviderFetch();
      hideAiSettingsError();
    });
  });

  aiProviderSave.addEventListener("click", async () => {
    if (!api || aiBusy) return;
    aiBusy = true;
    aiProviderSave.disabled = true;
    hideAiSettingsError();
    try {
      await saveProviderFromForm();
    } catch (err) {
      showAiSettingsError(errText(err));
    } finally {
      aiBusy = false;
      aiProviderSave.disabled = false;
    }
  });

  aiMessages.addEventListener("scroll", () => {
    const nearTop = aiMessages.scrollTop <= 40;
    const nearBottom = aiMessages.scrollHeight - aiMessages.scrollTop - aiMessages.clientHeight <= 40;
    if (nearTop && aiMessagesList.length > aiMessageWindow) {
      aiMessageWindow += 10;
      renderAiMessageWindow(true);
    } else if (
      nearBottom &&
      aiMessageWindow > 10 &&
      !aiMessages.querySelector(".ai-msg.is-streaming")
    ) {
      aiMessageWindow = 10;
      renderAiMessageWindow();
      scrollAiToBottom();
    }
  });

  aiProviderFetch.addEventListener("click", fetchProviderModels);
  aiProviderModelSearch.addEventListener("input", applyProviderModelFilter);
  aiGoRolesBtn.addEventListener("click", () => switchAiSettingsTab("roles"));

  [aiRoleChatModel, aiRoleChatEffort, aiRoleMemoryModel, aiRoleMemoryEffort, aiRoleAssistModel, aiRoleAssistEffort].forEach(
    (select) => {
      select.addEventListener("change", () => {
        aiRolesSaved.hidden = true;
        hideAiSettingsError();
      });
    }
  );

  aiRolesSave.addEventListener("click", async () => {
    if (!api || aiBusy) return;
    aiBusy = true;
    aiRolesSave.disabled = true;
    hideAiSettingsError();
    try {
      const roles = {
        chat: {
          model_id: aiRoleChatModel.value ? Number(aiRoleChatModel.value) : null,
          reasoning_effort: aiRoleChatEffort.value,
        },
        memory: {
          model_id: aiRoleMemoryModel.value ? Number(aiRoleMemoryModel.value) : null,
          reasoning_effort: aiRoleMemoryEffort.value,
        },
        assist: {
          model_id: aiRoleAssistModel.value ? Number(aiRoleAssistModel.value) : null,
          reasoning_effort: aiRoleAssistEffort.value,
        },
      };
      const next = await api.ai_set_roles(roles);
      if (next) applyAiState(next);
      aiRolesSaved.hidden = false;
      void refreshUsage();
    } catch (err) {
      showAiSettingsError(errText(err));
    } finally {
      aiBusy = false;
      aiRolesSave.disabled = false;
    }
  });

  aiContextBudget.addEventListener("input", () => {
    aiContextBudgetSaved.hidden = true;
    hideAiSettingsError();
  });

  aiContextBudgetSaveBtn.addEventListener("click", async () => {
    if (!api || aiBusy) return;
    const rawBudget = aiContextBudget.value.trim();
    if (!/^[1-9]\d*$/.test(rawBudget)) {
      showAiSettingsError("上下文预算必须为正整数（tokens）。");
      return;
    }
    const budget = Number(rawBudget);
    if (!Number.isSafeInteger(budget) || budget < 1) {
      showAiSettingsError("上下文预算超出可表示范围，请输入正整数。");
      return;
    }
    aiBusy = true;
    aiContextBudgetSaveBtn.disabled = true;
    hideAiSettingsError();
    try {
      const next = await api.ai_set_context_budget(budget);
      if (next) applyAiState(next);
      aiContextBudget.value = String(aiState.context_budget || 500000);
      aiContextBudgetSaved.hidden = false;
      void refreshUsage();
    } catch (err) {
      showAiSettingsError(errText(err));
    } finally {
      aiBusy = false;
      aiContextBudgetSaveBtn.disabled = false;
    }
  });

  [aiMemoryIntervalLayers, aiMemoryRefLayers].forEach((input) => {
    input.addEventListener("input", () => {
      aiMemoryScheduleSaved.hidden = true;
      hideAiSettingsError();
    });
  });

  aiMemoryScheduleSaveBtn.addEventListener("click", async () => {
    if (!api || aiBusy) return;
    const intervalRaw = aiMemoryIntervalLayers.value.trim();
    const refRaw = aiMemoryRefLayers.value.trim();
    const interval = Number(intervalRaw);
    const ref = Number(refRaw);
    if (!intervalRaw || !Number.isInteger(interval) || interval < 1) {
      showAiSettingsError("自动整理间隔层数必须为不小于 1 的整数。");
      return;
    }
    if (!refRaw || !Number.isInteger(ref) || ref < 1) {
      showAiSettingsError("整理参考层数必须为不小于 1 的整数。");
      return;
    }
    aiBusy = true;
    aiMemoryScheduleSaveBtn.disabled = true;
    hideAiSettingsError();
    try {
      const next = await api.ai_set_memory_schedule(interval, ref);
      if (next) applyAiState(next);
      aiMemoryIntervalLayers.value = String(aiState.auto_interval_layers || 2);
      aiMemoryRefLayers.value = String(aiState.auto_ref_layers || 3);
      aiMemoryScheduleSaved.hidden = false;
    } catch (err) {
      showAiSettingsError(errText(err));
    } finally {
      aiBusy = false;
      aiMemoryScheduleSaveBtn.disabled = false;
    }
  });

  aiSystemPrompt.addEventListener("input", () => {
    aiSystemPromptSaved.hidden = true;
    hideAiSettingsError();
  });

  aiSystemPromptSaveBtn.addEventListener("click", async () => {
    if (!api || aiBusy) return;
    const systemPrompt = aiSystemPrompt.value.trim();
    if (!systemPrompt) {
      showAiSettingsError("系统提示词不能为空。");
      return;
    }
    aiBusy = true;
    aiSystemPromptSaveBtn.disabled = true;
    hideAiSettingsError();
    try {
      const next = await api.ai_set_system_prompt(systemPrompt);
      if (next) applyAiState(next);
      aiSystemPrompt.value = aiState.system_prompt || "";
      aiSystemPromptSaved.hidden = false;
    } catch (err) {
      showAiSettingsError(errText(err));
    } finally {
      aiBusy = false;
      aiSystemPromptSaveBtn.disabled = false;
    }
  });

  aiSystemPromptResetBtn.addEventListener("click", async () => {
    if (!api || aiBusy) return;
    aiBusy = true;
    aiSystemPromptResetBtn.disabled = true;
    hideAiSettingsError();
    try {
      const next = await api.ai_reset_system_prompt();
      if (next) applyAiState(next);
      aiSystemPrompt.value = aiState.system_prompt || aiState.default_system_prompt || "";
      aiSystemPromptSaved.hidden = false;
    } catch (err) {
      showAiSettingsError(errText(err));
    } finally {
      aiBusy = false;
      aiSystemPromptResetBtn.disabled = false;
    }
  });

  aiSharedSkill.addEventListener("input", () => {
    aiSharedSkillSaved.hidden = true;
    hideAiSettingsError();
  });

  aiSharedSkillSaveBtn.addEventListener("click", async () => {
    if (!api || aiBusy) return;
    const skill = aiSharedSkill.value.trim();
    if (!skill) {
      showAiSettingsError("共享控制规则不能为空。");
      return;
    }
    aiBusy = true;
    aiSharedSkillSaveBtn.disabled = true;
    hideAiSettingsError();
    try {
      const next = await api.ai_set_shared_skill(skill);
      if (next) applyAiState(next);
      aiSharedSkill.value = aiState.shared_skill || "";
      aiSharedSkillSaved.hidden = false;
    } catch (err) {
      showAiSettingsError(errText(err));
    } finally {
      aiBusy = false;
      aiSharedSkillSaveBtn.disabled = false;
    }
  });

  aiSkill.addEventListener("input", () => {
    aiSkillSaved.hidden = true;
    hideAiSettingsError();
  });

  aiSkillDeviceTrigger.addEventListener("click", () => {
    if (aiSkillDeviceMenu.hidden) openSkillDeviceMenu();
    else closeSkillDeviceMenu();
  });
  aiSkillDeviceSearch.addEventListener("input", renderSkillDeviceOptions);
  document.addEventListener("mousedown", (event) => {
    if (!aiSkillDeviceMenu.hidden && !aiSkillDevicePicker.contains(event.target)) {
      closeSkillDeviceMenu();
    }
  });

  let aiHeartbeatOn = false;
  let aiHeartbeatTimer = null;
  let aiHeartbeatSent = false;

  function updateHeartbeatUi(label = "") {
    aiHeartbeatBtn.classList.toggle("btn-danger", aiHeartbeatOn);
    if (!aiHeartbeatOn) {
      aiHeartbeatBtn.textContent = "启动心跳";
      aiHeartbeatBtn.title = "";
      return;
    }
    const level = Number(aiState.heartbeat_level ?? 25);
    aiHeartbeatBtn.textContent = label || `心跳 ${level}`;
    aiHeartbeatBtn.title = "再次点击停止心跳";
  }

  async function heartbeatTick() {
    if (!aiHeartbeatOn) return;
    try {
      const state = await api.get_state();
      if (state.phase !== "connected") {
        updateHeartbeatUi("未连接设备");
        return;
      }
      if (state.sound_on || (state.wave && state.wave.active)) {
        updateHeartbeatUi();
        return;
      }
      const level = Number(aiState.heartbeat_level ?? 25);
      await api.vibrate(Math.round(level / 2));
      aiHeartbeatSent = true;
      updateHeartbeatUi(`心跳 ${level}`);
    } catch (err) {
      updateHeartbeatUi("心跳失败");
      aiHeartbeatBtn.title = err.message || "心跳失败";
    }
  }

  function startHeartbeat() {
    if (aiHeartbeatOn) return;
    aiHeartbeatOn = true;
    updateHeartbeatUi();
    void heartbeatTick();
    aiHeartbeatTimer = setInterval(() => void heartbeatTick(), 15000);
  }

  async function stopHeartbeat(sendStop = true) {
    if (!aiHeartbeatOn && !aiHeartbeatTimer) return;
    aiHeartbeatOn = false;
    if (aiHeartbeatTimer) {
      clearInterval(aiHeartbeatTimer);
      aiHeartbeatTimer = null;
    }
    updateHeartbeatUi();
    if (sendStop && aiHeartbeatSent) {
      aiHeartbeatSent = false;
      try {
        const state = await api.get_state();
        if (!state.sound_on && !(state.wave && state.wave.active)) await api.stop();
      } catch {}
    }
  }

  aiHeartbeatBtn.disabled = false;
  aiHeartbeatBtn.addEventListener("click", () => {
    if (aiHeartbeatOn) void stopHeartbeat();
    else startHeartbeat();
  });

  aiControlLimitsSaveBtn.addEventListener("click", async () => {
    if (!api) return;
    const minLevel = Number(aiMinVibrateLevel.value);
    const minSeconds = Number(aiMinVibrateSeconds.value);
    if (!Number.isInteger(minLevel) || minLevel < 10 || minLevel > 100) {
      showAiSettingsError("最小震动等级需为 10–100 的整数。");
      return;
    }
    if (!Number.isFinite(minSeconds) || minSeconds < 5) {
      showAiSettingsError("最小震动时长不能小于 5 秒。");
      return;
    }
    aiControlLimitsSaveBtn.disabled = true;
    try {
      const next = await api.ai_set_control_limits(
        minLevel,
        minSeconds,
        Number(aiHeartbeatLevel.value)
      );
      if (next) applyAiState(next);
      aiControlLimitsSaved.hidden = false;
      hideAiSettingsError();
    } catch (err) {
      showAiSettingsError(errText(err));
    } finally {
      aiControlLimitsSaveBtn.disabled = false;
    }
  });

  aiSharedSkillResetBtn.addEventListener("click", async () => {
    if (!api || aiBusy) return;
    aiSharedSkillResetBtn.disabled = true;
    try {
      const next = await api.ai_reset_shared_skill();
      if (next) applyAiState(next);
      aiSharedSkill.value = aiState.shared_skill || "";
      aiSharedSkillSaved.hidden = false;
      hideAiSettingsError();
    } catch (err) {
      showAiSettingsError(errText(err));
    } finally {
      aiSharedSkillResetBtn.disabled = false;
    }
  });

  aiSkillResetBtn.addEventListener("click", async () => {
    if (!api || aiBusy) return;
    const kind = aiSkillDeviceKind || aiState.active_device_kind || "tfrock";
    aiSkillResetBtn.disabled = true;
    try {
      const next = await api.ai_reset_skill(kind);
      if (next) applyAiState(next);
      const selected = selectedSkillDevice();
      aiSkill.value = selected ? selected.skill || "" : aiState.skill || "";
      renderSkillDevicePicker();
      aiSkillSaved.hidden = false;
      hideAiSettingsError();
    } catch (err) {
      showAiSettingsError(errText(err));
    } finally {
      aiSkillResetBtn.disabled = false;
    }
  });

  aiSkillSaveBtn.addEventListener("click", async () => {
    if (!api || aiBusy) return;
    const skill = aiSkill.value.trim();
    if (!skill) {
      showAiSettingsError("控制规则不能为空。");
      return;
    }
    const kind = aiSkillDeviceKind || aiState.active_device_kind || "tfrock";
    aiBusy = true;
    aiSkillSaveBtn.disabled = true;
    hideAiSettingsError();
    try {
      const next = await api.ai_set_skill(kind, skill);
      if (next) applyAiState(next);
      const selected = selectedSkillDevice();
      aiSkill.value = selected ? selected.skill || "" : aiState.skill || "";
      renderSkillDevicePicker();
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
    const opening = aiPersonaOpening.value.trim();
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
          ? await api.persona_create(name, content, opening)
          : await api.persona_update(aiEditingPersonaId, name, content, opening);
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

  aiUserCardAdd.addEventListener("click", () => openUserCardEditor(null));
  aiUserCardCancel.addEventListener("click", () => {
    closeUserCardEditor();
    hideAiSettingsError();
  });
  aiUserCardSave.addEventListener("click", async () => {
    if (!api || aiBusy) return;
    const name = aiUserCardName.value.trim();
    const content = aiUserCardContent.value.trim();
    if (!name) {
      showAiSettingsError("主角卡名称不能为空。");
      return;
    }
    if (!content) {
      showAiSettingsError("主角卡内容不能为空。");
      return;
    }
    aiBusy = true;
    aiUserCardSave.disabled = true;
    hideAiSettingsError();
    try {
      const next =
        aiEditingUserCardId == null
          ? await api.user_card_create(name, content)
          : await api.user_card_update(aiEditingUserCardId, name, content);
      if (next) applyAiState(next);
      closeUserCardEditor();
    } catch (err) {
      showAiSettingsError(errText(err));
    } finally {
      aiBusy = false;
      aiUserCardSave.disabled = false;
    }
  });

  const AI_ASSIST_KINDS = {
    persona: {
      label: "保存为人设卡",
      save: (name, content) => api.persona_create(name, content),
    },
    worldbook: {
      label: "保存为世界书",
      save: (name, content) => api.worldbook_create(name, content),
    },
    user_card: {
      label: "保存为主角卡",
      save: (name, content) => api.user_card_create(name, content),
    },
  };

  function updateAiAssistSaveLabel() {
    const kind = AI_ASSIST_KINDS[aiAssistKind.value] || AI_ASSIST_KINDS.persona;
    aiAssistSaveBtn.textContent = kind.label;
  }

  aiAssistKind.addEventListener("change", updateAiAssistSaveLabel);
  aiAssistGenerateBtn.addEventListener("click", async () => {
    if (!api || aiBusy) return;
    const prompt = aiAssistPrompt.value.trim();
    if (!prompt) {
      showAiSettingsError("请先输入写作要求。");
      return;
    }
    aiBusy = true;
    aiAssistGenerateBtn.disabled = true;
    hideAiSettingsError();
    aiAssistSaved.hidden = true;
    try {
      const result = await api.ai_assist_write(aiAssistKind.value, "", "", prompt);
      aiAssistName.value = (result && result.name) || "";
      aiAssistContent.value = (result && result.content) || "";
      aiAssistResult.hidden = false;
      aiAssistSaved.textContent = "已生成";
      aiAssistSaved.hidden = false;
    } catch (err) {
      showAiSettingsError(errText(err));
    } finally {
      aiBusy = false;
      aiAssistGenerateBtn.disabled = false;
    }
  });
  aiAssistSaveBtn.addEventListener("click", async () => {
    if (!api || aiBusy) return;
    const kind = aiAssistKind.value;
    const name = aiAssistName.value.trim();
    const content = aiAssistContent.value.trim();
    if (!name) {
      showAiSettingsError("生成名称不能为空。");
      return;
    }
    if (!content) {
      showAiSettingsError("生成内容不能为空。");
      return;
    }
    aiBusy = true;
    aiAssistSaveBtn.disabled = true;
    hideAiSettingsError();
    try {
      const target = AI_ASSIST_KINDS[kind] || AI_ASSIST_KINDS.persona;
      const next = await target.save(name, content);
      if (next) applyAiState(next);
      aiAssistResult.hidden = true;
      aiAssistPrompt.value = "";
      aiAssistSaved.textContent = "已保存";
      aiAssistSaved.hidden = false;
    } catch (err) {
      showAiSettingsError(errText(err));
    } finally {
      aiBusy = false;
      aiAssistSaveBtn.disabled = false;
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
    newSessionUserCard.replaceChildren();
    aiState.user_cards.forEach((card) => {
      const option = document.createElement("option");
      option.value = String(card.id);
      option.textContent = card.name;
      newSessionUserCard.appendChild(option);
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
    const hasUserCard = aiState.user_cards.length > 0;
    if (!hasPersona) {
      const option = document.createElement("option");
      option.value = "";
      option.textContent = "请先添加人设卡";
      newSessionPersona.appendChild(option);
    }
    if (!hasUserCard) {
      const option = document.createElement("option");
      option.value = "";
      option.textContent = "请先添加主角卡";
      newSessionUserCard.appendChild(option);
    }
    newSessionPersona.disabled = !hasPersona;
    newSessionUserCard.disabled = !hasUserCard;
    newSessionWorldbook.disabled = !hasPersona || !hasUserCard;
    newSessionHint.hidden = hasPersona && hasUserCard;
    newSessionCreate.disabled = !hasPersona || !hasUserCard;
    openModal(
      newSessionModal,
      hasPersona && hasUserCard ? newSessionPersona : newSessionCancel
    );
  }

  aiNewSessionBtn.addEventListener("click", openNewSessionModal);
  newSessionCreate.addEventListener("click", async () => {
    if (!api || aiBusy || newSessionCreate.disabled) return;
    const personaRaw = newSessionPersona.value;
    if (!personaRaw) {
      showNewSessionError("请选择人设卡。");
      return;
    }
    const userCardRaw = newSessionUserCard.value;
    if (!userCardRaw) {
      showNewSessionError("请选择主角卡。");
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
        worldbookRaw ? Number(worldbookRaw) : null,
        Number(userCardRaw)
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
      newSessionCreate.disabled = !aiState.personas.length || !aiState.user_cards.length;
    }
  });

  aiSessionSelect.addEventListener("change", () => {
    switchAiSession(aiSessionSelect.value ? Number(aiSessionSelect.value) : null);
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
    const status = activeMemoryStatus();
    if (status && status.autoFailure) {
      retryAiMemoryUpdate();
    } else {
      updateAiMemory();
    }
  });
  aiMemorySkipBtn.addEventListener("click", () => {
    skipAiMemoryUpdate();
  });
  aiInput.addEventListener("keydown", (event) => {
    if (event.key !== "Enter" || event.shiftKey || event.isComposing) return;
    if (aiGenerating) return;
    event.preventDefault();
    sendAiMessage();
  });
  aiInput.addEventListener("input", () => {
    updateChatControls();
    clearTimeout(aiUsageInputTimer);
    aiUsageInputTimer = setTimeout(() => {
      aiUsageInputTimer = null;
      void refreshUsage();
    }, 250);
  });
  aiReasoningEffort.addEventListener("change", async () => {
    if (!api || aiBusy) {
      aiReasoningEffort.value = aiState.reasoning_effort || "low";
      return;
    }
    const previous = aiState.reasoning_effort || "low";
    const value = aiReasoningEffort.value;
    try {
      const next = await api.ai_set_reasoning_effort(value);
      if (next) applyAiState(next);
      hideAiError();
    } catch (err) {
      aiReasoningEffort.value = previous;
      showAiError(errText(err));
    }
  });
  aiThemeSelect.addEventListener("change", async () => {
    if (!api) return;
    const previous = aiState.theme || "system";
    const value = aiThemeSelect.value;
    applyTheme(value);
    try {
      const next = await api.ai_set_theme(value);
      if (next) applyAiState(next);
      hideAiError();
    } catch (err) {
      aiThemeSelect.value = previous;
      applyTheme(previous);
      showAiError(errText(err));
    }
  });
  accentPicker?.addEventListener("click", async (event) => {
    const button = event.target.closest("[data-accent-choice]");
    if (!button || !api) return;
    const value = button.dataset.accentChoice === "blue" ? "blue" : "pink";
    const previous = aiState.accent === "blue" ? "blue" : "pink";
    if (value === previous) return;
    applyAccent(value);
    accentPicker.querySelectorAll("[data-accent-choice]").forEach((item) => {
      item.setAttribute("aria-checked", String(item.dataset.accentChoice === value));
    });
    try {
      const next = await api.ai_set_accent(value);
      if (next) applyAiState(next);
      hideAiError();
    } catch (err) {
      applyAccent(previous);
      accentPicker.querySelectorAll("[data-accent-choice]").forEach((item) => {
        item.setAttribute("aria-checked", String(item.dataset.accentChoice === previous));
      });
      showAiError(errText(err));
    }
  });
  aiUsageToggle.addEventListener("click", () => {
    aiUsageExpanded = !aiUsageExpanded;
    aiUsageDetail.hidden = !aiUsageExpanded;
    aiUsageToggle.setAttribute("aria-expanded", aiUsageExpanded ? "true" : "false");
    aiUsageToggleHint.textContent = aiUsageExpanded ? "收起明细分段" : "展开明细分段";
  });

  sessionMenuRename.addEventListener("click", () => {
    const session = aiState.sessions.find(
      (item) => String(item.id) === String(sessionContextMenu.dataset.sessionId)
    );
    closeSessionMenu();
    openRenameSession(session);
  });

  sessionMenuDelete.addEventListener("click", () => {
    const session = aiState.sessions.find(
      (item) => String(item.id) === String(sessionContextMenu.dataset.sessionId)
    );
    closeSessionMenu();
    confirmDeleteSession(session);
  });

  document.addEventListener("mousedown", (event) => {
    if (!sessionContextMenu.hidden && !sessionContextMenu.contains(event.target)) {
      closeSessionMenu();
    }
  });
  document.addEventListener("keydown", (event) => {
    if (event.key === "Escape" && !sessionContextMenu.hidden) closeSessionMenu();
  });
  window.addEventListener("resize", closeSessionMenu);
  window.addEventListener("scroll", closeSessionMenu, true);

  renameSessionSave.addEventListener("click", async () => {
    const session = aiState.sessions.find(
      (item) => String(item.id) === String(renameSessionTargetId)
    );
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
      renameSessionTargetId = null;
    } catch (err) {
      showRenameError(errText(err));
    } finally {
      aiBusy = false;
      renameSessionSave.disabled = false;
    }
  });

  confirmOk.addEventListener("click", async () => {
    const action = confirmAction;
    closeConfirm();
    if (action) await action();
  });
  confirmCancel.addEventListener("click", closeConfirm);
  aiControlClose.addEventListener("click", () => closeModal(aiControlModal));
  aiSettingsClose.addEventListener("click", () => closeModal(aiSettingsModal));
  newSessionClose.addEventListener("click", () => closeModal(newSessionModal));
  newSessionCancel.addEventListener("click", () => closeModal(newSessionModal));
  renameSessionClose.addEventListener("click", () => closeModal(renameSessionModal));
  renameSessionCancel.addEventListener("click", () => closeModal(renameSessionModal));

  [aiSettingsModal, aiSessionListModal, newSessionModal, renameSessionModal, confirmModal, aiControlModal].forEach((modal) => {
    modal.addEventListener("mousedown", (event) => {
      if (event.target !== modal) return;
      if (modal === confirmModal) closeConfirm();
      else closeModal(modal);
    });
  });

  document.addEventListener("keydown", (event) => {
    if (event.key !== "Escape") return;
    if (!aiSkillDeviceMenu.hidden) {
      closeSkillDeviceMenu();
      return;
    }
    if (!confirmModal.hidden) {
      closeConfirm();
    } else if (!renameSessionModal.hidden) {
      closeModal(renameSessionModal);
    } else if (!newSessionModal.hidden) {
      closeModal(newSessionModal);
    } else if (!aiSessionListModal.hidden) {
      closeModal(aiSessionListModal);
    } else if (!aiSettingsModal.hidden) {
      closeModal(aiSettingsModal);
    } else if (!aiControlModal.hidden) {
      closeModal(aiControlModal);
    }
  });

  async function send(fn) {
    if (!api) return false;
    try {
      const next = await fn();
      if (next) applyState(next);
      return true;
    } catch (err) {
      console.error(err);
      return false;
    }
  }

  function applyState(s) {
    state = s;
    const connectedNow = s.phase === "connected";
    if (wasDeviceConnected && !connectedNow) resetWaveHistory();
    if (wasDeviceConnected && !connectedNow && s.error) {
      unexpectedDisconnectError = s.error;
      showToast("设备连接已断开，请重新连接");
    } else if (connectedNow || !s.error || s.phase === "connecting") {
      unexpectedDisconnectError = null;
    }
    wasDeviceConnected = connectedNow;
    const selectedDevice = s.selected_device || { name: "未选择设备", kind: "tfrock", address: null };
    deviceSelectedSummary.textContent =
      s.phase === "connected" && selectedDevice.address
        ? `当前设备：${selectedDevice.name} · ${selectedDevice.address}`
        : "未连接设备";
    if (!deviceKindTouched && document.activeElement !== deviceKind) {
      deviceKind.value = selectedDevice.kind || "tfrock";
    }
    deviceKind.disabled = s.phase === "connecting" || s.phase === "connected";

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
    } else if (s.error && s.error !== unexpectedDisconnectError) {
      tone = "error";
      label = "连接设备";
    } else {
      label = "连接设备";
    }
    statusPill.dataset.tone = tone;
    statusText.textContent = label;
    statusPill.title = "查看设备连接";
    statusPill.setAttribute("aria-label", "查看设备连接");

    const connErrorText =
      s.phase === "disconnected" && s.error && s.error !== unexpectedDisconnectError
        ? s.error
        : "";
    if (connErrorText !== lastDeviceError) {
      lastDeviceError = connErrorText;
      if (connErrorText) {
        deviceScanHint.textContent = connErrorText;
      } else if (s.phase === "connected") {
        deviceScanHint.textContent = "";
      }
    }

    const connected = s.phase === "connected";
    const connecting = s.phase === "connecting";
    deviceScanBtn.disabled = connecting || deviceScanning;
    deviceScanBtn.textContent = deviceScanning
      ? "正在扫描…"
      : connected
        ? "重新扫描"
        : "扫描设备";
    deviceConnectBtn.hidden = connected;
    if (connecting) {
      deviceConnectBtn.disabled = true;
    }
    renderDevicePanel(s);
    const soundOn = Boolean(s.sound_on);
    const wave = s.wave || EMPTY_WAVE;
    const waveActive = Boolean(wave.active);
    const caps = deviceCapabilities(s);
    const multi = caps.stretch;
    if (multi !== lastWaveMulti) {
      lastWaveMulti = multi;
      renderWaveSteps();
    }
    if (multiLevels) multiLevels.hidden = !multi;
    if (singleIntensitySection) singleIntensitySection.hidden = multi;
    if (presetModesSection) presetModesSection.hidden = multi || !caps.presets;
    if (multi) {
      const levels = stateLevels(s);
      if (!multiSendTimer) {
        if (document.activeElement !== stretchSlider) stretchSlider.value = String(Math.round(levels.stretch));
        if (document.activeElement !== vibrationASlider) vibrationASlider.value = String(Math.round(levels.vibration_a));
        if (document.activeElement !== vibrationBSlider) vibrationBSlider.value = String(Math.round(levels.vibration_b));
      }
      paintChannelSliders();
    }
    const dashHeatEl = heatToggle.closest(".dash-heat");
    if (dashHeatEl) dashHeatEl.hidden = !caps.heat;
    const manualEnabled = connected && !soundOn && !waveActive;
    const manualRunning = connected && Boolean(s.running) && !waveActive && !soundOn;
    const dragActive = connected && dragDragging;
    tabControl.classList.toggle(
      "is-running",
      waveActive || soundOn || manualRunning || dragActive
    );
    consoleModes.forEach((btn) => {
      const pane = btn.dataset.controlPane;
      const running =
        pane === "wave"
          ? waveActive
          : pane === "sound"
            ? soundOn
            : pane === "drag"
              ? dragActive
              : manualRunning;
      btn.classList.toggle("is-running", running);
    });
    renderAiControlStatus(s);
    renderControlDashboard(s);

    levelSlider.disabled = !manualEnabled;
    for (const slider of [stretchSlider, vibrationASlider, vibrationBSlider]) {
      slider.disabled = !manualEnabled;
    }
    setDragEnabled(manualEnabled);
    heatToggle.disabled = !connected;
    heatToggle.checked = Boolean(s.heating);
    for (const btn of modeButtons) {
      btn.disabled = !manualEnabled;
    }

    if (!soundBusy) {
      soundToggle.checked = soundOn;
      soundToggle.disabled = waveActive;
    }
    deviceName.textContent = soundOn
      ? s.device || "正在打开音频源…"
      : "系统默认扬声器";

    if (soundOn && s.sound_running) {
      volValue.textContent = s.db <= -70 ? "静音" : `${Number(s.db).toFixed(1)} dB`;
      outValue.textContent = `${Math.round(s.level * 2)} / 100`;
    } else {
      volValue.textContent = "—";
      outValue.textContent = "—";
    }
    const level = soundOn && s.sound_running ? Number(s.level) : 0;
    meterFill.style.width = `${(Math.max(0, Math.min(50, level)) / 50) * 100}%`;
    meter.setAttribute("aria-valuenow", String(Math.round(level * 2)));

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
      setServiceListenChoice(service.listen === "0.0.0.0" ? "0.0.0.0" : "127.0.0.1");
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
    setServiceListenDisabled(serviceEnabled);
    serviceKey.disabled = serviceEnabled;
    serviceKeyCopyBtn.disabled = !(serviceKey.value || service.key);
    genKeyBtn.disabled = serviceEnabled;
    serviceLive.hidden = !serviceEnabled;
    if (serviceEnabled) {
      const url =
        service.urls && service.urls.length
          ? service.urls[0]
          : `http://127.0.0.1:${service.port}`;
      const base = url.replace(/\/$/, "");
      serviceUrl.textContent = base;
      serviceUrl.hidden = false;
      serviceMcpUrl.textContent = `${base}/mcp`;
      serviceMcpUrl.hidden = false;
    }
    servicePromptText.value = buildServicePrompt();
    const serviceMessage = serviceLocalError || service.error || "";
    serviceAlert.hidden = !serviceMessage;
    serviceError.textContent = serviceMessage;

    // 远程分享
    const share = s.share || EMPTY_SHARE;
    const shareActive = Boolean(share.active);
    const shareState = share.state || (shareActive ? "running" : "off");
    shareDisabledHint.hidden = serviceEnabled;
    const shareBusyOrStarting = shareBusy || shareState === "starting";
    if (!shareBusy) {
      shareToggle.checked = shareState !== "off";
    }
    shareToggle.disabled = !serviceEnabled || shareBusyOrStarting;
    shareSwitch.classList.toggle(
      "is-loading",
      shareBusyOrStarting || (shareState === "waiting_login" && !share.login_url)
    );
    shareLoading.hidden = !shareBusyOrStarting;
    if (shareBusyOrStarting) {
      const opening = shareState === "starting" || shareToggle.checked;
      shareLoadingText.textContent = opening
        ? shareState === "starting"
          ? "正在启动内置 Tailscale 并生成分享链接…"
          : "正在开启远程分享，请稍候…"
        : "正在关闭远程分享，请稍候…";
    }
    shareToggle.title = serviceEnabled ? "" : "请先开启接口服务";
    shareLive.hidden = !shareActive;
    if (shareActive) {
      shareLink.textContent = share.link || "";
      const guestOnline = Boolean(share.guest_online);
      shareGuestDot.classList.toggle("is-online", guestOnline);
      shareGuestStatus.textContent = guestOnline ? "访客在线" : "暂无访客在线";
      if (!shareBusy) {
        shareDisconnectBtn.disabled = !guestOnline;
        shareStopBtn.disabled = false;
        shareEndBtn.disabled = false;
      }
    }
    const waitingLogin = shareState === "waiting_login";
    shareLogin.hidden = !waitingLogin;
    shareLoginStatus.classList.toggle("is-waiting", waitingLogin);
    if (waitingLogin) {
      shareLoginUrl.textContent = share.login_url || "";
      shareLoginStatus.textContent = share.login_url
        ? "等待登录完成，登录后会自动继续开启分享…"
        : "正在获取登录链接…";
    }
    const shareMessage = shareLocalError || share.error || "";
    shareAlert.hidden = !shareMessage;
    shareError.textContent = shareMessage;
    shareRetryBtn.hidden = !(shareState === "error" || Boolean(shareLocalError));
    if (!shareBusy) {
      shareRetryBtn.disabled = false;
    }
    const shareHelpLink = share.help_url || "";
    shareHelp.hidden = !shareHelpLink;
    if (shareHelpLink) {
      shareHelpUrl.textContent = shareHelpLink;
      if (!shareBusy) {
        shareHelpBtn.disabled = false;
      }
    }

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
      const detail = multi
        ? `伸缩 ${Math.round(Number(wave.stretch) || 0)}% · 震动 ${Math.round(
            Number(wave.vibration_a) || 0
          )}%/${Math.round(Number(wave.vibration_b) || 0)}%`
        : `${Math.round(wave.strength)}%`;
      waveStatus.textContent = `${prefix}第 ${wave.index} / ${wave.total} 步 · ${detail} · 剩余 ${remaining.toFixed(1)} 秒`;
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
      set_levels: (stretch, vibrationA, vibrationB) =>
        invoke("set_levels", { stretch, vibrationA, vibrationB }),
      stop: () => invoke("stop"),
      set_mode: (mode) => invoke("set_mode", { mode }),
      set_heat: (on) => invoke("set_heat", { on }),
      reconnect: () => invoke("reconnect"),
      disconnect: () => invoke("disconnect"),
      set_device_kind: (kind) => invoke("set_device_kind", { kind }),
      set_sound: (on) => invoke("set_sound", { on }),
      set_sensitivity: (value) => invoke("set_sensitivity", { value }),
      start_wave: (steps, loop) => invoke("start_wave", { steps, loopFlag: loop }),
      stop_wave: () => invoke("stop_wave"),
      set_service: (enabled, port, apiKey, listen) =>
        invoke("set_service", { enabled, port, apiKey, listen }),
      set_share: (enabled) => invoke("set_share", { enabled }),
      retry_share: () => invoke("retry_share"),
      open_share_login: () => invoke("open_share_login"),
      open_share_help: () => invoke("open_share_help"),
      disconnect_guest: () => invoke("disconnect_guest"),
      scan_devices: (kind, timeoutSecs) =>
        invoke("scan_devices", { kind, timeoutSecs }),
      connect_device: (address, name, kind) =>
        invoke("connect_device", { address, name, kind }),
      ai_get_state: () => invoke("ai_get_state"),
      ai_provider_save: (id, name, baseUrl, apiKey, models) =>
        invoke("ai_provider_save", { id, name, baseUrl, apiKey, models }),
      ai_provider_delete: (id) => invoke("ai_provider_delete", { id }),
      ai_fetch_models: (baseUrl, apiKey) =>
        invoke("ai_fetch_models", { baseUrl, apiKey }),
      ai_model_remove: (id) => invoke("ai_model_remove", { id }),
      ai_set_roles: (roles) => invoke("ai_set_roles", { roles }),
      ai_set_shared_skill: (skill) => invoke("ai_set_shared_skill", { skill }),
      ai_set_skill: (kind, skill) => invoke("ai_set_skill", { kind, skill }),
      ai_reset_shared_skill: () => invoke("ai_reset_shared_skill"),
      ai_reset_skill: (kind) => invoke("ai_reset_skill", { kind }),
      ai_set_control_limits: (minLevel, minSeconds, heartbeatLevel) =>
        invoke("ai_set_control_limits", { minLevel, minSeconds, heartbeatLevel }),
      ai_set_system_prompt: (systemPrompt) =>
        invoke("ai_set_system_prompt", { systemPrompt }),
      ai_reset_system_prompt: () => invoke("ai_reset_system_prompt"),
      ai_set_theme: (theme) => invoke("ai_set_theme", { theme }),
      ai_set_accent: (accent) => invoke("ai_set_accent", { accent }),
      window_set_backdrop: (args) => invoke("window_set_backdrop", args),
      show_main_window: () => invoke("show_main_window"),
      ai_set_reasoning_effort: (effort) =>
        invoke("ai_set_reasoning_effort", { effort }),
      ai_assist_write: (kind, name, content, request) =>
        invoke("ai_assist_write", { kind, name, content, request }),
      ai_set_context_budget: (budget) => invoke("ai_set_context_budget", { budget }),
      ai_context_usage: (sessionId, pendingInput) =>
        invoke("ai_context_usage", { sessionId, pendingInput: pendingInput == null ? null : pendingInput }),
      ai_set_memory_schedule: (autoIntervalLayers, autoRefLayers) =>
        invoke("ai_set_memory_schedule", { autoIntervalLayers, autoRefLayers }),
      ai_memory_state: (sessionId) => invoke("ai_memory_state", { sessionId }),
      ai_retry_memory: (sessionId, requestId) =>
        invoke("ai_retry_memory", { sessionId, requestId }),
      ai_skip_memory: (sessionId) => invoke("ai_skip_memory", { sessionId }),
      persona_create: (name, content, opening = "") =>
        invoke("persona_create", { name, content, opening }),
      persona_update: (id, name, content, opening = "") =>
        invoke("persona_update", { id, name, content, opening }),
      persona_delete: (id) => invoke("persona_delete", { id }),
      worldbook_create: (name, content) =>
        invoke("worldbook_create", { name, content }),
      worldbook_update: (id, name, content) =>
        invoke("worldbook_update", { id, name, content }),
      worldbook_delete: (id) => invoke("worldbook_delete", { id }),
      user_card_create: (name, content) =>
        invoke("user_card_create", { name, content }),
      user_card_update: (id, name, content) =>
        invoke("user_card_update", { id, name, content }),
      user_card_delete: (id) => invoke("user_card_delete", { id }),
      session_create: (name, personaId, worldbookId, userCardId) =>
        invoke("session_create", { name, personaId, worldbookId, userCardId }),
      session_rename: (id, name) => invoke("session_rename", { id, name }),
      session_delete: (id) => invoke("session_delete", { id }),
      ai_messages: (sessionId) => invoke("ai_messages", { sessionId }),
      ai_send: (sessionId, text, requestId) =>
        invoke("ai_send", { sessionId, text, requestId }),
      ai_stop: (sessionId) => invoke("ai_stop", { sessionId }),
      ai_regenerate: (sessionId, requestId) =>
        invoke("ai_regenerate", { sessionId, requestId }),
      ai_apply_pending_controls: (sessionId, requestId) =>
        invoke("ai_apply_pending_controls", { sessionId, requestId }),
      memory_open_window: (sessionId) => invoke("memory_open_window", { sessionId }),
      memory_list_tables: (sessionId) => invoke("memory_list_tables", { sessionId }),
      memory_table_rows: (sessionId, tableId) =>
        invoke("memory_table_rows", { sessionId, tableId }),
      ai_update_memory: (sessionId, requestId) =>
        invoke("ai_update_memory", { sessionId, requestId }),
      sync_get_settings: () => invoke("sync_get_settings"),
      sync_save_settings: (settings) => invoke("sync_save_settings", { settings }),
      sync_test_connection: (url, username, appPassword) =>
        invoke("sync_test_connection", { url, username, appPassword }),
      sync_get_password: () => invoke("sync_get_password"),
      sync_set_password: (password) => invoke("sync_set_password", { password }),
      sync_now: (syncPassword) => invoke("sync_now", { syncPassword }),
      sync_upload: (syncPassword) => invoke("sync_upload", { syncPassword }),
      sync_download: (syncPassword) => invoke("sync_download", { syncPassword }),
    };
  }

  window.addEventListener("focus", () => {
    if (ready && activeAiSessionId != null) {
      void loadAiHudGlobalData(true);
      void loadAiHudMemory(true);
    }
  });

  const UI_BASE_WIDTH = 1500;
  const UI_BASE_HEIGHT = 940;

  function applyUiScale() {
    if (!appRoot) return;
    const scale = Math.max(
      0.78,
      Math.min(1.5, Math.min(window.innerWidth / UI_BASE_WIDTH, window.innerHeight / UI_BASE_HEIGHT))
    );
    appRoot.style.zoom = String(scale);
    appRoot.style.width = `${window.innerWidth / scale}px`;
    appRoot.style.height = `${window.innerHeight / scale}px`;
  }

  function readStoredWidth(key, fallback) {
    try {
      const value = Number(localStorage.getItem(key));
      return Number.isFinite(value) && value > 0 ? value : fallback;
    } catch {
      return fallback;
    }
  }

  function storeWidth(key, value) {
    try {
      localStorage.setItem(key, String(value));
    } catch {
      // Layout preference is best-effort.
    }
  }

  function clampWidth(value, min, max) {
    return Math.max(min, Math.min(max, Math.round(value)));
  }

  function setAiSidebarWidth(value) {
    const width = clampWidth(value, 200, 420);
    aiWorkspace.style.setProperty("--ai-sidebar-width", `${width}px`);
    storeWidth("pulsemuse.aiSidebarWidth", width);
  }

  function setAiHudWidth(value) {
    const width = clampWidth(value, 280, 560);
    aiWorkspace.style.setProperty("--ai-hud-width", `${width}px`);
    storeWidth("pulsemuse.aiHudWidthV4", width);
  }

  function currentCssWidth(name, fallback) {
    const raw = parseFloat(getComputedStyle(aiWorkspace).getPropertyValue(name));
    return Number.isFinite(raw) ? raw : fallback;
  }

  function bindAiResizer(handle, options) {
    if (!handle || !aiWorkspace) return;
    let startX = 0;
    let startWidth = 0;
    handle.addEventListener("pointerdown", (event) => {
      event.preventDefault();
      startX = event.clientX;
      startWidth = options.get();
      handle.setPointerCapture(event.pointerId);
      handle.classList.add("is-dragging");
      const move = (moveEvent) => {
        const delta =
          options.direction === "left" ? moveEvent.clientX - startX : startX - moveEvent.clientX;
        options.set(startWidth + delta);
      };
      const stop = () => {
        handle.classList.remove("is-dragging");
        handle.removeEventListener("pointermove", move);
        handle.removeEventListener("pointerup", stop);
        handle.removeEventListener("pointercancel", stop);
      };
      handle.addEventListener("pointermove", move);
      handle.addEventListener("pointerup", stop);
      handle.addEventListener("pointercancel", stop);
    });
    handle.addEventListener("keydown", (event) => {
      if (event.key !== "ArrowLeft" && event.key !== "ArrowRight") return;
      event.preventDefault();
      const step = event.shiftKey ? 32 : 8;
      const delta = event.key === "ArrowRight" ? step : -step;
      options.set(options.get() + (options.direction === "left" ? delta : -delta));
    });
  }

  function initAiResizers() {
    if (!aiWorkspace) return;
    setAiSidebarWidth(readStoredWidth("pulsemuse.aiSidebarWidth", 256));
    setAiHudWidth(readStoredWidth("pulsemuse.aiHudWidthV4", 380));
    bindAiResizer(aiSidebarResizer, {
      direction: "left",
      get: () => currentCssWidth("--ai-sidebar-width", 256),
      set: setAiSidebarWidth,
    });
    bindAiResizer(aiHudResizer, {
      direction: "right",
      get: () => currentCssWidth("--ai-hud-width", 380),
      set: setAiHudWidth,
    });
  }

  window.addEventListener("resize", applyUiScale);
  applyUiScale();
  initAiResizers();

  function init() {
    if (ready) return;
    const bridge = tauriApi();
    if (!bridge) return;
    ready = true;
    api = bridge;
    syncWindowBackdrop();
    applyState(state);
    poll();
    ensureAiEvents();
    refreshAi();
    void loadSyncState();
    setInterval(poll, 100);
    // 窗口初始隐藏，首屏 DOM 渲染完成后立即显示（隐藏窗口下 rAF 会被暂停，不能用它做延迟）。
    api?.show_main_window?.().catch(() => {});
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
