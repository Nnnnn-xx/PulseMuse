import { DEFAULT_CONFIG, advance, remainingSeconds, sanitizeConfig } from "../background/engine.js";

const $ = (id) => document.getElementById(id);
const NUMBER_FIELDS = ["gainStrength", "decayPerSecond", "maxStrength", "stepsPerSecond"];
const LOCAL_HOSTS = new Set(["127.0.0.1", "localhost", "[::1]", "::1"]);
let snapshot = null;
let messageTimer = null;
let pollBlocked = false;
let pollInFlight = false;
let liveStatus = null;
let liveStatusAt = 0;

function send(message) {
  try {
    return chrome.runtime.sendMessage(message).catch((e) => ({ ok: false, error: String(e) }));
  } catch (e) {
    return Promise.resolve({ ok: false, error: String(e) });
  }
}

function setMsg(id, text, tone) {
  const el = $(id);
  el.textContent = text || "";
  el.classList.toggle("error-text", tone === "error");
  el.classList.toggle("ok-text", tone === "ok");
}

function flashFormMsg(text, tone) {
  setMsg("formMsg", text, tone);
  clearTimeout(messageTimer);
  messageTimer = setTimeout(() => setMsg("formMsg", "", undefined), 4000);
}

function originPatternFor(apiBase) {
  try {
    const url = new URL(apiBase);
    if (LOCAL_HOSTS.has(url.hostname)) return null;
    return `${url.protocol}//${url.hostname}/*`;
  } catch {
    return null;
  }
}

/**
 * Request optional host access for non-local API origins.
 * Must be called synchronously from the user gesture (no await before request).
 */
function withOriginPermission(apiBase, proceed, onDenied) {
  const pattern = originPatternFor(apiBase);
  if (!pattern) {
    proceed();
    return;
  }
  let pending;
  try {
    pending = chrome.permissions.request({ origins: [pattern] });
  } catch (e) {
    if (onDenied) onDenied(String(e));
    return;
  }
  pending
    .then((granted) => {
      if (granted) proceed();
      else if (onDenied) onDenied("");
    })
    .catch((e) => {
      if (onDenied) onDenied(String(e));
    });
}

function fillForm() {
  if (!snapshot) return;
  const cfg = sanitizeConfig(snapshot.config);
  $("apiBase").value = cfg.apiBase;
  $("apiKey").value = cfg.apiKey;
  for (const field of NUMBER_FIELDS) $(field).value = cfg[field];
  $("resetOnWrong").checked = cfg.resetOnWrong;
}

function readForm() {
  const apiBase = $("apiBase").value.trim();
  if (!apiBase) {
    flashFormMsg("请填写接口地址", "error");
    return null;
  }
  try {
    const url = new URL(apiBase);
    if (url.protocol !== "http:" && url.protocol !== "https:") throw new Error("protocol");
  } catch {
    flashFormMsg("接口地址需是 http:// 或 https:// 开头的完整地址", "error");
    return null;
  }
  const apiKey = $("apiKey").value.trim();
  if (/\s/.test(apiKey)) {
    flashFormMsg("鉴权密钥不能包含空白字符", "error");
    return null;
  }
  const raw = {
    enabled: $("enabled").checked,
    apiBase,
    apiKey,
    resetOnWrong: $("resetOnWrong").checked,
  };
  for (const field of NUMBER_FIELDS) {
    const value = $(field).value;
    raw[field] = value === "" ? undefined : Number(value);
  }
  return sanitizeConfig({ ...DEFAULT_CONFIG, ...raw });
}

function renderHud() {
  if (!snapshot) return;
  const cfg = sanitizeConfig(snapshot.config);
  const eff = advance(snapshot.state, Date.now(), cfg);
  const active = eff.S > 0;

  $("hudStrength").textContent = String(Math.round(eff.S));
  $("hudDuration").textContent = `${remainingSeconds(eff, cfg).toFixed(1)}s`;
  const pct = Math.max(0, Math.min(100, (eff.S / Math.max(1, cfg.maxStrength)) * 100));
  $("hudBar").style.width = `${pct}%`;
  $("hud").classList.toggle("active", active);
  renderStatusBar();
}

/**
 * One single status place: live device/interface state plus runtime errors.
 * Runtime errors younger than the last status poll take priority until refreshed.
 */
function renderStatusBar() {
  const bar = $("deviceBar");
  const text = $("deviceText");
  bar.classList.remove("ok", "err", "wait");
  const rt = snapshot?.runtime || {};
  const live = liveStatus;
  const freshError =
    rt.lastError && typeof rt.lastError.at === "number" && rt.lastError.at > liveStatusAt
      ? rt.lastError
      : null;
  let tone = "wait";
  let label = "设备状态：检测中…";

  if (rt.authBlocked) {
    tone = "err";
    label = "鉴权失败：请检查接口密钥后重新保存";
  } else if (live && live.ok && live.connected) {
    if (rt.dirty) {
      tone = "err";
      label = "有波形待重试下发…";
    } else if (freshError) {
      tone = "err";
      label =
        freshError.status === 503
          ? "设备未连接，答题不会增加强度"
          : `下发失败：${freshError.message || "未知错误"}`;
    } else {
      tone = "ok";
      label = "设备已连接";
    }
  } else if (live && live.ok && !live.connected) {
    tone = "err";
    label = "设备未连接，答题不会增加强度";
  } else if (live && (live.auth || live.status === 401 || live.status === 429)) {
    tone = "err";
    label = "鉴权失败：检查接口密钥";
  } else if (live && live.status === 0) {
    tone = "err";
    label = "接口服务未连接";
  } else if (live) {
    tone = "err";
    label = live.error || "设备状态获取失败";
  }
  bar.classList.add(tone);
  text.textContent = label;
}

