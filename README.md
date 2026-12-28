# PulseMuse

PulseMuse 是 TF-ROCK（网易春风 App 里叫“岩石训练器”）蓝牙震动玩具的电脑端控制器：Rust 桌面客户端（单个 EXE，推荐）+ Python 库/命令行/本地 HTTP API。客户端包含角色扮演 AI 对话、9 张核心记忆表与 MCP 接口。

协议逆向记录见 [docs/PROTOCOL.md](docs/PROTOCOL.md)；完整的逆向分析过程见 [docs/ANALYSIS.md](docs/ANALYSIS.md)；术语见 [GLOSSARY.md](GLOSSARY.md)；其它语言可参照协议文档重写。

## 项目结构

```
client/              Rust 桌面客户端（Tauri 2 + WebView2，单 EXE）
  src/               协议、BLE、WASAPI 回环采集、波形序列、AI 会话/模型/记忆表/提示词、共享工具层、HTTP 服务与 MCP
  ui/                界面（index.html / app.css / app.js；独立记忆表窗口 memory.html / memory.js）
  icons/             应用图标
  tauri.conf.json    Tauri 配置（主窗口、记忆表独立窗口权限）
  .cargo/config.toml crates.io 镜像（rsproxy，可按需删除或替换）
scripts/smoke_ai.mjs           发布版 EXE 全链路验收冒烟脚本（覆盖 3 个页签与 AI/接口服务）
scripts/smoke/fake_openai.mjs  冒烟脚本内置的本地假 OpenAI 兼容服务（不访问外网）
skills/tfrock-control/SKILL.md 默认控制规则（Skill），同时供外部 AI 作为独立 Skill 文件使用
docs/adr/           架构决策记录
tfrock/             Python 库 + 命令行 + 独立 HTTP 服务
  protocol.py        协议常量、组帧、通知解析（纯函数，无 IO）
  toy.py             同步客户端 Toy（后台事件循环 + bleak）
  wave.py            波形序列：强度/时长步骤校验与时间推进（纯逻辑）
  server.py          HTTP JSON API（可独立运行，不含 AI/MCP）
  cli.py             命令行入口
docs/PROTOCOL.md     协议逆向文档
```

## Rust 客户端

环境：Windows 11、Rust stable（MSVC 工具链）、WebView2 运行时（Windows 11 自带）。验收冒烟脚本另需 Node.js 24+（见下文“冒烟验收”）。

```
cd client
cargo build --release
.\target\release\tfrock-client.exe
```

- 产物是单个可执行文件，不依赖 Python 运行环境；本仓库 `dist\tfrock-client.exe` 为本机构建产物（可重新构建覆盖）
- `client\.cargo\config.toml` 将 crates.io 指向 rsproxy 镜像（国内加速）；网络可直接访问 crates.io 时可删除该文件。首次构建需要下载并编译依赖，耗时几分钟；之后增量构建很快
- 可选参数：`tfrock-client.exe --address <BLE地址>` 跳过按名称扫描直接连接；`--name <设备名>`（默认 `TF-ROCK`）。用电脑控制前先关闭手机上的“春风元力”App 或断开其中的设备连接
- 数据保存在安装目录（`tfrock-client.exe` 所在目录）：`config.json` 与 `ai.db`。目录需可写（不要放在 `Program Files` 等只读目录，或为其授予写权限）。测试/冒烟可用环境变量 `TFROCK_DATA_DIR` 指向临时目录，隔离 `config.json` 与 `ai.db`，不污染真实配置
- `config.json` 明文保存接口服务端口/密钥、主模型与记忆模型配置、控制规则（Skill）、系统提示词、思考等级、上下文预算、自动整理参数与界面主题（`appearance.theme`）；API Key 与接口服务密钥为本地明文（不使用系统密钥库）。接口服务两个开关不持久化，每次启动默认关闭
- 界面分为三个页签：**控制**、**接口服务**、**AI**；主窗口默认 1200×900（最小 1000×720），记忆表窗口默认 1180×800（最小 900×620）

### 控制页签（基础、波形定制、声音共鸣）

