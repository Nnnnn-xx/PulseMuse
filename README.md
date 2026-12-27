# tfrock

TF-ROCK（网易春风 App 里叫“岩石训练器”）蓝牙震动玩具的电脑端控制器：Rust 桌面客户端（单个 EXE，推荐）+ Python 库/命令行/本地 HTTP API。

协议逆向记录见 [docs/PROTOCOL.md](docs/PROTOCOL.md)；完整的逆向分析过程见 [docs/ANALYSIS.md](docs/ANALYSIS.md)；其它语言可参照协议文档重写。

## 项目结构

```
client/              Rust 桌面客户端（Tauri 2 + WebView2，单 EXE）
  src/               协议、BLE、WASAPI 回环采集、波形序列、AI 设置与会话存储、HTTP 服务、控制器
  ui/                界面（index.html / app.css / app.js）
  icons/             应用图标
  tauri.conf.json    Tauri 配置（480×610 窗口、开启全局 API）
  .cargo/config.toml crates.io 镜像（rsproxy，可按需删除或替换）
tfrock/              Python 库 + 命令行 + 独立 HTTP 服务
  protocol.py        协议常量、组帧、通知解析（纯函数，无 IO）
  toy.py             同步客户端 Toy（后台事件循环 + bleak）
  wave.py            波形序列：强度/时长步骤校验与时间推进（纯逻辑）
  server.py          HTTP JSON API（可独立运行）
  cli.py             命令行入口
docs/PROTOCOL.md     协议逆向文档
```

## Rust 客户端

环境：Windows 11、Rust stable（MSVC 工具链）、WebView2 运行时（Windows 11 自带）。

```
cd client
cargo build --release
.\target\release\tfrock-client.exe
```

- 产物是单个可执行文件，不依赖 Python 运行环境；本仓库 `dist\tfrock-client.exe` 为本机构建产物（可重新构建覆盖）
- `client\.cargo\config.toml` 将 crates.io 指向 rsproxy 镜像（国内加速）；网络可直接访问 crates.io 时可删除该文件。首次构建需要下载并编译依赖，耗时几分钟；之后增量构建很快
- 可选参数：`tfrock-client.exe --address <BLE地址>` 跳过按名称扫描直接连接；`--name <设备名>`（默认 `TF-ROCK`）。用电脑控制前先关闭手机上的“春风元力”App 或断开其中的设备连接
- 数据保存在安装目录（`tfrock-client.exe` 所在目录）：`config.json` 与 `ai.db`。目录需可写（不要放在 `Program Files` 等只读目录，或为其授予写权限）
- 界面分为五个页签：
  - **基础**：手动强度滑块（0–50）、应用强度、停止、预设模式 1–10、加热开关；未连接时这些控件禁用，连接失败时显示错误信息和“重新连接”
  - **波形定制**：按顺序配置每一步的强度（0–100%）与时长（秒），可单步执行，也可组合多步；顶部“循环”开关控制是否循环播放。界面显示按比例预览条与当前播放进度（第几步、当前强度、剩余秒数）；播放中可点“停止播放”或“停止”取消
  - **声音共鸣**：打开开关后通过 WASAPI loopback 采集系统默认播放设备的输出，实时计算音量并映射为 0–50 的震动强度（静音时为 0），强度变化时走 `0xFFB7` 无响应通道写入；系统停止播放后自动衰减到 0；关闭模式或点“停止”会发送 `stop`
    - 敏感度滑块（0–100，默认 50）：映射按 dB 线性处理，每 1 格约位移 0.4 dB，总范围 ±20 dB。拉高 → 同样的声音得到更高强度（小音量也可触发）；拉低 → 需要更大音量才有同等震动。界面实时显示系统音量 dB 与当前震动强度
    - 界面上的“系统音量”指映射前的原始音量；采集失败会在面板内提示并自动关闭声音共鸣
  - **接口服务**：开关控制整个 HTTP 接口是否对外开放；关闭时只有客户端自己能控制设备，开启后其他程序可通过 HTTP 调用同一套接口
    - 端口（默认 8765）与鉴权密钥（至少 8 个字符、不能含空白，可一键随机生成）在界面中配置，服务开启期间字段锁定，需先关闭再修改
    - 开启后监听所有网卡（`0.0.0.0`），界面显示局域网访问地址；所有请求必须携带请求头 `X-API-Key: <密钥>`（兼容 `Authorization: Bearer <密钥>`），否则返回 401
    - 端口/密钥在服务成功开启时保存到安装目录的 `config.json`，下次启动沿用；首次开启时 Windows 防火墙可能询问，请允许专用网络访问
  - **AI**：当前提供主模型配置（Base URL、模型、API Key）、人设与世界书管理，以及会话的创建/切换/重命名/删除
    - 新建会话先选必填人设，再选可选世界书（可无）；被会话引用的人设/世界书不可直接删除；修改人设/世界书后引用它的会话立即生效
    - 人设、世界书、会话与消息等数据保存到安装目录的 `ai.db`（SQLite）；AI 配置保存在安装目录的 `config.json`，与接口服务配置互不覆盖