async function pollDeviceStatus(force = false) {
  if (!snapshot) return;
  if (pollInFlight) return;
  if (pollBlocked && !force) return;
  const cfg = sanitizeConfig(snapshot.config);
  if (!cfg.apiKey) {
    liveStatus = { ok: false, status: 401, auth: true };
    liveStatusAt = Date.now();
    renderStatusBar();
    return;
  }
  pollInFlight = true;
  try {
    const res = await send({ type: "device-status" });
    if (res?.auth || res?.status === 401 || res?.status === 429) pollBlocked = true;
    liveStatus = res || null;
    liveStatusAt = Date.now();
    renderStatusBar();
  } finally {
    pollInFlight = false;
  }
}

async function refresh() {
  const res = await send({ type: "get-snapshot" });
  if (!res || !res.ok) return;
  snapshot = res;
  $("enabled").checked = sanitizeConfig(snapshot.config).enabled;
  renderHud();
}

function handleSave() {
  const candidate = readForm();
  if (!candidate) return;
  withOriginPermission(
    candidate.apiBase,
    async () => {
      setMsg("formMsg", "保存中…", undefined);
      const res = await send({ type: "save-config", config: candidate });
      if (res && res.ok) {
        flashFormMsg("已保存", "ok");
        pollBlocked = false;
        await refresh();
        fillForm();
        pollDeviceStatus(true);
      } else {
        flashFormMsg(res?.error || "保存失败", "error");
      }
    },
    () => flashFormMsg("未授权访问该接口地址", "error"),
  );
}

function handleTest() {
  const apiBase = $("apiBase").value.trim();
  const apiKey = $("apiKey").value.trim();
  try {
    const url = new URL(apiBase);
    if (url.protocol !== "http:" && url.protocol !== "https:") throw new Error("protocol");
  } catch {
    setMsg("testResult", "地址格式不对", "error");
    return;
  }
  withOriginPermission(
    apiBase,
    async () => {
      setMsg("testResult", "测试中…", undefined);
      const res = await send({ type: "test-connection", apiBase, apiKey });
      if (res?.ok) {
        pollBlocked = false;
        pollDeviceStatus(true);
        if (res.device?.connected) {
          setMsg("testResult", "连接成功，设备已连接", "ok");
        } else {
          setMsg("testResult", res.device?.error || "鉴权通过，但设备未连接", "error");
        }
      } else if (res?.auth || res?.status === 401 || res?.status === 429) {
        pollBlocked = true;
        renderDeviceStatus({ ok: false, status: res?.status || 401, auth: true });
        setMsg("testResult", "鉴权失败：API Key 不对", "error");
      } else {
        setMsg("testResult", res?.error || "连接失败", "error");
      }
    },
    () => setMsg("testResult", "未授权访问该接口地址", "error"),
  );
}

async function handleSimulate() {
  const res = await send({ type: "answer", kind: "correct", via: "popup-test" });
  if (res?.skipped === "disabled") {
    flashFormMsg("请先打开右上角总开关", "error");
  } else if (res?.skipped === "disconnected") {
    flashFormMsg("设备未连接，未增加强度", "error");
  } else if (res?.ok === false) {
    flashFormMsg(res.error || "下发失败", "error");
  } else {
    flashFormMsg("已模拟一次答对", "ok");
  }
  await refresh();
  pollDeviceStatus(true);
}

async function handleStop() {
  const res = await send({ type: "stop" });
  if (res?.ok === false) {
    flashFormMsg(res.error ? `已清零，但停止请求失败：${res.error}` : "停止失败", "error");
  } else {
    flashFormMsg("已急停并清零", "ok");
  }
  await refresh();
  pollDeviceStatus(true);
}

async function handleEnabledToggle() {
  const cfg = sanitizeConfig({ ...(snapshot?.config || DEFAULT_CONFIG), enabled: $("enabled").checked });
  const res = await send({ type: "save-config", config: cfg });
  if (!res?.ok) {
    flashFormMsg(res?.error || "开关保存失败", "error");
  }
  await refresh();
}

function bind() {
  $("configForm").addEventListener("submit", (event) => {
    event.preventDefault();
    handleSave();
  });
  $("testBtn").addEventListener("click", handleTest);
  $("simulateBtn").addEventListener("click", handleSimulate);
  $("stopBtn").addEventListener("click", handleStop);
  $("enabled").addEventListener("change", handleEnabledToggle);

  chrome.storage.onChanged.addListener((changes, area) => {
    if (area !== "local") return;
    if (changes.config || changes.state || changes.runtime) refresh();
  });
}

(async function init() {
  bind();
  await refresh();
  fillForm();
  pollDeviceStatus(true);
  setInterval(renderHud, 250);
  setInterval(() => pollDeviceStatus(), 3000);
})();
