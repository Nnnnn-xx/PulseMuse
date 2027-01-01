import test from "node:test";
import assert from "node:assert/strict";
import http from "node:http";

const API_KEY = "demo-key-123456";
const WRONG_KEY = "wrong-key-12345";

function installChromeMock() {
  const store = {};
  const messageListeners = [];
  const alarmListeners = [];
  const installedListeners = [];
  let alarmsCreated = 0;

  globalThis.chrome = {
    storage: {
      local: {
        async get(keys) {
          const out = {};
          for (const key of Array.isArray(keys) ? keys : [keys]) {
            if (key in store) out[key] = structuredClone(store[key]);
          }
          return out;
        },
        async set(patch) {
          for (const [key, value] of Object.entries(patch)) store[key] = structuredClone(value);
        },
      },
    },
    runtime: {
      onMessage: { addListener: (fn) => messageListeners.push(fn) },
      onInstalled: { addListener: (fn) => installedListeners.push(fn) },
    },
    alarms: {
      async get() {
        return undefined;
      },
      async create() {
        alarmsCreated += 1;
      },
      async clear() {
        return true;
      },
      onAlarm: { addListener: (fn) => alarmListeners.push(fn) },
    },
    action: {
      async setBadgeText() {},
      async setBadgeBackgroundColor() {},
    },
  };

  const send = (message) =>
    new Promise((resolve) => {
      const listener = messageListeners[0];
      const ret = listener(message, {}, resolve);
      if (ret !== true) resolve(undefined);
    });

  const fireAlarm = async (name = "pulse-tick") => {
    for (const listener of alarmListeners) listener({ name });
    // enqueue() is FIFO, so a following snapshot waits for the alarm handler to finish.
    return send({ type: "get-snapshot" });
  };

  const fireInstalled = async () => {
    for (const listener of installedListeners) listener({ reason: "update" });
    return send({ type: "get-snapshot" });
  };

  return {
    store,
    send,
    fireAlarm,
    fireInstalled,
    get alarmCount() {
      return alarmsCreated;
    },
  };
}

function startServer() {
  const requests = [];
  let mode = "ok";
  const server = http.createServer((req, res) => {
    let raw = "";
    req.on("data", (chunk) => {
      raw += chunk;
    });
    req.on("end", () => {
      let body = null;
      try {
        body = raw ? JSON.parse(raw) : null;
      } catch {
        body = null;
      }
      requests.push({
        method: req.method,
        url: req.url,
        key: req.headers["x-api-key"] || "",
        body,
      });
      const json = (status, value) => {
        res.writeHead(status, { "content-type": "application/json" });
        res.end(JSON.stringify(value));
      };
      if (req.headers["x-api-key"] !== API_KEY) {
        json(401, { ok: false, error: "鉴权失败：缺少或错误的 API Key" });
        return;
      }
      if (req.method === "GET" && req.url === "/status") {
        if (mode === "device-offline") {
          json(503, { ok: false, error: "设备未连接" });
          return;
        }
        json(200, { ok: true, connected: true, running: false });
        return;
      }
      if (req.method === "POST" && req.url === "/wave") {
        if (mode === "device-offline") {
          json(503, { ok: false, error: "设备未连接" });
          return;
        }
        if (mode === "server-error") {
          json(500, { ok: false, error: "模拟服务端错误" });
          return;
        }
        json(200, { ok: true, running: true });
        return;
      }
      if (req.method === "POST" && req.url === "/stop") {
        json(200, { ok: true, running: false });
        return;
      }
      json(404, { ok: false, error: "未知接口" });
    });
  });
  return new Promise((resolve) => {
    server.listen(0, "127.0.0.1", () => {
      const { port } = server.address();
      resolve({
        url: `http://127.0.0.1:${port}`,
        requests,
        setMode: (next) => {
          mode = next;
        },
        close: () => new Promise((done) => server.close(done)),
      });
    });
  });
}

let mock;
let srv;

test.before(async () => {
  mock = installChromeMock();
  srv = await startServer();
  await import("../background/service.js");
});

test.after(async () => {
  await srv.close();
});

test.beforeEach(async () => {
  for (const key of Object.keys(mock.store)) delete mock.store[key];
  srv.requests.length = 0;
  srv.setMode("ok");
  await mock.send({
    type: "save-config",
    config: { apiBase: srv.url, apiKey: API_KEY },
  });
  srv.requests.length = 0;
});