- 控制页签采用左右两列布局：左列为手动强度与预设模式，右列为波形定制与声音共鸣
- **基础**：手动强度滑块（0–50）、应用强度、停止、预设模式 1–10、加热开关；未连接时这些控件禁用，连接失败时显示错误信息和“重新连接”
- **波形定制**：按顺序配置每一步的强度（0–100%）与时长（秒，> 0），可单步执行，也可组合多步；顶部“循环”开关控制是否循环播放。界面显示按比例预览条与当前播放进度（第几步、当前强度、剩余秒数）；播放中可点“停止播放”或“停止”取消。非法强度/时长会在面板内给出校验提示；未连接时禁用播放
- **声音共鸣**：打开开关后通过 WASAPI loopback 采集系统默认播放设备的输出，实时计算音量并映射为 0–50 的震动强度（静音时为 0），强度变化时走 `0xFFB7` 无响应通道写入；系统停止播放后自动衰减到 0；关闭模式或点“停止”会发送 `stop`
  - 敏感度滑块（0–100，默认 50）：映射按 dB 线性处理，每 1 格约位移 0.4 dB，总范围 ±20 dB。拉高 → 同样的声音得到更高强度（小音量也可触发）；拉低 → 需要更大音量才有同等震动。界面实时显示系统音量 dB 与当前震动强度
  - 界面上的“系统音量”指映射前的原始音量；采集失败会在面板内提示并自动关闭声音共鸣
- 声音共鸣与波形播放互斥：开启其中一个会取消另一个；手动“应用强度”、预设模式或“停止”也会取消正在播放的波形
- 退出窗口时会停止接口服务、发送 `stop` 并断开蓝牙；退出时若设备已断开则不会发送 `stop`

### 接口服务（普通接口与 MCP 接口）

“接口服务”页签使用 **一个总开关**，开启后同一端口同时提供 **普通接口** 与 **MCP 接口**，共用端口与鉴权密钥：

- 开启即监听 `0.0.0.0:端口`；关闭则停止监听、释放端口；开关每次启动默认关闭（不持久化开启状态）
- 端口（默认 8765）与鉴权密钥（至少 8 个字符、不能含空白，可一键随机生成；首次启动无有效配置时会自动生成一个 24 字符随机密钥）在界面中配置；服务开启期间字段锁定，需先关闭再修改。端口/密钥在服务成功开启时保存到 `config.json`，下次启动沿用
- 首次开启时 Windows 防火墙可能询问，请允许专用网络访问
- 鉴权：所有接口路径必须携带请求头 `X-API-Key: <密钥>`（兼容 `Authorization: Bearer <密钥>`），否则返回 `401`。未知路径或方法/路径不匹配一律返回 `404`（先匹配路由，再做鉴权）；服务关闭时端口不可访问
- 页签内提供「AI 接入提示词」卡片，按当前端口与密钥生成配置说明，可一键复制后发给 AI
- 普通接口保持原有行为：`GET /status`、`POST /vibrate`、`POST /mode`、`POST /wave`、`POST /stop`、`POST /heat`；返回 `{"ok": true, ...状态}`；参数错误 `400`；鉴权失败 `401`；设备未连接 `503`（`/status` 及各控制命令均如此）。`/wave` 播放期间，`/vibrate`、`/mode`、`/wave`、`/stop` 都会先取消当前波形；`/heat` 不打断波形。`/wave` 支持 `steps` 数组或单步 `{"strength":..., "seconds":...}`，`loop=true` 循环直到停止；`/vibrate` 也支持可选 `seconds`（≥10，映射为单步定时震动，到期自动停止）
- MCP 接口位于同一端口的 `POST /mcp`，实现无状态 JSON-RPC 2.0 的 MCP Streamable HTTP（响应为 `application/json`，不保存 session、不提供 SSE/服务端推送）：
  - 支持 `initialize`（回显 `protocolVersion`，`capabilities.tools`、`serverInfo.name = tfrock-control`）、`tools/list`、`tools/call`；无 `id` 的通知返回 `202` 空响应；非法 JSON 请求体返回 `400` JSON-RPC 解析错误；未知方法/未知工具返回 JSON-RPC 错误
  - 只暴露与内置 AI 共用工具层的 4 个玩具控制工具：`vibrate(level: 0–50, seconds?: ≥10)`、`wave(steps: [{strength: 0–100, seconds: >0}], loop)`、`stop()`、`get_status()`；不暴露记忆表工具、预设模式、加热或接口服务配置
  - 工具结果以 MCP `content: [{type: "text", text: ...}]` 与 `isError` 返回：设备未连接时 `vibrate`/`wave` 返回可读错误（`设备未连接`）且 `isError: true`，`get_status` 返回 `connected: false` 且不报错，`stop` 幂等成功
  - 示例（PowerShell/curl 均同）：

