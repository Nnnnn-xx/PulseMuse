// Service worker: receives answer events, updates the reward state in chrome.storage,
// and pushes the decay curve to PulseMuse via POST /wave. No long-lived timers:
// PulseMuse plays the curve locally, while a 30s alarm only retries failed pushes
// and refreshes the badge while a reward is active.

import {
  DEFAULT_CONFIG,
  advance,
  applyCorrect,
  applyWrong,
  buildWave,
  emptyState,
  sanitizeConfig,
  sanitizeState,
} from "./engine.js";

const KEY_CONFIG = "config";
const KEY_STATE = "state";
const KEY_RUNTIME = "runtime";
const KEY_CONFIG_VERSION = "configVersion";
const CONFIG_VERSION = 2;
const TICK_ALARM = "pulse-tick";
const TICK_MINUTES = 0.5;

class ApiError extends Error {
  constructor(message, status = 0, data = null) {
    super(message);
    this.name = "ApiError";
    this.status = status;
    this.data = data;
  }
}

function sanitizeRuntime(input) {
  const src = input && typeof input === "object" ? input : {};
  return {
    dirty: src.dirty === true,
    authBlocked: src.authBlocked === true,
    lastError: src.lastError ?? null,
    lastActivity: src.lastActivity ?? null,
  };
}

async function loadAll() {
  const data = await chrome.storage.local.get([KEY_CONFIG, KEY_STATE, KEY_RUNTIME]);
  return {
    config: sanitizeConfig(data[KEY_CONFIG]),
    state: sanitizeState(data[KEY_STATE]),
    runtime: sanitizeRuntime(data[KEY_RUNTIME]),
  };
}

async function saveState(state, runtime) {
  const patch = { [KEY_STATE]: state };
  if (runtime !== undefined) patch[KEY_RUNTIME] = runtime;
  await chrome.storage.local.set(patch);
}

async function apiFetch(cfg, path, { method = "GET", body, timeoutMs = 6000 } = {}) {
  const base = cfg.apiBase.replace(/\/+$/, "");
  const controller = new AbortController();
  const timer = setTimeout(() => controller.abort(), timeoutMs);
  try {
    const headers = {};
    if (cfg.apiKey) headers["X-API-Key"] = cfg.apiKey;
    if (body !== undefined) headers["Content-Type"] = "application/json";
    let res;
    try {
      res = await fetch(base + path, {
        method,
        headers,
        body: body === undefined ? undefined : JSON.stringify(body),
        signal: controller.signal,
      });
    } catch (e) {
      throw new ApiError(
        e?.name === "AbortError"
          ? "接口请求超时"
          : "无法连接接口服务（检查地址、服务是否开启，以及是否已授权该地址）",
        0,
      );
    }
    const text = await res.text().catch(() => "");
    let data = null;
    try {
      data = text ? JSON.parse(text) : null;
    } catch {
      data = null;
    }
    if (!res.ok) {
      const message = data && typeof data.error === "string" ? data.error : `接口返回 HTTP ${res.status}`;
      throw new ApiError(message, res.status, data);
    }
    return data;
  } finally {
    clearTimeout(timer);
  }
}

function isAuthStatus(status) {
  return status === 401 || status === 429;
}

async function setBadge(cfg, runtime, state, now) {
  try {
    if (runtime.authBlocked) {
      await chrome.action.setBadgeBackgroundColor({ color: "#c0392b" });
      await chrome.action.setBadgeText({ text: "!" });
      return;
    }
    const eff = advance(state, now, cfg);
    if (eff.S > 0) {
      await chrome.action.setBadgeBackgroundColor({ color: "#b51f55" });
      await chrome.action.setBadgeText({ text: String(Math.max(1, Math.round(eff.S))) });
    } else {
      await chrome.action.setBadgeText({ text: "" });
    }
  } catch {
    // Badge is best-effort.
  }
}

async function ensureTick() {
  const existing = await chrome.alarms.get(TICK_ALARM);
  if (!existing) {
    await chrome.alarms.create(TICK_ALARM, {
      delayInMinutes: TICK_MINUTES,
      periodInMinutes: TICK_MINUTES,
    });
  }
}

async function clearTick() {
  await chrome.alarms.clear(TICK_ALARM);
}

/** Retry a failed /wave push with the state advanced to now. */
async function retryPending(cfg, state, runtime, now) {
  const cur = advance(state, now, cfg);
  const rt = { ...runtime };
  const wave = buildWave(cur, cfg);
  if (wave.steps.length === 0) {
    rt.dirty = false;
    await saveState(cur, rt);
    return { state: cur, runtime: rt };
  }
  try {
    await apiFetch(cfg, "/wave", { method: "POST", body: wave });
    rt.dirty = false;
    rt.lastError = null;
    await saveState(cur, rt);
    return { state: cur, runtime: rt };
  } catch (e) {
    rt.lastError = {
      stage: "retry",
      status: e?.status || 0,
      message: e?.message || String(e),
      at: now,
    };
    if (e instanceof ApiError && isAuthStatus(e.status)) rt.authBlocked = true;
    // Keep the original state so the next retry continues decaying from lastAt.
    await saveState(state, rt);
    return { state, runtime: rt };
  }
}

