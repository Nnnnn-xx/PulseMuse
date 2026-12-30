#!/usr/bin/env node
// Repeatable acceptance smoke test for PulseMuse (all 3 tabs + full AI chain).
//
// Requirements:
//   - Node.js 24+ (built-in WebSocket, fetch, child_process, node:sqlite)
//   - Windows with WebView2 (same requirement as the app)
//   - No external network: a local fake OpenAI-compatible server is started in-process.
//
// Usage:
//   node scripts/smoke_ai.mjs [--exe <path to PulseMuse.exe>] [--keep]
//
// The script launches the release EXE with TFROCK_DATA_DIR pointing at a fresh temp
// directory, so the user's real config.json/ai.db beside the EXE are never touched.
// Exit code is 0 only when every check passes; logs and the last fake requests are
// printed on failure.

import fs from "node:fs";
import http from "node:http";
import net from "node:net";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { spawn, spawnSync } from "node:child_process";
import { DatabaseSync } from "node:sqlite";
import { startFakeOpenAI } from "./smoke/fake_openai.mjs";

const HERE = path.dirname(fileURLToPath(import.meta.url));
const REPO_ROOT = path.resolve(HERE, "..");
const SKILL_FILE = path.join(REPO_ROOT, "skills", "tfrock-control", "SKILL.md");

const argv = process.argv.slice(2);
function argValue(name) {
  const idx = argv.indexOf(name);
  if (idx >= 0 && idx + 1 < argv.length) return argv[idx + 1];
  return null;
}
if (argv.includes("--help") || argv.includes("-h")) {
  console.log(
    "Usage: node scripts/smoke_ai.mjs [--exe <path>] [--keep]\n" +
      "  --exe     Path to PulseMuse.exe (default: dist/PulseMuse.exe, else client/target/release/PulseMuse.exe; env PULSEMUSE_EXE)\n" +
      "  --keep    Keep the temporary data/webview directory for debugging"
  );
  process.exit(0);
}
const KEEP_TEMP = argv.includes("--keep");
const EXE_ARG =
  argValue("--exe") || process.env.PULSEMUSE_EXE || process.env.TFROCK_EXE || null;

function resolveExe() {
  if (EXE_ARG) return path.resolve(EXE_ARG);
  const dist = path.join(REPO_ROOT, "dist", "PulseMuse.exe");
  if (fs.existsSync(dist)) return dist;
  return path.join(REPO_ROOT, "client", "target", "release", "PulseMuse.exe");
}
const EXE_PATH = resolveExe();

const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

function assert(condition, message) {
  if (!condition) throw new Error(`ASSERT FAILED: ${message}`);
}
function eq(actual, expected, message) {
  if (actual !== expected) {
    throw new Error(
      `ASSERT FAILED: ${message} (expected ${JSON.stringify(expected)}, got ${JSON.stringify(actual)})`
    );
  }
}
function includes(haystack, needle, message) {
  const text = String(haystack ?? "");
  if (!text.includes(needle)) {
    throw new Error(
      `ASSERT FAILED: ${message} (missing ${JSON.stringify(needle)}; actual=${JSON.stringify(
        text.slice(0, 500)
      )})`
    );
  }
}
const steps = [];
function step(name, detail) {
  steps.push({ name, detail });
  console.log(`OK ${name}${detail ? ` — ${detail}` : ""}`);
}

async function waitUntil(fn, timeoutMs, label, intervalMs = 60) {
  const deadline = Date.now() + timeoutMs;
  let lastErr = null;
  while (Date.now() < deadline) {
    try {
      const value = await fn();
      if (value) return value;
    } catch (err) {
      lastErr = err;
    }
    await sleep(intervalMs);
  }
  throw new Error(
    `TIMEOUT waiting for ${label}${lastErr ? ` (last error: ${lastErr.message})` : ""}`
  );
}

function freePort() {
  return new Promise((resolve, reject) => {
    const server = net.createServer();
    server.once("error", reject);
    server.listen(0, "127.0.0.1", () => {
      const port = server.address().port;
      server.close(() => resolve(port));
    });
  });
}

function canConnect(port, host = "127.0.0.1", timeoutMs = 600) {
  return new Promise((resolve) => {
    const socket = net.connect({ host, port });
    let settled = false;
    const finish = (value) => {
      if (settled) return;
      settled = true;
      socket.destroy();
      resolve(value);
    };
    socket.once("connect", () => finish(true));
    socket.once("error", () => finish(false));
    socket.setTimeout(timeoutMs, () => finish(false));
  });
}

function httpCall(port, method, requestPath, opts = {}) {
  return new Promise((resolve, reject) => {
    const headers = { ...(opts.headers || {}) };
    if (opts.key !== undefined) headers["X-API-Key"] = opts.key;
    if (opts.bearer !== undefined) headers.Authorization = `Bearer ${opts.bearer}`;
    let payload = null;
    if (opts.body !== undefined) {
      payload = typeof opts.body === "string" ? opts.body : JSON.stringify(opts.body);
      headers["Content-Type"] = "application/json";
      headers["Content-Length"] = Buffer.byteLength(payload);
    }
    const req = http.request(
      {
        host: "127.0.0.1",
        port,
        method,
        path: requestPath,
        headers,
        agent: false,
        timeout: opts.timeoutMs ?? 5000,
      },
      (res) => {
        const chunks = [];
        res.on("data", (chunk) => chunks.push(chunk));
        res.on("end", () => {
          const text = Buffer.concat(chunks).toString("utf8");
          let json = null;
          try {
            json = JSON.parse(text);
          } catch {
            // non-JSON response
          }
          resolve({
            status: res.statusCode,
            headers: res.headers,
            text,
            json,
          });
        });
      }
    );
    req.once("timeout", () => req.destroy(new Error("HTTP timeout")));
    req.once("error", reject);
    if (payload !== null) req.write(payload);
    req.end();
  });
}

function readJsonFile(file) {
  return JSON.parse(fs.readFileSync(file, "utf8"));
}

function dirSnapshot(dir) {
  if (!fs.existsSync(dir)) return [];
  return fs
    .readdirSync(dir, { withFileTypes: true })
    .map((entry) => `${entry.isDirectory() ? "d:" : "f:"}${entry.name}`)
    .sort();
}

// ---------------------------------------------------------------------------
// CDP target wrapper
// ---------------------------------------------------------------------------

class CdpTarget {
  constructor(wsUrl, label) {
    this.wsUrl = wsUrl;
    this.label = label;
    this.nextId = 1;
    this.pending = new Map();
    this.errors = [];
    this.closed = false;
    this.ws = null;
  }

  async open() {
    this.ws = new WebSocket(this.wsUrl);
    await new Promise((resolve, reject) => {
      this.ws.onopen = resolve;
      this.ws.onerror = (event) =>
        reject(new Error(`CDP websocket error (${this.label}): ${String(event)}`));
    });
    this.ws.onmessage = (event) => {
      const msg = JSON.parse(event.data);
      if (msg.id && this.pending.has(msg.id)) {
        const { resolve, reject } = this.pending.get(msg.id);
        this.pending.delete(msg.id);
        if (msg.error) reject(new Error(`CDP error: ${JSON.stringify(msg.error)}`));
        else resolve(msg.result);
        return;
      }
      if (msg.method === "Runtime.exceptionThrown") {
        const detail = msg.params.exceptionDetails;
        this.errors.push(
          `page error: ${
            detail.exception?.description || detail.text || JSON.stringify(detail)
          }`
        );
      } else if (
        msg.method === "Runtime.consoleAPICalled" &&
        msg.params.type === "error"
      ) {
        this.errors.push(
          `console.error: ${msg.params.args
            .map((arg) => arg.value ?? arg.description ?? JSON.stringify(arg.preview ?? ""))
            .join(" ")}`
        );
      } else if (msg.method === "Log.entryAdded" && msg.params.entry.level === "error") {
        this.errors.push(`log error: ${msg.params.entry.text}`);
      }
    };
    this.ws.onclose = () => {
      this.closed = true;
      for (const { reject } of this.pending.values()) {
        reject(new Error(`CDP target closed (${this.label})`));
      }
      this.pending.clear();
    };
    await this.send("Runtime.enable");
    await this.send("Log.enable");
  }

  send(method, params = {}) {
    if (this.closed) return Promise.reject(new Error(`CDP target closed (${this.label})`));
    return new Promise((resolve, reject) => {
      const id = this.nextId++;
      this.pending.set(id, { resolve, reject });
      this.ws.send(JSON.stringify({ id, method, params }));
    });
  }

  async evaluate(expression, awaitPromise = false) {
    const res = await this.send("Runtime.evaluate", {
      expression,
      awaitPromise,
      returnByValue: true,
      userGesture: true,
    });
    if (res.exceptionDetails) {
      throw new Error(
        `JS exception: ${
          res.exceptionDetails.exception?.description ||
          res.exceptionDetails.text ||
          JSON.stringify(res.exceptionDetails)
        }`
      );
    }
    return res.result.value;
  }

  close() {
    try {
      this.ws?.close();
    } catch {
      // ignore
    }
  }
}

async function waitExpr(target, expr, timeoutMs, label) {
  await waitUntil(
    async () => {
      try {
        return await target.evaluate(`Boolean(${expr})`);
      } catch {
        return false;
      }
    },
    timeoutMs,
    label
  );
}

async function click(target, id) {
  await target.evaluate(`(() => {
    const el = document.getElementById(${JSON.stringify(id)});
    if (!el) throw new Error("missing element #" + ${JSON.stringify(id)});
    el.click();
    return true;
  })()`);
}

async function setField(target, id, value) {
  await target.evaluate(`(() => {
    const el = document.getElementById(${JSON.stringify(id)});
    if (!el) throw new Error("missing element #" + ${JSON.stringify(id)});
    el.focus();
    el.value = ${JSON.stringify(String(value))};
    el.dispatchEvent(new Event("input", { bubbles: true }));
    return true;
  })()`);
}

async function setSelect(target, id, value) {
  await target.evaluate(`(() => {
    const el = document.getElementById(${JSON.stringify(id)});
    if (!el) throw new Error("missing element #" + ${JSON.stringify(id)});
    el.value = ${JSON.stringify(String(value))};
    el.dispatchEvent(new Event("change", { bubbles: true }));
    return true;
  })()`);
}

async function setSelectByText(target, id, text) {
  await target.evaluate(`(() => {
    const el = document.getElementById(${JSON.stringify(id)});
    if (!el) throw new Error("missing element #" + ${JSON.stringify(id)});
    const option = Array.from(el.options).find((item) =>
      item.textContent.includes(${JSON.stringify(text)})
    );
    if (!option) throw new Error("missing option " + ${JSON.stringify(text)} + " in #" + ${JSON.stringify(id)});
    el.value = option.value;
    el.dispatchEvent(new Event("change", { bubbles: true }));
    return true;
  })()`);
}

async function getText(target, id) {
  return target.evaluate(
    `document.getElementById(${JSON.stringify(id)})?.textContent ?? ""`
  );
}

async function getValue(target, id) {
  return target.evaluate(
    `document.getElementById(${JSON.stringify(id)})?.value ?? ""`
  );
}

async function isHidden(target, id) {
  return target.evaluate(
    `Boolean(document.getElementById(${JSON.stringify(id)})?.hidden)`
  );
}

async function getStateViaTauri(target) {
  return target.evaluate(
    "window.__TAURI__.core.invoke('get_state')",
    true
  );
}

async function invokeTauri(target, cmd, args = {}) {
  return target.evaluate(
    `window.__TAURI__.core.invoke(${JSON.stringify(cmd)}, ${JSON.stringify(args)})`,
    true
  );
}

async function listTargets(cdpPort) {
  const res = await fetch(`http://127.0.0.1:${cdpPort}/json/list`, {
    signal: AbortSignal.timeout(1500),
  });
  if (!res.ok) throw new Error(`CDP list failed: ${res.status}`);
  return res.json();
}

async function openMainTarget(cdpPort) {
  const deadline = Date.now() + 30000;
  while (Date.now() < deadline) {
    try {
      const list = await listTargets(cdpPort);
      const page = list.find(
        (t) =>
          t.type === "page" &&
          t.webSocketDebuggerUrl &&
          !String(t.url || "").includes("memory.html") &&
          !String(t.url || "").startsWith("devtools://")
      );
      if (page) {
        const target = new CdpTarget(page.webSocketDebuggerUrl, "main");
        await target.open();
        return { target, info: page };
      }
    } catch {
      // WebView2 may not have opened its debugging endpoint yet
    }
    await sleep(180);
  }
  throw new Error("main WebView2 CDP target not found");
}

async function closePageTarget(cdpPort, target, targetId) {
  assert(targetId, "page target id for close");
  try {
    const res = await fetch(
      `http://127.0.0.1:${cdpPort}/json/close/${encodeURIComponent(targetId)}`
    );
    if (res.ok) return;
  } catch {
    // fall through to in-page close
  }
  await target.evaluate("window.close(); true").catch(() => {});
}

async function openMemoryTarget(cdpPort, timeoutMs = 20000) {
  const deadline = Date.now() + timeoutMs;
  while (Date.now() < deadline) {
    try {
      const list = await listTargets(cdpPort);
      const pages = list.filter((t) => t.type === "page" && t.webSocketDebuggerUrl);
      const page = pages.find(
        (t) =>
          String(t.url || "").includes("memory") ||
          String(t.title || "").includes("记忆表")
      );
      if (page) {
        const target = new CdpTarget(page.webSocketDebuggerUrl, "memory");
        await target.open();
        return { target, info: page };
      }
    } catch {
      // wait
    }
    await sleep(120);
  }
  throw new Error("memory WebView2 CDP target not found");
}

// ---------------------------------------------------------------------------
// App launcher
// ---------------------------------------------------------------------------

class AppInstance {
  constructor({ tempRoot, dataDir, phase, exePath }) {
    this.tempRoot = tempRoot;
    this.dataDir = dataDir;
    this.phase = phase;
    this.exePath = exePath;
    this.proc = null;
    this.cdpPort = null;
    this.main = null;
    this.stdout = "";
    this.stderr = "";
  }

  logs() {
    return `exit=${this.proc?.exitCode} stdout=${this.stdout.slice(-2000)} stderr=${this.stderr.slice(
      -2000
    )}`;
  }

  async start() {
    this.cdpPort = await freePort();
    const env = {
      ...process.env,
      TFROCK_DATA_DIR: this.dataDir,
      WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: `--remote-debugging-port=${this.cdpPort} --remote-allow-origins=*`,
      WEBVIEW2_USER_DATA_FOLDER: path.join(this.tempRoot, `webview2-${this.phase}`),
    };
    this.proc = spawn(this.exePath, [], {
      cwd: this.tempRoot,
      env,
      stdio: ["ignore", "pipe", "pipe"],
    });
    this.proc.stdout.on("data", (chunk) => {
      this.stdout += chunk.toString("utf8");
    });
    this.proc.stderr.on("data", (chunk) => {
      this.stderr += chunk.toString("utf8");
    });
    this.proc.on("exit", (code, signal) => {
      if (this.proc) {
        this.proc._exit = { code, signal };
      }
    });

    const deadline = Date.now() + 30000;
    while (Date.now() < deadline) {
      if (this.proc.exitCode !== null) {
        throw new Error(`app exited early: ${this.logs()}`);
      }
      try {
        const res = await fetch(`http://127.0.0.1:${this.cdpPort}/json/list`, {
          signal: AbortSignal.timeout(600),
        });
        if (res.ok) {
          const list = await res.json();
          if (Array.isArray(list) && list.some((t) => t.type === "page")) break;
        }
      } catch {
        // wait
      }
      await sleep(180);
    }
    if (this.proc.exitCode !== null) {
      throw new Error(`app exited while waiting for CDP: ${this.logs()}`);
    }

    const { target, info } = await openMainTarget(this.cdpPort);
    this.main = target;
    await waitExpr(
      this.main,
      "window.__TAURI__ && window.__TAURI__.core && document.getElementById('tab-ai') && document.getElementById('statusPill')",
      25000,
      "main app ready"
    );
    return { target, info };
  }

  async stop() {
    try {
      this.main?.close();
    } catch {
      // ignore
    }
    this.main = null;
    if (!this.proc) return;
    if (this.proc.exitCode === null) {
      if (process.platform === "win32") {
        spawnSync("taskkill", ["/F", "/T", "/PID", String(this.proc.pid)], {
          stdio: "ignore",
        });
      } else {
        this.proc.kill("SIGTERM");
      }
      const deadline = Date.now() + 5000;
      while (this.proc.exitCode === null && Date.now() < deadline) await sleep(80);
      if (this.proc.exitCode === null) {
        try {
          this.proc.kill("SIGKILL");
        } catch {
          // ignore
        }
      }
    }
    if (this.cdpPort) {
      await waitUntil(async () => !(await canConnect(this.cdpPort)), 4000, "CDP port closed").catch(
        () => {}
      );
    }
    await sleep(250);
    this.proc = null;
    this.cdpPort = null;
  }
}

// ---------------------------------------------------------------------------
// Fake request/DB helpers
// ---------------------------------------------------------------------------

function lastMain(fake, count = 1) {
  const mains = fake.requests.filter((r) => r.kind === "main");
  return mains[mains.length - count];
}
function mainRequests(fake, since = 0) {
  return fake.requests.slice(since).filter((r) => r.kind === "main");
}
function memRequests(fake, since = 0) {
  return fake.requests.slice(since).filter((r) => r.kind === "mem");
}

async function waitLog(fake, since, predicate, timeoutMs, label) {
  return waitUntil(() => {
    const entries = fake.requests.slice(since);
    return entries.find(predicate) || null;
  }, timeoutMs, label, 60);
}

// ---------------------------------------------------------------------------
// UI helpers for main window
// ---------------------------------------------------------------------------

async function openTab(main, tabId) {
  await click(main, tabId);
  const panelId = tabId.replace("tab-", "panel-");
  await waitExpr(main, `document.getElementById(${JSON.stringify(panelId)}).hidden === false`, 4000, `tab ${tabId} visible`);
  const selected = await main.evaluate(
    `document.getElementById(${JSON.stringify(tabId)}).getAttribute('aria-selected')`
  );
  eq(selected, "true", `${tabId} aria-selected`);
}

async function openAiSettings(main) {
  await click(main, "aiSettingsBtn");
  await waitExpr(main, `document.getElementById('aiSettingsModal').hidden === false`, 4000, "AI settings modal open");
}

async function addProviderModel(main, { name, baseUrl, apiKey, model }) {
  await switchAiSettingsTab(main, "providers");
  await click(main, "aiProviderAdd");
  await setField(main, "aiProviderName", name);
  await setField(main, "aiProviderBaseUrl", baseUrl);
  await setField(main, "aiProviderApiKey", apiKey);
  const keyDims = await main.evaluate(`(() => {
    const input = document.getElementById('aiProviderApiKey');
    const wrap = input.closest('.input-wrap');
    return {
      height: wrap.getBoundingClientRect().height,
      width: input.getBoundingClientRect().width,
    };
  })()`);
  assert(keyDims.height >= 30, `api key input height ${keyDims.height}`);
  assert(keyDims.width >= 200, `api key input width ${keyDims.width}`);
  await click(main, "aiProviderFetch");
  await waitExpr(
    main,
    `document.querySelectorAll('#aiProviderModels input[type=checkbox]').length > 0`,
    8000,
    `models fetched for ${name}`
  );
  await main.evaluate(`(() => {
    const label = Array.from(document.querySelectorAll('#aiProviderModels label')).find(
      (item) => item.textContent.trim() === ${JSON.stringify(model)}
    );
    if (!label) throw new Error("missing fetched model ${model}");
    const input = label.querySelector('input');
    input.checked = true;
    input.dispatchEvent(new Event("change", { bubbles: true }));
    return true;
  })()`);
  await click(main, "aiProviderSave");
  await waitSavedHint(main, "aiProviderSaved", 5000, `provider ${name} saved with ${model}`);
  await click(main, "aiProviderCancel");
}

