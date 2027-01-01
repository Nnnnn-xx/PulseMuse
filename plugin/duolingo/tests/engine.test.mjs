import test from "node:test";
import assert from "node:assert/strict";

import {
  DEFAULT_CONFIG,
  MAX_WAVE_STEPS,
  advance,
  applyCorrect,
  applyWrong,
  buildWave,
  emptyState,
  remainingSeconds,
  sanitizeApiBase,
  sanitizeConfig,
  sanitizeState,
} from "../background/engine.js";

const cfg = (over = {}) => sanitizeConfig({ ...DEFAULT_CONFIG, ...over });

test("sanitizeConfig fills defaults and clamps out-of-range values", () => {
  assert.deepEqual(sanitizeConfig({}), { ...DEFAULT_CONFIG });
  const c = sanitizeConfig({
    gainStrength: 999,
    decayPerSecond: "abc",
    maxStrength: 80,
    stepsPerSecond: 99,
    apiBase: "http://127.0.0.1:8765/",
    apiKey: "key-1234567890abcdef",
    resetOnWrong: 1,
  });
  assert.equal(c.gainStrength, 100);
  assert.equal(c.decayPerSecond, DEFAULT_CONFIG.decayPerSecond);
  assert.equal(c.maxStrength, 80);
  assert.equal(c.stepsPerSecond, 10);
  assert.equal(c.apiBase, "http://127.0.0.1:8765");
  assert.equal(c.apiKey, "key-1234567890abcdef");
  assert.equal(c.resetOnWrong, false);
});

test("sanitizeConfig keeps decay positive so the curve always stops", () => {
  assert.equal(sanitizeConfig({ decayPerSecond: 0 }).decayPerSecond, 0.1);
  assert.equal(sanitizeConfig({ decayPerSecond: -5 }).decayPerSecond, 0.1);
  assert.equal(sanitizeConfig({ decayPerSecond: 200 }).decayPerSecond, 100);
});

test("sanitizeApiBase rejects non-http origins and strips query/hash/slash", () => {
  assert.equal(sanitizeApiBase("ftp://example.com"), DEFAULT_CONFIG.apiBase);
  assert.equal(sanitizeApiBase("not a url"), DEFAULT_CONFIG.apiBase);
  assert.equal(sanitizeApiBase("https://example.test/base/?x=1#y"), "https://example.test/base");
});

test("advance decays strength by decayPerSecond", () => {
  const state = { S: 30, lastAt: 1000 };
  const next = advance(state, 4000, cfg());
  assert.equal(next.S, 24);
  assert.equal(next.lastAt, 4000);
});

test("advance floors at zero and stays expired", () => {
  const state = { S: 5, lastAt: 0 };
  assert.deepEqual(advance(state, 5000, cfg()), { S: 0, lastAt: 5000 });
  assert.deepEqual(advance({ S: 0, lastAt: 1000 }, 9000, cfg()), { S: 0, lastAt: 9000 });
});

test("advance ignores negative elapsed time (clock skew)", () => {
  const state = { S: 30, lastAt: 5000 };
  const next = advance(state, 1000, cfg());
  assert.equal(next.S, 30);
  assert.equal(next.lastAt, 1000);
});

test("applyCorrect adds gained strength on top of decayed state and caps it", () => {
  const next = applyCorrect({ S: 95, lastAt: 0 }, cfg(), 1000);
  assert.equal(next.S, 100);
  assert.equal(next.lastAt, 1000);
});

test("applyCorrect from an expired state starts fresh", () => {
  const next = applyCorrect({ S: 0, lastAt: 0 }, cfg(), 5000);
  assert.deepEqual(next, { S: 20, lastAt: 5000 });
});

test("applyWrong keeps decaying by default and resets when resetOnWrong is on", () => {
  const state = { S: 30, lastAt: 0 };
  const decayed = applyWrong(state, cfg(), 1000);
  assert.equal(decayed.S, 28);

  const reset = applyWrong(state, cfg({ resetOnWrong: true }), 1000);
  assert.deepEqual(reset, { S: 0, lastAt: 1000 });
});

test("remainingSeconds derives duration from strength and decay rate", () => {
  assert.ok(Math.abs(remainingSeconds({ S: 30, lastAt: 0 }, cfg()) - 15) < 1e-9);
  assert.equal(remainingSeconds({ S: 0, lastAt: 0 }, cfg()), 0);
});

test("buildWave decays step by step until strength reaches zero", () => {
  const wave = buildWave({ S: 20, lastAt: 0 }, cfg({ decayPerSecond: 3 }));
  assert.equal(wave.loop, false);
  assert.deepEqual(
    wave.steps.map((s) => s.strength),
    [20, 17, 14, 11, 8, 5, 2],
  );
  assert.deepEqual(
    wave.steps.map((s) => s.seconds),
    [1, 1, 1, 1, 1, 1, 0.667],
  );
});

test("buildWave for default one correct answer (20, decay 2/s, 1 step per second)", () => {
  const wave = buildWave({ S: 20, lastAt: 0 }, cfg());
  assert.deepEqual(
    wave.steps.map((s) => s.strength),
    [20, 18, 16, 14, 12, 10, 8, 6, 4, 2],
  );
  assert.ok(wave.steps.every((s) => s.seconds === 1));
});

test("buildWave is empty when strength is zero", () => {
  assert.deepEqual(buildWave({ S: 0, lastAt: 0 }, cfg()), { steps: [], loop: false });
});

test("buildWave uses fractional steps", () => {
  const wave = buildWave({ S: 2, lastAt: 0 }, cfg({ stepsPerSecond: 2, decayPerSecond: 1 }));
  assert.deepEqual(
    wave.steps.map((s) => s.strength),
    [2, 1.5, 1, 0.5],
  );
  assert.ok(wave.steps.every((s) => s.seconds === 0.5));
});

test("buildWave bounds payload size for long durations", () => {
  const wave = buildWave(
    { S: 100, lastAt: 0 },
    cfg({ stepsPerSecond: 10, decayPerSecond: 0.1 }),
  );
  assert.ok(wave.steps.length <= MAX_WAVE_STEPS);
  const total = wave.steps.reduce((sum, s) => sum + s.seconds, 0);
  // Seconds are rounded to milliseconds, so 1200 steps may drift by < 0.001s each.
  assert.ok(Math.abs(total - 1000) < 1);
  assert.ok(wave.steps.every((s) => s.strength > 0));
});

test("buildWave always emits strengths within 0..100 and positive seconds", () => {
  const wave = buildWave(sanitizeState({ S: 150, lastAt: 0 }), cfg({ stepsPerSecond: 4 }));
  assert.equal(wave.steps[0].strength, 100);
  assert.ok(wave.steps.length > 0);
  for (const step of wave.steps) {
    assert.ok(step.strength > 0 && step.strength <= 100, `strength ${step.strength}`);
    assert.ok(step.seconds > 0, `seconds ${step.seconds}`);
  }
});

test("stepsPerSecond is clamped to an integer in 1..10", () => {
  assert.equal(sanitizeConfig({ stepsPerSecond: 0 }).stepsPerSecond, 1);
  assert.equal(sanitizeConfig({ stepsPerSecond: 3.6 }).stepsPerSecond, 4);
  assert.equal(sanitizeConfig({ stepsPerSecond: "abc" }).stepsPerSecond, 1);
});

test("emptyState produces a zeroed state", () => {
  assert.deepEqual(emptyState(123), { S: 0, lastAt: 123 });
});