test("correct answer posts a decay /wave curve with the API key", async () => {
  const res = await mock.send({ type: "answer", kind: "correct", via: "dom" });
  assert.equal(res.ok, true);
  assert.equal(res.steps, 10);

  const waveReq = srv.requests.find((r) => r.url === "/wave");
  assert.ok(waveReq);
  assert.equal(waveReq.method, "POST");
  assert.equal(waveReq.key, API_KEY);
  assert.equal(waveReq.body.loop, false);
  assert.deepEqual(
    waveReq.body.steps.map((s) => s.strength),
    [20, 18, 16, 14, 12, 10, 8, 6, 4, 2],
  );
  assert.ok(waveReq.body.steps.every((s) => s.seconds === 1));

  const snap = await mock.send({ type: "get-snapshot" });
  assert.equal(Math.round(snap.state.S * 10) / 10, 20);
  assert.ok(snap.effective.S > 0 && snap.effective.S <= 20);
  assert.equal(snap.runtime.dirty, false);
});

test("consecutive correct answers accumulate and cap at maxStrength", async () => {
  for (let i = 0; i < 12; i += 1) {
    const res = await mock.send({ type: "answer", kind: "correct", via: "dom" });
    assert.equal(res.ok, true);
  }
  const waves = srv.requests.filter((r) => r.url === "/wave");
  assert.equal(waves.length, 12);
  const last = waves[waves.length - 1].body;
  assert.equal(last.steps[0].strength, 100);
  assert.equal(last.steps.length, 50);

  const snap = await mock.send({ type: "get-snapshot" });
  assert.equal(snap.state.S, 100);
});

test("wrong answers are ignored by default and stop+reset when enabled", async () => {
  await mock.send({ type: "answer", kind: "correct", via: "dom" });
  const ignored = await mock.send({ type: "answer", kind: "wrong", via: "dom" });
  assert.equal(ignored.ok, true);
  assert.equal(ignored.skipped, "wrong-ignored");
  assert.equal(srv.requests.filter((r) => r.url === "/stop").length, 0);

  await mock.send({
    type: "save-config",
    config: { apiBase: srv.url, apiKey: API_KEY, resetOnWrong: true },
  });
  const reset = await mock.send({ type: "answer", kind: "wrong", via: "dom" });
  assert.equal(reset.ok, true);
  assert.equal(reset.kind, "wrong-reset");
  assert.equal(srv.requests.filter((r) => r.url === "/stop").length, 1);

  const snap = await mock.send({ type: "get-snapshot" });
  assert.equal(snap.state.S, 0);
});

test("401 blocks further sends until a valid config is saved", async () => {
  await mock.send({
    type: "save-config",
    config: { apiBase: srv.url, apiKey: WRONG_KEY },
  });
  srv.requests.length = 0;

  const first = await mock.send({ type: "answer", kind: "correct", via: "dom" });
  assert.equal(first.ok, false);
  assert.equal(first.status, 401);
  assert.equal(srv.requests.filter((r) => r.url === "/wave").length, 1);

  const blocked = await mock.send({ type: "answer", kind: "correct", via: "dom" });
  assert.equal(blocked.ok, false);
  assert.equal(blocked.skipped, "auth-blocked");
  assert.equal(srv.requests.filter((r) => r.url === "/wave").length, 1);

  let snap = await mock.send({ type: "get-snapshot" });
  assert.equal(snap.runtime.authBlocked, true);

  // Saving the correct key clears the block and retries the pending wave.
  const saved = await mock.send({
    type: "save-config",
    config: { apiBase: srv.url, apiKey: API_KEY },
  });
  assert.equal(saved.ok, true);
  snap = await mock.send({ type: "get-snapshot" });
  assert.equal(snap.runtime.authBlocked, false);
  assert.equal(snap.runtime.dirty, false);
  assert.equal(srv.requests.filter((r) => r.url === "/wave").length, 2);

  const afterFix = await mock.send({ type: "answer", kind: "correct", via: "dom" });
  assert.equal(afterFix.ok, true);
});

test("test-connection reports auth failure and connected device", async () => {
  const bad = await mock.send({
    type: "test-connection",
    apiBase: srv.url,
    apiKey: WRONG_KEY,
  });
  assert.equal(bad.ok, false);
  assert.equal(bad.status, 401);

  const good = await mock.send({
    type: "test-connection",
    apiBase: srv.url,
    apiKey: API_KEY,
  });
  assert.equal(good.ok, true);
  assert.equal(good.device.connected, true);
});