async function closeAiSettings(main) {
  await click(main, "aiSettingsClose");
  await waitExpr(main, `document.getElementById('aiSettingsModal').hidden === true`, 4000, "AI settings modal closed");
}

async function switchAiSettingsTab(main, name) {
  await main.evaluate(`(() => {
    const btn = document.querySelector('[data-ai-settings-tab="${name}"]');
    if (!btn) throw new Error('missing settings tab ${name}');
    btn.click();
    return true;
  })()`);
  await waitExpr(
    main,
    `document.querySelector('[data-ai-settings-panel="${name}"]').hidden === false`,
    4000,
    `AI settings panel ${name} visible`
  );
}

async function waitSettingsError(main, substr, timeoutMs, label) {
  await waitExpr(
    main,
    `!document.getElementById('aiSettingsAlert').hidden && document.getElementById('aiSettingsError').textContent.includes(${JSON.stringify(substr)})`,
    timeoutMs,
    label
  );
}

async function waitSavedHint(main, id, timeoutMs, label) {
  await waitExpr(
    main,
    `document.getElementById(${JSON.stringify(id)}).hidden === false`,
    timeoutMs,
    label
  );
}

async function manageItemClick(main, containerId, itemName, actionText) {
  await main.evaluate(`(() => {
    const container = document.getElementById(${JSON.stringify(containerId)});
    const items = Array.from(container.querySelectorAll('.ai-manage-item'));
    const item = items.find((el) => el.querySelector('.ai-manage-name')?.textContent === ${JSON.stringify(itemName)});
    if (!item) throw new Error('manage item not found: ' + ${JSON.stringify(itemName)});
    const btn = Array.from(item.querySelectorAll('button')).find((b) => b.textContent.trim() === ${JSON.stringify(actionText)});
    if (!btn) throw new Error('manage action not found: ' + ${JSON.stringify(actionText)});
    btn.click();
    return true;
  })()`);
}

async function manageItemNames(main, containerId) {
  return main.evaluate(
    `Array.from(document.querySelectorAll('#${containerId} .ai-manage-item .ai-manage-name')).map((el) => el.textContent)`
  );
}

async function waitConfirmOpen(main) {
  await waitExpr(main, `document.getElementById('confirmModal').hidden === false`, 4000, "confirm modal open");
}

async function clickConfirm(main, ok) {
  await click(main, ok ? "confirmOk" : "confirmCancel");
  await waitExpr(main, `document.getElementById('confirmModal').hidden === true`, 4000, "confirm modal closed");
}

async function openSessionMenu(main, sessionName) {
  await main.evaluate(`(() => {
    const item = Array.from(document.querySelectorAll('#aiSessionSidebarList .ai-session-list-item')).find((el) => el.querySelector('.ai-session-list-name')?.textContent === ${JSON.stringify(sessionName)});
    if (!item) throw new Error('missing session ' + ${JSON.stringify(sessionName)});
    item.querySelector('.ai-session-more').click();
    return true;
  })()`);
  await waitExpr(main, `!document.getElementById('sessionContextMenu').hidden`, 3000, `session menu open for ${sessionName}`);
}

async function selectSession(main, sessionId) {
  await setSelect(main, "aiSessionSelect", String(sessionId));
  await waitExpr(
    main,
    `document.getElementById('aiSessionSelect').value === ${JSON.stringify(String(sessionId))}`,
    4000,
    `session ${sessionId} selected`
  );
}

async function waitChatIdle(main, count, timeoutMs, label) {
  const expected = Math.min(count, 10);
  await waitExpr(
    main,
    `!document.querySelector('#aiMessages .ai-msg.is-streaming') && document.querySelectorAll('#aiMessages .ai-msg').length === ${expected}`,
    timeoutMs,
    label
  );
}

async function setChatInput(main, text) {
  await setField(main, "aiInput", text);
}

async function pressEnter(main, shift = false) {
  await main.evaluate(`(() => {
    const el = document.getElementById('aiInput');
    el.focus();
    el.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', shiftKey: ${shift ? "true" : "false"}, bubbles: true, cancelable: true }));
    return true;
  })()`);
}

// ---------------------------------------------------------------------------
// Memory window helpers
// ---------------------------------------------------------------------------

async function memoryListInfo(mem) {
  return mem.evaluate(`Array.from(document.querySelectorAll('#memoryTableList .memory-table-item')).map((btn) => ({
    id: btn.dataset.tableId,
    name: btn.querySelector('.memory-table-item-name')?.textContent ?? '',
    count: btn.querySelector('.memory-table-item-count')?.textContent ?? '',
    mode: btn.querySelector('.memory-table-item-mode')?.textContent ?? '',
  }))`);
}

async function selectMemoryTable(mem, tableId) {
  await mem.evaluate(`(() => {
    const btn = document.querySelector('#memoryTableList .memory-table-item[data-table-id="${tableId}"]');
    if (!btn) throw new Error('missing memory table ${tableId}');
    btn.click();
    return true;
  })()`);
  await waitExpr(
    mem,
    `document.getElementById('memoryDetail').dataset.tableId === ${JSON.stringify(tableId)} && !document.getElementById('memoryDetail').hidden`,
    8000,
    `memory table ${tableId} selected`
  );
}

async function waitMemoryStatus(mem, substr, timeoutMs, label, toneClass = null) {
  const toneExpr = toneClass ? ` && document.getElementById('memoryStatus').classList.contains(${JSON.stringify(toneClass)})` : "";
  await waitExpr(
    mem,
    `document.getElementById('memoryStatus').textContent.includes(${JSON.stringify(substr)})${toneExpr}`,
    timeoutMs,
    label
  );
}

async function addMemoryDraft(mem, values, tableId) {
  await click(mem, "memoryAddRowBtn");
  await waitExpr(mem, `document.querySelector('#memoryForm .memory-record.is-draft') !== null`, 5000, `draft row for ${tableId}`);
  await mem.evaluate(`(() => {
    const draft = document.querySelector('#memoryForm .memory-record.is-draft');
    const values = ${JSON.stringify(values)};
    Object.keys(values).forEach((name) => {
      const el = Array.from(draft.querySelectorAll('.memory-cell-input')).find((node) => node.getAttribute('aria-label') === name);
      if (!el) throw new Error('missing draft column ' + name);
      el.value = values[name];
    });
    return true;
  })()`);
  await mem.evaluate(`document.querySelector('#memoryForm .memory-record.is-draft .btn-primary').click(); true`);
  await waitMemoryStatus(mem, "已新增行", 8000, `draft row saved in ${tableId}`);
}

async function editMemoryCell(mem, rowId, col, value) {
  await mem.evaluate(`(() => {
    const row = document.querySelector('#memoryForm .memory-record[data-row-id="${rowId}"]');
    if (!row) throw new Error('missing row ${rowId}');
    const el = Array.from(row.querySelectorAll('.memory-cell-input')).find((node) => node.getAttribute('aria-label') === ${JSON.stringify(col)});
    if (!el) throw new Error('missing cell ' + ${JSON.stringify(col)});
    el.focus();
    el.value = ${JSON.stringify(value)};
    el.dispatchEvent(new Event('input', { bubbles: true }));
    el.blur();
    return true;
  })()`);
}

async function rowCount(mem) {
  return mem.evaluate(`document.querySelectorAll('#memoryForm .memory-record[data-row-id]').length`);
}

async function setMemoryInjection(mem, mode) {
  await mem.evaluate(`(() => {
    const s = document.getElementById('memoryInjectionMode');
    s.value = ${JSON.stringify(mode)};
    s.dispatchEvent(new Event('change', { bubbles: true }));
    return true;
  })()`);
  await waitMemoryStatus(mem, "注入方式已保存", 8000, `injection mode ${mode} saved`);
}

// ---------------------------------------------------------------------------
// Phase 1: empty data dir -> tabs/legacy UI, settings/personas/worldbooks/sessions,
// service validation + external HTTP/MCP behavior, leave service on for restart test.
// ---------------------------------------------------------------------------