- 声音共鸣与波形播放互斥：开启其中一个会取消另一个；手动“应用强度”、预设模式或“停止”也会取消正在播放的波形
- 退出窗口时会停止接口服务、发送 `stop` 并断开蓝牙；接口服务每次启动时默认关闭，需在“接口服务”页签手动开启
- 当前声音共鸣采集默认输出端点，界面音频源显示为“系统默认播放设备”

## Python 库 / 命令行 / 独立 HTTP 服务（可选）

环境：Python 3.10+ 及 `bleak`（可 `pip install -e .`）。仅使用 Python 库/命令行/独立 HTTP 服务时需要安装，Rust 客户端不依赖 Python。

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

## HTTP JSON API

以下接口由 Rust 客户端的“接口服务”页签托管（监听 `0.0.0.0`，端口和密钥在界面配置，密钥必填，与客户端共享设备连接）；Python 的 `serve` 命令提供独立运行的同一套接口（默认监听 `127.0.0.1`、不鉴权，加 `--key` 后需请求头 `X-API-Key`，兼容 `Authorization: Bearer`）：

```
python -m tfrock serve --host 127.0.0.1 --port 8765
python -m tfrock serve --host 0.0.0.0 --port 8765 --key <密钥>
```

| 方法 | 路径 | 请求体 | 说明 |
|---|---|---|---|
| GET | `/status` | — | 当前状态 |
| POST | `/vibrate` | `{"level": 30}` | 手动强度 0–50 |
| POST | `/mode` | `{"mode": 3}` | 预设模式 1–10 |
| POST | `/wave` | `{"steps": [{"strength": 30, "seconds": 5}, {"strength": 50, "seconds": 10}, {"strength": 10, "seconds": 20}], "loop": false}` | 波形序列：`strength` 为 0–100%（映射到设备 0–50），`seconds` > 0；`loop=true` 循环直到停止；也支持单个步骤 `{"strength": 30, "seconds": 10}` |
| POST | `/stop` | `{}` | 停止震动并取消波形 |
| POST | `/heat` | `{"on": true}` | 加热开关 |

返回 `{"ok": true, ...状态}`；参数错误 400；鉴权失败 401；连不上设备 503。`/wave` 播放期间，`/vibrate`、`/mode`、`/wave`、`/stop` 都会先取消当前波形；`/heat` 不打断波形。循环波形需调用 `/stop`（或 `/vibrate`、`/mode`、新的 `/wave`）结束。

独立运行 `serve` 时启动会先连接一次设备：连接失败会输出排查提示并以非 0 状态退出，不进入服务。运行期间连接断开时，处理请求会再尝试重连一次，失败返回 503。客户端托管的服务在设备未连接时直接返回 503。

curl 示例（独立运行且未设置 `--key` 时去掉 `X-API-Key` 头）：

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
- 接口服务只接受带正确 `X-API-Key` 请求头的调用；更换端口/密钥需先关闭服务再重新开启
- `0xFF00` 服务（`0xFF01` 特征）没发现用途，官方 App 未使用
- 若 BLE 报错或扫描不到 `TF-ROCK`：确认 Windows 蓝牙已打开；先关闭再打开 Windows 蓝牙开关；玩具刚断开后可能需要几秒才重新广播；连续命令之间留 2–8 秒，或保持客户端连接