async function handleAnswer(message) {
  const { config: cfg, state, runtime } = await loadAll();
  if (!cfg.enabled) return { ok: true, skipped: "disabled" };
  const now = Date.now();
  const via = typeof message.via === "string" ? message.via : "dom";
  const challengeId = typeof message.challengeId === "string" ? message.challengeId : null;

  if (message.kind === "wrong") {
    const rt = { ...runtime, lastActivity: { kind: "wrong", at: now, via, challengeId } };
    if (!cfg.resetOnWrong) {
      await saveState(advance(state, now, cfg), rt);
      return { ok: true, skipped: "wrong-ignored" };
    }
    const next = applyWrong(state, cfg, now);
    rt.dirty = false;
    await saveState(next, rt);
    let error = null;
    try {
      await apiFetch(cfg, "/stop", { method: "POST", body: {} });
      rt.lastError = null;
    } catch (e) {
      error = e?.message || String(e);
      rt.lastError = { stage: "stop", status: e?.status || 0, message: error, at: now };
      await saveState(next, rt);
    }
    await clearTick();
    await setBadge(cfg, rt, next, now);
    return error ? { ok: false, kind: "wrong-reset", error } : { ok: true, kind: "wrong-reset" };
  }

  if (message.kind !== "correct") return { ok: false, error: "未知答题类型" };

  if (runtime.authBlocked) {
    return { ok: false, skipped: "auth-blocked", error: runtime.lastError?.message || "鉴权失败" };
  }

  const next = applyCorrect(state, cfg, now);
  const activity = { kind: "correct", at: now, via, challengeId };
  const rt = { ...runtime };
  const wave = buildWave(next, cfg);
  if (wave.steps.length === 0) {
    rt.dirty = false;
    rt.lastActivity = activity;
    await saveState(next, rt);
    await setBadge(cfg, rt, next, now);
    return { ok: true, steps: 0 };
  }

  let error = null;
  let disconnected = false;
  try {
    await apiFetch(cfg, "/wave", { method: "POST", body: wave });
    rt.dirty = false;
    rt.lastError = null;
    rt.lastActivity = activity;
  } catch (e) {
    error = e?.message || String(e);
    if (e instanceof ApiError && e.status === 503) {
      // Device not connected: do not add strength and do not queue a retry.
      disconnected = true;
      rt.dirty = false;
      rt.lastError = { stage: "wave", status: 503, message: "设备未连接", at: now };
    } else {
      rt.dirty = true;
      rt.lastActivity = activity;
      rt.lastError = { stage: "wave", status: e?.status || 0, message: error, at: now };
      if (e instanceof ApiError && isAuthStatus(e.status)) rt.authBlocked = true;
    }
  }
  const saved = disconnected ? advance(state, now, cfg) : next;
  await saveState(saved, rt);
  await setBadge(cfg, rt, saved, now);
  if (!rt.authBlocked) await ensureTick();
  if (disconnected) return { ok: false, status: 503, error: "设备未连接", skipped: "disconnected" };
  if (error) {
    return { ok: false, status: rt.lastError.status, error, skipped: rt.authBlocked ? "auth-blocked" : undefined };
  }
  return { ok: true, steps: wave.steps.length };
}

async function handleStop() {
  const { config: cfg, runtime } = await loadAll();
  const now = Date.now();
  const next = emptyState(now);
  const rt = { ...runtime, dirty: false, lastActivity: { kind: "stop", at: now, via: "popup" } };
  let error = null;
  try {
    await apiFetch(cfg, "/stop", { method: "POST", body: {} });
    rt.lastError = null;
  } catch (e) {
    error = e?.message || String(e);
    rt.lastError = { stage: "stop", status: e?.status || 0, message: error, at: now };
    if (e instanceof ApiError && isAuthStatus(e.status)) rt.authBlocked = true;
  }
  await saveState(next, rt);
  await clearTick();
  await setBadge(cfg, rt, next, now);
  return error ? { ok: false, error, status: rt.lastError.status } : { ok: true };
}

async function handleSaveConfig(message) {
  const cfg = sanitizeConfig(message?.config);
  const { state, runtime } = await loadAll();
  const now = Date.now();
  let rt = { ...runtime, authBlocked: false, lastError: null };
  await chrome.storage.local.set({ [KEY_CONFIG]: cfg, [KEY_RUNTIME]: rt });
  let cur = state;
  if (rt.dirty && cfg.enabled) {
    const res = await retryPending(cfg, cur, rt, now);
    cur = res.state;
    rt = res.runtime;
  }
  await setBadge(cfg, rt, cur, now);
  const eff = advance(cur, now, cfg);
  if (eff.S > 0 || (rt.dirty && !rt.authBlocked)) await ensureTick();
  return { ok: true, config: cfg };
}