```
curl -X POST http://127.0.0.1:8765/mcp -H "X-API-Key: <密钥>" -H "Content-Type: application/json" \
  -d "{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"initialize\",\"params\":{\"protocolVersion\":\"2025-03-26\"}}"
curl -X POST http://127.0.0.1:8765/mcp -H "X-API-Key: <密钥>" -H "Content-Type: application/json" \
  -d "{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"tools/list\",\"params\":{}}"
curl -X POST http://127.0.0.1:8765/mcp -H "X-API-Key: <密钥>" -H "Content-Type: application/json" \
  -d "{\"jsonrpc\":\"2.0\",\"id\":3,\"method\":\"tools/call\",\"params\":{\"name\":\"get_status\",\"arguments\":{}}}"
```

- 仓库同时提供默认控制规则 Skill 文件 [`skills/tfrock-control/SKILL.md`](skills/tfrock-control/SKILL.md)，内容与 AI 设置中内置的默认“控制规则（Skill）”完全一致，供外部 AI 客户端配合 MCP 使用

### AI 页签

AI 页签包含顶栏会话区、上下文用量条、流式聊天区、记忆表操作条与输入区：

- **会话**：顶部下拉切换会话 + “新建会话” + “记忆表” + “设置”。新建会话必须选择人设卡与主角卡，世界书可选（“无”），然后填写会话名称创建；创建后自动选中新会话。会话支持重命名与删除（删除前确认，并同时删除该会话的消息与记忆表数据）。被会话引用的人设、主角卡或世界书不能直接删除，会给出引用数量提示
- **聊天**：消息区仅渲染两侧气泡——右侧“我的对话”和左侧 AI 输出，均支持基础 Markdown：`**粗体**`、`*斜体*`/`_斜体_`、行内代码、代码块、有序/无序列表、`http(s)` 链接与换行；原始 HTML 一律转义为文本，不插入/执行脚本或图片，不提供旁白样式
  - Enter 发送、Shift+Enter 换行；生成中显示“停止生成”，点击后中断请求并保留已生成的部分回复；“重新生成”重试最后一条 AI 回复；“复制”复制任意一条消息的原始文本（未渲染 Markdown 的原文）
  - 输入框下方可设置主模型思考等级（低（默认）/ 中 / 高 / 不发送）；默认发送 `reasoning_effort: "low"`，选择“不发送”时不附带该字段
  - 不提供消息编辑、单条消息删除、swipe/多分支回复、人设导入导出
  - 主模型接口报错（含上下文超长）、流式中断、工具调用失败、工具轮数超限、记忆整理/压缩失败都会在输入区下方以清晰错误提示展示，保留已有消息与已输入文本；主模型的 API Key 可为空，不向接口发送温度等额外参数（思考等级除外），使用服务端默认
  - 主模型调用 `vibrate` / `wave` / `stop` 时不会立即震动：工具调用先排队，等本轮 AI 回复正文显示后由前端确认再执行；AI 页签输入框上方的状态栏默认只显示当前震动/待机状态，点击展开游戏化 HUD，显示实时波形、倒计时、强度/模式/循环以及当前会话的记忆表数据，失败时显示可读错误