test("failed /wave is retried on the next alarm with decayed state", async () => {
  await mock.send({
    type: "save-config",
    config: { apiBase: srv.url, apiKey: API_KEY, gainStrength: 30, decayPerSecond: 3 },
  });
  srv.requests.length = 0;
  srv.setMode("server-error");

  const failed = await mock.send({ type: "answer", kind: "correct", via: "dom" });
  assert.equal(failed.ok, false);
  assert.equal(failed.status, 500);

  let snap = await mock.send({ type: "get-snapshot" });
  assert.equal(snap.runtime.dirty, true);
  assert.equal(srv.requests.filter((r) => r.url === "/wave").length, 1);

  // Pretend 2 seconds passed since the failed answer.
  mock.store.state.lastAt = Date.now() - 2000;
  srv.setMode("ok");
  snap = await mock.fireAlarm();
  assert.equal(snap.runtime.dirty, false);

  const waves = srv.requests.filter((r) => r.url === "/wave");
  assert.equal(waves.length, 2);
  const startStrength = waves[1].body.steps[0].strength;
  assert.ok(Math.abs(startStrength - 24) < 0.5, `expected ~24, got ${startStrength}`);
});

test("answer while device is disconnected does not add strength and is not retried", async () => {
  srv.setMode("device-offline");
  const res = await mock.send({ type: "answer", kind: "correct", via: "dom" });
  assert.equal(res.ok, false);
  assert.equal(res.status, 503);
  assert.equal(res.skipped, "disconnected");
  assert.equal(res.error, "设备未连接");

  let snap = await mock.send({ type: "get-snapshot" });
  assert.equal(snap.state.S, 0);
  assert.equal(snap.runtime.dirty, false);
  assert.equal(snap.runtime.lastError.status, 503);

  // Still disconnected: a second answer also adds nothing.
  srv.requests.length = 0;
  const again = await mock.send({ type: "answer", kind: "correct", via: "dom" });
  assert.equal(again.skipped, "disconnected");
  snap = await mock.send({ type: "get-snapshot" });
  assert.equal(snap.state.S, 0);
  assert.equal(snap.runtime.dirty, false);
  assert.equal(srv.requests.filter((r) => r.url === "/wave").length, 1);
});

test("device-status reports connected, offline, and auth failure", async () => {
  let res = await mock.send({ type: "device-status" });
  assert.equal(res.ok, true);
  assert.equal(res.connected, true);

  srv.setMode("device-offline");
  res = await mock.send({ type: "device-status" });
  assert.equal(res.ok, true);
  assert.equal(res.connected, false);

  srv.setMode("ok");
  await mock.send({
    type: "save-config",
    config: { apiBase: srv.url, apiKey: WRONG_KEY },
  });
  res = await mock.send({ type: "device-status" });
  assert.equal(res.ok, false);
  assert.equal(res.connected, false);
  assert.equal(res.auth, true);
  assert.equal(res.status, 401);
});

test("stop posts /stop and clears local state", async () => {
  await mock.send({ type: "answer", kind: "correct", via: "dom" });
  const res = await mock.send({ type: "stop" });
  assert.equal(res.ok, true);
  assert.equal(srv.requests.filter((r) => r.url === "/stop").length, 1);
  const snap = await mock.send({ type: "get-snapshot" });
  assert.equal(snap.state.S, 0);
  assert.equal(snap.runtime.dirty, false);
});

test("installed migration sets new default reward values once and keeps endpoint settings", async () => {
  for (const key of Object.keys(mock.store)) delete mock.store[key];
  mock.store.config = {
    apiBase: "http://127.0.0.1:9999",
    apiKey: "keep-me",
    gainStrength: 10,
    decayPerSecond: 1,
    enabled: true,
  };
  const first = await mock.fireInstalled();
  assert.equal(first.config.gainStrength, 20);
  assert.equal(first.config.decayPerSecond, 2);
  assert.equal(first.config.apiBase, "http://127.0.0.1:9999");
  assert.equal(first.config.apiKey, "keep-me");
  assert.equal(mock.store.configVersion, 2);

  // A later reload must not overwrite user-customized values.
  mock.store.config = { ...first.config, gainStrength: 5, decayPerSecond: 1.5 };
  const second = await mock.fireInstalled();
  assert.equal(second.config.gainStrength, 5);
  assert.equal(second.config.decayPerSecond, 1.5);
});

test("disabled switch skips answers without calling the API", async () => {
  await mock.send({
    type: "save-config",
    config: { apiBase: srv.url, apiKey: API_KEY, enabled: false },
  });
  srv.requests.length = 0;
  const res = await mock.send({ type: "answer", kind: "correct", via: "dom" });
  assert.equal(res.ok, true);
  assert.equal(res.skipped, "disabled");
  assert.equal(srv.requests.length, 0);
});