async function handleTest(message) {
  const { config, state, runtime } = await loadAll();
  const candidate = sanitizeConfig({
    ...config,
    apiBase: message?.apiBase ?? config.apiBase,
    apiKey: message?.apiKey ?? config.apiKey,
  });
  let device = null;
  try {
    device = await apiFetch(candidate, "/status", { timeoutMs: 4000 });
  } catch (e) {
    if (e instanceof ApiError && e.status === 503) {
      // Auth already passed; the device simply is not connected.
      device = { connected: false, error: e.message };
    } else {
      return {
        ok: false,
        status: e?.status || 0,
        error: e?.message || String(e),
        auth: e instanceof ApiError && isAuthStatus(e.status),
      };
    }
  }
  const sameTarget = candidate.apiBase === config.apiBase && candidate.apiKey === config.apiKey;
  if (sameTarget && (runtime.authBlocked || runtime.lastError)) {
    const now = Date.now();
    let rt = { ...runtime, authBlocked: false, lastError: null };
    await chrome.storage.local.set({ [KEY_RUNTIME]: rt });
    let cur = state;
    if (rt.dirty && config.enabled) {
      const res = await retryPending(config, cur, rt, now);
      cur = res.state;
      rt = res.runtime;
    }
    await setBadge(config, rt, cur, now);
    const eff = advance(cur, now, config);
    if (eff.S > 0 || (rt.dirty && !rt.authBlocked)) await ensureTick();
  }
  return { ok: true, status: 200, device };
}

async function handleDeviceStatus() {
  const { config } = await loadAll();
  try {
    const data = await apiFetch(config, "/status", { timeoutMs: 2500 });
    return { ok: true, connected: !(data && data.connected === false), device: data };
  } catch (e) {
    if (e instanceof ApiError && e.status === 503) {
      return { ok: true, connected: false, error: e.message || "设备未连接" };
    }
    return {
      ok: false,
      connected: false,
      status: e?.status || 0,
      auth: e instanceof ApiError && isAuthStatus(e.status),
      error: e?.message || String(e),
    };
  }
}

async function handleGetSnapshot() {
  const { config, state, runtime } = await loadAll();
  const now = Date.now();
  return { ok: true, config, state, runtime, now, effective: advance(state, now, config) };
}

async function handleTick() {
  const { config, state, runtime } = await loadAll();
  const now = Date.now();
  let cur = state;
  let rt = runtime;
  if (rt.dirty && !rt.authBlocked) {
    const res = await retryPending(config, cur, rt, now);
    cur = res.state;
    rt = res.runtime;
  }
  await setBadge(config, rt, cur, now);
  const eff = advance(cur, now, config);
  const active = eff.S > 0;
  if (!active && (!rt.dirty || rt.authBlocked)) await clearTick();
}

// Serialize all reads/writes so concurrent messages cannot race on storage.
let chain = Promise.resolve();
function enqueue(task) {
  const run = chain.then(task, task);
  chain = run.then(
    () => undefined,
    () => undefined,
  );
  return run;
}

chrome.runtime.onMessage.addListener((message, _sender, sendResponse) => {
  enqueue(async () => {
    switch (message?.type) {
      case "answer":
        return handleAnswer(message);
      case "stop":
        return handleStop();
      case "save-config":
        return handleSaveConfig(message);
      case "test-connection":
        return handleTest(message);
      case "device-status":
        return handleDeviceStatus();
      case "get-snapshot":
        return handleGetSnapshot();
      default:
        return { ok: false, error: "未知消息类型" };
    }
  }).then(sendResponse, (e) => sendResponse({ ok: false, error: String(e) }));
  return true;
});

chrome.alarms.onAlarm.addListener((alarm) => {
  if (alarm?.name === TICK_ALARM) enqueue(handleTick);
});

/** One-time upgrade: new default reward values (20 per correct, decay 2/s) for existing installs. */
async function migrateConfigIfNeeded() {
  const data = await chrome.storage.local.get([KEY_CONFIG, KEY_CONFIG_VERSION]);
  if (data[KEY_CONFIG_VERSION] === CONFIG_VERSION) return;
  if (data[KEY_CONFIG] && typeof data[KEY_CONFIG] === "object") {
    const cfg = sanitizeConfig(data[KEY_CONFIG]);
    cfg.gainStrength = DEFAULT_CONFIG.gainStrength;
    cfg.decayPerSecond = DEFAULT_CONFIG.decayPerSecond;
    await chrome.storage.local.set({ [KEY_CONFIG]: cfg });
  }
  await chrome.storage.local.set({ [KEY_CONFIG_VERSION]: CONFIG_VERSION });
}

chrome.runtime.onInstalled.addListener(() => {
  enqueue(async () => {
    await migrateConfigIfNeeded();
    const { config } = await loadAll();
    await chrome.storage.local.set({ [KEY_CONFIG]: config });
  });
});
