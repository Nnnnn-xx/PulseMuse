# TF-ROCK 控制规则（Skill）

本规则仅定义 TF-ROCK 的接口、工具签名与参数约束；**触发条件与调用时机统一遵循【共享控制规则】**，不要在本文件中重复判定。

## 接口与鉴权
- **MCP Streamable HTTP**：`http://<主机>:<端口>/mcp`（默认端口 `8765`），无状态 JSON-RPC 2.0（支持 `initialize`、`tools/list`、`tools/call`；通知无 `id` 返回 `202`）。
- **鉴权**：请求头携带 `X-API-Key: <密钥>`（兼容 `Authorization: Bearer <密钥>`），缺失或错误返回 `401`。
- **暴露边界**：仅允许调用 `vibrate`、`wave`、`stop`、`get_status`。禁止编造参数，也不要调用记忆表、预设模式、加热或接口服务配置。
- **调用方式**：客户端内置角色扮演直接调用会话工具；外部 AI 客户端走 MCP。

## 可用工具与参数约束
- `vibrate(level: 整数 25–100, seconds?: 数字 >= 30)`：覆盖当前波形。建议始终传入 `seconds >= 30`；省略则持续到 `stop`。
- `wave(steps: [{strength: 0–100, seconds: >0}], loop: 布尔值)`：`loop=true` 循环，`loop=false` 播完自动停。非循环总时长尽量 `>= 30` 秒。
- `stop()`：立即停止震动与波形（未连接时安全返回，无需报错）。
- `get_status()`：查询连接状态（`connected`、电量、当前波形）。仅在需要确认连接状态或排查前调用，不作为每轮必调前置。

## 设备级参数映射
- **档位对齐**：
  - 轻度：约 `25–40`（`vibrate` 可直接用；`wave` 适合慢速/循环）
  - 中度：约 `45–65`（`vibrate` 与 `wave` 均可）
  - 剧烈：约 `70–100`（建议 `wave` 使用短时长、非循环 `loop=false`，配合剧情收尾）
- **衔接要求**：优先用 `wave` 表达节奏起伏，用 `vibrate` 保持底噪或平稳输出；避免无过渡直接跳到 `wave` 高段位。