async function runPhase1(ctx) {
  const { app, fake, dataDir, configPath, servicePort, serviceKey, mainBaseUrl, memBaseUrl } = ctx;
  const main = app.main;

  // ---- 3 tabs ----
  const tabs = await main.evaluate(
    "Array.from(document.querySelectorAll('[role=\"tab\"]')).map((t) => t.textContent.trim())"
  );
  eq(tabs.join("/"), "控制/接口服务/AI", "three tab labels");
  for (const id of ["tab-control", "tab-service", "tab-ai"]) {
    await openTab(main, id);
  }
  step("3 tabs present and switchable", tabs.join(" / "));

  // ---- Legacy: basic controls without BLE ----
  await openTab(main, "tab-control");
  await waitExpr(main, `document.getElementById('statusText').textContent.length > 0`, 5000, "status text shown");
  const statusTone = await main.evaluate("document.getElementById('statusPill').dataset.tone");
  assert(statusTone !== "connected", `no BLE device should be connected (tone=${statusTone})`);
  const statusLabel = await getText(main, "statusText");
  assert(!statusLabel.includes("已连接"), `status label must not say connected: ${statusLabel}`);
  const basicInfo = await main.evaluate(`(() => {
    const slider = document.getElementById('levelSlider');
    const modeBtns = Array.from(document.querySelectorAll('#modes .mode-btn'));
    return {
      min: slider.min, max: slider.max, value: slider.value, disabled: slider.disabled,
      levelText: document.getElementById('levelValue').textContent,
      applyDisabled: document.getElementById('applyBtn').disabled,
      stopDisabled: document.getElementById('stopBtn').disabled,
      heatDisabled: document.getElementById('heatToggle').disabled,
      modeCount: modeBtns.length,
      modeLabels: modeBtns.map((b) => b.textContent.trim()),
      modesDisabled: modeBtns.every((b) => b.disabled),
      retryExists: Boolean(document.getElementById('retryBtn')),
    };
  })()`);
  eq(basicInfo.min, "0", "level slider min");
  eq(basicInfo.max, "100", "level slider max");
  eq(basicInfo.value, "40", "level slider default value");
  eq(basicInfo.levelText, "40 / 100", "level output text");
  assert(basicInfo.disabled && basicInfo.applyDisabled && basicInfo.stopDisabled && basicInfo.heatDisabled, "basic controls disabled while disconnected");
  eq(basicInfo.modeCount, 10, "10 preset mode buttons");
  eq(basicInfo.modeLabels.join(","), "1,2,3,4,5,6,7,8,9,10", "mode button labels");
  assert(basicInfo.modesDisabled, "preset mode buttons disabled while disconnected");
  assert(!basicInfo.retryExists, "duplicate connection retry alert removed");
  await main.evaluate(`(() => { const el = document.getElementById('levelSlider'); el.value = '74'; el.dispatchEvent(new Event('input', { bubbles: true })); return true; })()`);
  eq(await getText(main, "levelValue"), "74 / 100", "level slider label updates on input");
  await main.evaluate(`(() => { const el = document.getElementById('levelSlider'); el.value = '40'; el.dispatchEvent(new Event('input', { bubbles: true })); return true; })()`);
  const invalidVibrate = await main.evaluate(
    `(async () => { try { await window.__TAURI__.core.invoke('vibrate', { level: 99 }); return 'ok'; } catch (err) { return 'err:' + String(err); } })()`,
    true
  );
  includes(invalidVibrate, "0..50", "basic vibrate backend validation error");
  const validVibrate = await invokeTauri(main, "vibrate", { level: 20 });
  assert(validVibrate && validVibrate.phase !== "connected", "disconnected vibrate returns state without error");
  step("basic tab UI/validation without BLE", `status=${statusLabel}`);

  // ---- Legacy: wave custom UI/validation + command path ----
  await openTab(main, "tab-control");
  const waveInitial = await main.evaluate(`(() => ({
    rows: document.querySelectorAll('#waveSteps .step-row').length,
    preview: document.querySelectorAll('#wavePreview .wave-seg').length,
    status: document.getElementById('waveStatus').textContent,
    playDisabled: document.getElementById('wavePlayBtn').disabled,
    loopChecked: document.getElementById('waveLoop').checked,
    firstStrength: document.querySelector('#waveSteps .step-row .step-strength').value,
    firstSeconds: document.querySelector('#waveSteps .step-row .step-seconds').value,
    values: Array.from(document.querySelectorAll('#waveSteps .step-row')).map((row) => ({
      s: row.querySelector('.step-strength').value,
      t: row.querySelector('.step-seconds').value,
    })),
  }))()`);
  eq(waveInitial.rows, 3, "wave default step count");
  eq(waveInitial.preview, 3, "wave preview segment count");
  eq(waveInitial.status, "未播放", "wave default status");
  assert(waveInitial.playDisabled, "wave play disabled while disconnected");
  eq(waveInitial.values.map((v) => `${v.s}/${v.t}`).join(","), "30/5,50/10,10/20", "wave default step values");
  await click(main, "addStepBtn");
  await waitExpr(main, `document.querySelectorAll('#waveSteps .step-row').length === 4`, 3000, "wave step added");
  eq(await main.evaluate("document.querySelectorAll('#wavePreview .wave-seg').length"), 4, "preview updated after add");
  await main.evaluate(`document.querySelector('#waveSteps .step-row[data-index="3"] .remove-step').click(); true`);
  await waitExpr(main, `document.querySelectorAll('#waveSteps .step-row').length === 3`, 3000, "wave step removed");
  // Edit strength/duration -> preview title reflects values.
  await main.evaluate(`(() => {
    const row = document.querySelector('#waveSteps .step-row[data-index="0"]');
    const s = row.querySelector('.step-strength');
    const t = row.querySelector('.step-seconds');
    s.value = '80'; s.dispatchEvent(new Event('input', { bubbles: true }));
    t.value = '2.5'; t.dispatchEvent(new Event('input', { bubbles: true }));
    return true;
  })()`);
  const segTitle = await main.evaluate(`document.querySelector('#wavePreview .wave-seg').title`);
  includes(segTitle, "第 1 步 · 80% · 2.5 秒", "wave preview title reflects step edits");
  // Invalid strength -> client validation error (dispatch click even though disconnected disables the button).
  await main.evaluate(`(() => {
    const row = document.querySelector('#waveSteps .step-row[data-index="0"]');
    const s = row.querySelector('.step-strength');
    s.value = '150'; s.dispatchEvent(new Event('input', { bubbles: true }));
    document.getElementById('wavePlayBtn').dispatchEvent(new MouseEvent('click', { bubbles: true, cancelable: true }));
    return true;
  })()`);
  await waitExpr(main, `!document.getElementById('waveAlert').hidden`, 3000, "wave strength validation alert");
  includes(await getText(main, "waveError"), "第 1 步的强度需为 0–100 的数字", "wave strength validation text");
  await main.evaluate(`(() => { const s = document.querySelector('#waveSteps .step-row[data-index="0"] .step-strength'); s.value = '30'; s.dispatchEvent(new Event('input', { bubbles: true })); return true; })()`);
  await waitExpr(main, `document.getElementById('waveAlert').hidden === true`, 3000, "wave alert cleared on input");
  await main.evaluate(`(() => {
    const row = document.querySelector('#waveSteps .step-row[data-index="0"]');
    const t = row.querySelector('.step-seconds');
    t.value = '0'; t.dispatchEvent(new Event('input', { bubbles: true }));
    document.getElementById('wavePlayBtn').dispatchEvent(new MouseEvent('click', { bubbles: true, cancelable: true }));
    return true;
  })()`);
  await waitExpr(main, `!document.getElementById('waveAlert').hidden`, 3000, "wave seconds validation alert");
  includes(await getText(main, "waveError"), "第 1 步的时长需为大于 0 的数字（秒）", "wave seconds validation text");
  await main.evaluate(`(() => { const t = document.querySelector('#waveSteps .step-row[data-index="0"] .step-seconds'); t.value = '5'; t.dispatchEvent(new Event('input', { bubbles: true })); const s = document.querySelector('#waveSteps .step-row[data-index="0"] .step-strength'); s.value = '30'; s.dispatchEvent(new Event('input', { bubbles: true })); return true; })()`);
  // Loop toggle and start/stop command path while disconnected.
  await click(main, "waveLoop");
  eq(await main.evaluate("document.getElementById('waveLoop').checked"), true, "wave loop toggle checked");
  await click(main, "waveLoop");
  const waveStartState = await invokeTauri(main, "start_wave", {
    steps: [{ strength: 40, seconds: 1 }],
    loopFlag: true,
  });
  eq(waveStartState.wave.active, false, "disconnected wave start does not activate playback");
  const waveStopState = await invokeTauri(main, "stop_wave", {});
  eq(waveStopState.wave.active, false, "disconnected wave stop stays inactive");
  const invalidWave = await main.evaluate(
    `(async () => {
      try {
        await window.__TAURI__.core.invoke('start_wave', { steps: [{ strength: 120, seconds: 1 }], loopFlag: false });
        return 'ok';
      } catch (err) { return 'err:' + String(err); }
    })()`,
    true
  );
  assert(invalidWave.startsWith("err:"), `invalid wave backend should reject: ${invalidWave}`);
  step("wave tab presets/validation/start-stop path without BLE");

  // ---- Legacy: sound mode toggle + sensitivity ----
  await openTab(main, "tab-control");
  const soundInit = await main.evaluate(`(() => ({
    checked: document.getElementById('soundToggle').checked,
    sensMin: document.getElementById('sensSlider').min,
    sensMax: document.getElementById('sensSlider').max,
    sensVal: document.getElementById('sensSlider').value,
    sensText: document.getElementById('sensValue').textContent,
    vol: document.getElementById('volValue').textContent,
    out: document.getElementById('outValue').textContent,
    meter: document.getElementById('meter').getAttribute('aria-valuenow'),
  }))()`);
  assert(soundInit.checked === false, "sound mode starts off");
  eq(soundInit.sensMin, "0", "sensitivity min");
  eq(soundInit.sensMax, "100", "sensitivity max");
  eq(soundInit.sensVal, "50", "sensitivity default");
  eq(soundInit.sensText, "50", "sensitivity output default");
  eq(soundInit.vol, "—", "volume placeholder");
  eq(soundInit.out, "—", "vibration output placeholder");
  eq(soundInit.meter, "0", "sound meter starts at 0");
  await main.evaluate(`(() => { const s = document.getElementById('sensSlider'); s.value = '73'; s.dispatchEvent(new Event('input', { bubbles: true })); return true; })()`);
  eq(await getText(main, "sensValue"), "73", "sensitivity label updates");
  const clamped = await invokeTauri(main, "set_sensitivity", { value: 73 });
  eq(clamped, 73, "set_sensitivity accepted");
  await invokeTauri(main, "set_sensitivity", { value: 50 });
  await main.evaluate(`(() => { const s = document.getElementById('sensSlider'); s.value = '50'; s.dispatchEvent(new Event('input', { bubbles: true })); return true; })()`);
  // Toggle sound on: either audio capture starts (soundToggle checked) or a clear error is shown.
  await click(main, "soundToggle");
  let soundOutcome = null;
  await waitUntil(async () => {
    const info = await main.evaluate(`({
      checked: document.getElementById('soundToggle').checked,
      alertVisible: !document.getElementById('soundAlert').hidden,
      error: document.getElementById('soundError').textContent,
      stopDisabled: document.getElementById('soundToggle').disabled,
    })`);
    if (info.checked && info.stopDisabled === false) {
      soundOutcome = { mode: "running", ...info };
      return true;
    }
    if (info.alertVisible && info.error.includes("系统音频采集失败")) {
      soundOutcome = { mode: "error", ...info };
      return true;
    }
    return false;
  }, 8000, "sound mode toggle result");
  if (soundOutcome.mode === "running") {
    const state = await getStateViaTauri(main);
    assert(state.sound_on === true, "sound_on true after successful toggle");
    await click(main, "soundToggle");
    await waitExpr(main, `document.getElementById('soundToggle').checked === false`, 4000, "sound mode turned off");
    const offState = await getStateViaTauri(main);
    eq(offState.sound_on, false, "sound_on false after turning off");
  } else {
    includes(soundOutcome.error, "系统音频采集失败", "sound capture error is readable");
    const state = await getStateViaTauri(main);
    eq(state.sound_on, false, "failed sound capture resets sound_on");
  }
  step("sound tab toggle/sensitivity", soundOutcome.mode);

  // ---- Legacy: service tab initial state/fields ----
  await openTab(main, "tab-service");
  const serviceInit = await main.evaluate(`({
    enabled: document.getElementById('serviceToggle').checked,
    liveHidden: document.getElementById('serviceLive').hidden,
    port: document.getElementById('servicePort').value,
    key: document.getElementById('serviceKey').value,
    portDisabled: document.getElementById('servicePort').disabled,
    keyDisabled: document.getElementById('serviceKey').disabled,
    hint: document.getElementById('serviceHint').textContent,
    prompt: document.getElementById('servicePromptText').value,
  })`);
  assert(serviceInit.enabled === false, "service switch starts off");
  includes(serviceInit.hint, "/mcp", "service hint mentions MCP on same port");
  includes(serviceInit.prompt, "X-API-Key", "service prompt includes auth header");
  includes(serviceInit.prompt, "/mcp", "service prompt includes MCP endpoint");
  assert(serviceInit.liveHidden === true, "service live indicator hidden at start");
  eq(serviceInit.port, "8765", "default service port field");
  assert(
    serviceInit.key.length === 24 && !/\s/.test(serviceInit.key),
    `default service key is a generated 24-char key (len=${serviceInit.key.length})`
  );
  assert(serviceInit.portDisabled === false && serviceInit.keyDisabled === false, "service fields editable while off");
  includes(serviceInit.hint, "/mcp", "service hint mentions /mcp");
  includes(serviceInit.hint, "/status", "service hint mentions /status");
  step("service tab initial dual switches/fields");

  // ---- AI tab initial empty state ----
  await openTab(main, "tab-ai");
  await waitExpr(main, `!document.getElementById('aiSettingsBtn').disabled && !document.getElementById('aiNewSessionBtn').disabled`, 6000, "AI state loaded");
  const aiInit = await main.evaluate(`({
    placeholderHidden: document.getElementById('aiPlaceholder').hidden,
    placeholderDesc: document.getElementById('aiPlaceholderDesc').textContent,
    selectDisabled: document.getElementById('aiSessionSelect').disabled,
    selectOptions: document.getElementById('aiSessionSelect').options.length,
    selectText: document.getElementById('aiSessionSelect').options[0]?.textContent ?? '',
    memoryDisabled: document.getElementById('aiMemoryBtn').disabled,
    chatHidden: document.getElementById('aiChat').hidden,
    composerHidden: document.getElementById('aiComposer').hidden,
  })`);
  assert(aiInit.placeholderHidden === false, "empty AI placeholder visible");
  assert(aiInit.selectDisabled && aiInit.selectOptions === 1 && aiInit.selectText === "暂无会话", "no session placeholder select");
  assert(aiInit.memoryDisabled && aiInit.chatHidden && aiInit.composerHidden, "empty AI state controls hidden/disabled");
  // Empty persona blocks new session.
  await click(main, "aiNewSessionBtn");
  await waitExpr(main, `!document.getElementById('newSessionModal').hidden`, 4000, "new session modal open");
  const emptySession = await main.evaluate(`({
    hintHidden: document.getElementById('newSessionHint').hidden,
    hint: document.getElementById('newSessionHint').textContent,
    personaDisabled: document.getElementById('newSessionPersona').disabled,
    personaText: document.getElementById('newSessionPersona').options[0]?.textContent ?? '',
    userCardDisabled: document.getElementById('newSessionUserCard').disabled,
    userCardText: document.getElementById('newSessionUserCard').options[0]?.textContent ?? '',
    createDisabled: document.getElementById('newSessionCreate').disabled,
  })`);
  assert(emptySession.hintHidden === false, "missing user-card hint visible");
  includes(emptySession.hint, "人设卡和主角卡", "missing card hint text");
  assert(emptySession.personaDisabled === false, "built-in persona available");
  includes(emptySession.personaText, "夏澄", "built-in persona option");
  assert(emptySession.userCardDisabled && emptySession.createDisabled, "new session blocked without user card");
  includes(emptySession.userCardText, "请先添加主角卡", "placeholder user-card option");
  await click(main, "newSessionCancel");
  await waitExpr(main, `document.getElementById('newSessionModal').hidden`, 4000, "new session modal closed");
  step("AI tab empty state and missing user-card session block");

  // ---- AI settings: 13 grouped tabs ----
  await openAiSettings(main);
  const setTabs = await main.evaluate(
    "Array.from(document.querySelectorAll('[data-ai-settings-tab]')).map((b) => b.textContent.trim())"
  );
  eq(
    setTabs.join("/"),
    "外观/供应商/模型列表/角色分配/上下文与记忆/系统提示词/共享控制规则/控制规则/WebDAV 同步/主角卡/人设/世界书/AI 写卡",
    "13 AI settings tabs"
  );
  for (const [tab, panel] of [
    ["providers", "providers"],
    ["models", "models"],
    ["roles", "roles"],
    ["context", "context"],
    ["system", "system"],
    ["sharedSkill", "sharedSkill"],
    ["skill", "skill"],
    ["sync", "sync"],
    ["userCards", "userCards"],
    ["personas", "personas"],
    ["worldbooks", "worldbooks"],
    ["assist", "assist"],
    ["appearance", "appearance"],
  ]) {
    await switchAiSettingsTab(main, tab);
    const visiblePanels = await main.evaluate(
      "Array.from(document.querySelectorAll('[data-ai-settings-panel]')).filter((p) => !p.hidden).map((p) => p.dataset.aiSettingsPanel)"
    );
    eq(visiblePanels.join(","), panel, `only ${tab} settings panel visible`);
  }
  await switchAiSettingsTab(main, "sharedSkill");
  includes(await getValue(main, "aiSharedSkill"), "核心原则", "shared skill editor shows default rules");
  await switchAiSettingsTab(main, "appearance");
  eq(await getValue(main, "aiThemeSelect"), "system", "theme defaults to system");
  await setSelect(main, "aiThemeSelect", "dark");
  await waitExpr(main, `document.documentElement.dataset.theme === 'dark'`, 4000, "dark theme applied");
  eq(readJsonFile(configPath).appearance.theme, "dark", "dark theme persisted");
  await setSelect(main, "aiThemeSelect", "light");
  await waitExpr(main, `document.documentElement.dataset.theme === 'light'`, 4000, "light theme applied");
  await setSelect(main, "aiThemeSelect", "system");
  await waitExpr(main, `document.documentElement.dataset.theme === (window.matchMedia('(prefers-color-scheme: dark)').matches ? 'dark' : 'light')`, 4000, "system theme applied");
  step("Settings 13 grouped tabs and theme switching");

  // Providers, models, roles, budget, and schedule.
  await addProviderModel(main, {
    name: "主供应商",
    baseUrl: mainBaseUrl,
    apiKey: "sk-main",
    model: "main-model",
  });
  await addProviderModel(main, {
    name: "记忆供应商",
    baseUrl: memBaseUrl,
    apiKey: "sk-mem",
    model: "memory-model",
  });
  await switchAiSettingsTab(main, "models");
  const modelNames = await main.evaluate(
    "Array.from(document.querySelectorAll('#aiModelList .ai-manage-name')).map((el) => el.textContent)"
  );
  eq(modelNames.join(","), "main-model,memory-model", "model list contains fetched models");
  await click(main, "aiGoRolesBtn");
  await waitExpr(
    main,
    `document.querySelector('[data-ai-settings-panel="roles"]').hidden === false`,
    4000,
    "go roles button opens role assignment"
  );
  await setSelectByText(main, "aiRoleChatModel", "main-model");
  await setSelect(main, "aiRoleChatEffort", "low");
  await setSelectByText(main, "aiRoleMemoryModel", "memory-model");
  await setSelect(main, "aiRoleMemoryEffort", "none");
  await setSelectByText(main, "aiRoleAssistModel", "main-model");
  await setSelect(main, "aiRoleAssistEffort", "low");
  await click(main, "aiRolesSave");
  await waitSavedHint(main, "aiRolesSaved", 5000, "roles saved");
  let cfg = readJsonFile(configPath);
  eq(cfg.ai.providers.length, 2, "config providers persisted");
  eq(cfg.ai.models.length, 2, "config models persisted");
  eq(cfg.ai.roles.chat.reasoning_effort, "low", "config chat effort");
  eq(cfg.ai.roles.memory.reasoning_effort, "none", "config memory effort");
  eq(cfg.ai.roles.assist.reasoning_effort, "low", "config assist effort");
  await switchAiSettingsTab(main, "context");
  eq(await getValue(main, "aiContextBudget"), "500000", "default context budget 500000");
  await setField(main, "aiContextBudget", "0");
  await click(main, "aiContextBudgetSaveBtn");
  await waitSettingsError(main, "上下文预算必须为正整数（tokens）", 4000, "budget zero validation");
  await setField(main, "aiContextBudget", "abc");
  await click(main, "aiContextBudgetSaveBtn");
  await waitSettingsError(main, "上下文预算必须为正整数（tokens）", 4000, "budget non-integer validation");
  await setField(main, "aiContextBudget", "123456");
  await click(main, "aiContextBudgetSaveBtn");
  await waitSavedHint(main, "aiContextBudgetSaved", 5000, "budget saved");
  assert(readJsonFile(configPath).ai.context_budget === 123456, "budget persisted to config");
  eq(await getValue(main, "aiMemoryIntervalLayers"), "2", "default auto interval 2");
  eq(await getValue(main, "aiMemoryRefLayers"), "3", "default auto ref 3");
  await setField(main, "aiMemoryIntervalLayers", "0");
  await click(main, "aiMemoryScheduleSaveBtn");
  await waitSettingsError(main, "自动整理间隔层数必须为不小于 1 的整数", 4000, "interval validation");
  await setField(main, "aiMemoryIntervalLayers", "2");
  await setField(main, "aiMemoryRefLayers", "0");
  await click(main, "aiMemoryScheduleSaveBtn");
  await waitSettingsError(main, "整理参考层数必须为不小于 1 的整数", 4000, "ref layers validation");
  await setField(main, "aiMemoryIntervalLayers", "3");
  await setField(main, "aiMemoryRefLayers", "4");
  await click(main, "aiMemoryScheduleSaveBtn");
  await waitSavedHint(main, "aiMemoryScheduleSaved", 5000, "schedule saved");
  cfg = readJsonFile(configPath);
  assert(cfg.ai.auto_interval_layers === 3 && cfg.ai.auto_ref_layers === 4, "schedule persisted 3/4");

  // Personas CRUD.
  await switchAiSettingsTab(main, "personas");
  const builtinPersonaList = await getText(main, "aiPersonaList");
  includes(builtinPersonaList, "夏澄", "built-in persona card present");
  includes(builtinPersonaList, "大学同班同学", "built-in persona content preview");
  await click(main, "aiPersonaAdd");
  await waitExpr(main, `!document.getElementById('aiPersonaEditor').hidden`, 3000, "persona editor open");
  await click(main, "aiPersonaSave");
  await waitSettingsError(main, "人设名称不能为空", 3000, "persona name validation");
  await setField(main, "aiPersonaName", "女仆小春");
  await click(main, "aiPersonaSave");
  await waitSettingsError(main, "人设内容不能为空", 3000, "persona content validation");
  await setField(main, "aiPersonaContent", "你是女仆小春，温柔体贴，称呼用户为主人。请以角色身份回应。");
  await click(main, "aiPersonaSave");
  await waitExpr(main, `document.getElementById('aiPersonaEditor').hidden === true`, 5000, "persona saved editor closed");
  assert((await manageItemNames(main, "aiPersonaList")).includes("女仆小春"), "persona created");
  await click(main, "aiPersonaAdd");
  await waitExpr(main, `!document.getElementById('aiPersonaEditor').hidden`, 3000, "second persona editor open");
  await setField(main, "aiPersonaName", "临时人设");
  await setField(main, "aiPersonaContent", "临时人设内容，稍后会被编辑和删除。");
  await setField(main, "aiPersonaOpening", "2026-02-03 09:00 周二\n星海商圈-陶艺店\n「你来了。」");
  await click(main, "aiPersonaSave");
  await waitExpr(main, `document.getElementById('aiPersonaEditor').hidden === true`, 5000, "second persona saved");
  await manageItemClick(main, "aiPersonaList", "临时人设", "编辑");
  await waitExpr(main, `!document.getElementById('aiPersonaEditor').hidden`, 3000, "persona edit editor open");
  eq(await getValue(main, "aiPersonaName"), "临时人设", "persona edit prefilled");
  includes(await getValue(main, "aiPersonaOpening"), "星海商圈-陶艺店", "persona opening prefilled");
  await setField(main, "aiPersonaName", "临时人设改");
  await setField(main, "aiPersonaContent", "临时人设修改后的内容。");
  await setField(main, "aiPersonaOpening", "2026-02-03 09:00 周二\n星海商圈-陶艺店\n「你来了。」");
  await click(main, "aiPersonaSave");
  await waitExpr(main, `document.getElementById('aiPersonaEditor').hidden === true`, 5000, "persona updated");
  let pNames = await manageItemNames(main, "aiPersonaList");
  assert(pNames.includes("临时人设改") && !pNames.includes("临时人设"), `persona renamed: ${pNames}`);
  await manageItemClick(main, "aiPersonaList", "临时人设改", "删除");
  await waitConfirmOpen(main);
  includes(await getText(main, "confirmTitle"), "删除人设", "persona delete confirm title");
  await clickConfirm(main, true);
  await waitExpr(
    main,
    `Array.from(document.querySelectorAll('#aiPersonaList .ai-manage-name')).map((el) => el.textContent).indexOf('临时人设改') === -1`,
    5000,
    "temp persona deleted"
  );
  pNames = await manageItemNames(main, "aiPersonaList");
  eq(pNames.join(","), "夏澄,女仆小春", "remaining persona list");

  // Worldbooks CRUD.
  await switchAiSettingsTab(main, "worldbooks");
  includes(await getText(main, "aiWorldbookList"), "还没有世界书", "empty worldbook list text");
  await click(main, "aiWorldbookAdd");
  await waitExpr(main, `!document.getElementById('aiWorldbookEditor').hidden`, 3000, "worldbook editor open");
  await click(main, "aiWorldbookSave");
  await waitSettingsError(main, "世界书名称不能为空", 3000, "worldbook name validation");
  await setField(main, "aiWorldbookName", "海边学园");
  await click(main, "aiWorldbookSave");
  await waitSettingsError(main, "世界书内容不能为空", 3000, "worldbook content validation");
  await setField(main, "aiWorldbookContent", "故事发生在海边的魔法学园，学生与海风、魔法为伴。");
  await click(main, "aiWorldbookSave");
  await waitExpr(main, `document.getElementById('aiWorldbookEditor').hidden === true`, 5000, "worldbook saved");
  assert((await manageItemNames(main, "aiWorldbookList")).includes("海边学园"), "worldbook created");
  await click(main, "aiWorldbookAdd");
  await waitExpr(main, `!document.getElementById('aiWorldbookEditor').hidden`, 3000, "temp worldbook editor open");
  await setField(main, "aiWorldbookName", "临时世界书");
  await setField(main, "aiWorldbookContent", "临时世界书内容。");
  await click(main, "aiWorldbookSave");
  await waitExpr(main, `document.getElementById('aiWorldbookEditor').hidden === true`, 5000, "temp worldbook saved");
  await manageItemClick(main, "aiWorldbookList", "临时世界书", "编辑");
  await waitExpr(main, `!document.getElementById('aiWorldbookEditor').hidden`, 3000, "worldbook edit open");
  eq(await getValue(main, "aiWorldbookName"), "临时世界书", "worldbook edit prefilled");
  await setField(main, "aiWorldbookName", "临时世界书改");
  await setField(main, "aiWorldbookContent", "临时世界书修改后的内容。");
  await click(main, "aiWorldbookSave");
  await waitExpr(main, `document.getElementById('aiWorldbookEditor').hidden === true`, 5000, "worldbook updated");
  let wNames = await manageItemNames(main, "aiWorldbookList");
  assert(wNames.includes("临时世界书改") && !wNames.includes("临时世界书"), `worldbook renamed: ${wNames}`);
  await manageItemClick(main, "aiWorldbookList", "临时世界书改", "删除");
  await waitConfirmOpen(main);
  includes(await getText(main, "confirmTitle"), "删除世界书", "worldbook delete confirm title");
  await clickConfirm(main, true);
  await waitExpr(
    main,
    `Array.from(document.querySelectorAll('#aiWorldbookList .ai-manage-name')).map((el) => el.textContent).indexOf('临时世界书改') === -1`,
    5000,
    "temp worldbook deleted"
  );
  wNames = await manageItemNames(main, "aiWorldbookList");
  eq(wNames.join(","), "海边学园", "remaining worldbook list");

  // User cards CRUD.
  await switchAiSettingsTab(main, "userCards");
  includes(await getText(main, "aiUserCardList"), "还没有主角卡", "empty user card list text");
  await click(main, "aiUserCardAdd");
  await waitExpr(main, `!document.getElementById('aiUserCardEditor').hidden`, 3000, "user card editor open");
  await click(main, "aiUserCardSave");
  await waitSettingsError(main, "主角卡名称不能为空", 3000, "user card name validation");
  await setField(main, "aiUserCardName", "主角小林");
  await click(main, "aiUserCardSave");
  await waitSettingsError(main, "主角卡内容不能为空", 3000, "user card content validation");
  await setField(main, "aiUserCardContent", "小林，20岁，普通大学生，黑发，性格安静。");
  await click(main, "aiUserCardSave");
  await waitExpr(main, `document.getElementById('aiUserCardEditor').hidden === true`, 5000, "user card saved");
  assert((await manageItemNames(main, "aiUserCardList")).includes("主角小林"), "user card created");
  await click(main, "aiUserCardAdd");
  await waitExpr(main, `!document.getElementById('aiUserCardEditor').hidden`, 3000, "temp user card editor open");
  await setField(main, "aiUserCardName", "临时主角");
  await setField(main, "aiUserCardContent", "临时主角内容。");
  await click(main, "aiUserCardSave");
  await waitExpr(main, `document.getElementById('aiUserCardEditor').hidden === true`, 5000, "temp user card saved");
  await manageItemClick(main, "aiUserCardList", "临时主角", "编辑");
  await waitExpr(main, `!document.getElementById('aiUserCardEditor').hidden`, 3000, "user card edit open");
  eq(await getValue(main, "aiUserCardName"), "临时主角", "user card edit prefilled");
  await setField(main, "aiUserCardName", "临时主角改");
  await click(main, "aiUserCardSave");
  await waitExpr(main, `document.getElementById('aiUserCardEditor').hidden === true`, 5000, "user card updated");
  await manageItemClick(main, "aiUserCardList", "临时主角改", "删除");
  await waitConfirmOpen(main);
  includes(await getText(main, "confirmTitle"), "删除主角卡", "user card delete confirm title");
  await clickConfirm(main, true);
  await waitExpr(main, `Array.from(document.querySelectorAll('#aiUserCardList .ai-manage-name')).map((el) => el.textContent).indexOf('临时主角改') === -1`, 5000, "temp user card deleted");
  eq((await manageItemNames(main, "aiUserCardList")).join(","), "主角小林", "remaining user card list");

  // AI assisted card writing.
  await switchAiSettingsTab(main, "assist");
  await setField(main, "aiAssistPrompt", "写一个调皮的同班同学");
  await click(main, "aiAssistGenerateBtn");
  await waitExpr(main, `!document.getElementById('aiAssistResult').hidden && document.getElementById('aiAssistName').value === 'AI 辅助人设'`, 5000, "AI assist generated persona");
  eq(await getValue(main, "aiAssistContent"), "你是 AI 辅助生成的人设内容。", "AI assist content");
  await click(main, "aiAssistSaveBtn");
  await waitExpr(main, `document.getElementById('aiAssistSaved').textContent === '已保存'`, 5000, "AI assist saved");
  await switchAiSettingsTab(main, "personas");
  assert((await manageItemNames(main, "aiPersonaList")).includes("AI 辅助人设"), "AI assist persona saved");
  await manageItemClick(main, "aiPersonaList", "AI 辅助人设", "删除");
  await waitConfirmOpen(main);
  await clickConfirm(main, true);
  await waitExpr(main, `Array.from(document.querySelectorAll('#aiPersonaList .ai-manage-name')).map((el) => el.textContent).indexOf('AI 辅助人设') === -1`, 5000, "AI assist persona deleted");

  // System prompt editor: default prefill then save custom marker.
  await switchAiSettingsTab(main, "system");
  const defaultSystemUi = await getValue(main, "aiSystemPrompt");
  includes(defaultSystemUi, "成人向写作规则", "default system prompt prefilled");
  await setField(main, "aiSystemPrompt", ctx.customSystem);
  await click(main, "aiSystemPromptSaveBtn");
  await waitSavedHint(main, "aiSystemPromptSaved", 5000, "system prompt saved");
  cfg = readJsonFile(configPath);
  eq(cfg.ai.system_prompt, ctx.customSystem, "custom system prompt persisted");

  // Skill editor: default content then save custom marker.
  await switchAiSettingsTab(main, "skill");
  const defaultSkillFile = fs.readFileSync(SKILL_FILE, "utf8").replace(/\r\n/g, "\n");
  const defaultSkillUi = await getValue(main, "aiSkill");
  eq(defaultSkillUi, defaultSkillFile, "skill editor prefilled with repo default Skill file");
  includes(defaultSkillUi, "可用工具", "default skill contains device tools");
  const CUSTOM_SKILL = "CUSTOM-SKILL-MARKER：仅在 SMOKE 测试剧情需要时使用控制工具。";
  await setField(main, "aiSkill", CUSTOM_SKILL);
  await click(main, "aiSkillSaveBtn");
  await waitSavedHint(main, "aiSkillSaved", 5000, "skill saved");
  cfg = readJsonFile(configPath);
  eq(cfg.ai.skill, CUSTOM_SKILL, "custom skill persisted");
  await closeAiSettings(main);
  step("AI settings models/copy/budget/schedule/persona/worldbook/user-card/assist/system/skill", "persisted");

  // ---- Sessions: create persona -> optional worldbook, rename, delete ----
  await click(main, "aiNewSessionBtn");
  await waitExpr(main, `!document.getElementById('newSessionModal').hidden`, 4000, "new session modal open");
  const newSessionOptions = await main.evaluate(`({
    personas: Array.from(document.getElementById('newSessionPersona').options).map((o) => ({ v: o.value, t: o.textContent })),
    userCards: Array.from(document.getElementById('newSessionUserCard').options).map((o) => ({ v: o.value, t: o.textContent })),
    worldbooks: Array.from(document.getElementById('newSessionWorldbook').options).map((o) => ({ v: o.value, t: o.textContent })),
    personaDisabled: document.getElementById('newSessionPersona').disabled,
    userCardDisabled: document.getElementById('newSessionUserCard').disabled,
  })`);
  eq(newSessionOptions.personas.map((o) => o.t).join(","), "夏澄,女仆小春", "new session persona options");
  eq(newSessionOptions.userCards.map((o) => o.t).join(","), "主角小林", "new session user card options");
  eq(newSessionOptions.worldbooks.map((o) => o.t).join(","), "无,海边学园", "new session worldbook options include none");
  assert(newSessionOptions.personaDisabled === false, "persona select enabled");
  assert(newSessionOptions.userCardDisabled === false, "user card select enabled");
  await main.evaluate(`(() => {
    const s = document.getElementById('newSessionPersona');
    const opt = Array.from(s.options).find((o) => o.textContent === '女仆小春');
    s.value = opt.value;
    s.dispatchEvent(new Event('change', { bubbles: true }));
    return true;
  })()`);
  await main.evaluate(`(() => {
    const s = document.getElementById('newSessionWorldbook');
    const opt = Array.from(s.options).find((o) => o.textContent === '海边学园');
    s.value = opt.value;
    s.dispatchEvent(new Event('change', { bubbles: true }));
    return true;
  })()`);
  await setField(main, "newSessionName", "主线会话");
  await click(main, "newSessionCreate");
  await waitExpr(main, `document.getElementById('newSessionModal').hidden === true`, 6000, "main session created");
  await waitExpr(main, `document.getElementById('aiSessionSelect').options.length === 1 && !document.getElementById('aiSessionSelect').disabled`, 5000, "main session selected");
  const mainId = Number(await getValue(main, "aiSessionSelect"));
  assert(Number.isInteger(mainId) && mainId > 0, `main session id ${mainId}`);
  await waitExpr(main, `document.getElementById('aiSessionMeta').hidden === false && document.getElementById('aiChat').hidden === false && document.getElementById('aiComposer').hidden === false`, 5000, "main session UI visible");
  eq(await getText(main, "aiPersonaChip"), "人设：女仆小春", "main session persona chip");
  eq(await getText(main, "aiUserCardChip"), "主角：主角小林", "main session user card chip");
  eq(await getText(main, "aiWorldbookChip"), "世界书：海边学园", "main session worldbook chip");
  assert((await main.evaluate("document.querySelectorAll('#aiMessages .ai-msg').length")) === 0, "new session has no messages");
  assert((await main.evaluate("document.getElementById('aiUsage').hidden")) === false, "context usage visible for session");
  assert((await main.evaluate("document.getElementById('aiMemoryBar').hidden")) === false, "memory bar visible for session");

  // Second session without worldbook.
  await click(main, "aiNewSessionBtn");
  await waitExpr(main, `!document.getElementById('newSessionModal').hidden`, 4000, "second new session modal open");
  await main.evaluate(`(() => {
    const s = document.getElementById('newSessionWorldbook');
    s.value = '';
    s.dispatchEvent(new Event('change', { bubbles: true }));
    return true;
  })()`);
  await setField(main, "newSessionName", "第二线");
  await click(main, "newSessionCreate");
  await waitExpr(main, `document.getElementById('newSessionModal').hidden === true`, 6000, "second session created");
  await waitExpr(main, `document.getElementById('aiSessionSelect').options.length === 2`, 5000, "two sessions listed");
  const secondId = Number(await getValue(main, "aiSessionSelect"));
  assert(secondId > 0 && secondId !== mainId, `second session id ${secondId}`);
  eq(await getText(main, "aiWorldbookChip"), "无世界书", "second session no worldbook chip");
  await click(main, "aiSessionListBtn");
  await waitExpr(
    main,
    `!document.getElementById('aiSessionListModal').hidden && document.querySelectorAll('#aiSessionList .ai-session-list-item').length === 2`,
    4000,
    "session list modal shows sessions"
  );
  const sessionListText = await getText(main, "aiSessionList");
  includes(sessionListText, "主线会话", "session list shows main session");
  includes(sessionListText, "女仆小春", "session list shows persona name");
  await main.evaluate(`(() => {
    const item = Array.from(document.querySelectorAll('#aiSessionList .ai-session-list-item')).find((el) => el.textContent.includes('主线会话'));
    if (!item) throw new Error('main session item missing');
    item.click();
    return true;
  })()`);
  await waitExpr(
    main,
    `document.getElementById('aiSessionListModal').hidden === true && document.getElementById('aiSessionSelect').value === '${mainId}'`,
    4000,
    "session list switches to main session"
  );
  await click(main, "aiPersonaChip");
  await waitExpr(
    main,
    `!document.getElementById('aiSettingsModal').hidden && !document.getElementById('aiPersonaEditor').hidden && document.getElementById('aiPersonaName').value === '女仆小春'`,
    4000,
    "persona chip opens persona editor"
  );
  await closeAiSettings(main);
  await selectSession(main, mainId);
  await waitExpr(main, `document.getElementById('aiWorldbookChip').textContent === '世界书：海边学园'`, 4000, "switched back to main session");

  // Rename main session.
  await openSessionMenu(main, "主线会话");
  await click(main, "sessionMenuRename");
  await waitExpr(main, `document.getElementById('renameSessionModal').hidden === false`, 4000, "rename modal open");
  eq(await getValue(main, "renameSessionInput"), "主线会话", "rename prefilled");
  await setField(main, "renameSessionInput", "   ");
  await click(main, "renameSessionSave");
  await waitExpr(main, `!document.getElementById('renameSessionAlert').hidden && document.getElementById('renameSessionError').textContent.includes('会话名称不能为空')`, 4000, "rename empty validation");
  await setField(main, "renameSessionInput", "主线剧情");
  await click(main, "renameSessionSave");
  await waitExpr(main, `document.getElementById('renameSessionModal').hidden === true`, 5000, "rename saved");
  await waitExpr(main, `Array.from(document.getElementById('aiSessionSelect').options).some((o) => o.value === '${mainId}' && o.textContent === '主线剧情')`, 4000, "renamed session option");

  // Temp session: delete cancel then confirm.
  await click(main, "aiNewSessionBtn");
  await waitExpr(main, `!document.getElementById('newSessionModal').hidden`, 4000, "temp session modal open");
  await setField(main, "newSessionName", "待删除会话");
  await click(main, "newSessionCreate");
  await waitExpr(main, `document.getElementById('newSessionModal').hidden === true`, 6000, "temp session created");
  await waitExpr(main, `document.getElementById('aiSessionSelect').options.length === 3`, 5000, "three sessions listed");
  const tempId = Number(await getValue(main, "aiSessionSelect"));
  assert(tempId > 0 && tempId !== mainId && tempId !== secondId, "temp session id distinct");
  await openSessionMenu(main, "待删除会话");
  await click(main, "sessionMenuDelete");
  await waitConfirmOpen(main);
  const confirmText = await getText(main, "confirmText");
  includes(confirmText, "待删除会话", "session delete confirm names session");
  includes(confirmText, "消息与记忆表数据", "session delete warns cascade");
  await clickConfirm(main, false);
  eq(await main.evaluate("document.getElementById('aiSessionSelect').options.length"), 3, "cancel session delete keeps session");
  await openSessionMenu(main, "待删除会话");
  await click(main, "sessionMenuDelete");
  await waitConfirmOpen(main);
  await clickConfirm(main, true);
  await waitExpr(main, `document.getElementById('aiSessionSelect').options.length === 2`, 6000, "temp session deleted");
  const optionValues = await main.evaluate(
    "Array.from(document.getElementById('aiSessionSelect').options).map((o) => o.value)"
  );
  assert(!optionValues.includes(String(tempId)), "deleted session option gone");
  // DB session count = 2 and temp removed.
  const sessionRows = await ctx.dbAll("SELECT id, name FROM sessions ORDER BY id");
  eq(sessionRows.length, 2, "2 sessions persisted");
  assert(sessionRows.some((r) => r.id === mainId && r.name === "主线剧情"), "main session persisted renamed");
  assert(!sessionRows.some((r) => r.id === tempId), "temp session removed from DB");
  await selectSession(main, mainId);
  await waitExpr(main, `document.getElementById('aiWorldbookChip').textContent === '世界书：海边学园'`, 4000, "main session active after delete");

  // Referenced persona/worldbook cannot be deleted.
  await openAiSettings(main);
  await switchAiSettingsTab(main, "personas");
  await manageItemClick(main, "aiPersonaList", "女仆小春", "删除");
  await waitConfirmOpen(main);
  await clickConfirm(main, true);
  await waitSettingsError(main, "正被", 5000, "referenced persona deletion blocked");
  includes(await getText(main, "aiSettingsError"), "无法删除", "referenced persona error names failure");
  assert((await manageItemNames(main, "aiPersonaList")).includes("女仆小春"), "referenced persona still present");
  await switchAiSettingsTab(main, "worldbooks");
  await manageItemClick(main, "aiWorldbookList", "海边学园", "删除");
  await waitConfirmOpen(main);
  await clickConfirm(main, true);
  await waitSettingsError(main, "无法删除", 5000, "referenced worldbook deletion blocked");
  includes(await getText(main, "aiSettingsError"), "引用", "referenced worldbook error mentions references");
  assert((await manageItemNames(main, "aiWorldbookList")).includes("海边学园"), "referenced worldbook still present");
  await closeAiSettings(main);
  step("sessions create/switch/rename/delete + reference protection", `main=${mainId}, second=${secondId}`);

  // ---- Service: validation, single switch, both endpoints, off, then leave on for restart test ----
  await openTab(main, "tab-service");
  await setField(main, "servicePort", String(servicePort));
  await setField(main, "serviceKey", "abc");
  await click(main, "serviceToggle");
  await waitExpr(main, `!document.getElementById('serviceAlert').hidden && document.getElementById('serviceError').textContent.includes('至少需要 16 个字符')`, 4000, "short key validation");
  assert((await main.evaluate("document.getElementById('serviceToggle').checked")) === false, "invalid key restores service switch");
  await setField(main, "serviceKey", "abc def gh ij klm");
  await click(main, "serviceToggle");
  await waitExpr(main, `!document.getElementById('serviceAlert').hidden && document.getElementById('serviceError').textContent.includes('不能包含空白')`, 4000, "whitespace key validation");
  assert((await main.evaluate("document.getElementById('serviceToggle').checked")) === false, "whitespace key restores switch");
  await setField(main, "serviceKey", serviceKey);
  await setField(main, "servicePort", "0");
  await click(main, "serviceToggle");
  await waitExpr(main, `!document.getElementById('serviceAlert').hidden && document.getElementById('serviceError').textContent.includes('端口需为 1–65535')`, 4000, "invalid port validation");
  assert((await main.evaluate("document.getElementById('serviceToggle').checked")) === false, "invalid port restores switch");
  await setField(main, "servicePort", String(servicePort));
  await click(main, "genKeyBtn");
  const generatedKey = await getValue(main, "serviceKey");
  assert(generatedKey.length === 24 && !/\s/.test(generatedKey), `generated key shape: ${generatedKey}`);
  await setField(main, "serviceKey", serviceKey);
  step("service field validation and random key generation");

  // Enable the single service switch.
  await click(main, "serviceToggle");
  await waitExpr(
    main,
    `document.getElementById('serviceToggle').checked === true && document.getElementById('serviceLive').hidden === false && document.getElementById('serviceUrl').hidden === false && document.getElementById('serviceMcpUrl').hidden === false && !document.getElementById('serviceToggle').disabled`,
    8000,
    "service running with both endpoints"
  );
  assert((await isHidden(main, "serviceUrl")) === false && (await isHidden(main, "serviceMcpUrl")) === false, "both URLs shown");
  assert((await getText(main, "serviceUrl")).includes(`:${servicePort}`), "service URL shows port");
  assert((await main.evaluate("document.getElementById('servicePort').disabled && document.getElementById('serviceKey').disabled")) === true, "service fields locked while running");
  includes(await getValue(main, "servicePromptText"), serviceKey, "service prompt includes current key");
  includes(await getValue(main, "servicePromptText"), `:${servicePort}`, "service prompt includes current port");
  await click(main, "servicePromptCopyBtn");
  await waitExpr(main, `!document.getElementById('servicePromptCopied').hidden`, 4000, "service prompt copied");
  cfg = readJsonFile(configPath);
  eq(cfg.port, servicePort, "service port persisted");
  eq(cfg.api_key, "", "service key kept out of plaintext config");
  assert(cfg.enabled === undefined, "switch state not persisted to config");

  // External: ordinary and MCP endpoints on the same port/key.
  eq((await httpCall(servicePort, "GET", "/status")).status, 401, "status missing key 401");
  eq((await httpCall(servicePort, "GET", "/status", { key: "wrong-key-000" })).status, 401, "status wrong key 401");
  eq((await httpCall(servicePort, "GET", "/status", { bearer: "wrong-key-000" })).status, 401, "status wrong bearer 401");
  const statusRes = await httpCall(servicePort, "GET", "/status", { key: serviceKey });
  eq(statusRes.status, 503, "status without BLE 503");
  eq(statusRes.json?.ok, false, "status 503 ok false");
  includes(statusRes.json?.error, "设备未连接", "status 503 error readable");
  eq((await httpCall(servicePort, "GET", "/status", { bearer: serviceKey })).status, 503, "status Bearer auth compatible");
  for (const [p, body] of [
    ["/vibrate", { level: 30 }],
    ["/mode", { mode: 3 }],
    ["/wave", { steps: [{ strength: 40, seconds: 2 }], loop: false }],
    ["/wave", { strength: 25, seconds: 1.5 }],
    ["/stop", {}],
    ["/heat", { on: true }],
  ]) {
    const res = await httpCall(servicePort, "POST", p, { key: serviceKey, body });
    eq(res.status, 503, `ordinary ${p} without BLE 503`);
    includes(res.json?.error, "设备未连接", `ordinary ${p} 503 readable`);
  }
  const badVibrate = await httpCall(servicePort, "POST", "/vibrate", { key: serviceKey, body: { level: 101 } });
  eq(badVibrate.status, 400, "ordinary vibrate validation 400");
  includes(badVibrate.json?.error, "25..100", "ordinary vibrate validation text");
  eq((await httpCall(servicePort, "POST", "/mode", { key: serviceKey, body: { mode: 0 } })).status, 400, "ordinary mode validation 400");
  eq((await httpCall(servicePort, "POST", "/heat", { key: serviceKey, body: { on: "yes" } })).status, 400, "ordinary heat validation 400");
  eq((await httpCall(servicePort, "POST", "/wave", { key: serviceKey, body: { steps: [] } })).status, 400, "ordinary wave validation 400");
  eq((await httpCall(servicePort, "POST", "/vibrate", { key: serviceKey, body: "{bad" })).status, 400, "ordinary malformed JSON 400");
  eq((await httpCall(servicePort, "GET", "/vibrate", { key: serviceKey })).status, 404, "GET /vibrate 404");
  eq((await httpCall(servicePort, "POST", "/status", { key: serviceKey, body: {} })).status, 404, "POST /status 404");
  eq((await httpCall(servicePort, "GET", "/unknown", { key: serviceKey })).status, 404, "unknown path 404");

  const mcpInit = await httpCall(servicePort, "POST", "/mcp", {
    key: serviceKey,
    body: { jsonrpc: "2.0", id: 1, method: "initialize", params: { protocolVersion: "2025-03-26" } },
  });
  eq(mcpInit.status, 200, "MCP initialize 200");
  eq(mcpInit.json?.result?.protocolVersion, "2025-03-26", "MCP protocol version");
  eq((await httpCall(servicePort, "POST", "/mcp", { body: { jsonrpc: "2.0", id: 2, method: "tools/list" } })).status, 401, "MCP missing key 401");
  const mcpList = await httpCall(servicePort, "POST", "/mcp", {
    key: serviceKey,
    body: { jsonrpc: "2.0", id: 3, method: "tools/list", params: {} },
  });
  eq(mcpList.status, 200, "MCP tools/list 200");
  eq((mcpList.json?.result?.tools || []).length, 4, "4 MCP tools");
  const mcpUnknown = await httpCall(servicePort, "POST", "/mcp", {
    key: serviceKey,
    body: { jsonrpc: "2.0", id: 4, method: "tools/call", params: { name: "table_list", arguments: {} } },
  });
  eq(mcpUnknown.json?.error?.code, -32602, "MCP unknown tool JSON-RPC error");
  const mcpBadJson = await httpCall(servicePort, "POST", "/mcp", { key: serviceKey, body: "{not-json" });
  eq(mcpBadJson.status, 400, "MCP malformed JSON HTTP 400");
  eq(mcpBadJson.json?.error?.code, -32700, "MCP malformed JSON parse error code");
  step("single service switch serves ordinary and MCP on shared port/key");

  // Turn off -> listener released, fields unlocked.
  await click(main, "serviceToggle");
  await waitExpr(
    main,
    `document.getElementById('serviceToggle').checked === false && document.getElementById('serviceLive').hidden === true && !document.getElementById('servicePort').disabled && !document.getElementById('serviceToggle').disabled`,
    6000,
    "service off"
  );
  await waitUntil(async () => !(await canConnect(servicePort)), 5000, "service port released when off");
  let offFetchFailed = false;
  try {
    await httpCall(servicePort, "POST", "/mcp", { key: serviceKey, body: { jsonrpc: "2.0", id: 10, method: "tools/list" } });
  } catch {
    offFetchFailed = true;
  }
  assert(offFetchFailed, "requests fail after service off");
  assert((await main.evaluate("document.getElementById('servicePort').disabled === false && document.getElementById('serviceKey').disabled === false")) === true, "service fields unlocked when off");
  step("service off releases port and blocks access");

  // Leave enabled to verify switch resets off after restart, while port/key persist.
  await click(main, "serviceToggle");
  await waitExpr(
    main,
    `document.getElementById('serviceToggle').checked === true && document.getElementById('serviceLive').hidden === false && document.getElementById('serviceUrl').hidden === false && document.getElementById('serviceMcpUrl').hidden === false && !document.getElementById('serviceToggle').disabled`,
    6000,
    "service re-enabled before restart"
  );
  cfg = readJsonFile(configPath);
  eq(cfg.port, servicePort, "service port still persisted");
  eq(cfg.api_key, "", "service key still kept out of plaintext config");

  assert(main.errors.length === 0, `phase1 main console/page errors: ${JSON.stringify(main.errors)}`);
  step("phase 1 complete: no console/page errors", "0 errors");
  return { mainId, secondId };
}

