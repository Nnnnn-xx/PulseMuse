// In-process fake OpenAI-compatible server used by scripts/smoke_ai.mjs.
//
// It serves two base URLs:
//   /main/v1/chat/completions  - main role-play model (streaming markdown + toy/read-tool calls)
//   /mem/v1/chat/completions   - memory model (normal memory update + compression)
//
// No external network is used: the server binds 127.0.0.1 on an ephemeral port.

import http from "node:http";

export const NORMAL_MARKDOWN_CHUNKS = [
  "正常流式回复完成。你好，**世界**！还有 *斜体* 和 `行内代码`。\n\n",
  "- 第一项\n- 第二项\n\n",
  "1. 有序一\n2. 有序二\n\n",
  "```js\nconst x = 1 < 2;\n```\n\n",
  "链接：[示例](https://example.com)\n\n",
  "多链接：[标签_一](https://example.com/a_b_c) 和 [星号*二*](https://example.com/x_y_z?q=1_2)\n\n",
  '原始 HTML：<img src=x onerror="window.__xss=1"> <script>window.__xss=2</script> 结束',
];

const DEFAULT_ROW = {
  姓名: "Aria",
  性别: "女",
  一句话介绍: "转校生",
  对主角态度: "关系：恋人；态度：温柔相处",
};

const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

function jsonResponse(res, status, payload) {
  if (res.writableEnded || res.destroyed) return;
  const body = JSON.stringify(payload);
  res.writeHead(status, {
    "Content-Type": "application/json; charset=utf-8",
    "Content-Length": Buffer.byteLength(body),
  });
  res.end(body);
}

function startSse(res) {
  if (res.writableEnded || res.destroyed) return;
  res.writeHead(200, {
    "Content-Type": "text/event-stream; charset=utf-8",
    "Cache-Control": "no-cache",
    Connection: "keep-alive",
  });
  res.flushHeaders?.();
}

function sseChunk(res, delta, finishReason = null) {
  if (res.writableEnded || res.destroyed) return;
  const payload = {
    id: "chatcmpl-smoke",
    object: "chat.completion.chunk",
    choices: [{ index: 0, delta, finish_reason: finishReason }],
  };
  try {
    res.write(`data: ${JSON.stringify(payload)}\n\n`);
  } catch {
    // client disconnected (expected when stopping generation)
  }
}

function sseDone(res) {
  if (res.writableEnded || res.destroyed) return;
  try {
    res.write("data: [DONE]\n\n");
    res.end();
  } catch {
    // ignore closed socket
  }
}

async function streamContent(res, chunks, chunkDelayMs) {
  startSse(res);
  for (const chunk of chunks) {
    if (chunkDelayMs > 0) await sleep(chunkDelayMs);
    sseChunk(res, { content: chunk });
  }
  sseChunk(res, {}, "stop");
  sseDone(res);
}

function streamToolCalls(res, calls, content = "") {
  startSse(res);
  if (content) sseChunk(res, { content });
  sseChunk(res, {
    tool_calls: calls.map((call, index) => ({
      index,
      id: call.id,
      type: "function",
      function: { name: call.name, arguments: call.arguments },
    })),
  });
  sseChunk(res, {}, "tool_calls");
  sseDone(res);
}

async function readJsonBody(req) {
  const chunks = [];
  for await (const chunk of req) chunks.push(chunk);
  const raw = Buffer.concat(chunks).toString("utf8");
  if (!raw.trim()) return {};
  try {
    return JSON.parse(raw);
  } catch {
    return null;
  }
}

/**
 * Start the fake OpenAI server.
 *
 * `control` is mutable from the test script:
 *   - memoryDelayMs: delay before a normal memory-update reply
 *   - compressionDelayMs: delay before deleting old rows during compression
 *   - memoryUpsertNext: when true, the next normal memory update calls table_upsert
 */
