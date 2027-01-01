// Isolated-world content script: turns Duolingo feedback into answer events.
// Primary source: the result banner `[data-test="blame blame-correct" | "blame blame-incorrect"]`.
// Backup source: delphi_correct / delphi_wrong events mirrored by content/hook.js.
(() => {
  if (window.__pulseMuseDuolingoDetect) return;
  window.__pulseMuseDuolingoDetect = true;

  const HOOK_SOURCE = "pulsemuse-duolingo-hook";
  // Both sources report the same answer within the same tick; accept the first one only.
  const CROSS_SOURCE_COOLDOWN_MS = 800;
  const MAX_SEEN = 80;
  const seenChallenges = new Set();
  const seenOrder = [];
  let lastReport = { kind: null, at: 0 };

  function rememberChallenge(id) {
    if (!id || seenChallenges.has(id)) return;
    seenChallenges.add(id);
    seenOrder.push(id);
    while (seenOrder.length > MAX_SEEN) seenChallenges.delete(seenOrder.shift());
  }

  function report(kind, meta = {}) {
    const now = Date.now();
    const challengeId = meta.challengeId || null;
    if (challengeId && seenChallenges.has(challengeId)) return false;
    if (lastReport.kind === kind && now - lastReport.at < CROSS_SOURCE_COOLDOWN_MS) {
      rememberChallenge(challengeId);
      return false;
    }
    lastReport = { kind, at: now };
    rememberChallenge(challengeId);
    try {
      const pending = chrome.runtime.sendMessage({
        type: "answer",
        kind,
        via: meta.via || "dom",
        challengeId,
        clientSessionId: meta.clientSessionId || null,
        at: now,
      });
      if (pending && typeof pending.catch === "function") pending.catch(() => {});
    } catch {
      // Extension context invalidated (e.g. extension reloaded); nothing to report to.
    }
    return true;
  }

  // ---- Primary: DOM feedback banner ----
  const BANNER_CORRECT = '[data-test~="blame-correct"], [data-testid~="blame-correct"]';
  const BANNER_WRONG = '[data-test~="blame-incorrect"], [data-testid~="blame-incorrect"]';
  let consumedEl = null;

  function readBanner() {
    const correct = document.querySelector(BANNER_CORRECT);
    if (correct) return { el: correct, kind: "correct" };
    const wrong = document.querySelector(BANNER_WRONG);
    if (wrong) return { el: wrong, kind: "wrong" };
    return null;
  }

  function checkDom() {
    const found = readBanner();
    if (!found) {
      consumedEl = null;
      return;
    }
    // The banner stays mounted until the user continues; count each mounted banner once.
    if (found.el === consumedEl) return;
    consumedEl = found.el;
    report(found.kind, { via: "dom" });
  }

  // Run synchronously inside the observer callback (microtask): a setTimeout throttle gets
  // stretched to seconds in background tabs and breaks cross-source dedupe.
  new MutationObserver(checkDom).observe(document.documentElement, {
    childList: true,
    subtree: true,
    attributes: true,
    attributeFilter: ["data-test", "data-testid"],
  });

  // ---- Backup: telemetry events from MAIN-world hook ----
  window.addEventListener("message", (event) => {
    if (event.source !== window) return;
    const data = event.data;
    if (!data || data.source !== HOOK_SOURCE || data.type !== "answer") return;
    if (data.kind !== "correct" && data.kind !== "wrong") return;
    report(data.kind, {
      via: "network",
      challengeId: typeof data.challengeId === "string" ? data.challengeId : null,
      clientSessionId: typeof data.clientSessionId === "string" ? data.clientSessionId : null,
    });
  });

  // A lesson page can be restored with a banner already visible.
  checkDom();
})();