// ---------------------------------------------------------------------------
// Phase 2: restart with same data dir -> persistence, full AI chat chain,
// memory window, manual/auto update, injection, compression + blocked retry.
// ---------------------------------------------------------------------------

async function runPhase2(ctx, ids) {
  const { app, fake, dataDir, configPath, servicePort, serviceKey, tempRoot } = ctx;
  const main = app.main;
  const { mainId, secondId } = ids;

  // Service defaults off after restart, port/key persisted.
  assert(!(await canConnect(servicePort)), "service port closed after restart (switches default off)");
  await openTab(main, "tab-service");
  await waitExpr(
    main,
    `document.getElementById('servicePort').value === ${JSON.stringify(String(servicePort))} && document.getElementById('serviceKey').value === ${JSON.stringify(serviceKey)}`,
    8000,
    "service fields restored after restart"
  );
  const serviceAfter = await main.evaluate(`({
    enabled: document.getElementById('serviceToggle').checked,
    liveHidden: document.getElementById('serviceLive').hidden,
    port: document.getElementById('servicePort').value,
    key: document.getElementById('serviceKey').value,
  })`);
  assert(serviceAfter.enabled === false, "service switch resets off after restart");
  assert(serviceAfter.liveHidden === true, "service live hidden after restart");
  eq(serviceAfter.port, String(servicePort), "service port persisted across restart");
  eq(serviceAfter.key, serviceKey, "service key persisted across restart");
  step("restart: service switches off, port/key persisted");

  // AI tab persisted state and settings.
  await openTab(main, "tab-ai");
  await waitExpr(main, `!document.getElementById('aiSettingsBtn').disabled && document.getElementById('aiSessionSelect').options.length === 2 && !document.getElementById('aiSessionSelect').disabled`, 8000, "persisted sessions loaded");
  await openAiSettings(main);
  await switchAiSettingsTab(main, "providers");
  const providerNames = await main.evaluate(
    "Array.from(document.querySelectorAll('#aiProviderList .ai-manage-name')).map((el) => el.textContent)"
  );
  eq(providerNames.join(","), "主供应商,记忆供应商", "persisted provider list in UI");
  await switchAiSettingsTab(main, "models");
  const persistedModels = await main.evaluate(
    "Array.from(document.querySelectorAll('#aiModelList .ai-manage-name')).map((el) => el.textContent)"
  );
  eq(persistedModels.join(","), "main-model,memory-model", "persisted model list in UI");
  await switchAiSettingsTab(main, "roles");
  const roleUi = await main.evaluate(`({
    chat: document.getElementById('aiRoleChatModel').selectedOptions[0]?.textContent ?? '',
    memory: document.getElementById('aiRoleMemoryModel').selectedOptions[0]?.textContent ?? '',
    assist: document.getElementById('aiRoleAssistModel').selectedOptions[0]?.textContent ?? '',
    chatEffort: document.getElementById('aiRoleChatEffort').value,
    memoryEffort: document.getElementById('aiRoleMemoryEffort').value,
    assistEffort: document.getElementById('aiRoleAssistEffort').value,
  })`);
  includes(roleUi.chat, "main-model", "persisted chat role model in UI");
  includes(roleUi.memory, "memory-model", "persisted memory role model in UI");
  includes(roleUi.assist, "main-model", "persisted assist role model in UI");
  eq(roleUi.chatEffort, "low", "persisted chat effort in UI");
  eq(roleUi.memoryEffort, "none", "persisted memory effort in UI");
  eq(roleUi.assistEffort, "low", "persisted assist effort in UI");
  await switchAiSettingsTab(main, "context");
  eq(await getValue(main, "aiContextBudget"), "123456", "persisted budget 123456 after restart");
  eq(await getValue(main, "aiMemoryIntervalLayers"), "3", "persisted interval 3 after restart");
  eq(await getValue(main, "aiMemoryRefLayers"), "4", "persisted ref 4 after restart");
  await switchAiSettingsTab(main, "personas");
  const pNames = await manageItemNames(main, "aiPersonaList");
  eq(pNames.join(","), "夏澄,女仆小春", "persisted persona list");
  await switchAiSettingsTab(main, "worldbooks");
  const wNames = await manageItemNames(main, "aiWorldbookList");
  eq(wNames.join(","), "海边学园", "persisted worldbook list");
  await switchAiSettingsTab(main, "system");
  eq(await getValue(main, "aiSystemPrompt"), ctx.customSystem, "persisted custom system prompt after restart");
  await switchAiSettingsTab(main, "skill");
  eq(await getValue(main, "aiSkill"), ctx.customSkill, "persisted custom skill after restart");
  const skillTabs = await main.evaluate("document.querySelectorAll('[data-ai-settings-tab]').length");
  eq(skillTabs, 13, "13 settings tabs after restart");

  // Set budget to 500000 and schedule interval high for controlled main chat tests.
  await switchAiSettingsTab(main, "context");
  await setField(main, "aiContextBudget", "500000");
  await click(main, "aiContextBudgetSaveBtn");
  await waitSavedHint(main, "aiContextBudgetSaved", 5000, "budget 500000 saved");
  await switchAiSettingsTab(main, "context");
  await setField(main, "aiMemoryIntervalLayers", "20");
  await setField(main, "aiMemoryRefLayers", "3");
  await click(main, "aiMemoryScheduleSaveBtn");
  await waitSavedHint(main, "aiMemoryScheduleSaved", 5000, "interval 20/ref 3 saved for chat chain");
  await closeAiSettings(main);
  cfgCheck: {
    const cfg = readJsonFile(configPath);
    assert(cfg.ai.context_budget === 500000, "budget 500000 persisted");
    assert(cfg.ai.auto_interval_layers === 20 && cfg.ai.auto_ref_layers === 3, "schedule 20/3 persisted");
  }
  step("restart: AI settings/personas/worldbooks/sessions persisted", "budget set 500000, interval 20");

  // Select main session.
  await selectSession(main, mainId);
  await waitExpr(main, `document.getElementById('aiWorldbookChip').textContent === '世界书：海边学园'`, 5000, "main session active");
  await waitExpr(main, `document.querySelector('#aiMessages .ai-chat-empty') !== null`, 6000, "main session empty chat");

  // ---- Context usage bar and breakdown ----
  await waitExpr(main, `!document.getElementById('aiUsage').hidden && document.getElementById('aiUsageNumbers').textContent.includes('/ 500,000 tokens')`, 6000, "usage numbers show 500000 budget");
  const usageUi = await main.evaluate(`({
    numbers: document.getElementById('aiUsageNumbers').textContent,
    percent: document.getElementById('aiUsagePercent').textContent,
    aria: document.getElementById('aiUsageBar').getAttribute('aria-valuenow'),
    fill: document.getElementById('aiUsageFill').style.width,
  })`);
  assert(/^\d+(\.\d+)?%$/.test(usageUi.percent), `usage percent shown: ${usageUi.percent}`);
  assert(Number(usageUi.aria) >= 0 && usageUi.fill.endsWith("%"), "usage bar has fill value");
  await click(main, "aiUsageToggle");
  await waitExpr(main, `document.getElementById('aiUsageDetail').hidden === false && document.getElementById('aiUsageToggle').getAttribute('aria-expanded') === 'true'`, 3000, "usage breakdown expanded");
  const segments = await main.evaluate(
    "Array.from(document.querySelectorAll('#aiUsageSegments .ai-usage-segment')).map((row) => ({ label: row.querySelector('.ai-usage-segment-label').textContent, tokens: row.querySelector('.ai-usage-segment-tokens').textContent }))"
  );
  for (const label of ["系统提示词", "共享控制规则", "控制规则(Skill)", "主角卡", "人设", "世界书", "表规则", "记忆表使用说明", "注入记忆表", "最近消息", "工具定义"]) {
    assert(segments.some((s) => s.label === label), `usage breakdown includes ${label}: ${JSON.stringify(segments.map((s) => s.label))}`);
  }
  assert(segments.every((s) => /tokens$/.test(s.tokens)), "usage segment token labels");
  await click(main, "aiUsageToggle");
  step("context usage bar + breakdown", `${usageUi.numbers} ${usageUi.percent}`);

  // ---- Chat: Enter/Shift+Enter, streaming markdown/XSS, request contract ----
  assert((await main.evaluate("document.querySelectorAll('#aiMessages .ai-msg button').length")) === 0, "no message action buttons");
  const sendText = "第一行\n第二行";
  await setChatInput(main, sendText);
  await pressEnter(main, true);
  await sleep(120);
  eq(await main.evaluate("document.querySelectorAll('#aiMessages .ai-msg').length"), 0, "Shift+Enter does not send");
  assert((await main.evaluate("document.getElementById('aiInput').value")) === sendText, "Shift+Enter keeps input");
  await main.evaluate(`(() => {
    const el = document.getElementById('aiReasoningEffort');
    el.value = 'high';
    el.dispatchEvent(new Event('change', { bubbles: true }));
  })()`);
  await sleep(300);
  const logBeforeNormal = fake.requests.length;
  await pressEnter(main, false);
  await waitExpr(main, `document.querySelector('#aiMessages .ai-msg.is-streaming') !== null`, 4000, "streaming bubble appears after Enter");
  const duringSend = await main.evaluate(`({
    stopHidden: document.getElementById('aiStopBtn').hidden,
    sendDisabled: document.getElementById('aiSendBtn').disabled,
    input: document.getElementById('aiInput').value,
    userBubble: document.querySelector('#aiMessages .ai-msg.user .ai-bubble')?.textContent ?? '',
    brCount: document.querySelectorAll('#aiMessages .ai-msg.user .ai-bubble br').length,
  })`);
  assert(duringSend.stopHidden === false && duringSend.sendDisabled === true && duringSend.input === "", "send controls during generation");
  includes(duringSend.userBubble, "第一行", "user bubble shows first line");
  includes(duringSend.userBubble, "第二行", "user bubble shows second line");
  assert(duringSend.brCount >= 1, "user newline rendered as <br>");
  await waitChatIdle(main, 2, 12000, "first streamed reply complete");
  assert((await main.evaluate("document.getElementById('aiSendBtn').disabled")) === true, "send disabled when input is empty");
  await waitExpr(main, `document.querySelector('#aiMessages .ai-msg:last-child .ai-bubble').textContent.includes('原始 HTML')`, 4000, "markdown reply content");
  const messageLayers = await main.evaluate(
    "Array.from(document.querySelectorAll('#aiMessages .ai-layer')).map((el) => el.textContent)"
  );
  eq(messageLayers.join(","), "#1,#2", "message layer labels show #1 and #2");
  eq(fake.requests[logBeforeNormal].reasoning_effort, "high", "reasoning effort sent to main model");
  const renderInfo = await main.evaluate(`(() => {
    const rows = document.querySelectorAll('#aiMessages .ai-msg');
    const assistantRow = rows[rows.length - 1];
    const userRow = rows[rows.length - 2];
    const bubble = assistantRow.querySelector('.ai-bubble');
    const link = bubble.querySelector('a');
    return {
      links: Array.from(bubble.querySelectorAll('a')).map((a) => ({
        href: a.getAttribute('href'),
        text: a.textContent,
        target: a.getAttribute('target'),
        rel: a.getAttribute('rel'),
      })),
      assistantClass: assistantRow.classList.contains('assistant'),
      userClass: userRow.classList.contains('user'),
      bubbleCount: rows.length,
      strong: Array.from(bubble.querySelectorAll('strong')).map((e) => e.textContent),
      em: Array.from(bubble.querySelectorAll('em')).map((e) => e.textContent),
      codes: Array.from(bubble.querySelectorAll('code')).map((e) => e.textContent),
      pre: bubble.querySelectorAll('pre').length,
      ul: bubble.querySelectorAll('ul li').length,
      ol: bubble.querySelectorAll('ol li').length,
      link: link ? { href: link.getAttribute('href'), text: link.textContent, rel: link.getAttribute('rel') } : null,
      scriptCount: bubble.querySelectorAll('script').length,
      imgCount: bubble.querySelectorAll('img').length,
      text: bubble.textContent,
      xss: window.__xss,
      controls: rows[rows.length - 1].querySelectorAll('button').length,
    };
  })()`);
  assert(renderInfo.assistantClass && renderInfo.userClass, "assistant/user bubbles distinguishable");
  assert(renderInfo.strong.includes("世界") && renderInfo.em.includes("斜体"), "bold/italic markdown rendered");
  assert(renderInfo.codes.includes("行内代码") && renderInfo.pre >= 1 && renderInfo.codes.some((c) => c.includes("const x = 1 < 2;")), "inline/fenced code rendered");
  eq(renderInfo.ul, 2, "unordered list items");
  eq(renderInfo.ol, 2, "ordered list items");
  assert(renderInfo.link && renderInfo.link.href === "https://example.com" && renderInfo.link.rel.includes("noopener"), "sanitized link rendered");
  const linksDump = JSON.stringify(renderInfo.links);
  eq(renderInfo.links.length, 3, `three markdown links rendered after adding edge-case links: ${linksDump}`);
  eq(renderInfo.links[1].href, "https://example.com/a_b_c", `URL underscores preserved in href: ${linksDump}`);
  eq(renderInfo.links[1].text, "标签_一", `label underscores preserved: ${linksDump}`);
  eq(renderInfo.links[2].href, "https://example.com/x_y_z?q=1_2", `URL underscores/query preserved in second link: ${linksDump}`);
  eq(renderInfo.links[2].text, "星号*二*", `label asterisks preserved: ${linksDump}`);
  for (const link of renderInfo.links) {
    eq(link.target, "_blank", `link target unchanged for ${link.href}`);
    includes(link.rel, "noopener", "link rel noopener");
    includes(link.rel, "noreferrer", "link rel noreferrer");
  }
  eq(renderInfo.scriptCount, 0, "no script elements injected");
  eq(renderInfo.imgCount, 0, "no img elements injected");
  eq(renderInfo.xss, undefined, "raw HTML XSS did not execute");
  includes(renderInfo.text, "<script>", "raw HTML shown escaped as text");
  eq(renderInfo.controls, 0, "assistant message has no action buttons");
  const normalReq = mainRequests(fake, logBeforeNormal).pop();
  eq(normalReq.path, "/main/v1/chat/completions", "main model request path");
  eq(normalReq.authorization, "Bearer sk-main", "main model bearer auth");
  eq(normalReq.model, "main-model", "main model name sent");
  eq(normalReq.stream, true, "main model stream true");
  eq(normalReq.tools.join(","), "vibrate,wave,stop,get_status,table_list,table_describe,table_read", "main model tools are 4 toy + 3 read-only memory tools");
  assert(!normalReq.tools.some((n) => n === "table_upsert" || n === "table_delete"), "main model has no write tools");
  const sys = normalReq.system;
  assert(sys.startsWith(ctx.customSystem), "system prompt starts with custom system prompt");
  for (const needle of [
    ctx.customSystem,
    ctx.customSkill,
    "【共享控制规则】",
    "【控制规则】",
    "【人设】\n你是女仆小春",
    "【世界书】\n故事发生在海边的魔法学园",
    "【记忆表规则】",
    "【记忆表使用说明】",
  ]) {
    includes(sys, needle, "main system prompt content");
  }
  assert(!sys.includes("【记忆表内容】"), "empty memory tables omit 记忆表内容 section");
  const order = ["【共享控制规则】", "【控制规则】", "【人设】", "【世界书】", "【记忆表规则】", "【记忆表使用说明】"].map((h) => sys.indexOf(h));
  assert(order.every((v, i) => i === 0 || order[i - 1] < v), `system prompt section order: ${order}`);
  assert(!sys.includes("TF-ROCK 控制规则"), "custom skill replaced default device skill");
  eq(normalReq.messages.length, 2, "first main request has system + user");
  eq(normalReq.messages[0].role, "system", "first message system");
  eq(normalReq.messages[1].role, "user", "second message user");
  eq(normalReq.messages[1].content, sendText, "user message newline preserved in request");
  step("Enter/Shift+Enter, streaming markdown/XSS-safe bubbles, request contract", "sanitized + ordered prompt");

  // ---- Regenerate last AI reply ----
  await setChatInput(main, "重新生成测试");
  await click(main, "aiSendBtn");
  await waitChatIdle(main, 4, 12000, "first-send before regenerate");
  await waitExpr(main, `document.querySelector('#aiMessages .ai-msg:last-child .ai-bubble').textContent.includes('首次回复')`, 4000, "first reply content");
  const logBeforeRegen = fake.requests.length;
  await click(main, "aiRegenerateBtn");
  await waitExpr(main, `document.querySelector('#aiMessages .ai-msg.is-streaming') !== null`, 4000, "regenerate streaming starts");
  await waitChatIdle(main, 4, 12000, "regenerated reply complete");
  const regenUi = await main.evaluate(`({
    last: document.querySelector('#aiMessages .ai-msg:last-child .ai-bubble').textContent,
    strong: document.querySelector('#aiMessages .ai-msg:last-child .ai-bubble strong')?.textContent,
    count: document.querySelectorAll('#aiMessages .ai-msg').length,
  })`);
  includes(regenUi.last, "重新生成的回复", "regenerated content replaced");
  eq(regenUi.strong, "新内容", "regenerated markdown bold");
  eq(regenUi.count, 4, "regenerate keeps message count");
  const regenReq = mainRequests(fake, logBeforeRegen).pop();
  assert(!regenReq.messages.some((m) => m.content.includes("首次回复")), "regenerate request excludes old AI reply");
  eq(regenReq.messages[regenReq.messages.length - 1].content, "重新生成测试", "regenerate ends with last user message");
  step("regenerate last AI reply", "count kept, old reply excluded");

  // ---- Stop generation keeps partial output ----
  await setChatInput(main, "STOPTEST 请慢慢详细描述");
  await click(main, "aiSendBtn");
  await waitExpr(main, `document.querySelector('#aiMessages .ai-msg.is-streaming .ai-bubble')?.textContent.includes('停止前已生成的部分')`, 8000, "partial stream visible before stop");
  await click(main, "aiStopBtn");
  await waitChatIdle(main, 6, 8000, "stop keeps partial assistant message");
  const stopUi = await main.evaluate(`({
    last: document.querySelector('#aiMessages .ai-msg:last-child .ai-bubble').textContent,
    stopHidden: document.getElementById('aiStopBtn').hidden,
    sendDisabled: document.getElementById('aiSendBtn').disabled,
  })`);
  includes(stopUi.last, "停止前已生成的部分", "partial output kept after stop");
  assert(stopUi.stopHidden && stopUi.sendDisabled, "stop restored and empty input keeps send disabled");
  step("stop generation preserves partial output");

  // ---- Model API error handling ----
  const ERR_TEXT = "ERRORTEST 触发接口错误";
  await setChatInput(main, ERR_TEXT);
  await click(main, "aiSendBtn");
  await waitExpr(main, `!document.getElementById('aiAlert').hidden && document.getElementById('aiError').textContent.includes('HTTP 500')`, 8000, "API error alert shown");
  includes(await getText(main, "aiError"), "fake upstream failure 500 detail", "API error detail shown");
  await waitExpr(main, `!document.querySelector('#aiMessages .ai-msg.is-streaming')`, 5000, "streaming cleared on error");
  const errUi = await main.evaluate(`({
    count: document.querySelectorAll('#aiMessages .ai-msg').length,
    input: document.getElementById('aiInput').value,
    last: document.querySelector('#aiMessages .ai-msg:last-child .ai-bubble').textContent,
  })`);
  eq(errUi.count, 6, "error does not add messages");
  eq(errUi.input, ERR_TEXT, "error preserves typed input");
  includes(errUi.last, "停止前已生成的部分", "previous messages intact after error");
  step("model API error visible and recovers", "HTTP 500 detail, input preserved");

  // ---- Main model toy tool call + disconnected-safe readable tool result (clears error) ----
  const TOOL_TEXT = "TOOLTEST 请调用工具";
  const logBeforeTool = fake.requests.length;
  await setChatInput(main, TOOL_TEXT);
  await click(main, "aiSendBtn");
  await waitChatIdle(main, 8, 12000, "tool-call exchange complete");
  await waitExpr(main, `document.querySelector('#aiMessages .ai-msg:last-child .ai-bubble').textContent.includes('工具调用完成')`, 4000, "tool-call final reply");
  assert(await main.evaluate("document.querySelector('#aiMessages .ai-msg:last-child').classList.contains('is-control')"), "control-triggered assistant bubble marked");
  assert((await main.evaluate("document.getElementById('aiAlert').hidden")) === true, "successful send clears API error alert");
  const toolMainReqs = mainRequests(fake, logBeforeTool);
  assert(toolMainReqs.length === 2, `tool call loop made 2 main requests, got ${toolMainReqs.length}`);
  eq(toolMainReqs[0].last_user, TOOL_TEXT, "tool call initiated from tool test message");
  assert(toolMainReqs[1].tool_results.length === 3, "second main request carries 3 tool results");
  assert(toolMainReqs[1].tool_results.some((t) => t.includes("设备未连接")), "vibrate tool result readable 设备未连接");
  assert(toolMainReqs[1].tool_results.some((t) => t.includes("tables")), "table_list read-only tool result returned tables");
  assert(toolMainReqs[1].tool_results.some((t) => t.includes("\"ok\":true")), "stop tool result executed immediately");
  assert(toolMainReqs[1].tools.join(",") === "vibrate,wave,stop,get_status,table_list,table_describe,table_read", "main tools remain read-only on followup");
  await waitExpr(main, `!document.getElementById('aiHudPanel').hidden && document.getElementById('aiHudTitle').textContent.includes('已停止')`, 5000, "AI control status panel shows applied stop after reply");
  const hudPanel = await main.evaluate(`(() => {
    const panel = document.getElementById('aiHudPanel');
    const root = getComputedStyle(document.documentElement);
    return {
      backgroundImage: getComputedStyle(panel).backgroundImage,
      pink: root.getPropertyValue('--hud-pink').trim(),
      accent: root.getPropertyValue('--accent').trim(),
      canvasWidth: document.getElementById('aiHudCanvas').getBoundingClientRect().width,
      canvasHeight: document.getElementById('aiHudCanvas').getBoundingClientRect().height,
    };
  })()`);
  assert(hudPanel.backgroundImage === "none", `HUD panel is a flat tonal surface: ${hudPanel.backgroundImage}`);
  assert(hudPanel.accent.length > 0, "theme accent token is defined");
  eq(hudPanel.pink, hudPanel.accent, "HUD accent follows the theme accent");
  assert(hudPanel.canvasWidth > 0 && hudPanel.canvasHeight > 0, `HUD waveform canvas visible: ${JSON.stringify(hudPanel)}`);
  await waitExpr(main, `document.getElementById('aiHudTables').children.length >= 9`, 5000, "HUD shows memory tables");
  assert((await getText(main, "aiHudTables")).includes("主角信息"), "HUD shows memory table names");
  step("main model toy tool call + readable disconnected tool result", "vibrate 设备未连接 + table_list ok + deferred stop applied + HUD memory");

  // ---- Manual memory update tool upsert + DB verification ----
  const logBeforeManual = fake.requests.length;
  fake.control.memoryUpsertNext = true;
  await click(main, "aiMemoryUpdateBtn");
  await waitExpr(main, `document.getElementById('aiMemoryUpdateStatus').dataset.tone === 'ok' && document.getElementById('aiMemoryUpdateStatus').textContent.includes('记忆表更新成功')`, 15000, "manual memory update succeeded");
  includes(await getText(main, "aiMemoryUpdateStatus"), "新增 1 行", "manual update summary shows inserted row");
  const manualEntries = memRequests(fake, logBeforeManual);
  assert(manualEntries.length === 2, `manual update made tool call + follow-up (2 mem requests), got ${manualEntries.length}`);
  assert(manualEntries[1].tool_results.some((t) => t.includes("romance_targets")), "memory tool result readable");
  const romanceRows = await ctx.dbAll(
    "SELECT row_id, data FROM memory_rows WHERE session_id = ? AND table_id = 'romance_targets' ORDER BY row_id",
    [mainId]
  );
  eq(romanceRows.length, 1, "manual memory update persisted one romance_targets row");
  const ariaData = JSON.parse(romanceRows[0].data);
  eq(ariaData["姓名"], "Aria", "DB romance row 姓名");
  eq(ariaData["一句话介绍"], "转校生", "DB romance row 一句话介绍");
  step("manual memory update tool upsert + DB verification", `row_id=${romanceRows[0].row_id}`);
  await waitExpr(
    main,
    `document.getElementById('aiHudTables').textContent.includes('恋爱对象表 1')`,
    5000,
    "HUD memory counts refresh after update"
  );

  // ---- Independent memory table window (second CDP target) ----
  await click(main, "aiMemoryBtn");
  const memOpen = await openMemoryTarget(app.cdpPort);
  const mem = memOpen.target;
  ctx.memory = mem;
  await waitExpr(mem, `window.__TAURI__ && document.querySelectorAll('#memoryTableList .memory-table-item').length === 10`, 15000, "memory window 10 tables loaded");
  const memTheme = await mem.evaluate("document.documentElement.dataset.theme");
  assert(memTheme === "light" || memTheme === "dark", "memory window applies theme");
  const pageTargets = (await listTargets(app.cdpPort)).filter((t) => t.type === "page");
  eq(pageTargets.length, 2, "memory window is a second page target");
  includes(await getText(mem, "memorySession"), "主线剧情", "memory window shows active session name");
  const initialTables = await memoryListInfo(mem);
  const expectedTableNames = [
    "全局数据表",
    "主角信息表",
    "恋爱对象表",
    "重要角色表",
    "人物关系表",
    "在场角色表",
    "即时生理反应表",
    "NSFW信息表",
    "恋爱日记表",
    "纪要表",
  ];
  eq(initialTables.map((t) => t.name).join(","), expectedTableNames.join(","), "10 core table names");
  const firstMemoryRow = await mem.evaluate(`(() => {
    const row = document.querySelector('#memoryTableList .memory-table-row');
    return row ? { id: row.dataset.tableId, draggable: row.draggable } : null;
  })()`);
  eq(firstMemoryRow?.id, "global_data", "global data table is first in memory window");
  assert(firstMemoryRow?.draggable === true, "memory table rows are draggable");
  eq(initialTables.find((t) => t.id === "romance_targets").count, "1 行", "romance table row count from manual update");
  eq(initialTables.find((t) => t.id === "romance_targets").mode, "索引+关键词命中", "romance default injection mode label");
  eq(initialTables.find((t) => t.id === "protagonist_info").mode, "整表注入", "protagonist default injection mode label");
  eq(initialTables.find((t) => t.id === "chronicle").mode, "索引+关键词命中", "chronicle default injection mode label");
  await selectMemoryTable(mem, "global_data");
  await addMemoryDraft(
    mem,
    {
      "当前详细地点": "星海商圈-陶艺店",
      "经过的时间": "0分",
      "当前时间": "2026-02-03 09:00 周二",
    },
    "global_data"
  );
  // Select romance table, inspect grid and edit a cell.
  await selectMemoryTable(mem, "romance_targets");
  await waitExpr(mem, `document.querySelectorAll('#memoryForm .memory-record[data-row-id]').length === 1`, 5000, "romance row rendered");
  const headers = await mem.evaluate("Array.from(document.querySelectorAll('#memoryForm .memory-field-label')).map((el) => el.textContent)");
  eq(headers[0], "姓名", "grid first field 姓名");
  assert(headers.includes("姓名") && headers.includes("最近亲密互动"), "record fields shown");
  const ariaRowId = Number(
    await mem.evaluate(`document.querySelector('#memoryForm .memory-record[data-row-id]').dataset.rowId`)
  );
  const ariaName = await mem.evaluate(
    `document.querySelector('#memoryForm .memory-record[data-row-id] .memory-cell-input[aria-label="姓名"]').value`
  );
  eq(ariaName, "Aria", "grid shows Aria row");
  await editMemoryCell(mem, ariaRowId, "最近亲密互动", "一起看电影");
  await waitMemoryStatus(mem, "已保存", 8000, "cell edit saved", "is-ok");
  await selectMemoryTable(mem, "protagonist_info");
  await selectMemoryTable(mem, "romance_targets");
  await waitExpr(mem, `document.querySelectorAll('#memoryForm .memory-record[data-row-id]').length === 1`, 5000, "row reloaded after table switch");
  eq(
    await mem.evaluate(
      `document.querySelector('#memoryForm .memory-record[data-row-id] .memory-cell-input[aria-label="最近亲密互动"]').value`
    ),
    "一起看电影",
    "edited cell persists after table re-selection"
  );
  // Invalid birthday rejected and reverted.
  await editMemoryCell(mem, ariaRowId, "生日", "2000-13-40");
  await waitExpr(mem, `!document.getElementById('memoryAlert').hidden && document.getElementById('memoryStatus').classList.contains('is-err')`, 8000, "invalid birthday rejected");
  includes(await getText(mem, "memoryStatus"), "生日", "validation error names column");
  eq(
    await mem.evaluate(
      `document.querySelector('#memoryForm .memory-record[data-row-id] .memory-cell-input[aria-label="生日"]').value`
    ),
    "",
    "invalid cell reverted to original"
  );
  // Add second row, unique conflict, cancel/confirm delete.
  await addMemoryDraft(mem, { 姓名: "Mika", 一句话介绍: "同学" }, "romance_targets");
  await waitExpr(mem, `document.querySelectorAll('#memoryForm .memory-record[data-row-id]').length === 2`, 5000, "second romance row added");
  const mikaRow = await mem.evaluate(`(() => {
    const row = Array.from(document.querySelectorAll('#memoryForm .memory-record[data-row-id]')).find((r) => r.querySelector('.memory-cell-input[aria-label="姓名"]').value === 'Mika');
    return row ? row.dataset.rowId : null;
  })()`);
  assert(mikaRow, "Mika row id found");
  await editMemoryCell(mem, Number(mikaRow), "姓名", "Aria");
  await waitExpr(mem, `document.getElementById('memoryStatus').classList.contains('is-err') && document.getElementById('memoryStatus').textContent.includes('已存在')`, 8000, "unique key conflict rejected");
  eq(
    await mem.evaluate(`document.querySelector('#memoryForm .memory-record[data-row-id="${mikaRow}"] .memory-cell-input[aria-label="姓名"]').value`),
    "Mika",
    "unique conflict reverted"
  );
  await mem.evaluate(`document.querySelector('#memoryForm .memory-record[data-row-id="${mikaRow}"] .memory-record-head .link-btn').click(); true`);
  await waitExpr(mem, `document.getElementById('confirmModal').hidden === false`, 4000, "memory delete confirm open");
  includes(await getText(mem, "confirmText"), "恋爱对象表", "delete confirm names table");
  await mem.evaluate("document.getElementById('confirmCancel').click(); true");
  await waitExpr(mem, `document.getElementById('confirmModal').hidden === true`, 4000, "memory delete cancelled");
  eq(await rowCount(mem), 2, "cancel delete keeps row");
  await mem.evaluate(`document.querySelector('#memoryForm .memory-record[data-row-id="${mikaRow}"] .memory-record-head .link-btn').click(); true`);
  await waitExpr(mem, `document.getElementById('confirmModal').hidden === false`, 4000, "memory delete confirm reopened");
  await mem.evaluate("document.getElementById('confirmOk').click(); true");
  await waitMemoryStatus(mem, "已删除", 8000, "memory row deleted");
  await waitExpr(mem, `document.querySelectorAll('#memoryForm .memory-record[data-row-id]').length === 1`, 5000, "only Aria row remains");
  // Rules modal.
  await click(mem, "memoryRulesBtn");
  await waitExpr(mem, `document.getElementById('rulesModal').hidden === false`, 4000, "memory rules modal open");
  const rulesInfo = await mem.evaluate(`({
    summary: document.getElementById('rulesSummary').textContent,
    columns: document.querySelectorAll('#rulesColumnsBody tr').length,
    columnsText: document.getElementById('rulesColumnsBody').textContent,
    text: document.getElementById('rulesText').textContent,
  })`);
  includes(rulesInfo.summary, "索引列", "rules summary shows index columns");
  includes(rulesInfo.summary, "关键词列", "rules summary shows keyword columns");
  assert(rulesInfo.columns > 0, "rules column constraints rows");
  includes(rulesInfo.columnsText, "YYYY-MM-DD", "rules column constraints show birthday format");
  includes(rulesInfo.text, "列定义", "full cleaned rules shown");
  assert(rulesInfo.text.length > 200, "full rules length");
  await click(mem, "rulesClose");
  await waitExpr(mem, `document.getElementById('rulesModal').hidden === true`, 4000, "rules modal closed");
  // Injection mode full persists to DB.
  await setMemoryInjection(mem, "full");
  await waitExpr(mem, `document.querySelector('#memoryTableList .memory-table-item[data-table-id="romance_targets"] .memory-table-item-mode').textContent.includes('整表注入')`, 5000, "sidebar mode updated to full");
  let settingsRows = await ctx.dbAll(
    "SELECT injection_mode FROM memory_table_settings WHERE session_id = ? AND table_id = 'romance_targets'",
    [mainId]
  );
  eq(settingsRows.length, 1, "romance injection setting stored");
  eq(settingsRows[0].injection_mode, "full", "romance injection_mode DB full");
  step("memory window: 10 tables, cell edit/add/delete/rules/injection", "validations + DB");

  // Add long chronicle row and set full injection (for budget compression test).
  await selectMemoryTable(mem, "chronicle");
  await waitExpr(mem, `document.querySelectorAll('#memoryForm .memory-record[data-row-id]').length === 0`, 4000, "chronicle initially empty");
  const longChronicle = "长".repeat(580) + "压缩测试标记";
  await addMemoryDraft(
    mem,
    {
      编码索引: "AM0001",
      时间跨度: "2026-01-01 10:00 ~ 2026-01-01 12:00",
      概览: "压缩测试纪要",
      纪要: longChronicle,
      重要对话: "保留关键对话",
    },
    "chronicle"
  );
  await waitExpr(mem, `document.querySelectorAll('#memoryForm .memory-record[data-row-id]').length === 1`, 5000, "chronicle row added");
  await setMemoryInjection(mem, "full");
  await waitExpr(mem, `document.querySelector('#memoryTableList .memory-table-item[data-table-id="chronicle"] .memory-table-item-mode').textContent.includes('整表注入')`, 5000, "chronicle mode updated to full");
  const chronicleRowsDb = await ctx.dbAll(
    "SELECT row_id, data FROM memory_rows WHERE session_id = ? AND table_id = 'chronicle'",
    [mainId]
  );
  eq(chronicleRowsDb.length, 1, "chronicle row persisted in DB");
  eq(JSON.parse(chronicleRowsDb[0].data)["编码索引"], "AM0001", "chronicle code persisted");
  step("chronicle long row added and full injection persisted", `row_id=${chronicleRowsDb[0].row_id}`);

  // Memory window reuse across sessions (same target, updated session data).
  await selectSession(main, secondId);
  await waitExpr(main, `document.getElementById('aiWorldbookChip').textContent === '无世界书'`, 4000, "second session active");
  await click(main, "aiMemoryBtn");
  await waitExpr(mem, `document.getElementById('memorySession').textContent.includes('第二线')`, 8000, "memory window switched to second session");
  const pageTargetsReuse = (await listTargets(app.cdpPort)).filter((t) => t.type === "page");
  eq(pageTargetsReuse.length, 2, "memory window reused (still 2 page targets)");
  await waitExpr(mem, `document.querySelectorAll('#memoryTableList .memory-table-item').length === 10`, 5000, "second session memory tables loaded");
  eq((await memoryListInfo(mem)).find((t) => t.id === "romance_targets").count, "0 行", "second session has empty memory tables");
  await selectSession(main, mainId);
  await waitExpr(main, `document.getElementById('aiWorldbookChip').textContent === '世界书：海边学园'`, 4000, "main session active again");
  await click(main, "aiMemoryBtn");
  await waitExpr(mem, `document.getElementById('memorySession').textContent.includes('主线剧情')`, 8000, "memory window switched back to main");
  await click(mem, "memoryRefreshBtn");
  await waitMemoryStatus(mem, "已刷新", 5000, "memory window refresh");
  await selectMemoryTable(mem, "chronicle");
  await waitExpr(mem, `document.querySelectorAll('#memoryForm .memory-record[data-row-id]').length === 1`, 5000, "main session chronicle row still loaded after reuse");
  step("memory window reused for session switch", "2 page targets, table data isolated");

  // ---- Injection mode affects next main request ----
  let logStart = fake.requests.length;
  await setChatInput(main, "注入测试：整表模式");
  await click(main, "aiSendBtn");
  await waitChatIdle(main, 10, 12000, "full injection send complete");
  let reqFull = mainRequests(fake, logStart).pop();
  includes(reqFull.system, "【记忆表内容】", "full injection adds 记忆表内容 section");
  includes(reqFull.system, "【恋爱对象表（romance_targets）· 整表】", "full injection includes romance table block");
  includes(reqFull.system, "转校生", "full injection includes Aria row content");
  includes(reqFull.system, "【纪要表（chronicle）· 整表】", "full injection includes chronicle block");
  includes(reqFull.system, "压缩测试标记", "full injection includes chronicle row content");
  // Switch romance to tool_only -> next request excludes it.
  await selectMemoryTable(mem, "romance_targets");
  await setMemoryInjection(mem, "tool_only");
  await waitExpr(mem, `document.querySelector('#memoryTableList .memory-table-item[data-table-id="romance_targets"] .memory-table-item-mode').textContent.includes('仅工具读取')`, 5000, "romance mode tool_only in sidebar");
  settingsRows = await ctx.dbAll(
    "SELECT injection_mode FROM memory_table_settings WHERE session_id = ? AND table_id = 'romance_targets'",
    [mainId]
  );
  eq(settingsRows[0].injection_mode, "tool_only", "romance injection_mode DB tool_only");
  logStart = fake.requests.length;
  await setChatInput(main, "注入测试：仅工具模式");
  await click(main, "aiSendBtn");
  await waitChatIdle(main, 12, 12000, "tool_only injection send complete");
  const reqToolOnly = mainRequests(fake, logStart).pop();
  assert(!reqToolOnly.system.includes("【恋爱对象表（romance_targets）· 整表】"), "tool_only excludes romance table block");
  assert(!reqToolOnly.system.includes("转校生"), "tool_only excludes Aria row content");
  includes(reqToolOnly.system, "【记忆表规则】", "table rules still injected in tool_only");
  // Restore full for persistence check after restart.
  await setMemoryInjection(mem, "full");
  await waitExpr(mem, `document.querySelector('#memoryTableList .memory-table-item[data-table-id="romance_targets"] .memory-table-item-mode').textContent.includes('整表注入')`, 5000, "romance mode restored full");
  step("injection mode persists and changes next main request", "full vs tool_only");

  // ---- Over-budget compression summary + still-over block + retry ----
  const usageBefore = await invokeTauri(main, "ai_context_usage", {
    sessionId: mainId,
    pendingInput: null,
  });
  const memInjectSegment = usageBefore.segments.find((s) => s.key === "memory_injection");
  assert(memInjectSegment && memInjectSegment.tokens > 300, `chronicle row adds tokens to injected memory: ${JSON.stringify(memInjectSegment)}`);
  const compressBudget = usageBefore.used - 80;
  assert(compressBudget > 0, `compression test budget positive: ${compressBudget}`);
  await openAiSettings(main);
  await switchAiSettingsTab(main, "context");
  await setField(main, "aiContextBudget", String(compressBudget));
  await click(main, "aiContextBudgetSaveBtn");
  await waitSavedHint(main, "aiContextBudgetSaved", 5000, "compression test budget saved");
  await closeAiSettings(main);
  await waitExpr(main, `document.getElementById('aiUsagePercent').dataset.tone === 'over'`, 4000, "usage bar shows over budget");
  const logBeforeCompress = fake.requests.length;
  await setChatInput(main, "触发压缩测试：请压缩记忆表");
  await click(main, "aiSendBtn");
  await waitExpr(main, `!document.getElementById('aiCompressionBar').hidden && document.getElementById('aiCompressionStatus').textContent.includes('正在压缩记忆表…（第 1/2 次）')`, 5000, "compression running status visible");
  await waitChatIdle(main, 14, 20000, "compression then main reply complete");
  await waitExpr(main, `document.getElementById('aiCompressionStatus').dataset.tone === 'ok' && document.getElementById('aiCompressionStatus').textContent.includes('第 1 次压缩完成')`, 5000, "compression summary shown");
  const compStatus = await getText(main, "aiCompressionStatus");
  includes(compStatus, "合并/删除 1 行", "compression summary merged rows");
  assert(!compStatus.includes("缩减 0 tokens"), `compression reduced tokens positive: ${compStatus}`);
  const compEntries = memRequests(fake, logBeforeCompress);
  assert(compEntries.some((e) => e.system.includes("独立记忆压缩模型")), "memory model received compression prompt");
  assert(compEntries.some((e) => e.tool_results.some((t) => t.includes("chron") || t.includes("chronicle"))), "compression table_delete tool executed");
  const mainAfterComp = mainRequests(fake, logBeforeCompress);
  assert(mainAfterComp.length === 1 && mainAfterComp[0].last_user.includes("触发压缩测试"), "main request sent after compression");
  const chronicleAfter = await ctx.dbAll(
    "SELECT row_id FROM memory_rows WHERE session_id = ? AND table_id = 'chronicle'",
    [mainId]
  );
  eq(chronicleAfter.length, 0, "compression deleted chronicle row from DB");
  const usageAfter = await invokeTauri(main, "ai_context_usage", { sessionId: mainId, pendingInput: null });
  assert(usageAfter.used < usageBefore.used, `compression reduced estimated usage (${usageBefore.used} -> ${usageAfter.used})`);
  step("over-budget compression reduces context and shows summary", `used ${usageBefore.used} -> ${usageAfter.used}`);

  // Still-over-budget blocks send after 2 attempts, keeps input, shows breakdown.
  await openAiSettings(main);
  await switchAiSettingsTab(main, "context");
  await setField(main, "aiContextBudget", "100");
  await click(main, "aiContextBudgetSaveBtn");
  await waitSavedHint(main, "aiContextBudgetSaved", 5000, "tiny budget saved");
  await closeAiSettings(main);
  const BLOCKED_TEXT = "预算仍超，不应发送的消息";
  await setChatInput(main, BLOCKED_TEXT);
  const memBeforeBlock = memRequests(fake).length;
  const mainBeforeBlock = mainRequests(fake).length;
  await click(main, "aiSendBtn");
  await waitExpr(main, `!document.getElementById('aiAlert').hidden && document.getElementById('aiError').textContent.includes('上下文超过预算，压缩 2 次后仍超出')`, 15000, "still-over-budget error shown");
  const blockedErr = await getText(main, "aiError");
  includes(blockedErr, "分段占用", "blocked error includes breakdown");
  includes(blockedErr, "本次未发送，输入已保留", "blocked error notes input kept");
  await waitExpr(main, `!document.querySelector('#aiMessages .ai-msg.is-streaming')`, 5000, "blocked send cleans streaming");
  const blockedUi = await main.evaluate(`({
    count: document.querySelectorAll('#aiMessages .ai-msg').length,
    input: document.getElementById('aiInput').value,
    alertHidden: document.getElementById('aiAlert').hidden,
    detailHidden: document.getElementById('aiUsageDetail').hidden,
    expanded: document.getElementById('aiUsageToggle').getAttribute('aria-expanded'),
    compText: document.getElementById('aiCompressionStatus').textContent,
    compTone: document.getElementById('aiCompressionStatus').dataset.tone,
  })`);
  eq(blockedUi.count, 10, "blocked send adds no messages");
  eq(blockedUi.input, BLOCKED_TEXT, "blocked send preserves input");
  eq(blockedUi.detailHidden, false, "usage breakdown auto-expanded when blocked");
  eq(blockedUi.expanded, "true", "usage toggle aria-expanded true");
  includes(blockedUi.compText, "压缩 2 次后仍超预算，已阻止发送", "compression status explains block");
  eq(blockedUi.compTone, "error", "compression status tone error");
  const memAfterBlock = memRequests(fake).length;
  const mainAfterBlock = mainRequests(fake).length;
  eq(mainAfterBlock, mainBeforeBlock, "blocked send made no main model request");
  assert(memAfterBlock - memBeforeBlock >= 2, `blocked send ran at least 2 compression requests (got ${memAfterBlock - memBeforeBlock})`);
  step("still-over-budget blocks send after 2 compressions", "input + breakdown preserved");

  // Retry after raising budget succeeds with preserved input.
  await openAiSettings(main);
  await switchAiSettingsTab(main, "context");
  await setField(main, "aiContextBudget", "500000");
  await click(main, "aiContextBudgetSaveBtn");
  await waitSavedHint(main, "aiContextBudgetSaved", 5000, "budget restored 500000");
  await closeAiSettings(main);
  await click(main, "aiSendBtn");
  await waitChatIdle(main, 16, 15000, "retry send after budget restore complete");
  await waitExpr(main, `document.getElementById('aiAlert').hidden === true && document.getElementById('aiInput').value === ''`, 5000, "alert cleared and input cleared after retry");
  await waitExpr(main, `document.getElementById('aiUsageNumbers').textContent.includes('/ 500,000 tokens')`, 5000, "usage bar back to 500000 budget");
  step("retry after adjusting budget sends preserved message", "count 16, alert cleared");

  // ---- Auto memory update (schedule 2/3): background status, waiting send, failure skip/retry ----
  await openAiSettings(main);
  await switchAiSettingsTab(main, "context");
  await setField(main, "aiMemoryIntervalLayers", "2");
  await setField(main, "aiMemoryRefLayers", "3");
  await click(main, "aiMemoryScheduleSaveBtn");
  await waitSavedHint(main, "aiMemoryScheduleSaved", 5000, "schedule 2/3 saved for auto tests");
  await closeAiSettings(main);
  await selectSession(main, secondId);
  await waitExpr(main, `document.getElementById('aiWorldbookChip').textContent === '无世界书'`, 4000, "second session active for auto tests");
  await waitExpr(main, `document.querySelectorAll('#aiMessages .ai-msg').length === 1 && document.querySelector('#aiMessages .ai-layer')?.textContent === '#0' && document.getElementById('aiMessages').textContent.includes('星海大学教学楼走廊')`, 5000, "second session shows built-in opening line at layer #0");
  const autoStartLog = fake.requests.length;

  await setChatInput(main, "自动整理第一句测试");
  await click(main, "aiSendBtn");
  await waitChatIdle(main, 3, 12000, "auto test first reply complete");
  await waitExpr(main, `document.getElementById('aiMemoryUpdateStatus').textContent.includes('正在整理记忆') && document.getElementById('aiMemoryUpdateStatus').dataset.tone === 'busy'`, 5000, "auto memory update running visible");
  assert((await main.evaluate("document.getElementById('aiMemoryUpdateBtn').disabled")) === true, "manual memory update disabled while auto running");
  await setChatInput(main, "等待整理时发送第二句");
  const waitingState = await main.evaluate(`({
    text: document.getElementById('aiMemoryUpdateStatus').textContent,
    tone: document.getElementById('aiMemoryUpdateStatus').dataset.tone,
    manualDisabled: document.getElementById('aiMemoryUpdateBtn').disabled,
    sendDisabled: document.getElementById('aiSendBtn').disabled,
  })`);
  includes(waitingState.text, "正在整理记忆", "memory update running keeps 正在整理记忆 status");
  eq(waitingState.tone, "busy", "memory update status tone busy");
  eq(waitingState.manualDisabled, true, "manual update disabled while waiting for memory");
  eq(waitingState.sendDisabled, true, "send disabled while memory update is running");
  await waitExpr(main, `document.getElementById('aiMemoryUpdateStatus').dataset.tone === 'ok' && document.getElementById('aiMemoryUpdateStatus').textContent.includes('记忆表更新成功')`, 15000, "auto memory update success before second send");
  await waitExpr(main, `document.getElementById('aiSendBtn').disabled === false`, 5000, "send enabled after memory update");
  await click(main, "aiSendBtn");
  await waitChatIdle(main, 5, 20000, "second reply completes after memory update");
  await waitExpr(main, `document.getElementById('aiMemoryUpdateStatus').dataset.tone === 'ok' && document.getElementById('aiMemoryUpdateStatus').textContent.includes('记忆表更新成功')`, 15000, "auto memory update success after second reply");
  let kinds = fake.requests.slice(autoStartLog).map((r) => r.kind);
  eq(kinds.join(","), "main,mem,main,mem", "auto update background request order");
  step("auto memory update runs in background and blocks send until done", kinds.join(","));

  // Forced failure -> retry/skip buttons, blocked send preserves input, skip continues.
  await setChatInput(main, "FAILMEM 触发记忆失败");
  await click(main, "aiSendBtn");
  await waitChatIdle(main, 7, 15000, "third reply before memory failure");
  await waitExpr(main, `document.getElementById('aiMemoryUpdateStatus').dataset.tone === 'error' && document.getElementById('aiMemoryUpdateStatus').textContent.includes('记忆整理失败')`, 10000, "auto memory failure shown");
  await waitExpr(main, `!document.getElementById('aiMemoryRetryBtn').hidden && document.getElementById('aiMemoryRetryBtn').textContent === '重试更新' && !document.getElementById('aiMemorySkipBtn').hidden && document.getElementById('aiMemorySkipBtn').textContent === '跳过并继续发送'`, 5000, "retry and skip buttons visible");
  const SKIP_TEXT = "失败后继续发送的消息";
  await setChatInput(main, SKIP_TEXT);
  await click(main, "aiSendBtn");
  await waitExpr(main, `!document.getElementById('aiAlert').hidden && document.getElementById('aiError').textContent.includes('记忆整理失败')`, 8000, "blocked send shows memory failure");
  const blockedSkipUi = await main.evaluate(`({
    count: document.querySelectorAll('#aiMessages .ai-msg').length,
    input: document.getElementById('aiInput').value,
    streaming: Boolean(document.querySelector('#aiMessages .ai-msg.is-streaming')),
    retryHidden: document.getElementById('aiMemoryRetryBtn').hidden,
    skipHidden: document.getElementById('aiMemorySkipBtn').hidden,
  })`);
  eq(blockedSkipUi.count, 7, "blocked send adds no messages on memory failure");
  eq(blockedSkipUi.input, SKIP_TEXT, "blocked memory failure preserves input");
  assert(!blockedSkipUi.streaming && !blockedSkipUi.retryHidden && !blockedSkipUi.skipHidden, "memory failure retains retry/skip");
  await click(main, "aiMemorySkipBtn");
  await waitChatIdle(main, 9, 20000, "skip continues sending preserved message");
  await waitExpr(main, `document.getElementById('aiInput').value === ''`, 5000, "input cleared after skip flow");
  await waitExpr(main, `document.getElementById('aiMemoryUpdateStatus').dataset.tone === 'ok' && document.getElementById('aiMemoryUpdateStatus').textContent.includes('记忆表更新成功')`, 15000, "post-skip auto memory update succeeds");
  kinds = fake.requests.slice(autoStartLog).map((r) => r.kind);
  eq(kinds.join(","), "main,mem,main,mem,main,mem,main,mem", "skip flow request order");
  step("memory failure skip continues sending", "input preserved, request order verified");

  // Second forced failure -> retry succeeds, input preserved, resend works.
  await setChatInput(main, "FAILMEM2 再次触发失败");
  await click(main, "aiSendBtn");
  await waitChatIdle(main, 11, 15000, "fourth reply before second memory failure");
  await waitExpr(main, `document.getElementById('aiMemoryUpdateStatus').dataset.tone === 'error' && document.getElementById('aiMemoryUpdateStatus').textContent.includes('记忆整理失败')`, 10000, "second memory failure shown");
  const RETRY_TEXT = "重试后继续发送的消息";
  await setChatInput(main, RETRY_TEXT);
  await click(main, "aiSendBtn");
  await waitExpr(main, `!document.getElementById('aiAlert').hidden && document.getElementById('aiError').textContent.includes('记忆整理失败') && document.getElementById('aiInput').value === ${JSON.stringify(RETRY_TEXT)}`, 8000, "blocked send before retry preserves input");
  await click(main, "aiMemoryRetryBtn");
  await waitExpr(main, `document.getElementById('aiMemoryUpdateStatus').dataset.tone === 'ok' && document.getElementById('aiMemoryUpdateStatus').textContent.includes('记忆表更新成功') && document.getElementById('aiMemoryRetryBtn').hidden`, 12000, "retry memory update succeeded");
  const afterRetry = await main.evaluate(`({ input: document.getElementById('aiInput').value, count: document.querySelectorAll('#aiMessages .ai-msg').length })`);
  eq(afterRetry.input, RETRY_TEXT, "retry preserves typed message");
  eq(afterRetry.count, 10, "retry alone does not send/drop messages");
  await click(main, "aiSendBtn");
  await waitChatIdle(main, 13, 20000, "resend after retry completes");
  await waitExpr(main, `document.getElementById('aiInput').value === ''`, 5000, "input cleared after retry resend");
  await waitExpr(main, `document.getElementById('aiMemoryUpdateStatus').dataset.tone === 'ok' && document.getElementById('aiMemoryUpdateStatus').textContent.includes('记忆表更新成功')`, 15000, "post-retry auto update succeeds");
  kinds = fake.requests.slice(autoStartLog).map((r) => r.kind);
  eq(kinds.join(","), "main,mem,main,mem,main,mem,main,mem,main,mem,mem,main,mem", "retry flow request order");
  const autoDbState = await ctx.dbAll(
    "SELECT state, processed_layers, skipped_count FROM memory_schedule_state WHERE session_id = ?",
    [secondId]
  );
  eq(autoDbState[0].state, "idle", "second session schedule idle after auto tests");
  eq(autoDbState[0].processed_layers, 12, "second session processed layers 12");
  eq(autoDbState[0].skipped_count, 1, "second session skipped count 1");
  const secondMsgRows = await ctx.dbAll("SELECT COUNT(*) AS n FROM messages WHERE session_id = ?", [secondId]);
  eq(Number(secondMsgRows[0].n), 13, "second session persisted 13 messages");
  step("memory failure retry succeeds and resend works", "12 messages, skipped=1, idle");

  // Final main-session send to flush auto memory and leave schedule idle before restart.
  await selectSession(main, mainId);
  await waitExpr(main, `document.getElementById('aiMessages') && !document.getElementById('aiChat').hidden`, 4000, "main session active for final message");
  await waitExpr(main, `document.querySelectorAll('#aiMessages .ai-msg').length === 10 && !document.querySelector('#aiMessages .ai-msg.is-streaming')`, 6000, "main session recent messages loaded");
  await setChatInput(main, "收尾消息：确认自动整理完成");
  await click(main, "aiSendBtn");
  await waitChatIdle(main, 18, 15000, "final main reply complete");
  const finalSchedule = await waitUntil(async () => {
    const state = await invokeTauri(main, "ai_memory_state", { sessionId: mainId });
    return state && state.state === "idle" && state.processed_layers === 18 ? state : null;
  }, 15000, "final main auto memory flush");
  eq(finalSchedule.state, "idle", "main session schedule idle at end of phase2");
  eq(finalSchedule.processed_layers, 18, "main session processed layers 18");
  step("final main auto memory flush", "idle, processed 18");

  // ---- Closing the memory window must not stop controller/BLE/sound/service ----
  const serviceBeforeMemClose = await invokeTauri(main, "set_service", {
    enabled: true,
    port: servicePort,
    apiKey: serviceKey,
  });
  assert(
    serviceBeforeMemClose.service.enabled === true,
    "service started before closing memory window"
  );
  const statusBeforeMemClose = await httpCall(servicePort, "GET", "/status", {
    key: serviceKey,
  });
  eq(statusBeforeMemClose.status, 503, "service alive (readable BLE 503) before closing memory window");
  includes(statusBeforeMemClose.json?.error, "设备未连接", "service status error readable before memory close");
  const memTarget = (await listTargets(app.cdpPort)).find(
    (t) => String(t.url || "").includes("memory") || String(t.title || "").includes("记忆表")
  );
  assert(memTarget?.id, "memory target found before close");
  await closePageTarget(app.cdpPort, mem, memTarget.id);
  mem.close();
  await waitUntil(
    async () => (await listTargets(app.cdpPort)).filter((t) => t.type === "page").length === 1,
    6000,
    "memory window closed"
  );
  await main.evaluate("window.dispatchEvent(new Event('focus'))");
  await waitExpr(
    main,
    `document.getElementById('aiHudContext').textContent.includes('星海商圈-陶艺店') && document.getElementById('aiHudContext').textContent.includes('2026-02-03 09:00 周二')`,
    5000,
    "collapsed HUD shows global data location and time"
  );
  const stateAfterMemClose = await getStateViaTauri(main);
  assert(
    stateAfterMemClose.service.enabled === true,
    "controller service stays enabled after memory window close"
  );
  const statusAfterMemClose = await httpCall(servicePort, "GET", "/status", {
    key: serviceKey,
  });
  eq(statusAfterMemClose.status, 503, "service still responds after memory window close");
  includes(statusAfterMemClose.json?.error, "设备未连接", "service status error readable after memory close");
  const sensAfterMemClose = await invokeTauri(main, "set_sensitivity", { value: 45 });
  assert(typeof sensAfterMemClose === "number", "main controller controls respond after memory window close");
  await invokeTauri(main, "set_sensitivity", { value: 50 });
  await invokeTauri(main, "set_service", {
    enabled: false,
    port: servicePort,
    apiKey: serviceKey,
  });
  await waitUntil(async () => !(await canConnect(servicePort)), 5000, "service stopped after memory close regression");
  step("closing memory window keeps controller/service alive", "service /status reachable after memory close");

  assert(main.errors.length === 0, `phase2 main console/page errors: ${JSON.stringify(main.errors)}`);
  assert(mem.errors.length === 0, `phase2 memory console/page errors: ${JSON.stringify(mem.errors)}`);
  step("phase 2 complete: no console/page errors", "main=0, memory=0");
  return { mainMessages: 18, secondMessages: 13, secondLayers: 12, mainId, secondId };
}