- **AI 设置（9 个分段）**：外观（跟随系统 / 浅色 / 深色，浅色与深色同时作用于控制、接口服务、AI 页签和震动状态栏）、主模型、记忆模型、主角卡、人设、世界书、AI 写卡、系统提示词、控制规则。
  - **主模型**：Base URL、模型名称、API Key（可空）与上下文预算（tokens，默认 `500000`）。Base URL 需以 `http://` 或 `https://` 开头
  - **记忆模型**：独立配置 Base URL、模型名称、API Key（可空）；提供“一键复制主模型配置”。另含自动整理间隔（层，默认 `2`）与整理参考层数（层，默认 `3`），均为不小于 1 的整数；层指对话时间线上的一条消息（用户消息或 AI 消息各占 1 层）
  - **主角卡**：添加/编辑/删除；名称与内容不能为空；被会话引用时不可删除；创建会话时必选一张。不同故事可定义不同主角卡；默认没有内置主角卡
  - **人设**：添加/编辑/删除；名称与内容不能为空；被会话引用时不可删除；修改人设后引用它的会话下一次请求立即生效。首次启动会内置一张“夏澄”青梅竹马人设卡，可自由编辑或删除
  - **世界书**：添加/编辑/删除；名称与内容不能为空；可为“无”；被会话引用时不可删除；修改后下一次请求立即生效
  - **AI 写卡**：使用主模型 API 与内置写卡提示词，选择类型（人设卡 / 世界书 / 主角卡）并输入写作要求，生成名称与内容后可继续修改并保存为对应卡片
  - **系统提示词**：全局可编辑文本，位于每次主模型请求最前面，用于调整文风与写作规则；默认预填适配本项目的成人向写作规则（所有角色均为成年人、双方自愿、禁止未成年人与真实人物等），支持“恢复默认”；保存后下一次请求立即生效，不能为空
  - **控制规则（Skill）**：全局可编辑文本，默认预填内置内容（与 `skills/tfrock-control/SKILL.md` 同一文案），每次主模型请求都会注入；保存后下一次请求立即生效，不能为空。它只包含何时/如何控制玩具的规则，记忆表维护与压缩规则属于固定系统提示，不可编辑
- **默认控制规则要点**：仅在亲密、性爱或明显情欲张力场景配合剧情控制玩具；人设与世界书永远优先；不提及工具/接口/不切换旁白口吻、不打断角色扮演；强度渐进（约 10–20 轻度、25–35 中等、40–50 强烈）；`vibrate` 始终传 `seconds` 且至少 10 秒，非循环波形总时长尽量 ≥10 秒，避免用户还没读完回复就结束；波形配合节奏（前戏/缓慢可循环，高潮/急切更短更强且非循环）；先完成剧情描写再在回复末尾调用控制工具；场景切换/停顿/结束时调用 `stop`；设备未连接不反复重试、不向用户展示技术错误；不编造接口外参数。AI 控制不受额外应用层开关或额外强度上限限制（设备协议范围：`vibrate` 0–50，`wave` 强度 0–100%），并保留随时停止能力
- **主模型工具与提示词**：
  - 主模型系统提示顺序固定为：系统提示词 → 控制规则（Skill）→ 主角卡 → 人设 → 世界书（可选）→ 9 张核心表的清理规则 → 按注入配置生成的记忆表内容 → 记忆表使用/冲突规则（阶段性快照、最近文本优先、不得向用户提表、最近 5 轮查不到再用只读工具）
  - 人设、世界书、系统提示词与 Skill 中的 `{{Username}}`（兼容 `{{user}}` / `{{username}}` 等大小写写法）会替换为当前会话所选主角卡名称；未选择主角卡时替换为“用户”
  - 主模型可调用 4 个玩具控制工具 `vibrate` / `wave` / `stop` / `get_status`，以及只读记忆表工具 `table_list` / `table_describe` / `table_read`（默认按最近更新返回 20 行与总数，`query` 可做包含匹配，`limit` 默认 20、上限 100）；**没有**写入记忆表的工具。每条用户消息最多 20 轮工具调用。`vibrate` 支持可选 `seconds`（≥10，定时震动）；`vibrate` / `wave` / `stop` 在回复显示后执行，`get_status` 与只读记忆表工具立即执行
  - 每次请求只附带最近 5 个来回（最多 10 条消息）的对话文本；更早消息不会发给主模型，原始消息永不删除
  - 工具调用失败、设备未连接（如 `vibrate` 返回可读的 `设备未连接`、`get_status` 返回 `connected: false`）不会中断剧情继续
- **9 张核心记忆表**：表结构与清理规则是内置固定 JSON 定义（不支持模板导入或界面改列/改表/改规则），行数据以 JSON 保存在 `ai.db`，AI 通过结构化工具而非 SQL 读写。每张表的列名、类型、长度/格式约束、唯一键、默认注入方式与完整规则可在记忆表窗口查看：