export async function startFakeOpenAI(options = {}) {
  const control = {
    memoryDelayMs: options.memoryDelayMs ?? 1100,
    compressionDelayMs: options.compressionDelayMs ?? 800,
    memoryUpsertNext: false,
    chunkDelayMs: options.chunkDelayMs ?? 35,
  };
  const requests = [];
  const userCounts = new Map();
  const failedOnce = new Set();

  function record(entry) {
    requests.push(entry);
    return entry;
  }

  function buildEntry(req, path, body) {
    const messages = Array.isArray(body?.messages) ? body.messages : [];
    const system = messages.find((m) => m?.role === "system")?.content ?? "";
    const users = messages.filter((m) => m?.role === "user");
    const lastUser = users.length ? String(users[users.length - 1]?.content ?? "") : "";
    const toolResults = messages
      .filter((m) => m?.role === "tool")
      .map((m) => String(m?.content ?? ""));
    const tools = Array.isArray(body?.tools)
      ? body.tools.map((tool) => tool?.function?.name ?? tool?.name ?? "")
      : [];
    const kind = path.startsWith("/mem/") ? "mem" : path.startsWith("/main/") ? "main" : "other";
    return {
      seq: requests.length + 1,
      kind,
      path,
      model: body?.model ?? null,
      stream: body?.stream ?? null,
      reasoning_effort: body?.reasoning_effort ?? null,
      authorization: req.headers.authorization ?? null,
      tools,
      last_user: lastUser,
      messages: messages.map((m) => ({
        role: m?.role,
        content: typeof m?.content === "string" ? m.content : "",
        tool_call_id: m?.tool_call_id ?? null,
      })),
      tool_results: toolResults,
      system: String(system),
    };
  }

  async function handleMain(res, body, entry) {
    const messages = Array.isArray(body?.messages) ? body.messages : [];
    const lastUser = entry.last_user;
    const hasToolResult = messages.some((m) => m?.role === "tool");

    if (
      entry.system.includes("人设卡写作助手") ||
      entry.system.includes("世界书写作助手") ||
      entry.system.includes("主角卡写作助手")
    ) {
      const payload = entry.system.includes("人设卡写作助手")
        ? { name: "AI 辅助人设", content: "你是 AI 辅助生成的人设内容。" }
        : entry.system.includes("世界书写作助手")
        ? { name: "AI 辅助世界书", content: "这是 AI 辅助生成的世界书内容。" }
        : { name: "AI 辅助主角", content: "这是 AI 辅助生成的主角卡内容。" };
      await streamContent(res, [JSON.stringify(payload)], 0);
      return;
    }

    if (lastUser.includes("ERRORTEST")) {
      jsonResponse(res, 500, {
        error: { message: "fake upstream failure 500 detail" },
      });
      return;
    }

    if (lastUser.includes("STOPTEST")) {
      startSse(res);
      sseChunk(res, { content: "停止前已生成的部分" });
      await new Promise((resolve) => {
        let settled = false;
        const finish = () => {
          if (settled) return;
          settled = true;
          clearTimeout(timer);
          resolve();
        };
        const timer = setTimeout(finish, 6000);
        req_close_guard(res, finish);
      });
      if (!res.writableEnded && !res.destroyed) res.destroy();
      return;
    }

    if (lastUser.includes("TOOLTEST")) {
      if (hasToolResult) {
        await streamContent(
          res,
          ["工具调用完成，", "剧情继续。"],
          control.chunkDelayMs
        );
        return;
      }
      streamToolCalls(res, [
        {
          id: "call_vibrate_1",
          name: "vibrate",
          arguments: JSON.stringify({ level: 25 }),
        },
        {
          id: "call_table_list_1",
          name: "table_list",
          arguments: "{}",
        },
        {
          id: "call_stop_1",
          name: "stop",
          arguments: "{}",
        },
      ]);
      return;
    }

    const key = lastUser.trim();
    const count = (userCounts.get(key) ?? 0) + 1;
    userCounts.set(key, count);
    if (count > 1) {
      await streamContent(
        res,
        ["重新生成的回复：", "**新内容**"],
        control.chunkDelayMs
      );
      return;
    }
    if (lastUser.includes("重新生成")) {
      await streamContent(res, ["首次回复：", "**首次内容**"], control.chunkDelayMs);
      return;
    }
    await streamContent(res, NORMAL_MARKDOWN_CHUNKS, control.chunkDelayMs);
  }

  async function handleMemory(res, body, entry) {
    const messages = Array.isArray(body?.messages) ? body.messages : [];
    const hasToolResult = messages.some((m) => m?.role === "tool");
    const firstUser = messages.find((m) => m?.role === "user")?.content ?? "";
    const isCompression =
      entry.system.includes("独立记忆压缩模型") || firstUser.startsWith("【当前表】");

    if (isCompression) {
      const tableMatch = firstUser.match(/【当前表】[^\n]*（([a-z_]+)）/);
      const table = tableMatch?.[1] ?? "";
      const rowPart =
        firstUser.split("【本批记忆表行】")[1]?.split("【窗口外旧对话")[0] ?? "";
      const rowIds = [];
      if (table === "chronicle" && !hasToolResult) {
        for (const match of rowPart.matchAll(/"row_id"\s*:\s*(\d+)/g)) {
          rowIds.push(Number(match[1]));
        }
      }
      if (hasToolResult) {
        await streamContent(res, ["压缩完成：已按规则合并或改写记忆表。"], 0);
        return;
      }
      if (rowIds.length > 0) {
        await sleep(control.compressionDelayMs);
        streamToolCalls(res, [
          {
            id: "call_compress_delete_1",
            name: "table_delete",
            arguments: JSON.stringify({ table: "chronicle", row_ids: rowIds }),
          },
        ]);
        return;
      }
      await streamContent(res, ["当前表无需压缩。"], 0);
      return;
    }

    // Normal memory update (auto or manual).
    for (const marker of ["FAILMEM", "FAILMEM2"]) {
      if (firstUser.includes(marker) && !failedOnce.has(marker)) {
        failedOnce.add(marker);
        jsonResponse(res, 500, {
          error: { message: "fake memory upstream failure 500" },
        });
        return;
      }
    }

    await sleep(control.memoryDelayMs);
    if (hasToolResult) {
      await streamContent(res, ["记忆表更新完成。"], 0);
      return;
    }
    if (control.memoryUpsertNext) {
      control.memoryUpsertNext = false;
      streamToolCalls(res, [
        {
          id: "call_upsert_1",
          name: "table_upsert",
          arguments: JSON.stringify({
            table: "romance_targets",
            rows: [DEFAULT_ROW],
          }),
        },
      ]);
      return;
    }
    await streamContent(res, ["记忆整理完成（smoke）。"], 0);
  }

  function req_close_guard(res, finish) {
    // Fires when the HTTP client cancels/closes the streaming connection.
    res.once("close", finish);
    res.once("error", finish);
    res.socket?.once("close", finish);
  }

  const server = http.createServer(async (req, res) => {
    try {
      const path = (req.url || "/").split("?")[0];
      const body = await readJsonBody(req);
      if (body === null) {
        jsonResponse(res, 400, { error: { message: "invalid JSON" } });
        return;
      }
      const entry = record(buildEntry(req, path, body));
      entry.statusHint = "ok";
      if (path === "/main/v1/models" || path === "/mem/v1/models") {
        const ids =
          path === "/main/v1/models"
            ? ["main-model", "main-model-alt"]
            : ["memory-model", "memory-model-alt"];
        entry.statusHint = "models";
        jsonResponse(res, 200, {
          object: "list",
          data: ids.map((id) => ({ id, object: "model" })),
        });
        return;
      }
      if (path === "/main/v1/chat/completions") {
        await handleMain(res, body, entry);
        entry.statusHint = "sse";
        return;
      }
      if (path === "/mem/v1/chat/completions") {
        await handleMemory(res, body, entry);
        entry.statusHint = "sse";
        return;
      }
      entry.statusHint = "404";
      jsonResponse(res, 404, { error: { message: "not found" } });
    } catch (error) {
      if (!res.writableEnded && !res.destroyed) {
        try {
          jsonResponse(res, 500, { error: { message: String(error) } });
        } catch {
          // ignore
        }
      }
    }
  });

  await new Promise((resolve, reject) => {
    server.once("error", reject);
    server.listen(0, "127.0.0.1", resolve);
  });
  const port = server.address().port;

  return {
    port,
    control,
    requests,
    async close() {
      await new Promise((resolve) => {
        server.closeAllConnections?.();
        server.close(() => resolve());
      });
    },
  };
}