// ---------------------------------------------------------------------------
// Phase 3: final restart verifies messages, memory rows/cells/modes persisted,
// service off, config final state; then checks DB and cleans up.
// ---------------------------------------------------------------------------

async function runPhase3(ctx, ids, expected) {
  const { app, fake, dataDir, configPath, servicePort, serviceKey } = ctx;
  const main = app.main;
  const { mainId, secondId } = ids;

  assert(!(await canConnect(servicePort)), "service port closed after second restart");
  const cfg = readJsonFile(configPath);
  eq(cfg.ai.providers.length, 2, "final config provider count");
  eq(cfg.ai.providers[0].name, "主供应商", "final config main provider name");
  eq(cfg.ai.providers[0].base_url, ctx.mainBaseUrl, "final config main provider base_url");
  eq(cfg.ai.providers[0].api_key, "", "final config main provider key kept out of plaintext");
  eq(cfg.ai.providers[1].name, "记忆供应商", "final config memory provider name");
  eq(cfg.ai.providers[1].base_url, ctx.memBaseUrl, "final config memory provider base_url");
  eq(cfg.ai.providers[1].api_key, "", "final config memory provider key kept out of plaintext");
  eq(cfg.ai.models.length, 2, "final config model count");
  const modelName = (id) => cfg.ai.models.find((model) => model.id === id)?.model;
  eq(modelName(cfg.ai.roles.chat.model_id), "main-model", "final config chat role model");
  eq(modelName(cfg.ai.roles.memory.model_id), "memory-model", "final config memory role model");
  eq(modelName(cfg.ai.roles.assist.model_id), "main-model", "final config assist role model");
  eq(cfg.ai.roles.chat.reasoning_effort, "high", "final config chat effort");
  eq(cfg.ai.roles.memory.reasoning_effort, "none", "final config memory effort");
  eq(cfg.ai.roles.assist.reasoning_effort, "low", "final config assist effort");
  eq(cfg.ai.skill, ctx.customSkill, "final config custom skill");
  assert(cfg.ai.context_budget === 500000, "final config budget 500000");
  assert(cfg.ai.auto_interval_layers === 2 && cfg.ai.auto_ref_layers === 3, "final config schedule 2/3");
  eq(cfg.port, servicePort, "final config service port");
  eq(cfg.api_key, "", "final config service key kept out of plaintext");
  assert(cfg.enabled === undefined, "final config has no persisted switch");

  await openTab(main, "tab-service");
  await waitExpr(
    main,
    `document.getElementById('servicePort').value === ${JSON.stringify(String(servicePort))} && document.getElementById('serviceKey').value === ${JSON.stringify(serviceKey)}`,
    8000,
    "service fields restored after final restart"
  );
  const serviceFinal = await main.evaluate(`({
    enabled: document.getElementById('serviceToggle').checked,
    liveHidden: document.getElementById('serviceLive').hidden,
    port: document.getElementById('servicePort').value,
    key: document.getElementById('serviceKey').value,
  })`);
  assert(serviceFinal.enabled === false && serviceFinal.liveHidden === true, "service off after final restart");
  eq(serviceFinal.port, String(servicePort), "service port field restored after final restart");
  eq(serviceFinal.key, serviceKey, "service key field restored after final restart");

  await openTab(main, "tab-ai");
  await waitExpr(main, `document.getElementById('aiSessionSelect').options.length === 2 && !document.getElementById('aiSessionSelect').disabled`, 8000, "sessions loaded after final restart");
  const optionTexts = await main.evaluate(
    "Array.from(document.getElementById('aiSessionSelect').options).map((o) => o.textContent)"
  );
  assert(optionTexts.includes("主线剧情") && optionTexts.includes("第二线"), `session names persisted: ${optionTexts}`);
  await selectSession(main, mainId);
  await waitExpr(main, `document.getElementById('aiWorldbookChip').textContent === '世界书：海边学园'`, 5000, "worldbook persisted on main session");
  eq(await getText(main, "aiPersonaChip"), "人设：女仆小春", "persona persisted on main session");
  await waitExpr(main, `document.querySelectorAll('#aiMessages .ai-msg').length === 10 && !document.querySelector('#aiMessages .ai-msg.is-streaming')`, 8000, "main session messages persisted");
  const persistedLast = await main.evaluate(
    "document.querySelector('#aiMessages .ai-msg:last-child .ai-bubble').textContent"
  );
  includes(persistedLast, "原始 HTML", "last assistant reply persisted");
  await waitExpr(main, `!document.getElementById('aiUsage').hidden && document.getElementById('aiUsageNumbers').textContent.includes('/ 500,000 tokens')`, 10000, "usage bar works after restart");

  // Memory table window after restart: rows and injection modes persisted.
  await click(main, "aiMemoryBtn");
  const memOpen = await openMemoryTarget(app.cdpPort);
  const mem = memOpen.target;
  await waitExpr(mem, `window.__TAURI__ && document.querySelectorAll('#memoryTableList .memory-table-item').length === 10`, 15000, "memory window tables loaded after restart");
  const info = await memoryListInfo(mem);
  eq(info.find((t) => t.id === "romance_targets").count, "1 行", "romance row persisted after restart");
  eq(info.find((t) => t.id === "romance_targets").mode, "整表注入", "romance injection mode persisted after restart");
  eq(info.find((t) => t.id === "chronicle").count, "0 行", "chronicle row deleted by compression persisted");
  await selectMemoryTable(mem, "romance_targets");
  await waitExpr(mem, `document.querySelectorAll('#memoryForm .memory-record[data-row-id]').length === 1`, 5000, "romance row rendered after restart");
  eq(
    await mem.evaluate(
      `Array.from(document.querySelectorAll('#memoryForm .memory-record[data-row-id] .memory-cell-input')).find((el) => el.getAttribute('aria-label') === '最近亲密互动').value`
    ),
    "一起看电影",
    "edited memory cell persisted after restart"
  );
  eq(
    await mem.evaluate(
      `Array.from(document.querySelectorAll('#memoryForm .memory-record[data-row-id] .memory-cell-input')).find((el) => el.getAttribute('aria-label') === '姓名').value`
    ),
    "Aria",
    "Aria row persisted after restart"
  );
  step("final restart: messages, memory rows/cells/modes and config persisted", `main=${expected.mainMessages} msgs`);

  assert(main.errors.length === 0, `phase3 main console/page errors: ${JSON.stringify(main.errors)}`);
  assert(mem.errors.length === 0, `phase3 memory console/page errors: ${JSON.stringify(mem.errors)}`);
  step("phase 3 complete: no console/page errors", "main=0, memory=0");

  // DB checks while app still running (read-only queries).
  const db = ctx.dbAll;
  const sessionRows = await db("SELECT id, name FROM sessions ORDER BY id");
  eq(sessionRows.length, 2, "DB 2 sessions after final restart");
  eq(sessionRows.find((r) => r.id === mainId).name, "主线剧情", "DB main session name");
  eq(sessionRows.find((r) => r.id === secondId).name, "第二线", "DB second session name");
  eq(Number((await db("SELECT COUNT(*) AS n FROM personas"))[0].n), 2, "DB 2 personas (built-in + created)");
  eq(Number((await db("SELECT COUNT(*) AS n FROM user_cards"))[0].n), 1, "DB 1 user card");
  eq(Number((await db("SELECT COUNT(*) AS n FROM worldbooks"))[0].n), 1, "DB 1 worldbook");
  eq(
    Number((await db("SELECT COUNT(*) AS n FROM messages WHERE session_id = ?", [mainId]))[0].n),
    expected.mainMessages,
    "DB main messages count"
  );
  eq(
    Number((await db("SELECT COUNT(*) AS n FROM messages WHERE session_id = ?", [secondId]))[0].n),
    expected.secondMessages,
    "DB second messages count"
  );
  const romance = await db(
    "SELECT data FROM memory_rows WHERE session_id = ? AND table_id = 'romance_targets'",
    [mainId]
  );
  eq(romance.length, 1, "DB 1 romance row");
  const aria = JSON.parse(romance[0].data);
  eq(aria["姓名"], "Aria", "DB Aria name");
  eq(aria["最近亲密互动"], "一起看电影", "DB Aria edited interaction");
  eq((await db("SELECT COUNT(*) AS n FROM memory_rows WHERE session_id = ? AND table_id = 'chronicle'", [mainId]))[0].n, 0, "DB chronicle rows removed by compression");
  const modeRows = await db(
    "SELECT table_id, injection_mode FROM memory_table_settings WHERE session_id = ? ORDER BY table_id",
    [mainId]
  );
  const modes = Object.fromEntries(modeRows.map((r) => [r.table_id, r.injection_mode]));
  eq(modes.romance_targets, "full", "DB romance mode full persisted");
  eq(modes.chronicle, "full", "DB chronicle mode full persisted");
  const schedules = await db(
    "SELECT session_id, state, processed_layers, skipped_count FROM memory_schedule_state ORDER BY session_id"
  );
  const mainSchedule = schedules.find((s) => s.session_id === mainId);
  const secondSchedule = schedules.find((s) => s.session_id === secondId);
  eq(mainSchedule.state, "idle", "DB main schedule idle");
  eq(mainSchedule.processed_layers, expected.mainMessages, "DB main processed layers");
  eq(secondSchedule.state, "idle", "DB second schedule idle");
  eq(secondSchedule.processed_layers, expected.secondLayers, "DB second processed layers");
  eq(secondSchedule.skipped_count, 1, "DB second skipped count");
  step("DB persistence checks", "sessions/personas/worldbooks/messages/memory/schedule");
}

