# PulseMuse

PulseMuse 是蓝牙互动设备的电脑端控制器，当前支持 TF-ROCK（网易春风 App 里叫“岩石训练器”），提供 Rust 桌面客户端（单个 EXE，推荐）和 Python 库/命令行/本地 HTTP API。桌面客户端包含设备控制、AI 角色扮演对话、10 张核心记忆表与 MCP 接口，设备层按可扩展架构设计。

协议逆向记录见 [docs/PROTOCOL.md](docs/PROTOCOL.md)，完整分析过程见 [docs/ANALYSIS.md](docs/ANALYSIS.md)，术语见 [GLOSSARY.md](GLOSSARY.md)。

## 功能概览

- **设备控制**：BLE 扫描与设备选择、手动强度（0–50）、预设模式 1–10、加热、波形序列（多步强度/时长，可循环）、声音共鸣（WASAPI 回环采集系统音量，按敏感度映射为震动强度）
- **AI 角色扮演**：流式对话、Markdown 渲染、多会话、人设（含可选开场白）与世界书、AI 辅助写卡、可编辑系统提示词与控制规则（Skill）、10 张记忆表（含全局数据表）、上下文用量与超预算压缩、思考等级、震动状态栏与可展开 HUD
- **模型配置**：多供应商管理（名称、Base URL、API Key）、从供应商获取并勾选模型、模型列表、三个 AI 角色（主对话、记忆整理、辅助写卡）分别选择模型与默认思考强度
- **接口服务**：一个总开关，同一端口同时提供普通 HTTP 接口与 MCP 接口，共用端口和鉴权密钥；界面提供可一键复制的 AI 接入提示词
- **外观**：浅色、深色、跟随系统，覆盖主界面、震动状态栏和记忆表窗口
- **Python 可选组件**：库、命令行和独立 HTTP 服务，不包含 AI、记忆表或 MCP

## 当前支持的设备

| 设备 | 连接方式 | 已支持功能 | 协议 / 控制规则 |
|---|---|---|---|
| TF-ROCK（网易春风“岩石训练器”） | BLE，广播名 `TF-ROCK` | 震动、预设模式 1–10、加热、波形序列、声音共鸣 | [docs/PROTOCOL.md](docs/PROTOCOL.md) / [skills/tfrock-control/SKILL.md](skills/tfrock-control/SKILL.md) |

当前仅 TF-ROCK 已实现。控制页签可扫描附近蓝牙设备，选择设备与类型后连接；选择保存在 `config.json` 的 `device` 字段。后续设备放在 `client/src/devices/<name>/`，通过通用 `Device` 抽象接入；共享控制规则在 `skills/roleplay-control/SKILL.md`，每个设备对应自己的控制 Skill，新增设备不需要改写现有工具、MCP、HTTP 或 AI 对话层。伸缩、旋转等新模式通过新增设备能力和动作接入。

## 项目结构

```
client/              Rust 桌面客户端（Tauri 2 + WebView2，单 EXE）
  src/               协议、BLE、声音采集、波形、AI 会话/模型/记忆表、工具层、HTTP 服务与 MCP
  ui/                主界面与独立记忆表窗口
scripts/smoke_ai.mjs           发布版 EXE 全链路验收脚本
scripts/smoke/fake_openai.mjs  验收脚本内置的本地假 OpenAI 服务
skills/roleplay-control/SKILL.md 共享角色扮演控制规则
skills/tfrock-control/SKILL.md   TF-ROCK 设备控制规则
skills/ble-protocol-analysis/SKILL.md 蓝牙协议分析流程
docs/               协议文档、分析记录与 ADR
tfrock/             Python 库、命令行与独立 HTTP 服务
```

## 快速开始

环境：Windows 11、Rust stable（MSVC 工具链）、WebView2 运行时（Windows 11 自带）。验收脚本另需 Node.js 24+。

```
cd client
cargo build --release
.\target\release\tfrock-client.exe
```

