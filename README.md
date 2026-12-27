# tfrock

TF-ROCK（网易春风 App 里叫“岩石训练器”）蓝牙震动玩具的电脑端接口：Python 库 + 命令行 + 本地 HTTP JSON API。
协议逆向记录见 [docs/PROTOCOL.md](docs/PROTOCOL.md)；完整的逆向分析过程见 [docs/ANALYSIS.md](docs/ANALYSIS.md)；其它语言可参照协议文档重写。

## 环境

- Windows 11，BLE 适配器，系统蓝牙开关必须打开
- Python 3.10+ 及 `bleak`（可 `pip install -e .`）
- 同一时间只允许一个中心设备连接玩具。用电脑控制前，先关闭手机上的“春风元力”App，或断开其中的设备连接
- 玩具开机后 BLE 广播名 `TF-ROCK`

## 项目结构

```
tfrock/
  protocol.py   协议常量、组帧、通知解析（纯函数，无 IO）
  toy.py        同步客户端 Toy（后台事件循环 + bleak）
  cli.py        命令行入口
  server.py     本地 HTTP JSON API
docs/PROTOCOL.md  协议逆向文档（跨语言重写用）
```

## 快速开始

在项目根目录（`D:\Project\test`）：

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
python -m tfrock serve --port 8765
```

通用参数：`--address <BLE地址>` 跳过扫描直接连接；`--name` 指定设备名（默认 `TF-ROCK`）。

强度约定：接口强度为 0–50，对应官方 App 的 0–100 滑块（推断 App 数值 ≈ 本接口 level × 2）。
预设模式共 10 个（1–10）。`vibrate` 和 `mode` 默认在 `--seconds`（默认 10 秒）后自动执行 `stop`；加 `--keep` 则发送后立即退出。

> **注意**：BLE 断开不会使玩具停止震动（实测），必须发送 `stop` 或让玩具关机。
> 命令行 `vibrate` 和 `mode` 默认到期自动执行 `stop`；`--keep` 与 `Toy.disconnect()` 不会自动 `stop`；
> HTTP 服务在 Ctrl+C 退出时会尽量发送 `stop`。手动调用 `disconnect()` 前请先执行 `stop()`。

## Python 库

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

## HTTP JSON API

```
python -m tfrock serve --host 127.0.0.1 --port 8765
```

| 方法 | 路径 | 请求体 | 说明 |
|---|---|---|---|
| GET | `/status` | — | 当前状态 |
| POST | `/vibrate` | `{"level": 30}` | 手动强度 0–50 |
| POST | `/mode` | `{"mode": 3}` | 预设模式 1–10 |
| POST | `/stop` | `{}` | 停止震动 |
| POST | `/heat` | `{"on": true}` | 加热开关 |

返回 `{"ok": true, ...状态}`；参数错误 400；连不上玩具 503。

服务启动时会先连接一次设备：连接失败会输出排查提示并以非 0 状态退出，不进入服务。启动前请确认玩具已开机、手机端 App 已断开、Windows 蓝牙已打开。运行期间连接断开时，处理请求会再尝试重连一次，失败返回 503。

curl 示例：

```
curl http://127.0.0.1:8765/status
curl -X POST http://127.0.0.1:8765/vibrate -H "Content-Type: application/json" -d "{\"level\": 30}"
```

PowerShell 示例：

```
Invoke-RestMethod -Uri http://127.0.0.1:8765/vibrate -Method Post -ContentType "application/json" -Body '{"level":30}'
```

## 已知行为与注意事项

- 断开连接**不会**停止震动或预设模式（实测重连后 `state` 仍为 1）
- 设备无配对、无加密；MTU 默认 23 就够（命令帧只有 7 字节）
- 官方 App 连接后会发一次握手 `00 20 00 01 00`；实测不握手也能控制
- `0xFF00` 服务（`0xFF01` 特征）没发现用途，官方 App 未使用
- 若 `bleak` 报 `Bluetooth radio is not powered on`，先在 Windows 设置里打开蓝牙开关
- PC 端 BLE 广播接收可能不稳定：扫描不到 TF-ROCK 时，先关闭再打开 Windows 蓝牙开关；玩具刚断开后可能需要几秒才重新广播，连续命令之间留 2–8 秒，也可直接运行 `serve` 保持一条连接