| 表 ID | 名称 | 唯一键 | 默认注入方式 |
|---|---|---|---|
| `protagonist_info` | 主角信息表（单行 `row_id=1`） | 单行 | 整表 |
| `romance_targets` | 恋爱对象表 | 姓名 | 索引+关键词命中（索引：姓名、一句话介绍、对主角态度；关键词：姓名） |
| `important_characters` | 重要角色表 | 姓名 | 索引+关键词命中（索引：姓名、一句话介绍；关键词：姓名） |
| `character_relations` | 人物关系表 | 人物A+人物B（无序对） | 索引+关键词命中（索引列为空，按关键词 人物A/人物B 命中整行） |
| `present_characters` | 在场角色表 | 姓名 | 整表 |
| `instant_physiology` | 即时生理反应表 | 姓名 | 整表 |
| `nsfw_info` | NSFW信息表 | 姓名 | 索引+关键词命中（索引列为空，按关键词 姓名 命中整行） |
| `romance_diary` | 恋爱日记表 | 无自然键（`row_id` 自动分配，多行） | 索引+关键词命中（索引：写作角色、事件类型；关键词：写作角色） |
| `chronicle` | 纪要表 | 编码索引（`AM0001` 起） | 索引+关键词命中（索引：编码索引、时间跨度、概览；关键词：编码索引） |

  - **注入方式**（每张表可独立切换并即时保存，按会话生效）：`整表`（总是注入整表内容）/ `索引+关键词命中`（索引始终注入，命中关键词的行整行注入）/ `仅工具读取`（不注入，仅 AI 通过工具读取）。关键词匹配范围为主模型请求时的最近 5 个来回对话 + 当前用户输入
  - 注入格式为带表名和列名的可读文本块；初始内容为空，由记忆模型按各表规则维护或用户在记忆表窗口编辑
- **独立记忆表窗口**：点击 AI 页签“记忆表”打开独立可缩放窗口（约 960×640）。左侧列出 9 张表、行数与当前注入方式；右侧网格展示 `row_id`（只读，自动分配不复用）与全部列，支持：
  - 单元格编辑（失焦/Enter 即时保存，校验列名/类型/长度/格式/唯一键，失败显示错误并还原）
  - 新增行（单行表已有行时禁用新增）与删除行（确认后删除，所有表均可由用户删除）
  - “规则说明”查看表摘要、列约束表与完整清理规则
  - 切换该表注入方式（整表 / 索引+关键词 / 仅工具读取）
  - “刷新”；窗口在切换会话后再次点击“记忆表”会复用并切换到当前会话；表格操作与 AI 写入共用校验与存储层并串行提交，避免并发写坏
- **记忆模型的整理、压缩与上下文预算**：
  - 每次 AI 回复完成后，若距上次整理新增层数达到“自动整理间隔”（默认 2 层，即每 1 个来回）则后台异步触发记忆整理，界面显示“正在整理记忆…”；下一条用户消息发送前若整理未完成，会等待它完成并在界面显示等待状态。整理参考窗口为最近“整理参考层数”条消息（默认 3 条，用户与 AI 均包含）
  - 记忆模型可用工具：只读 `table_list`、`table_describe`、`table_read` 与写入 `table_upsert`、`table_delete`，最多 20 轮工具调用；`table_upsert` 按 `row_id` 或唯一键匹配更新（部分合并），不存在则插入；校验失败返回可读错误供模型重试。普通整理模式下，AI 只允许删除在场角色表与即时生理反应表的行（场景切换），其它表的删除只能由用户在记忆表窗口确认执行
  - 自动整理失败时显示“记忆整理失败”，提供“重试更新”与“跳过并继续发送”；失败状态下发送会被阻止并保留输入，跳过会推进层基线并继续发送保留的消息，重试成功后输入仍保留、需再次点击发送。也可随时点击“立即更新记忆表”手动触发同一整理任务（失败时有“重试”，成功后显示轮数/新增/更新/删除行摘要）
  - 上下文用量条显示已用 / 预算 tokens、百分比，可展开分段明细：系统提示词、控制规则(Skill)、主角卡、人设、世界书、表规则、记忆表使用说明、注入记忆表、最近消息、工具定义。估算规则：CJK 字符约 1 token/字，其它字符约 4 字符/token（向上取整），包含工具定义。预算为客户端估算上限而非模型真实窗口；发送前、记忆更新后、压缩后、表格编辑后刷新
  - 估算超过预算时**不截断**，先由记忆模型执行压缩任务（显示“正在压缩记忆表…（第 n/2 次）”）：按表分块读写，允许合并并删除纪要表、恋爱日记表的旧行，可把最近 5 个来回之外未入表的旧对话补入这两张表；在场角色表、即时生理反应表按原规则重写/删行；其它表只能改写已有字段，不能新增/删除旧行。最近 5 个来回的消息原文保持不变，不生成独立摘要，不删除任何原始消息。成功后显示结果摘要（如合并/删除行数与缩减的估算 tokens）
  - 压缩后重新估算，仍超预算最多再压缩一次（共 2 次）；两次后仍超则不发送主模型请求，展开占用明细并显示错误（含分段占用），保留输入；压缩失败同样给出可读错误并保留输入。调整预算或精简记忆表内容后可再次发送。若模型接口返回上下文超长错误，会原样提示并建议调低预算/换模型
  - 其它默认限制：主模型与记忆模型工具循环均最多 20 轮；主模型请求只带最近 5 个来回（最多 10 条消息）；不支持消息编辑、单条删除、swipe/多分支、人设导入导出、独立滚动摘要、向量/嵌入检索、AI 控制预设模式/加热/接口服务配置