- 产物是单个可执行文件，不依赖 Python；`dist\tfrock-client.exe` 为本机构建产物
- 可选参数：`--address <BLE地址>` 跳过扫描直接连接；`--name <设备名>`（默认 `TF-ROCK`）。使用前先关闭手机上的“春风元力”App 或断开其中的设备连接
- 数据保存在 EXE 所在目录：`config.json` 与 `ai.db`。目录需可写，不要放在 `Program Files` 等只读目录
- 测试或冒烟可用环境变量 `TFROCK_DATA_DIR` 指向临时目录，隔离 `config.json` 与 `ai.db`
- `config.json` 明文保存设备选择（`device`）、接口服务端口/密钥、供应商与模型列表、角色模型与默认思考强度、控制规则、系统提示词、上下文预算、自动整理参数与主题；API Key 与接口密钥为本地明文。接口服务开关不持久化，每次启动默认关闭
- 主窗口默认 1400×900（最小 1120×720），记忆表窗口默认 1180×800（最小 900×620）

## 接口服务

“接口服务”页签使用一个总开关，开启后同一端口同时提供普通接口与 MCP 接口：

- 监听 `0.0.0.0:端口`，默认端口 8765；关闭即停止监听并释放端口
- 鉴权使用 `X-API-Key: <密钥>`（兼容 `Authorization: Bearer <密钥>`）；鉴权失败返回 401，未知路径或方法不匹配返回 404，参数错误返回 400，设备未连接返回 503
- 普通接口：`GET /status`、`POST /vibrate`、`POST /mode`、`POST /wave`、`POST /stop`、`POST /heat`
- MCP 接口：`POST /mcp`，无状态 JSON-RPC 2.0 Streamable HTTP，提供 `vibrate`、`wave`、`stop`、`get_status` 四个工具
- 页签内的“AI 接入提示词”会按当前端口和密钥生成配置说明，可一键复制后发给 AI
- 首次开启时 Windows 防火墙可能询问，请允许专用网络访问

## 冒烟验收

```
cd client
cargo test
cargo build --release
cd ..
node scripts/smoke_ai.mjs --exe dist/tfrock-client.exe
```

脚本在临时目录创建隔离的数据目录和 WebView2 用户目录，使用本地假 OpenAI 服务，不访问外网，也不操作真实 BLE 或音频设备。省略 `--exe` 时默认查找 `dist/tfrock-client.exe` 与 `client/target/release/tfrock-client.exe`；`--keep` 保留临时目录便于排查。成功时输出 `SMOKE_AI_OK`。

## Python 组件（可选）

需要 Python 3.10+ 与 `bleak`（可 `pip install -e .`）。Rust 客户端不依赖 Python。

```
python -m tfrock scan
python -m tfrock status
python -m tfrock vibrate 30
python -m tfrock vibrate 30 --seconds 30
python -m tfrock mode 3 --seconds 15
python -m tfrock stop
python -m tfrock heat on
python -m tfrock wave 30:5 50:10 10:20
python -m tfrock serve --port 8765
```

通用参数：`--address <BLE地址>` 跳过扫描直接连接；`--name` 指定设备名（默认 `TF-ROCK`）。`vibrate` 和 `mode` 默认在 `--seconds`（默认 10 秒）后自动 `stop`，加 `--keep` 则发送后立即退出；`wave` 步骤格式为 `强度%:秒`，`--loop` 循环到 Ctrl+C。Python 的独立 HTTP 服务默认监听 `127.0.0.1`、不鉴权，加 `--key` 后需请求头 `X-API-Key`。

## 已知行为

- BLE 断开不会使玩具停止震动，必须发送 `stop` 或关机；客户端退出时会主动发送 `stop`，进程被强杀或断电则不会
- 设备无配对、无加密；MTU 默认 23 即可
- 声音共鸣采集系统默认播放设备，切换输出设备后可重新开关声音共鸣
- MCP 为无状态 Streamable HTTP（仅 `POST /mcp`，无 session、无旧版 HTTP+SSE/stdio）
- 若 BLE 报错或扫描不到 `TF-ROCK`：确认 Windows 蓝牙已打开；先关闭再打开蓝牙开关；玩具刚断开后可能需要几秒才重新广播；连续命令之间留 2–8 秒，或保持客户端连接
