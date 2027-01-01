// MAIN-world hook: observes Duolingo's telemetry POST /api/1/sync/batch and mirrors
// delphi_correct / delphi_wrong events to the isolated content script via postMessage.
// It never blocks or rewrites the page's requests.
(() => {
  if (window.__pulseMuseDuolingoHook) return;
  window.__pulseMuseDuolingoHook = true;

  const SOURCE = "pulsemuse-duolingo-hook";
  const SYNC_RE = /\/api\/1\/sync\/batch(?:[?#]|$)/;
  const ANSWER_TYPES = { delphi_correct: "correct", delphi_wrong: "wrong" };

  function emit(event) {
    if (!event || typeof event !== "object") return;
    const kind = ANSWER_TYPES[event.event_type];
    if (!kind) return;
    const attrs = event.attributes || {};
    window.postMessage(
      {
        source: SOURCE,
        type: "answer",
        kind,
        challengeId: typeof attrs.challenge_id === "string" ? attrs.challenge_id : null,
        clientSessionId: typeof attrs.client_session_id === "string" ? attrs.client_session_id : null,
        ts: Number.isFinite(event.client_timestamp_ms) ? event.client_timestamp_ms : Date.now(),
      },
      "*",
    );
  }

  function handleBody(body) {
    if (typeof body !== "string" || !body) return;
    let parsed;
    try {
      parsed = JSON.parse(body);
    } catch {
      return;
    }
    const events = Array.isArray(parsed) ? parsed : Array.isArray(parsed?.events) ? parsed.events : [parsed];
    for (const event of events) emit(event);
  }

  const origFetch = window.fetch;
  if (typeof origFetch === "function") {
    window.fetch = function pulseMuseFetch(input, init) {
      try {
        const url = typeof input === "string" ? input : input?.url || "";
        const method = String(init?.method || input?.method || "GET").toUpperCase();
        if (method === "POST" && SYNC_RE.test(url)) {
          handleBody(typeof init?.body === "string" ? init.body : null);
        }
      } catch {}
      return origFetch.apply(this, arguments);
    };
  }

  const proto = XMLHttpRequest.prototype;
  const origOpen = proto.open;
  const origSend = proto.send;
  proto.open = function pulseMuseOpen(method, url) {
    this.__pmMethod = String(method || "GET").toUpperCase();
    this.__pmUrl = String(url || "");
    return origOpen.apply(this, arguments);
  };
  proto.send = function pulseMuseSend(body) {
    try {
      if (this.__pmMethod === "POST" && SYNC_RE.test(this.__pmUrl)) {
        handleBody(typeof body === "string" ? body : null);
      }
    } catch {}
    return origSend.apply(this, arguments);
  };
})();
