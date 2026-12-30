(() => {
  "use strict";

  const $ = (id) => document.getElementById(id);

  const memorySession = $("memorySession");
  const memoryStatus = $("memoryStatus");
  const memoryAlert = $("memoryAlert");
  const memoryError = $("memoryError");
  const memoryRefreshBtn = $("memoryRefreshBtn");
  const memoryTableList = $("memoryTableList");
  const memoryEmpty = $("memoryEmpty");
  const memoryDetail = $("memoryDetail");
  const memoryTableName = $("memoryTableName");
  const memoryRowCount = $("memoryRowCount");
  const memoryInjectionMode = $("memoryInjectionMode");
  const memoryRulesBtn = $("memoryRulesBtn");
  const memoryAddRowBtn = $("memoryAddRowBtn");
  const memoryHeadingActions = $("memoryHeadingActions");
  const memoryCollapseAllBtn = $("memoryCollapseAllBtn");
  const memoryExpandAllBtn = $("memoryExpandAllBtn");
  const memoryGridWrap = $("memoryGridWrap");
  const memoryGrid = $("memoryGrid");
  const memoryGridHead = $("memoryGridHead");
  const memoryGridBody = $("memoryGridBody");
  const memoryForm = $("memoryForm");
  const memoryRowsEmpty = $("memoryRowsEmpty");
  const rulesModal = $("rulesModal");
  const rulesTitle = $("rulesTitle");
  const rulesClose = $("rulesClose");
  const rulesSummary = $("rulesSummary");
  const rulesColumnsBody = $("rulesColumnsBody");
  const rulesText = $("rulesText");
  const confirmModal = $("confirmModal");
  const confirmTitle = $("confirmTitle");
  const confirmText = $("confirmText");
  const confirmCancel = $("confirmCancel");
  const confirmOk = $("confirmOk");

  let api = null;
  let started = false;
  let sessionId = null;
  let sessionName = "";
  let tables = [];
  let selectedTableId = null;
  let tableDef = null;
  let rows = [];
  let draft = null;
  let confirmAction = null;
  let selectSeq = 0;
  let mutationChain = Promise.resolve();
  let statusTimer = null;
  let dragTableId = null;
  let dropTarget = null;
  function applyTheme(theme) {
    window.PulseMuseTheme.apply(theme);
    syncWindowBackdrop();
  }

  async function syncWindowBackdrop() {
    if (!api || !api.window_set_backdrop) return;
    const dark = document.documentElement.dataset.theme === "dark";
    try {
      const ok = await api.window_set_backdrop(dark);
      if (ok) document.documentElement.dataset.mica = "on";
    } catch (err) {
      // ignore backdrop failures on unsupported systems
    }
  }

  function applyAccent(accent) {
    window.PulseMuseTheme.applyAccent(accent);
  }

  async function setupTheme() {
    try {
      applyTheme(await api.ai_get_theme());
    } catch (err) {
      applyTheme("system");
    }
    try {
      applyAccent(await api.ai_get_accent());
    } catch (err) {
      applyAccent("pink");
    }
    if (window.__TAURI__ && window.__TAURI__.event && window.__TAURI__.event.listen) {
      try {
        await window.__TAURI__.event.listen("theme_changed", (event) => {
          applyTheme(event && event.payload);
        });
        await window.__TAURI__.event.listen("accent_changed", (event) => {
          applyAccent(event && event.payload);
        });
      } catch (err) {
        console.error(err);
      }
    }
    window.PulseMuseTheme.onChange(() => {});
  }

  function parseSessionId() {
    try {
      const raw = new URLSearchParams(window.location.search).get("session_id");
      if (raw && /^\d+$/.test(raw.trim())) {
        const value = Number(raw.trim());
        if (Number.isSafeInteger(value) && value > 0) return value;
      }
    } catch (err) {
      // ignore malformed URL
    }
    const injected = Number(window.__TFROCK_MEMORY_SESSION_ID__);
    if (Number.isSafeInteger(injected) && injected > 0) return injected;
    return null;
  }

  function tauriApi() {
    if (!window.__TAURI__ || !window.__TAURI__.core) return null;
    const invoke = window.__TAURI__.core.invoke;
    return {
      ai_get_state: () => invoke("ai_get_state"),
      ai_get_theme: () => invoke("ai_get_theme"),
      ai_get_accent: () => invoke("ai_get_accent"),
      window_set_backdrop: (dark) => invoke("window_set_backdrop", { dark }),
      memory_list_tables: (sessionIdArg) =>
        invoke("memory_list_tables", { sessionId: sessionIdArg }),
      memory_reorder_tables: (order) => invoke("memory_reorder_tables", { order }),
      memory_describe_table: (sessionIdArg, tableId) =>
        invoke("memory_describe_table", { sessionId: sessionIdArg, tableId }),
      memory_table_rows: (sessionIdArg, tableId) =>
        invoke("memory_table_rows", { sessionId: sessionIdArg, tableId }),
      memory_upsert_rows: (sessionIdArg, tableId, rowsArg) =>
        invoke("memory_upsert_rows", { sessionId: sessionIdArg, tableId, rows: rowsArg }),
      memory_insert_rows: (sessionIdArg, tableId, rowsArg) =>
        invoke("memory_insert_rows", { sessionId: sessionIdArg, tableId, rows: rowsArg }),
      memory_current_session: () => invoke("memory_current_session"),
      memory_delete_rows: (sessionIdArg, tableId, rowIds) =>
        invoke("memory_delete_rows", { sessionId: sessionIdArg, tableId, rowIds }),
      memory_set_injection_mode: (sessionIdArg, tableId, mode) =>
        invoke("memory_set_injection_mode", { sessionId: sessionIdArg, tableId, mode }),
      memory_injection_mode: (sessionIdArg, tableId) =>
        invoke("memory_injection_mode", { sessionId: sessionIdArg, tableId }),
    };
  }

  function errText(err) {
    if (err == null) return "未知错误";
    if (typeof err === "string") return err;
    if (typeof err === "object") {
      if ("message" in err) return String(err.message);
      try {
        return JSON.stringify(err);
      } catch (e) {
        return String(err);
      }
    }
    return String(err);
  }

  function showStatus(text, kind) {
    if (statusTimer) {
      clearTimeout(statusTimer);
      statusTimer = null;
    }
    if (!text) {
      memoryStatus.hidden = true;
      memoryStatus.textContent = "";
      memoryStatus.title = "";
      memoryStatus.className = "memory-status";
      return;
    }
    memoryStatus.hidden = false;
    memoryStatus.textContent = text;
    memoryStatus.title = text;
    memoryStatus.className = `memory-status is-${kind === "err" ? "err" : "ok"}`;
    if (kind !== "err") {
      statusTimer = setTimeout(() => {
        showStatus("");
      }, 4000);
    }
  }

  function reportError(message) {
    const text = String(message || "未知错误");
    memoryAlert.hidden = false;
    memoryError.textContent = text;
    showStatus(text, "err");
  }

  function hideError() {
    memoryAlert.hidden = true;
    memoryError.textContent = "";
  }

  function succeed(message) {
    hideError();
    showStatus(message, "ok");
  }

  function queueMutation(task) {
    const run = mutationChain.then(task, task);
    mutationChain = run.catch(() => {});
    return run;
  }

  function cellText(value) {
    if (value == null) return "";
    if (typeof value === "object") return JSON.stringify(value);
    return String(value);
  }

  function typedValue(raw, col) {
    if (col.type === "int") {
      const trimmed = raw.trim();
      if (/^-?\d+$/.test(trimmed)) {
        const value = Number(trimmed);
        if (Number.isSafeInteger(value)) return value;
      }
      return trimmed;
    }
    return raw;
  }

  function typeLabel(type) {
    if (type === "int") return "整数";
    if (type === "text") return "长文本";
    return "短文本";
  }

  function columnHint(col) {
    let hint = `${col.name}：${typeLabel(col.type)}`;
    if (col.max_len != null) hint += `，最多 ${col.max_len} 字`;
    if (col.required) hint += "，必填";
    if (col.format) hint += `，格式：${col.format}`;
    if (Array.isArray(col.enum) && col.enum.length) hint += `，可选：${col.enum.join("、")}`;
    if (col.min != null || col.max != null) {
      hint += `，范围：${col.min != null ? col.min : "—"} ~ ${col.max != null ? col.max : "—"}`;
    }
    return hint;
  }

  function formatLabel(col) {
    const parts = [];
    if (col.format) parts.push(col.format);
    if (Array.isArray(col.enum) && col.enum.length) parts.push(`可选：${col.enum.join("、")}`);
    return parts.length ? parts.join("；") : "—";
  }

  function rangeLabel(col) {
    if (col.min == null && col.max == null) return "—";
    return `${col.min != null ? col.min : "—"} ~ ${col.max != null ? col.max : "—"}`;
  }

  function clearDropIndicators() {
    memoryTableList
      .querySelectorAll(".memory-table-row")
      .forEach((row) => row.classList.remove("is-drop-before", "is-drop-after"));
  }

  async function persistTableOrder() {
    if (!api) return;
    try {
      await api.memory_reorder_tables(tables.map((table) => table.id));
      succeed("表顺序已保存");
    } catch (err) {
      reportError(`保存表顺序失败：${errText(err)}`);
    }
  }

  function renderTableList() {
    memoryTableList.replaceChildren();
    tables.forEach((table) => {
      const li = document.createElement("li");
      li.className = "memory-table-row";
      li.draggable = true;
      li.dataset.tableId = table.id;
      const handle = document.createElement("span");
      handle.className = "memory-drag-handle";
      handle.setAttribute("aria-hidden", "true");
      handle.textContent = "⋮⋮";
      const btn = document.createElement("button");
      btn.type = "button";
      btn.className = "memory-table-item" + (table.id === selectedTableId ? " is-selected" : "");
      btn.dataset.tableId = table.id;
      if (table.id === selectedTableId) btn.setAttribute("aria-current", "true");

      const top = document.createElement("span");
      top.className = "memory-table-item-top";
      const name = document.createElement("span");
      name.className = "memory-table-item-name";
      name.textContent = table.name;
      const count = document.createElement("span");
      count.className = "memory-table-item-count";
      count.dataset.rowCount = String(table.row_count == null ? 0 : table.row_count);
      count.textContent = `${table.row_count == null ? 0 : table.row_count} 行`;
      top.append(name, count);

      const meta = document.createElement("span");
      meta.className = "memory-table-item-meta";
      const mode = document.createElement("span");
      mode.className = "memory-table-item-mode";
      mode.dataset.mode = table.injection_mode || "";
      mode.textContent = table.injection_mode_label || table.injection_mode || "";
      meta.append(mode);

      btn.append(top, meta);
      btn.addEventListener("click", () => {
        if (selectedTableId === table.id && tableDef && !draft) return;
        selectedTableId = table.id;
        draft = null;
        renderTableList();
        void loadSelectedTable();
      });
      li.addEventListener("dragstart", (event) => {
        dragTableId = table.id;
        li.classList.add("is-dragging");
        event.dataTransfer.effectAllowed = "move";
        event.dataTransfer.setData("text/plain", table.id);
      });
      li.addEventListener("dragover", (event) => {
        if (!dragTableId || dragTableId === table.id) return;
        event.preventDefault();
        event.dataTransfer.dropEffect = "move";
        const rect = li.getBoundingClientRect();
        const before = event.clientY < rect.top + rect.height / 2;
        clearDropIndicators();
        li.classList.add(before ? "is-drop-before" : "is-drop-after");
        dropTarget = { id: table.id, before };
      });
      li.addEventListener("dragleave", () => {
        li.classList.remove("is-drop-before", "is-drop-after");
      });
      li.addEventListener("drop", (event) => {
        event.preventDefault();
        if (!dragTableId || !dropTarget) return;
        const fromIndex = tables.findIndex((item) => item.id === dragTableId);
        if (fromIndex < 0) return;
        const [moved] = tables.splice(fromIndex, 1);
        let targetIndex = tables.findIndex((item) => item.id === dropTarget.id);
        if (targetIndex < 0) {
          tables.splice(fromIndex, 0, moved);
          return;
        }
        if (!dropTarget.before) targetIndex += 1;
        tables.splice(targetIndex, 0, moved);
        dragTableId = null;
        dropTarget = null;
        renderTableList();
        void persistTableOrder();
      });
      li.addEventListener("dragend", () => {
        dragTableId = null;
        dropTarget = null;
        li.classList.remove("is-dragging");
        clearDropIndicators();
      });
      li.append(handle, btn);
      memoryTableList.appendChild(li);
    });
  }

  function createCellInput(col, value, { isDraft = false } = {}) {
    const isText = col.type === "text";
    const el = document.createElement(isText ? "textarea" : "input");
    el.className = "memory-cell-input";
    if (isText) {
      el.rows = 1;
    } else {
      el.type = "text";
      if (col.type === "int") el.inputMode = "numeric";
    }
    el.value = cellText(value);
    el.setAttribute("aria-label", col.name);
    el.title = columnHint(col);
    if (isDraft) el.dataset.draft = "true";
    return el;
  }

  let fieldSeq = 0;
  const collapsedRows = new Set();
  const expandedRows = new Set();

  function isRowCollapsed(key, rowCount) {
    return rowCount > 5 ? !expandedRows.has(key) : collapsedRows.has(key);
  }

  function rowSummary(row, def) {
    const parts = [];
    for (const col of def.columns) {
      if (col.type === "text") continue;
      const val = cellText(row[col.name]).trim();
      if (!val) continue;
      parts.push(val);
      if (parts.length >= 2) break;
    }
    return parts.join(" · ");
  }

  function makeField(col, value, { isDraft = false } = {}) {
    const field = document.createElement("div");
    const wide = col.type === "text" || Number(col.max_len) >= 80;
    field.className = wide ? "memory-field is-wide" : "memory-field";
    const label = document.createElement("label");
    label.className = "memory-field-label";
    label.textContent = col.name;
    label.title = columnHint(col);
    const el = createCellInput(col, value, { isDraft });
    fieldSeq += 1;
    const id = `memory-field-${fieldSeq}`;
    el.id = id;
    label.htmlFor = id;
    field.append(label, el);
    return { field, el };
  }

  function autoGrow(el) {
    if (el.tagName !== "TEXTAREA") return;
    el.style.height = "auto";
    el.style.height = `${Math.min(el.scrollHeight + 2, 480)}px`;
  }

  function growTextareas(root) {
    root.querySelectorAll("textarea").forEach(autoGrow);
  }

  function bindEnterBlur(el) {
    el.addEventListener("keydown", (event) => {
      if (event.key !== "Enter" || event.isComposing) return;
      if (el.tagName === "TEXTAREA" && event.shiftKey) return;
      event.preventDefault();
      el.blur();
    });
  }

  function appendRowFields(container, row, def) {
    def.columns.forEach((col) => {
      const { field, el } = makeField(col, row[col.name]);
      const original = cellText(row[col.name]);
      el.dataset.original = original;
      el.addEventListener("blur", () => {
        void commitCell(el, row.row_id, col, original);
      });
      bindEnterBlur(el);
      el.addEventListener("input", () => autoGrow(el));
      container.appendChild(field);
    });
  }

  function createRecordCard(row, def) {
    const key = `${def.id}:${row.row_id}`;
    const collapsed = isRowCollapsed(key, rows.length);
    const card = document.createElement("article");
    card.className = collapsed ? "memory-record is-collapsed" : "memory-record";
    card.dataset.rowId = String(row.row_id);
    const head = document.createElement("header");
    head.className = "memory-record-head";
    const toggle = document.createElement("button");
    toggle.type = "button";
    toggle.className = "memory-record-toggle";
    toggle.setAttribute("aria-expanded", String(!collapsed));
    toggle.innerHTML =
      '<svg class="memory-record-chevron" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M9 6l6 6-6 6"/></svg>';
    const idSpan = document.createElement("span");
    idSpan.className = "memory-record-id";
    idSpan.textContent = `#${row.row_id}`;
    const sumSpan = document.createElement("span");
    sumSpan.className = "memory-record-summary";
    sumSpan.textContent = rowSummary(row, def);
    toggle.append(idSpan, sumSpan);
    toggle.addEventListener("click", () => {
      const nowCollapsed = card.classList.toggle("is-collapsed");
      toggle.setAttribute("aria-expanded", String(!nowCollapsed));
      if (nowCollapsed) {
        collapsedRows.add(key);
        expandedRows.delete(key);
      } else {
        collapsedRows.delete(key);
        expandedRows.add(key);
      }
    });
    const delBtn = document.createElement("button");
    delBtn.type = "button";
    delBtn.className = "link-btn danger";
    delBtn.textContent = "删除";
    delBtn.setAttribute("aria-label", `删除第 ${row.row_id} 行`);
    delBtn.addEventListener("click", () => confirmDeleteRow(row.row_id));
    head.append(toggle, delBtn);
    const grid = document.createElement("div");
    grid.className = "memory-form";
    appendRowFields(grid, row, def);
    card.append(head, grid);
    return card;
  }

  function renderGrid() {
    const def = tableDef;
    if (!def) return;
    memoryGrid.hidden = true;
    const single = Boolean(def.single_row) && rows.length > 0;
    memoryForm.className = single ? "memory-form" : "memory-list";
    memoryForm.replaceChildren();
    if (single) {
      appendRowFields(memoryForm, rows[0], def);
    } else {
      rows.forEach((row) => {
        memoryForm.appendChild(createRecordCard(row, def));
      });
    }
    memoryForm.hidden = single ? false : rows.length === 0;
    growTextareas(memoryForm);
    memoryRowsEmpty.hidden = rows.length > 0;
  }

  function renderDetail() {
    if (!tableDef) {
      memoryDetail.hidden = true;
      memoryEmpty.hidden = false;
      return;
    }
    memoryEmpty.hidden = true;
    memoryDetail.hidden = false;
    memoryDetail.dataset.tableId = tableDef.id;
    memoryTableName.textContent = tableDef.name;
    memoryRowCount.textContent = `${rows.length} 行`;
    memoryInjectionMode.value = tableDef.injection_mode || "full";
    const singleRowFull = Boolean(tableDef.single_row) && rows.length > 0;
    memoryAddRowBtn.disabled = singleRowFull || Boolean(draft);
    memoryAddRowBtn.title = singleRowFull ? "该表为单行表，请直接编辑现有行" : "";
    memoryHeadingActions.hidden = Boolean(tableDef.single_row) || rows.length === 0;
    renderGrid();
  }

  async function loadSelectedTable() {
    const tableId = selectedTableId;
    if (!tableId) {
      tableDef = null;
      rows = [];
      renderDetail();
      return;
    }
    const seq = ++selectSeq;
    try {
      const [desc, rowData] = await Promise.all([
        api.memory_describe_table(sessionId, tableId),
        api.memory_table_rows(sessionId, tableId),
      ]);
      if (seq !== selectSeq) return;
      tableDef = desc;
      rows = Array.isArray(rowData.rows) ? rowData.rows : [];
      draft = null;
      const summary = tables.find((table) => table.id === tableId);
      if (summary) {
        summary.row_count = desc.row_count;
        summary.injection_mode = desc.injection_mode;
        summary.injection_mode_label = desc.injection_mode_label;
      }
      renderDetail();
      renderTableList();
    } catch (err) {
      if (seq !== selectSeq) return;
      reportError(errText(err));
    }
  }

  async function reloadData() {
    const list = await api.memory_list_tables(sessionId);
    tables = Array.isArray(list.tables) ? list.tables : [];
    if (!selectedTableId || !tables.some((table) => table.id === selectedTableId)) {
      selectedTableId = tables.length ? tables[0].id : null;
      tableDef = null;
      rows = [];
    }
    renderTableList();
    if (!selectedTableId) {
      tableDef = null;
      rows = [];
      renderDetail();
      return;
    }
    await loadSelectedTable();
  }

  async function loadSession() {
    hideError();
    try {
      const state = await api.ai_get_state();
      const sessions = (state && state.sessions) || [];
      const session = sessions.find((item) => Number(item.id) === Number(sessionId));
      if (!session) throw new Error("会话不存在或已被删除");
      sessionName = session.name || "";
      memorySession.textContent = `会话：${sessionName}`;
      memorySession.title = `#${sessionId} · ${sessionName}`;
    } catch (err) {
      memorySession.textContent = `会话 #${sessionId == null ? "—" : sessionId}`;
      reportError(errText(err));
      return;
    }
    try {
      await reloadData();
    } catch (err) {
      reportError(errText(err));
    }
  }

  function applySessionId(next) {
    if (!Number.isInteger(next) || next <= 0 || next === sessionId) return false;
    sessionId = next;
    selectedTableId = null;
    tableDef = null;
    rows = [];
    draft = null;
    selectSeq += 1;
    try {
      history.replaceState(null, "", `memory.html?session_id=${sessionId}`);
    } catch (err) {
      // ignore history failures
    }
    return true;
  }

  async function setupSessionListener() {
    if (!window.__TAURI__ || !window.__TAURI__.event || !window.__TAURI__.event.listen) return;
    try {
      await window.__TAURI__.event.listen("memory_session_changed", (event) => {
        const payload = event && event.payload;
        const next = payload ? Number(payload.session_id) : NaN;
        if (applySessionId(next)) void loadSession();
      });
    } catch (err) {
      console.error(err);
    }
  }

  function commitCell(el, rowId, col, original) {
    const tableId = selectedTableId;
    if (!tableId || !tableDef || sessionId == null) return;
    const rawText = el.value;
    if (rawText === original) {
      el.classList.remove("is-invalid");
      return;
    }
    const tableName = tableDef.name;
    return queueMutation(async () => {
      try {
        const value = typedValue(rawText, col);
        await api.memory_upsert_rows(sessionId, tableId, [
          { row_id: rowId, [col.name]: value },
        ]);
        el.classList.remove("is-invalid");
        await reloadData();
        succeed(`已保存：${tableName} · ${col.name}`);
      } catch (err) {
        el.classList.add("is-invalid");
        if (el.isConnected) el.value = original;
        reportError(`保存失败（${tableName} · ${col.name}）：${errText(err)}`);
      }
    });
  }

  function startDraftRow() {
    if (!tableDef || draft || sessionId == null) return;
    if (tableDef.single_row && rows.length > 0) {
      reportError("该表为单行表，已存在一行；请直接编辑现有行。");
      return;
    }
    const tableId = selectedTableId;
    const card = document.createElement("article");
    card.className = "memory-record is-draft";
    const head = document.createElement("header");
    head.className = "memory-record-head";
    const idSpan = document.createElement("span");
    idSpan.className = "memory-record-id";
    idSpan.textContent = "新行";
    const actions = document.createElement("div");
    actions.className = "memory-draft-actions";
    const saveBtn = document.createElement("button");
    saveBtn.type = "button";
    saveBtn.className = "btn btn-primary";
    saveBtn.textContent = "保存";
    saveBtn.addEventListener("click", () => void saveDraftRow());
    const cancelBtn = document.createElement("button");
    cancelBtn.type = "button";
    cancelBtn.className = "btn btn-ghost";
    cancelBtn.textContent = "取消";
    cancelBtn.addEventListener("click", () => cancelDraftRow());
    actions.append(saveBtn, cancelBtn);
    head.append(idSpan, actions);

    const grid = document.createElement("div");
    grid.className = "memory-form";
    const inputs = [];
    tableDef.columns.forEach((col) => {
      const { field, el } = makeField(col, col.default, { isDraft: true });
      el.addEventListener("keydown", (event) => {
        if (event.key !== "Enter" || event.isComposing) return;
        if (el.tagName === "TEXTAREA" && event.shiftKey) return;
        event.preventDefault();
        void saveDraftRow();
      });
      el.addEventListener("input", () => autoGrow(el));
      inputs.push({ col, el });
      grid.appendChild(field);
    });
    card.append(head, grid);

    memoryForm.className = "memory-list";
    memoryForm.hidden = false;
    memoryForm.appendChild(card);
    growTextareas(memoryForm);
    memoryRowsEmpty.hidden = true;
    memoryAddRowBtn.disabled = true;
    draft = { tableId, el: card, inputs, saving: false };
    const first = inputs.length ? inputs[0].el : null;
    if (first) setTimeout(() => first.focus(), 0);
  }

  function cancelDraftRow() {
    if (!draft) return;
    draft = null;
    renderGrid();
    const singleRowFull = Boolean(tableDef && tableDef.single_row) && rows.length > 0;
    memoryAddRowBtn.disabled = singleRowFull;
    memoryRowsEmpty.hidden = rows.length > 0;
  }

  function saveDraftRow() {
    const current = draft;
    if (!current || current.saving || !api) return;
    current.saving = true;
    const tableId = current.tableId;
    const tableName = tableDef ? tableDef.name : tableId;
    return queueMutation(async () => {
      if (draft !== current) return;
      try {
        const row = {};
        current.inputs.forEach(({ col, el }) => {
          row[col.name] = typedValue(el.value, col);
        });
        await api.memory_insert_rows(sessionId, tableId, [row]);
        draft = null;
        await reloadData();
        succeed(`已新增行：${tableName}`);
      } catch (err) {
        current.saving = false;
        reportError(`新增行失败（${tableName}）：${errText(err)}`);
      }
    });
  }

  function confirmDeleteRow(rowId) {
    if (!tableDef || sessionId == null) return;
    const tableId = selectedTableId;
    const tableName = tableDef.name;
    askConfirm(
      "删除行",
      `确定删除「${tableName}」中的第 ${rowId} 行吗？删除后无法恢复。`,
      () =>
        queueMutation(async () => {
          try {
            const res = await api.memory_delete_rows(sessionId, tableId, [rowId]);
            if (Array.isArray(res && res.not_found) && res.not_found.length) {
              throw new Error("未找到该行，可能已被删除");
            }
            await reloadData();
            succeed(`已删除第 ${rowId} 行`);
          } catch (err) {
            reportError(`删除行失败（${tableName}）：${errText(err)}`);
          }
        })
    );
  }

  function askConfirm(title, text, action) {
    confirmTitle.textContent = title;
    confirmText.textContent = text;
    confirmAction = action;
    confirmModal.hidden = false;
    confirmCancel.focus();
  }

  function closeConfirm() {
    confirmAction = null;
    confirmModal.hidden = true;
  }

  function openRulesModal() {
    if (!tableDef) return;
    rulesTitle.textContent = `${tableDef.name} · 规则说明`;
    renderRules(tableDef);
    rulesModal.hidden = false;
    rulesClose.focus();
  }

  function renderRules(def) {
    rulesSummary.replaceChildren();
    const chips = [
      ["表 ID", def.id],
      ["唯一键", def.unique_key],
      ["默认注入", def.default_injection_label || def.default_injection],
      ["当前注入", def.injection_mode_label || def.injection_mode],
      ["单行表", def.single_row ? "是" : "否"],
      [
        "索引列",
        Array.isArray(def.index_columns) && def.index_columns.length
          ? def.index_columns.join("、")
          : "无",
      ],
      [
        "关键词列",
        Array.isArray(def.keyword_columns) && def.keyword_columns.length
          ? def.keyword_columns.join("、")
          : "无",
      ],
      ["AI 普通删除", def.ai_normal_delete ? "允许（按规则）" : "禁止（仅用户确认删除）"],
    ];
    chips.forEach(([label, value]) => {
      const chip = document.createElement("span");
      chip.className = "memory-rule-chip";
      chip.textContent = `${label}：${value == null ? "—" : value}`;
      rulesSummary.appendChild(chip);
    });

    rulesColumnsBody.replaceChildren();
    (def.columns || []).forEach((col) => {
      const tr = document.createElement("tr");
      const cells = [
        col.name,
        typeLabel(col.type),
        col.required ? "是" : "否",
        col.max_len != null ? `${col.max_len} 字` : "—",
        col.default === "" || col.default == null ? "（空）" : String(col.default),
        formatLabel(col),
        rangeLabel(col),
      ];
      cells.forEach((text) => {
        const td = document.createElement("td");
        td.textContent = text;
        tr.appendChild(td);
      });
      rulesColumnsBody.appendChild(tr);
    });
    rulesText.textContent = def.rules || "";
  }

  memoryInjectionMode.addEventListener("change", () => {
    if (!tableDef || !api || sessionId == null) return;
    const tableId = selectedTableId;
    const mode = memoryInjectionMode.value;
    const previous = tableDef.injection_mode || "full";
    if (mode === previous) return;
    queueMutation(async () => {
      try {
        const res = await api.memory_set_injection_mode(sessionId, tableId, mode);
        await reloadData();
        succeed(`注入方式已保存：${res.injection_mode_label || mode}`);
      } catch (err) {
        if (selectedTableId === tableId && tableDef) {
          memoryInjectionMode.value = previous;
        }
        reportError(`保存注入方式失败：${errText(err)}`);
      }
    });
  });

  memoryRulesBtn.addEventListener("click", openRulesModal);
  memoryAddRowBtn.addEventListener("click", startDraftRow);
  memoryCollapseAllBtn.addEventListener("click", () => {
    if (!tableDef || tableDef.single_row) return;
    rows.forEach((row) => {
      const key = `${tableDef.id}:${row.row_id}`;
      collapsedRows.add(key);
      expandedRows.delete(key);
    });
    renderGrid();
  });
  memoryExpandAllBtn.addEventListener("click", () => {
    if (!tableDef || tableDef.single_row) return;
    rows.forEach((row) => {
      const key = `${tableDef.id}:${row.row_id}`;
      collapsedRows.delete(key);
      expandedRows.add(key);
    });
    renderGrid();
  });
  memoryRefreshBtn.addEventListener("click", () => {
    if (!api || sessionId == null) return;
    queueMutation(async () => {
      await loadSession();
      if (!memoryAlert.hidden) return;
      succeed("已刷新");
    });
  });

  rulesClose.addEventListener("click", () => {
    rulesModal.hidden = true;
  });
  rulesModal.addEventListener("click", (event) => {
    if (event.target === rulesModal) rulesModal.hidden = true;
  });
  confirmCancel.addEventListener("click", closeConfirm);
  confirmModal.addEventListener("click", (event) => {
    if (event.target === confirmModal) closeConfirm();
  });
  confirmOk.addEventListener("click", async () => {
    const action = confirmAction;
    confirmAction = null;
    confirmModal.hidden = true;
    if (action) await action();
  });
  document.addEventListener("keydown", (event) => {
    if (event.key !== "Escape") return;
    if (!rulesModal.hidden) {
      rulesModal.hidden = true;
      return;
    }
    if (!confirmModal.hidden) closeConfirm();
  });

  async function start() {
    await setupTheme();
    sessionId = parseSessionId();
    if (sessionId == null) {
      try {
        const state = await api.ai_get_state();
        const sessions = (state && state.sessions) || [];
        if (sessions.length) sessionId = Number(sessions[sessions.length - 1].id);
      } catch (err) {
        reportError(errText(err));
        return;
      }
    }
    if (sessionId == null || !Number.isInteger(sessionId) || sessionId <= 0) {
      memorySession.textContent = "会话 #—";
      reportError("未指定会话，无法打开记忆表。");
      return;
    }
    await setupSessionListener();
    try {
      const latest = Number(await api.memory_current_session());
      applySessionId(latest);
    } catch (err) {
      // 旧后端或窗口首次创建时没有该命令，忽略即可
    }
    await loadSession();
  }

  function boot() {
    if (started) return;
    const bridge = tauriApi();
    if (!bridge) return;
    started = true;
    api = bridge;
    void start();
  }

  boot();
  if (!started) {
    const wait = setInterval(() => {
      if (started) {
        clearInterval(wait);
      } else {
        boot();
      }
    }, 50);
  }
})();