// ---------------------------------------------------------------------------
// Main orchestration
// ---------------------------------------------------------------------------

async function main() {
  if (!fs.existsSync(EXE_PATH)) {
    throw new Error(
      `release EXE not found: ${EXE_PATH}. Build with "cargo build --release" or pass --exe <path>.`
    );
  }
  const exeDir = path.dirname(EXE_PATH);
  const beforeExeDir = dirSnapshot(exeDir);
  const tempRoot = fs.mkdtempSync(path.join(os.tmpdir(), "tfrock-smoke-"));
  const dataDir = path.join(tempRoot, "data");
  fs.mkdirSync(dataDir, { recursive: true });
  const configPath = path.join(dataDir, "config.json");
  const dbPath = path.join(dataDir, "ai.db");
  fs.writeFileSync(
    configPath,
    JSON.stringify({
      device: { address: "00:00:00:00:00:00", name: "TF-ROCK", kind: "tfrock" },
    })
  );
  const servicePort = await freePort();
  const serviceKey = "smoke-service-key-123456";
  const customSkill = "CUSTOM-SKILL-MARKER：仅在 SMOKE 测试剧情需要时使用控制工具。";
  const customSystem = "CUSTOM-SYSTEM-MARKER：保持角色扮演并调整文风。";

  let fake = null;
  const apps = [];
  let ok = false;
  let failure = null;

  const dbAll = async (sql, params = []) => {
    const deadline = Date.now() + 5000;
    let lastErr = null;
    while (Date.now() < deadline) {
      let db = null;
      try {
        db = new DatabaseSync(dbPath);
        const rows = db.prepare(sql).all(...params);
        return rows;
      } catch (err) {
        lastErr = err;
        await sleep(80);
      } finally {
        try {
          db?.close();
        } catch {
          // ignore
        }
      }
    }
    throw new Error(`DB query failed: ${sql}: ${lastErr?.message}`);
  };

  try {
    fake = await startFakeOpenAI();
    const mainBaseUrl = `http://127.0.0.1:${fake.port}/main/v1`;
    const memBaseUrl = `http://127.0.0.1:${fake.port}/mem/v1`;
    const ctxBase = {
      fake,
      tempRoot,
      dataDir,
      configPath,
      dbPath,
      mainBaseUrl,
      memBaseUrl,
      servicePort,
      serviceKey,
      customSkill,
      customSystem,
      dbAll,
    };

    console.log(`EXE: ${EXE_PATH}`);
    console.log(`TEMP DATA DIR: ${dataDir}`);
    console.log(`FAKE OPENAI: http://127.0.0.1:${fake.port} (main ${mainBaseUrl}, memory ${memBaseUrl})`);

    // ---- Phase 1 ----
    let app = new AppInstance({ tempRoot, dataDir, phase: "p1", exePath: EXE_PATH });
    apps.push(app);
    await app.start();
    // Make sure ours is really the main page target and app is loaded.
    await waitExpr(app.main, "document.getElementById('tab-control') && document.getElementById('statusPill')", 15000, "phase1 app ready");
    const ids = await runPhase1({ ...ctxBase, app });
    await app.stop();

    // ---- Phase 2 ----
    app = new AppInstance({ tempRoot, dataDir, phase: "p2", exePath: EXE_PATH });
    apps.push(app);
    await app.start();
    await waitExpr(app.main, "document.getElementById('tab-control') && document.getElementById('statusPill')", 15000, "phase2 app ready");
    const expected = await runPhase2({ ...ctxBase, app }, ids);
    await app.stop();

    // ---- Phase 3 ----
    app = new AppInstance({ tempRoot, dataDir, phase: "p3", exePath: EXE_PATH });
    apps.push(app);
    await app.start();
    await waitExpr(app.main, "document.getElementById('tab-control') && document.getElementById('statusPill')", 15000, "phase3 app ready");
    await runPhase3({ ...ctxBase, app }, ids, expected);
    await app.stop();

    // Exe directory must not have been touched by the isolated data dir.
    const afterExeDir = dirSnapshot(exeDir);
    eq(
      afterExeDir.join("|"),
      beforeExeDir.join("|"),
      "release EXE directory untouched (no config.json/ai.db created beside EXE)"
    );
    assert(!fs.existsSync(path.join(exeDir, "config.json")) || beforeExeDir.includes("f:config.json"), "no new config.json beside EXE");
    assert(!fs.existsSync(path.join(exeDir, "ai.db")) || beforeExeDir.includes("f:ai.db"), "no new ai.db beside EXE");

    ok = true;
    console.log(`SMOKE_AI_OK (${steps.length} steps)`);
  } catch (err) {
    failure = err;
    console.error(`\nSMOKE FAILED: ${err?.stack || err}`);
    if (fake) {
      const recent = fake.requests.slice(-25).map((r) => ({
        seq: r.seq,
        kind: r.kind,
        path: r.path,
        last_user: String(r.last_user || "").slice(0, 120),
        tools: r.tools,
        tool_results: (r.tool_results || []).map((t) => String(t).slice(0, 160)),
      }));
      console.error("--- recent fake requests ---");
      console.error(JSON.stringify(recent, null, 2));
      for (const app of apps) {
        if (app.main?.errors?.length) {
          console.error(`--- ${app.phase} main console/page errors ---`);
          console.error(JSON.stringify(app.main.errors, null, 2));
        }
      }
    }
    console.error(`--- completed steps (${steps.length}) ---`);
    for (const s of steps) console.error(`  ${s.name}${s.detail ? ` — ${s.detail}` : ""}`);
  } finally {
    for (const app of apps) {
      try {
        await app.stop();
      } catch {
        // ignore
      }
    }
    // Close any memory CDP targets explicitly before killing fake server.
    if (fake) {
      try {
        await fake.close();
      } catch {
        // ignore
      }
    }
    if (!KEEP_TEMP) {
      try {
        fs.rmSync(tempRoot, { recursive: true, force: true, maxRetries: 10, retryDelay: 200 });
      } catch (err) {
        console.error(`WARN: could not remove temp dir ${tempRoot}: ${err}`);
      }
    } else {
      console.log(`Kept temp data dir: ${tempRoot}`);
    }
  }
  process.exit(ok ? 0 : 1);
}

main().catch((err) => {
  console.error(err?.stack || err);
  process.exit(1);
});