### 数据文件与默认路径

- `config.json`：位于 `TFROCK_DATA_DIR`（若设置）否则 EXE 所在安装目录。保存 `port`、`api_key`、`appearance.theme` 及 `ai` 下的 `main_model`、`memory_model`、`skill`、`system_prompt`、`reasoning_effort`、`context_budget`、`auto_interval_layers`、`auto_ref_layers`；接口服务开关状态不写入
- `ai.db`：位于同一数据目录的 SQLite 数据库，保存人设、主角卡（`user_cards`）、世界书、会话、消息、每会话记忆表行数据与注入方式、记忆表计数器、自动整理调度状态、上次摘要与内置人设种子标记（`app_meta`）。删除会话会级联删除该会话的消息与记忆表数据

### 冒烟验收

发布版 EXE 的可重复全链路验收脚本不依赖外部网络或真实 BLE/音频设备：

- 要求：Windows + WebView2、Node.js 24+（使用内置 `WebSocket`、`fetch`、`node:sqlite`、`child_process`，无需安装 npm 依赖）
- 运行方式（在仓库根目录）：

```
cd client
cargo test
cargo build --release
cd ..
node scripts/smoke_ai.mjs --exe dist/tfrock-client.exe
```

  省略 `--exe` 时默认依次查找 `dist/tfrock-client.exe` 与 `client/target/release/tfrock-client.exe`（也可用环境变量 `TFROCK_EXE`）。`--keep` 会保留临时数据/WebView2 目录便于排查。失败时输出失败步骤、控制台/页面错误与最近的假模型请求摘要，退出码非 0
- 隔离：脚本在系统临时目录创建新的 `TFROCK_DATA_DIR` 与 WebView2 用户数据目录，使用随机空闲端口启动 EXE 与本地假 OpenAI 兼容服务（覆盖主模型与记忆模型）；不读写 `dist`/安装目录旁的 `config.json`、`ai.db`，也不会启动真实 BLE/音频采集操作（声音页签只验证开关/敏感度与可读错误）
- 覆盖内容：3 个页签及原有基础/波形定制/声音共鸣/接口服务无 BLE 回归；内置人设、主角卡、AI 写卡、系统提示词与延迟设备控制；人设/世界书/会话 CRUD、引用保护、新建会话必填人设与主角卡、可选世界书；AI 九段设置、主题切换与复制主模型、预算/整理参数持久化；Enter/Shift+Enter、流式 Markdown 与原始 HTML 转义、停止保留部分、重新生成、复制、API 错误；控制规则 Skill 保存与重启注入、主模型玩具工具调用及断开可读结果；9 张记忆表独立窗口（作为第二个 CDP 页面目标）编辑/新增/删除/规则/注入方式、手动更新工具写入数据库校验、注入方式影响下一次主模型请求；自动整理后台状态与发送等待、失败重试/跳过；上下文用量分段、超预算压缩摘要、仍超阻止与调预算重试；接口服务双开关校验、MCP-only/双开/全关、401/404/503/202、MCP 4 工具与 `/mcp` 调用、端口释放、重启默认关闭；两次重启后消息、记忆表、注入方式与配置持久化；主窗口与记忆表窗口零控制台/页面错误；以及数据库持久化校验。成功时打印 `SMOKE_AI_OK`

