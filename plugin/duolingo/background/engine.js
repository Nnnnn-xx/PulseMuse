// Pure reward model shared by the service worker and popup:
// config sanitizing, state transitions and PulseMuse /wave curve generation.
// The reward is a single strength value that decays linearly to zero; there is no
// separate duration — the vibration stops by itself once strength reaches 0.

export const DEFAULT_CONFIG = Object.freeze({
  enabled: true,
  apiBase: "http://127.0.0.1:8765",
  apiKey: "",
  gainStrength: 20,
  decayPerSecond: 2,
  maxStrength: 100,
  // Curve granularity: strength updates per second (1 = one step per second, 10 = 0.1s steps).
  stepsPerSecond: 1,
  resetOnWrong: false,
});

// PulseMuse /wave has no step-count limit, but keep payloads bounded.
export const MAX_WAVE_STEPS = 1200;
// Decay must stay positive so the curve always reaches zero and stops.
export const MIN_DECAY_PER_SECOND = 0.1;
export const MIN_STEPS_PER_SECOND = 1;
export const MAX_STEPS_PER_SECOND = 10;

function num(value, fallback, min, max) {
  const n = typeof value === "number" ? value : Number(value);
  if (!Number.isFinite(n)) return fallback;
  return Math.min(max, Math.max(min, n));
}

export function sanitizeApiBase(input, fallback = DEFAULT_CONFIG.apiBase) {
  const raw = typeof input === "string" ? input.trim() : "";
  if (!raw) return fallback;
  try {
    const url = new URL(raw);
    if (url.protocol !== "http:" && url.protocol !== "https:") return fallback;
    url.hash = "";
    url.search = "";
    return url.toString().replace(/\/+$/, "");
  } catch {
    return fallback;
  }
}

export function sanitizeConfig(input = {}) {
  const src = input && typeof input === "object" ? input : {};
  return {
    enabled: src.enabled !== false,
    apiBase: sanitizeApiBase(src.apiBase),
    apiKey: typeof src.apiKey === "string" ? src.apiKey.trim() : "",
    gainStrength: num(src.gainStrength, DEFAULT_CONFIG.gainStrength, 0, 100),
    decayPerSecond: num(src.decayPerSecond, DEFAULT_CONFIG.decayPerSecond, MIN_DECAY_PER_SECOND, 100),
    maxStrength: num(src.maxStrength, DEFAULT_CONFIG.maxStrength, 1, 100),
    stepsPerSecond: Math.round(
      num(src.stepsPerSecond, DEFAULT_CONFIG.stepsPerSecond, MIN_STEPS_PER_SECOND, MAX_STEPS_PER_SECOND),
    ),
    resetOnWrong: src.resetOnWrong === true,
  };
}

export function sanitizeState(input) {
  const src = input && typeof input === "object" ? input : {};
  return {
    S: num(src.S, 0, 0, 100),
    lastAt: num(src.lastAt, 0, 0, Number.MAX_SAFE_INTEGER),
  };
}

export function emptyState(now = Date.now()) {
  return { S: 0, lastAt: now };
}

/** Project stored state forward to `now`: strength decays linearly, floored at zero. */
export function advance(state, now, cfg) {
  const s = sanitizeState(state);
  const at = Number.isFinite(now) ? now : Date.now();
  if (s.S <= 0) return { S: 0, lastAt: at };
  // Clock skew: never let elapsed time go negative and inflate the reward.
  const dt = Math.max(0, (at - s.lastAt) / 1000);
  return { S: Math.max(0, s.S - cfg.decayPerSecond * dt), lastAt: at };
}

/** A correct answer advances existing decay, then adds strength within the cap. */
export function applyCorrect(state, cfg, now) {
  const cur = advance(state, now, cfg);
  return {
    S: Math.min(cfg.maxStrength, cur.S + cfg.gainStrength),
    lastAt: cur.lastAt,
  };
}

/** A wrong answer decays normally, or resets to zero when `resetOnWrong` is enabled. */
export function applyWrong(state, cfg, now) {
  const cur = advance(state, now, cfg);
  if (!cfg.resetOnWrong) return cur;
  return { S: 0, lastAt: cur.lastAt };
}

/** Seconds until strength decays to zero at the configured rate. */
export function remainingSeconds(state, cfg) {
  const s = sanitizeState(state);
  const decay = Math.max(MIN_DECAY_PER_SECOND, cfg.decayPerSecond);
  return Math.max(0, s.S) / decay;
}

/**
 * Encode the remaining reward as one PulseMuse /wave sequence.
 * strength stays within 0..100 (the core maps it to device 0..50); seconds are > 0.
 * The last step is shortened to end exactly when strength reaches zero.
 * loop is false so PulseMuse stops the device automatically when the curve ends.
 */
export function buildWave(state, cfg) {
  const s = sanitizeState(state);
  const S = Math.min(100, Math.max(0, s.S));
  if (S <= 0) return { steps: [], loop: false };
  const decay = Math.max(MIN_DECAY_PER_SECOND, cfg.decayPerSecond);
  const timeToZero = S / decay;
  const step = Math.max(1 / cfg.stepsPerSecond, timeToZero / MAX_WAVE_STEPS);
  const steps = [];
  let t = 0;
  while (t < timeToZero - 1e-9) {
    const dur = Math.min(step, timeToZero - t);
    const strength = S - decay * t;
    const rounded = Math.round(Math.min(100, Math.max(0, strength)) * 100) / 100;
    if (rounded <= 0) break;
    steps.push({
      strength: rounded,
      seconds: Math.max(0.01, Math.round(dur * 1000) / 1000),
    });
    t += dur;
  }
  return { steps, loop: false };
}
