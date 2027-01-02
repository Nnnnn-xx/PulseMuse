// In-page floating dashboard: the collapsed plugin icon expands into the live
// strength, remaining time and scrolling vibration curve. Settings stay in the
// popup; this script only reads chrome.storage and sends simulate/stop actions.
(() => {
  const HOST_ID = "pulsemuse-duolingo-overlay";
  if (document.getElementById(HOST_ID)) return;

  const SAMPLE_MS = 100;
  const WINDOW_MS = 30000;
  const MESSAGE_MS = 4000;
  const POLL_MS = 3000;
  const STORAGE_KEYS = ["config", "state", "runtime"];

  const STYLE = `
:host {
  color-scheme: light dark;
  --bg: #ffffff;
  --surface: #ffffff;
  --surface2: #f6f4f7;
  --surface3: #ece8ef;
  --border: #ebe6ee;
  --fg: #151217;
  --muted: #6f6878;
  --accent: #b51f55;
  --accent-soft: rgba(181, 31, 85, 0.08);
  --accent-border: rgba(181, 31, 85, 0.28);
  --err: #c0392b;
  --ok: #2e7d5b;
  --glow: rgba(181, 31, 85, 0.28);
  --wave-line: #b51f55;
  --wave-muted: rgba(111, 104, 120, 0.45);
  --wave-grid: rgba(181, 31, 85, 0.1);
  --wave-bg: #ffffff;
  font: 13px/1.45 "Segoe UI Variable Text", "Microsoft YaHei UI", system-ui, -apple-system, sans-serif;
}
@media (prefers-color-scheme: dark) {
  :host {
    --bg: #0b0a0d;
    --surface: #141217;
    --surface2: #1c1920;
    --surface3: #26222c;
    --border: #2b2632;
    --fg: #f6f2f8;
    --muted: #a79fb0;
    --accent: #d59cb5;
    --accent-soft: rgba(213, 156, 181, 0.16);
    --accent-border: rgba(213, 156, 181, 0.4);
    --err: #ff6b6b;
    --ok: #7fd1a8;
    --glow: rgba(213, 156, 181, 0.42);
    --wave-line: #d59cb5;
    --wave-muted: rgba(167, 159, 176, 0.45);
    --wave-grid: rgba(213, 156, 181, 0.12);
    --wave-bg: #141217;
  }
}
*,
*::before,
*::after {
  box-sizing: border-box;
}
.wrap {
  display: flex;
  flex-direction: column;
  align-items: flex-end;
  gap: 10px;
}
.wrap[data-open="true"] .fab {
  display: none;
}
.fab {
  position: relative;
  width: 48px;
  height: 48px;
  padding: 0;
  border: 0;
  border-radius: 14px;
  background: transparent;
  cursor: pointer;
  touch-action: none;
  transition: transform 0.15s ease;
}
.fab.dragging {
  cursor: grabbing;
  transform: none;
}
.fab:hover {
  transform: translateY(-2px);
}
.fab:focus-visible {
  outline: 2px solid var(--accent);
  outline-offset: 3px;
}
.fab .icon {
  display: block;
  width: 48px;
  height: 48px;
  border-radius: 14px;
  box-shadow: 0 4px 14px rgba(0, 0, 0, 0.22);
}
.fab::after {
  content: "";
  position: absolute;
  inset: -5px;
  border-radius: 18px;
  border: 2px solid var(--accent);
  box-shadow: 0 0 14px var(--glow);
  opacity: 0;
  transform: scale(0.9);
  transition:
    opacity 0.2s,
    transform 0.2s;
  pointer-events: none;
}
.fab.active::after {
  opacity: 1;
  transform: scale(1);
}
.panel {
  width: 300px;
  padding: 12px 14px;
  display: flex;
  flex-direction: column;
  gap: 10px;
  background: var(--surface);
  color: var(--fg);
  border: 1px solid var(--border);
  border-radius: 18px;
  box-shadow:
    0 1px 2px rgba(21, 18, 23, 0.06),
    0 10px 30px rgba(21, 18, 23, 0.18);
}
.panel[hidden] {
  display: none;
}
.top {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 10px;
  cursor: grab;
  touch-action: none;
  user-select: none;
}
.top.dragging {
  cursor: grabbing;
}
.brand {
  display: flex;
  align-items: center;
  gap: 9px;
  min-width: 0;
}
.brand .icon {
  width: 28px;
  height: 28px;
  border-radius: 9px;
  flex: none;
}
.brand h1 {
  margin: 0;
  font-size: 14px;
  font-weight: 600;
}
.sub {
  margin: 0;
  font-size: 10.5px;
  color: var(--muted);
}
.collapse {
  width: 26px;
  height: 26px;
  padding: 0;
  display: grid;
  place-items: center;
  border: 1px solid var(--border);
  border-radius: 999px;
  background: var(--surface2);
  color: var(--muted);
  cursor: pointer;
  flex: none;
}
.collapse:hover {
  background: var(--surface3);
  color: var(--fg);
}
.collapse:focus-visible {
  outline: 2px solid var(--accent);
  outline-offset: 2px;
}
.collapse svg {
  display: block;
  width: 14px;
  height: 14px;
}
 .device-bar {
   display: flex;
   align-items: center;
   gap: 8px;
   padding: 6px 12px;
   border-radius: 999px;
   background: var(--surface2);
   border: 1px solid var(--border);
   font-size: 11.5px;
   color: var(--muted);
   line-height: 1.35;
 }
 .device-bar .status-dot {
   width: 8px;
   height: 8px;
   border-radius: 50%;
   background: var(--muted);
   flex: none;
 }
 .device-bar.ok {
   color: var(--ok);
   border-color: rgba(46, 125, 91, 0.28);
   background: rgba(46, 125, 91, 0.06);
 }
 .device-bar.ok .status-dot {
   background: var(--ok);
   box-shadow: 0 0 6px rgba(46, 125, 91, 0.45);
 }
 .device-bar.err {
   color: var(--err);
   border-color: rgba(192, 57, 43, 0.28);
   background: rgba(192, 57, 43, 0.06);
 }
 .device-bar.err .status-dot {
   background: var(--err);
 }
 .hud {
   display: flex;
   flex-direction: column;
   gap: 8px;
 }
.hud-row {
  display: flex;
  align-items: flex-end;
  gap: 22px;
}
.metric {
  display: flex;
  flex-direction: column;
  gap: 2px;
}
.label {
  font-size: 11px;
  color: var(--muted);
}
.value {
  font-size: 32px;
  line-height: 1.05;
  font-weight: 500;
}
.value.small {
  font-size: 20px;
  padding-bottom: 4px;
}
.serif {
  font-family: Georgia, "Noto Serif SC", serif;
  font-variant-numeric: tabular-nums;
}
.wave {
  display: block;
  width: 100%;
  height: 92px;
}
.actions {
  display: flex;
  gap: 8px;
}
.btn {
  border-radius: 999px;
  padding: 5px 12px;
  font: inherit;
  font-size: 12px;
  font-weight: 500;
  cursor: pointer;
  border: 1px solid transparent;
  transition:
    background 0.12s,
    border-color 0.12s;
}
.btn:focus-visible {
  outline: none;
  box-shadow: 0 0 0 3px var(--accent-soft);
  border-color: var(--accent-border);
}
.btn.ghost {
  background: var(--surface2);
  border-color: var(--border);
  color: var(--fg);
}
.btn.ghost:hover {
  background: var(--surface3);
}
.btn.danger {
  background: transparent;
  border-color: var(--border);
  color: var(--err);
}
.btn.danger:hover {
  border-color: var(--err);
  background: rgba(192, 57, 43, 0.06);
}
.hint {
  margin: 0;
  font-size: 11px;
  color: var(--muted);
  min-height: 16px;
}
.hint.error {
  color: var(--err);
}
.hint.ok {
  color: var(--ok);
}
`;

  const TEMPLATE = `
<div class="wrap" data-open="false">
  <section class="panel" aria-label="多邻国激励仪表盘" hidden>
    <header class="top">
      <div class="brand">
        <img class="icon" alt="" />
        <div>
          <h1>多邻国激励</h1>
          <p class="sub">PulseMuse 震动联动</p>
        </div>
      </div>
      <button type="button" class="collapse" aria-label="收起悬浮窗" title="收起">
        <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
          <path d="M6 9l6 6 6-6" />
        </svg>
      </button>
     </header>
     <div class="device-bar wait" data-el="deviceBar">
       <span class="status-dot" aria-hidden="true"></span>
       <span data-el="deviceText">设备状态：检测中…</span>
     </div>
     <section class="hud">
      <div class="hud-row">
        <div class="metric">
          <span class="label">当前强度</span>
          <span class="value serif" data-el="strength">0</span>
        </div>
        <div class="metric">
          <span class="label">剩余时长</span>
          <span class="value serif small" data-el="duration">0.0s</span>
        </div>
      </div>
      <canvas class="wave" aria-label="震动波形"></canvas>
    </section>
    <div class="actions">
      <button type="button" class="btn ghost" data-act="simulate">模拟答对</button>
      <button type="button" class="btn danger" data-act="stop">急停</button>
    </div>
    <p class="hint" role="status" data-el="msg"></p>
  </section>
  <button
    type="button"
    class="fab"
    aria-label="展开多邻国激励仪表盘"
    aria-expanded="false"
    title="展开 PulseMuse 多邻国激励仪表盘"
  >
    <img class="icon" alt="" />
  </button>
</div>
`;

  const host = document.createElement("div");
  host.id = HOST_ID;
  host.style.cssText = "position:fixed;right:18px;bottom:18px;z-index:2147483647;";
  const shadow = host.attachShadow({ mode: "open" });
  shadow.innerHTML = `<style>${STYLE}</style>${TEMPLATE}`;

  const wrap = shadow.querySelector(".wrap");
  const panel = shadow.querySelector(".panel");
  const fab = shadow.querySelector(".fab");
  const canvas = shadow.querySelector(".wave");
   const strengthEl = shadow.querySelector('[data-el="strength"]');
   const durationEl = shadow.querySelector('[data-el="duration"]');
   const msgEl = shadow.querySelector('[data-el="msg"]');
   const deviceBar = shadow.querySelector('[data-el="deviceBar"]');
   const deviceText = shadow.querySelector('[data-el="deviceText"]');

  const iconUrl = chrome.runtime.getURL("icons/icon-48.png");
  for (const img of shadow.querySelectorAll("img.icon")) img.src = iconUrl;

   let engine = null;
   let statusLib = null;
   let snapshot = null;
   let open = false;
   let fabActive = false;
   let lastStrengthText = "";
   let lastDurationText = "";
   let lastStatusTone = "";
   let lastStatusLabel = "";
   let messageTimer = null;
   let colors = null;
   let position = null;
   let drag = null;
   let suppressClick = false;
   let liveStatus = null;
   let liveStatusAt = 0;
   let pollBlocked = false;
   let pollInFlight = false;
   let deviceDisconnected = false;
   const history = [];
   let lastSampleAt = 0;

  function cssVar(name, fallback) {
    const value = getComputedStyle(host).getPropertyValue(name).trim();
    return value || fallback;
  }

  function readColors() {
    colors = {
      line: cssVar("--wave-line", "#b51f55"),
      muted: cssVar("--wave-muted", "rgba(111, 104, 120, 0.45)"),
      grid: cssVar("--wave-grid", "rgba(181, 31, 85, 0.1)"),
      bg: cssVar("--wave-bg", "#ffffff"),
    };
  }
  if (typeof matchMedia === "function") {
    const darkQuery = matchMedia("(prefers-color-scheme: dark)");
    if (darkQuery.addEventListener) darkQuery.addEventListener("change", readColors);
  }

  function send(message) {
    try {
      return chrome.runtime.sendMessage(message).then(
        (res) => res ?? { ok: false, error: "扩展未响应" },
        (e) => ({ ok: false, error: String(e) }),
      );
    } catch (e) {
      return Promise.resolve({ ok: false, error: String(e) });
    }
  }

  async function load() {
    if (!engine) return;
    let data;
    try {
      data = await chrome.storage.local.get(STORAGE_KEYS);
    } catch {
      return;
    }
     snapshot = {
       config: engine.sanitizeConfig(data.config),
       state: engine.sanitizeState(data.state),
       runtime: data.runtime && typeof data.runtime === "object" ? data.runtime : {},
     };
   }

  function viewAt(now) {
    if (!engine || !snapshot) return { raw: 0, strength: 0, remaining: 0, active: false };
    const cfg = snapshot.config;
    const eff = engine.advance(snapshot.state, now, cfg);
    const raw = eff.S;
    return {
      raw,
      strength: Math.max(0, Math.min(1, raw / Math.max(1, cfg.maxStrength))),
      remaining: engine.remainingSeconds(eff, cfg),
      active: raw > 0,
    };
  }

  function showMessage(text, tone) {
    msgEl.textContent = text || "";
    msgEl.classList.toggle("ok", tone === "ok");
    msgEl.classList.toggle("error", tone === "error");
    clearTimeout(messageTimer);
    if (text) messageTimer = setTimeout(() => showMessage(""), MESSAGE_MS);
  }

  async function simulate() {
    const res = await send({ type: "answer", kind: "correct", via: "overlay-test" });
    if (res?.skipped === "disabled") showMessage("请先在扩展设置里打开总开关", "error");
    else if (res?.skipped === "disconnected") showMessage("设备未连接，未增加强度", "error");
    else if (res?.skipped === "auth-blocked") showMessage(res.error || "鉴权失败", "error");
    else if (res?.ok === false) showMessage(res.error || "下发失败", "error");
     else showMessage("已模拟一次答对", "ok");
     await load();
     if (open) pollDeviceStatus(true);
   }

  async function stop() {
    const res = await send({ type: "stop" });
     if (res?.ok === false) {
       showMessage(res.error ? `已清零，但停止请求失败：${res.error}` : "停止失败", "error");
     } else {
       showMessage("已急停并清零", "ok");
     }
     await load();
     if (open) pollDeviceStatus(true);
   }

   function resetHistory(perfNow) {
     history.length = 0;
     const count = Math.round(WINDOW_MS / SAMPLE_MS);
     for (let i = 0; i < count; i += 1) {
       history.push({ t: perfNow - (count - i) * SAMPLE_MS, value: 0, active: false });
     }
     lastSampleAt = perfNow - SAMPLE_MS;
   }

   function traceSmoothPath(ctx, points) {
    ctx.moveTo(points[0][0], points[0][1]);
    for (let i = 1; i < points.length - 1; i += 1) {
      const xc = (points[i][0] + points[i + 1][0]) / 2;
      const yc = (points[i][1] + points[i + 1][1]) / 2;
      ctx.quadraticCurveTo(points[i][0], points[i][1], xc, yc);
    }
    const last = points[points.length - 1];
    ctx.lineTo(last[0], last[1]);
  }

   function pushSample(perfNow, view) {
     if (!history.length) resetHistory(perfNow);
    if (perfNow - lastSampleAt >= SAMPLE_MS) {
      history.push({ t: perfNow, value: view.strength, active: view.active });
      lastSampleAt = perfNow;
    }
    const cutoff = perfNow - WINDOW_MS;
    while (history.length && history[0].t < cutoff) history.shift();
  }

  function drawWave(view, perfNow) {
    pushSample(perfNow, view);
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

    const padL = 6;
    const padR = 6;
    const padT = 8;
    const padB = 18;
    const plotW = Math.max(1, w - padL - padR);
    const plotH = Math.max(1, h - padT - padB);
    const bottom = padT + plotH;
    const cutoff = perfNow - WINDOW_MS;

    // Grid
    ctx.strokeStyle = colors.grid;
    ctx.lineWidth = 1;
    for (let i = 1; i <= 3; i += 1) {
      const y = padT + (plotH * i) / 4;
      ctx.beginPath();
      ctx.moveTo(padL, y);
      ctx.lineTo(padL + plotW, y);
      ctx.stroke();
    }

    const points = [];
    for (const item of history) {
      if (item.t < cutoff) continue;
      const x = padL + ((item.t - cutoff) / WINDOW_MS) * plotW;
      const oscillation = item.active
        ? Math.sin((item.t / 1000) * 6 + x * 0.05) * (0.02 + 0.04 * item.value)
        : 0;
      const value = Math.max(0, Math.min(1, item.value + oscillation));
      points.push([x, bottom - value * plotH]);
    }
    const currentX = padL + plotW;
    const currentOscillation = view.active
      ? Math.sin((perfNow / 1000) * 6 + currentX * 0.05) * (0.02 + 0.04 * view.strength)
      : 0;
    const currentY = bottom - Math.max(0, Math.min(1, view.strength + currentOscillation)) * plotH;
    if (!points.length || points[points.length - 1][0] < currentX - 1) {
      points.push([currentX, currentY]);
    }

    const recentActive =
      view.active || history.some((item) => item.active && item.t >= perfNow - 2000);
    const lineColor = recentActive ? colors.line : colors.muted;

    if (points.length) {
      ctx.beginPath();
      ctx.moveTo(points[0][0], bottom);
      ctx.lineTo(points[0][0], points[0][1]);
      traceSmoothPath(ctx, points);
      ctx.lineTo(points[points.length - 1][0], bottom);
      ctx.closePath();
      const topY = points.reduce((minY, [, y]) => Math.min(minY, y), bottom);
      const gradient = ctx.createLinearGradient(0, topY, 0, bottom);
      gradient.addColorStop(0, lineColor);
      gradient.addColorStop(0.55, lineColor);
      gradient.addColorStop(1, "transparent");
      ctx.save();
      ctx.globalAlpha = recentActive ? 0.22 : 0.1;
      ctx.fillStyle = gradient;
      ctx.fill();
      ctx.restore();

      ctx.save();
      ctx.beginPath();
      traceSmoothPath(ctx, points);
      ctx.lineJoin = "round";
      ctx.lineCap = "round";
      if (recentActive) {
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

    ctx.fillStyle = lineColor;
    if (recentActive) {
      const pulse = (Math.sin(perfNow / 300) + 1) / 2;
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
    ctx.fillStyle = colors.bg;
    ctx.beginPath();
    ctx.arc(currentX, currentY, 1.4, 0, Math.PI * 2);
    ctx.fill();
    ctx.restore();

    ctx.fillStyle = colors.muted;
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
      ctx.fillText(label.text, label.x, padT + plotH + 4);
    }
  }

   function renderStatus() {
     if (!statusLib || !snapshot) return;
     const args = {
       config: snapshot.config,
       runtime: snapshot.runtime,
       live: liveStatus,
       liveAt: liveStatusAt,
     };
     const next = statusLib.deriveDeviceStatus(args);
     if (next.tone !== lastStatusTone || next.label !== lastStatusLabel) {
       lastStatusTone = next.tone;
       lastStatusLabel = next.label;
       deviceBar.classList.remove("ok", "err", "wait");
       deviceBar.classList.add(next.tone);
       deviceText.textContent = next.label;
     }
     const disconnected = statusLib.isDeviceDisconnected(args);
     if (disconnected && !deviceDisconnected) {
       resetHistory(performance.now());
       showMessage("设备未连接，震动曲线已清空", "error");
     }
     deviceDisconnected = disconnected;
   }

   async function pollDeviceStatus(force = false) {
     if (!engine || !snapshot) return;
     if (!open && !force) return;
     if (pollInFlight) return;
     if (pollBlocked && !force) return;
     if (!snapshot.config.apiKey) {
       liveStatus = null;
       liveStatusAt = Date.now();
       return;
     }
     pollInFlight = true;
     try {
       const res = await send({ type: "device-status" });
       if (res?.auth || res?.status === 401 || res?.status === 429) pollBlocked = true;
       liveStatus = res || null;
       liveStatusAt = Date.now();
     } finally {
       pollInFlight = false;
     }
   }

   function renderHud(view) {
    const strengthText = String(Math.round(view.raw));
    if (strengthText !== lastStrengthText) {
      lastStrengthText = strengthText;
      strengthEl.textContent = strengthText;
    }
    const durationText = `${view.remaining.toFixed(1)}s`;
    if (durationText !== lastDurationText) {
      lastDurationText = durationText;
      durationEl.textContent = durationText;
    }
  }

  function setOpen(next) {
    open = Boolean(next);
    panel.hidden = !open;
    wrap.dataset.open = String(open);
    fab.setAttribute("aria-expanded", String(open));
     if (position) applyPosition(position.left, position.top);
     if (open) {
       pollDeviceStatus(true);
       drawWave(viewAt(Date.now()), performance.now());
     }
   }

  function applyPosition(left, top) {
    const rect = host.getBoundingClientRect();
    const maxLeft = Math.max(0, window.innerWidth - rect.width);
    const maxTop = Math.max(0, window.innerHeight - rect.height);
    const x = Math.max(0, Math.min(maxLeft, left));
    const y = Math.max(0, Math.min(maxTop, top));
    position = { left: x, top: y };
    host.style.left = `${x}px`;
    host.style.top = `${y}px`;
    host.style.right = "auto";
    host.style.bottom = "auto";
  }

  async function loadPosition() {
    try {
      const data = await chrome.storage.local.get(["overlayPos"]);
      const pos = data?.overlayPos;
      if (pos && Number.isFinite(pos.left) && Number.isFinite(pos.top)) {
        applyPosition(pos.left, pos.top);
      }
    } catch {
      // Position is best-effort; keep the default bottom-right corner.
    }
  }

  async function savePosition() {
    if (!position) return;
    try {
      await chrome.storage.local.set({ overlayPos: position });
    } catch {
      // Ignore storage failures; the current position still applies this page.
    }
  }

  function startDrag(event, handle) {
    if (event.button !== 0) return;
    const rect = host.getBoundingClientRect();
    drag = {
      pointerId: event.pointerId,
      handle,
      startX: event.clientX,
      startY: event.clientY,
      offsetX: event.clientX - rect.left,
      offsetY: event.clientY - rect.top,
      moved: false,
    };
    try {
      handle.setPointerCapture(event.pointerId);
    } catch {
      // Pointer capture is optional; drag still works while the pointer stays over the handle.
    }
    handle.classList.add("dragging");
    event.preventDefault();
  }

  function moveDrag(event) {
    if (!drag || event.pointerId !== drag.pointerId) return;
    if (!drag.moved) {
      if (Math.hypot(event.clientX - drag.startX, event.clientY - drag.startY) < 4) return;
      drag.moved = true;
    }
    applyPosition(event.clientX - drag.offsetX, event.clientY - drag.offsetY);
  }

  function endDrag(event) {
    if (!drag || event.pointerId !== drag.pointerId) return;
    const { handle, moved } = drag;
    drag = null;
    handle.classList.remove("dragging");
    try {
      handle.releasePointerCapture(event.pointerId);
    } catch {
      // Already released.
    }
    if (moved) {
      suppressClick = true;
      setTimeout(() => {
        suppressClick = false;
      }, 0);
      savePosition();
    }
  }

   function frame(perfNow) {
     const view = viewAt(Date.now());
     if (view.active !== fabActive) {
       fabActive = view.active;
       fab.classList.toggle("active", fabActive);
     }
     renderStatus();
     const curveView = deviceDisconnected
       ? { ...view, strength: 0, active: false }
      : view;
     if (open) {
       renderHud(view);
       drawWave(curveView, perfNow);
     } else {
       pushSample(perfNow, curveView);
     }
     requestAnimationFrame(frame);
   }

  fab.addEventListener("pointerdown", (event) => startDrag(event, fab));
  fab.addEventListener("pointermove", moveDrag);
  fab.addEventListener("pointerup", endDrag);
  fab.addEventListener("pointercancel", endDrag);
  fab.addEventListener("click", () => {
    if (suppressClick) {
      suppressClick = false;
      return;
    }
    setOpen(true);
  });
  const topBar = shadow.querySelector(".top");
  topBar.addEventListener("pointerdown", (event) => {
    if (event.target.closest(".collapse")) return;
    startDrag(event, topBar);
  });
  topBar.addEventListener("pointermove", moveDrag);
  topBar.addEventListener("pointerup", endDrag);
  topBar.addEventListener("pointercancel", endDrag);
  shadow.querySelector(".collapse").addEventListener("click", () => setOpen(false));
  shadow.addEventListener("keydown", (event) => {
    if (event.key === "Escape" && open) setOpen(false);
  });
  shadow.querySelector('[data-act="simulate"]').addEventListener("click", simulate);
  shadow.querySelector('[data-act="stop"]').addEventListener("click", stop);

  document.documentElement.appendChild(host);
  readColors();
  loadPosition();
  window.addEventListener("resize", () => {
    if (position) applyPosition(position.left, position.top);
  });

  Promise.all([
    import(chrome.runtime.getURL("background/engine.js")),
    import(chrome.runtime.getURL("background/status.js")),
  ])
    .then(async ([engineMod, statusMod]) => {
      engine = engineMod;
      statusLib = statusMod;
      await load();
      chrome.storage.onChanged.addListener((changes, area) => {
        if (area !== "local") return;
        if (changes.config) {
          pollBlocked = false;
          if (open) pollDeviceStatus(true);
        }
        if (changes.config || changes.state || changes.runtime) load();
      });
      setInterval(() => pollDeviceStatus(), POLL_MS);
      requestAnimationFrame(frame);
    })
    .catch(() => host.remove());
})();