## Python 库 / 命令行 / 独立 HTTP 服务（可选）

环境：Python 3.10+ 及 `bleak`（可 `pip install -e .`）。仅使用 Python 库/命令行/独立 HTTP 服务时需要安装，Rust 客户端不依赖 Python。Python 的独立 HTTP 服务不包含 AI、记忆表或 MCP 接口。

在项目根目录：

```
python -m tfrock scan
python -m tfrock status
python -m tfrock vibrate 30
python -m tfrock vibrate 30 --seconds 30
python -m tfrock vibrate 30 --keep
python -m tfrock mode 3 --seconds 15
python -m tfrock stop
python -m tfrock heat on
python -m tfrock heat off
python -m tfrock wave 30:5 50:10 10:20
python -m tfrock wave 30:10 --loop
python -m tfrock serve --port 8765
```

通用参数：`--address <BLE地址>` 跳过扫描直接连接；`--name` 指定设备名（默认 `TF-ROCK`）。

强度约定：接口强度为 0–50，对应官方 App 的 0–100 滑块（推断 App 数值 ≈ 本接口 level × 2）。
预设模式共 10 个（1–10）。`vibrate` 和 `mode` 默认在 `--seconds`（默认 10 秒）后自动执行 `stop`；加 `--keep` 则发送后立即退出。`wave` 的步骤格式为 `强度%:秒`，不循环时播完自动 `stop`，`--loop` 循环到 Ctrl+C。

### Python 库

```python
from tfrock import Toy

with Toy() as toy:            # 自动扫描名字 TF-ROCK（取信号最强的）
    toy.vibrate(30)           # 0..50，写 0xFFB5（有响应）
    print(toy.status.state, toy.status.mode, toy.status.battery)
# with 退出时：发送 stop + 断开

toy = Toy(address="XX:XX:XX:XX:XX:XX").connect()
toy.vibrate(30)
toy.set_mode(3)               # 预设模式 1..10
toy.heat(True)
toy.vibrate(40, fast=True)    # 走 0xFFB7 无响应写入，适合高频连续更新/渐变
toy.stop()
toy.disconnect()              # 仅断链路，不发 stop
```

- `toy.status`：最近一次状态回执（`Status`：`fields` / `battery` / `state` / `running` / `mode` / `heating`）
- `toy.status_dict()`：返回字典，便于打印或转 JSON
- `toy.last_error`：最近一次错误帧（`DeviceError`）
- `toy.on_notification`：回调函数，签名 `(Status | DeviceError | RawNotification) -> None`，在 BLE 线程执行
- 参数校验：`level` 0..50、`mode` 1..10，超范围时在本地抛出 `ValueError`
- 波形序列可用 `tfrock.wave` 的 `WaveStep` / `parse_steps` / `WaveSequencer`（纯逻辑，由调用方按时间驱动）

> **注意**：BLE 断开不会使玩具停止震动（实测），必须发送 `stop` 或让玩具关机。
> 命令行 `vibrate` 和 `mode` 默认到期自动执行 `stop`；`--keep` 与 `Toy.disconnect()` 不会自动 `stop`；
> 手动调用 `disconnect()` 前请先执行 `stop()`。

## 普通 HTTP JSON API

以下普通接口由 Rust 客户端的“接口服务”页签在开启“普通接口”时托管（监听 `0.0.0.0`，端口和密钥在界面配置），也可由 Python 的 `serve` 命令独立运行（默认监听 `127.0.0.1`、不鉴权，加 `--key` 后需请求头 `X-API-Key`，兼容 `Authorization: Bearer`）；MCP 接口仅由 Rust 客户端提供（见上文“接口服务”）。Rust 客户端关闭对应开关或路径未知时返回 `404`；鉴权失败 `401`；参数错误 `400`；连不上设备 `503`。

```
python -m tfrock serve --host 127.0.0.1 --port 8765
python -m tfrock serve --host 0.0.0.0 --port 8765 --key <密钥>
```

| 方法 | 路径 | 请求体 | 说明 |
|---|---|---|---|
| GET | `/status` | — | 当前状态（设备未连接时 Rust 客户端返回 503） |
| POST | `/vibrate` | `{"level": 30}` 或 `{"level": 30, "seconds": 15}` | 手动强度 0–50；可选 `seconds` ≥10 定时自动停止 |
| POST | `/mode` | `{"mode": 3}` | 预设模式 1–10 |
| POST | `/wave` | `{"steps": [{"strength": 30, "seconds": 5}, {"strength": 50, "seconds": 10}, {"strength": 10, "seconds": 20}], "loop": false}` | 波形序列：`strength` 为 0–100%（映射到设备 0–50），`seconds` > 0；`loop=true` 循环直到停止；也支持单个步骤 `{"strength": 30, "seconds": 10}` |
| POST | `/stop` | `{}` | 停止震动并取消波形 |
| POST | `/heat` | `{"on": true}` | 加热开关（不打断波形） |

返回 `{"ok": true, ...状态}`；参数错误 400；鉴权失败 401；连不上设备 503。`/wave` 播放期间，`/vibrate`、`/mode`、`/wave`、`/stop` 都会先取消当前波形；`/heat` 不打断波形。循环波形需调用 `/stop`（或 `/vibrate`、`/mode`、新的 `/wave`）结束。

独立运行 `serve` 时启动会先连接一次设备：连接失败会输出排查提示并以非 0 状态退出，不进入服务。运行期间连接断开时，处理请求会再尝试重连一次，失败返回 503。Rust 客户端托管的普通接口在设备未连接时直接返回 503。

curl 示例（独立运行且未设置 `--key` 时去掉 `X-API-Key` 头；Rust 客户端将 `X-API-Key` 换成界面中的密钥）：

```
curl http://127.0.0.1:8765/status -H "X-API-Key: <密钥>"
curl -X POST http://127.0.0.1:8765/vibrate -H "X-API-Key: <密钥>" -H "Content-Type: application/json" -d "{\"level\": 30}"
curl -X POST http://127.0.0.1:8765/wave -H "X-API-Key: <密钥>" -H "Content-Type: application/json" -d "{\"steps\":[{\"strength\":30,\"seconds\":5},{\"strength\":50,\"seconds\":10},{\"strength\":10,\"seconds\":20}],\"loop\":false}"
curl -X POST http://127.0.0.1:8765/stop -H "X-API-Key: <密钥>" -H "Content-Type: application/json" -d "{}"
```

PowerShell 示例：

```
Invoke-RestMethod -Uri http://127.0.0.1:8765/vibrate -Method Post -ContentType "application/json" -Headers @{"X-API-Key"="<密钥>"} -Body '{"level":30}'
```

## 已知行为与注意事项

- 断开连接**不会**停止震动或预设模式（实测重连后 `state` 仍为 1）；客户端退出时会主动发送 `stop`，进程被强杀/断电则不会
- 设备无配对、无加密；MTU 默认 23 就够（命令帧只有 7 字节）
- 官方 App 连接后会发一次握手 `00 20 00 01 00`；实测不握手也能控制
- 声音共鸣采集的是系统默认播放设备（改为其它输出设备后可重新开关声音共鸣）
- 接口服务普通接口与 MCP 接口共享端口/密钥，鉴权接受 `X-API-Key` 与 `Authorization: Bearer`；关闭的接口路径返回 404，鉴权失败 401；每次启动两个开关默认关闭，更换端口/密钥需先关闭服务再重新开启
- MCP 为无状态 Streamable HTTP（仅 `POST /mcp`、无 session、无旧版 HTTP+SSE/stdio），通知返回 202 空响应；只暴露 `vibrate`、`wave`、`stop`、`get_status` 四个玩具工具
- 若 BLE 报错或扫描不到 `TF-ROCK`：确认 Windows 蓝牙已打开；先关闭再打开 Windows 蓝牙开关；玩具刚断开后可能需要几秒才重新广播；连续命令之间留 2–8 秒，或保持客户端连接
- `0xFF00` 服务（`0xFF01` 特征）没发现用途，官方 App 未使用
