# TF-ROCK 协议逆向分析过程记录

分析日期：2026-12-27
配套文档：协议规格见 [PROTOCOL.md](PROTOCOL.md)，接口使用说明见 [../README.md](../README.md)。

## 1. 目标与结论

- 设备：TF-ROCK 蓝牙震动玩具（网易春风 App 内叫“岩石训练器”）。
- 目标：先确定 BLE 控制协议，再在电脑上实现可按强度控制震动的通用接口。
- 结论：完整还原了 GATT 控制协议（服务/特征、命令帧格式、校验、参数范围、状态通知），并在 PC 上用 bleak 直连玩具完成验证；最终实现为 Rust 桌面客户端，早期 Python 原型已移除。

## 2. 环境与工具

| 用途 | 环境 / 工具 |
|---|---|
| 玩具 | TF-ROCK（BLE 广播名 `TF-ROCK`，无配对、无加密） |
| 官方 App | `com.tryfun.intelligent`（春风元力，App 内设备名“岩石训练器”） |
| 手机侧调试 | Xiaomi 15，Android 17（HyperOS），nRF Connect，KernelSU |
| PC 侧验证 | Windows 11，Intel 蓝牙适配器，Python 3.14 + bleak |
| 抓包 | Android 开发者选项“打开蓝牙数据包日志”的完整模式；完整 `btsnoop_hci_*.log` 用手机 root 直接读取 |
| 解析 | 自写 Python 解析 btsnoop → HCI ACL → L2CAP(CID 4) → ATT（机器上没有 tshark） |

## 3. 分析过程

### 3.1 确认链路类型并枚举 GATT

最初在 nRF Connect 中只看到 `Generic Access`，是因为当时停在 **SERVER** 标签，显示的是手机自身的 GATT 服务。切到 **CLIENT** 标签后才是玩具的服务树：

| 服务 / 特征 | UUID | 属性 | 初步判断 |
|---|---|---|---|
| `0xFFAC` | `0000ffac-0000-1000-8000-00805f9b34fb` | — | 厂商控制服务 |
| `0xFFB4` | `0000ffb4-...` | Read | 读状态（19 字节） |
| `0xFFB5` | `0000ffb5-...` | Read / Write | 很可能是命令写入口 |
| `0xFFB7` | `0000ffb7-...` | Read / Write Without Response | 高频写入通道 |
| `0xFFB8` | `0000ffb8-...` | Read / Notify | 回执 / 状态通知，CCCD `0x2902` |
| `0xFF00` / `0xFF01` | `0000ff00-...` / `0000ff01-...` | Read / Write / Write Without Response | 另一个厂商服务，用途未知 |

另外还有标准服务 `0x1800`、`0x1801`、`0x180A`。设备信息读出 Model `BLE-MODEL-001`、Serial `BLE-001`。

读 `0xFFB4` 得到 19 字节：`00 01 00 0F 00 42 01 00 02 00 05 00 07 01 08 00 13 00 93`；`0xFFB5`、`0xFFB7` 读出全 0；`0xFFB8` 可订阅。连接后状态为 **NOT BONDED**，无需配对或加密。

### 3.2 抓包方案的选择与问题

思路：用 Android 的 HCI snoop 日志，操作官方 App，抓它往 `0xFFB5`/`0xFFB7` 写的原始字节。

遇到的问题：

1. **只通过 settings 开启不生效**：先执行 `settings put global bluetooth_hci_log 1` 并重启蓝牙，日志目录里只有 `btsnooz_hci_*.log`，没有完整的 `btsnoop_hci.log`。
   必须在开发者选项 UI 里把“打开蓝牙数据包日志”从“已停用”选成“已启用”，再关开蓝牙，才出现 `btsnoop_hci_*.log`。
2. **bugreport 里的日志被截断**：`adb bugreport` 第一次 180 秒超时，第二次 600 秒成功（276 MB）。zip 里的 `FS/data/misc/bluetooth/logs/btsnooz_hci_*.log` 是 bugreport 用的快照格式，ACL 数据只保留前 10 字节（记录头 `original_length > included_length`），看不到完整 ATT 值。
3. **截图/日志导出太慢，改用 root 直接读**：手机上装了 KernelSU（`me.weishu.kernelsu`），但 adb shell 起初看不到 `su`；在 KernelSU 里把 Shell（`com.android.shell`）的超级用户开关打开后，`su -c id` 成功。之后直接 `cat /data/misc/bluetooth/logs/btsnoop_hci_*.log`，文件头是 `btsnoop\0`，datalink 1002（HCI UART H4），ACL 记录 `original_length == included_length`，没有任何截断（一次检查：585 条 ACL 全部完整）。
4. **自写解析器的 bug**：ATT 的 L2CAP 长度字段只计算 ATT 部分，脚本一开始又减了 4，导致每个 ATT 被截掉尾部（句柄变成 0），解析结果都是残缺帧；修正为 `pl[4:4+l2len]` 后数据完整。

最终稳定的抓包方法（可复现）：

1. 手机开发者选项 → “打开蓝牙数据包日志”选“已启用” → 关开一次蓝牙；
2. 启动官方 App，连接并操作（每次操作记下时间顺序）；
3. root 读取 `/data/misc/bluetooth/logs/btsnoop_hci_*.log`（或 `adb bugreport` 仅用于粗略排查）；
4. 用 Wireshark 或自写脚本按 `btsnoop → HCI ACL → L2CAP(CID=4) → ATT` 解析。

### 3.3 操作官方 App，还原下行命令

官方 App（`com.tryfun.intelligent`）打开后自动连上 TF-ROCK。连接后抓到的动作：

- 订阅 `0xFFB8`（写 CCCD `01 00`）→ 立即收到状态通知；
- 读 `0xFFB4`；
- 交换 MTU 到 23；
- 写 `0xFFB5 = 00 20 00 01 00` → 收到 `0xFFB8` 通知 `00 21 00 05 00 02 00 01 00`（后续确认这是握手，非必需）。

之后逐项点击界面功能并对照日志，得到 7 字节命令帧的完整结构：

`[seq 1B][0x02 1B][0x00 0x03 2B][cmd 1B][arg 1B][checksum 1B]`，checksum = `(-(cmd+arg)) & 0xFF`。

| 界面操作 | App 写入（`0xFFB5`，含 seq） | 观察到的回执/效果 |
|---|---|---|
| 模式 1 | `01 02 00 03 08 01 f7` | 通知 `07=1, 08=1`，玩具开始运行 |
| 模式 2 / 3 / 4 | `02 ... 08 02 f6` / `03 ... 08 03 f5` / `04 ... 08 04 f4` | `08` 等于模式号 |
| 模式 6 / 7 / 8 / 9 | `05 ... 08 06 f2` / `06 ... 08 07 f1` / `07 ... 08 08 f0` / `08 ... 08 09 ef` | 第一页没有模式 5，实际点击的是模式 6–9 |
| 模式 5 / 10（第二页） | `00 ... 08 05 f3` / `01 ... 08 0a ee` | 确认共 10 个模式（1–10） |
| 点“振动”徽标 | 无写入 | 它只是状态标签 |
| “加热”开 / 关 | `0b ... 05 01 fa` / `0c ... 05 00 fb` | 通知字段 `05` 变 1/0，界面图标变亮/变灰 |
| 再点模式 9（暂停/停止） | `0d ... 07 00 f9` | 通知 `07=0, 08=0` |
| 退出“指划遥控”页 | `0f ... 07 02 f7` | 通知 `07=2`、`08` 保持档位 |

“指划遥控”页最初未能触发写入：

- 点击左侧滑条、拖动上方大区域均无写入；
- 确认需要在底部圆形“振动”按钮上上下拖动（按钮本身即滑杆），才会产生写入：
  - 先往 `0xFFB5` 写 2 帧 `09`；
  - 随后高频往 `0xFFB7`（无响应写）连续发 `09 XX`，约 50–100 ms 一帧，`XX` 随按钮高度变化；
  - 拖到顶部附近 `XX` 最大为 `0x32`（50）；从高往低拖会依次变小。

同一时期在“循环”按钮上只观察到多写一帧 `0x09 0x32`，没有持续流；“声音共鸣”功能只看到两条 `0xFFB5` 写入，因需求只要强度控制，没有继续展开。

### 3.4 上行通知与状态字段

通知值在 `0xFFB8` 上，统一为 `[seq][type][length 2B 大端][payload]`：

- `type=0x01`：设备主动状态推送（seq=0），订阅后立刻推、状态变化后推、运行时约 1–5 秒周期推；
- `type=0x03`：命令回执，`seq` 回显命令的 seq；
- `type=0x0F`：错误帧（如强度写 100 时收到 `00 0F 00 01 00`）；
- `type=0x21`：`0x20` 握手的应答。

状态帧 19 字节：`[seq][type][00 0F][7 组 (id,value) 共 14B][checksum]`，`checksum = (-sum(前 14 字节)) & 0xFF`。逐项统计 App 操作后的状态变化，得到：

| id | 观察 | 判断 |
|---|---|---|
| `0x00` | 0x22–0x42，用一段时间下降、静置不变 | 推测电量百分比（未与 App 数值对照确认） |
| `0x01` / `0x02` / `0x13` | 恒为 0 | 含义不明 |
| `0x05` | 0 / 1 | 加热开/关 |
| `0x07` | 0 / 1 / 2 | 0=停止，1=运行，2=退出指划或断开重连时见到（含义未完全确认） |
| `0x08` | 0x00–0x0a | `08` 命令后=模式号；`09` 命令后=档位（0/2/5/10→1，20→2，25/30→3，40/50→4，拟合 `clamp(ceil(level/10),1,4)`） |

### 3.5 用 PC 直连验证协议

手机抓包只能说明“App 发了什么”，还需要确认设备是否接受这些帧，以及哪些握手或订阅是必需的。

1. 打开 Windows 蓝牙：系统 Bluetooth radio 为 Off，用 PowerShell + WinRT `Windows.Devices.Radios.Radio` API 将其打开（未改动 Wi-Fi）。
2. `pip install bleak`，扫描并直连 TF-ROCK。
3. **跳过 `0x20` 握手**，只订阅 `0xFFB8`，直接写 `01 02 00 03 08 01 f7`（模式1）→ 玩具立即震动，收到回执 `07=1, 08=1`；再写 `02 02 00 03 07 00 f9`（停止）→ 回执 `07=0, 08=0`。说明握手非必需。
4. 强度范围验证：`09 00`、`09 14`（20）、`09 32`（50）都接受；`09 64`（100）返回错误帧 `00 0F 00 01 00`，不生效。
5. `0xFFB5`（Write Request）与 `0xFFB7`（Write Command / 无响应）发同样帧都有效；`0xFFB7` 没有即时回执（App 高频拖动即走此通道）。
6. `07 02` 验证：回执 `07=02, 08=保持`。
7. 断开行为验证：写强度 40 后直接断开连接，2 秒后重连，状态仍是 `07=01, 08=04`，说明**BLE 断开不会停震**，停止必须显式发 `07 00`（或设备自动关机）。
8. 附带验证：`0xFF01` 写同样命令帧无反应；`0xFFB4` 读回的 19 字节与状态推送格式相同。

### 3.6 早期 Python 原型与真机验证

早期基于这些结论实现过 Python 原型 `tfrock`（现已移除，以下保留当时的验证记录）：

- `protocol.py`：帧构造、校验、通知解析、参数校验（纯函数，便于其它语言对照移植）；
- `toy.py`：同步 `Toy` 客户端（后台事件循环 + bleak），提供 `vibrate / set_mode / stop / heat`、状态缓存、通知回执等待；
- `cli.py`：`scan / status / vibrate / mode / stop / heat / serve`；
- `server.py`：本地 HTTP JSON API，**启动时连接设备，连接失败则输出提示并退出**；请求处理中掉线才尝试重连，失败返回 503；
- `docs/PROTOCOL.md`：跨语言协议规格；`README.md`：使用说明。

真机验证记录：

| 检查 | 结果 |
|---|---|
| `python -m tfrock scan` | 扫描到 TF-ROCK |
| `python -m tfrock status` | 读到 `battery=34, state=1, heating=false` |
| `python -m tfrock vibrate 30 --seconds 3` | 回执 `state=1, mode=3`；3 秒后自动 stop，`state=0` |
| `python -m tfrock mode 1 --seconds 2` | 回执 `mode=1`；停止后归零 |
| `python -m tfrock heat on` / `heat off` | 回执字段 `05` 依次 1 / 0 |
| `python -m tfrock stop` | 停止成功 |
| `fast=True`（走 0xFFB7） | 下一条回执确认生效（level 40 → 档位 4） |
| HTTP `/status` `/vibrate` `/mode` `/heat` `/stop` | 全部 200，状态与预期一致 |
| HTTP level=51 / 未知路径 | 400 / 404 |
| `serve --name NO_SUCH_DEVICE` | 打印排查提示并以退出码 2 退出 |
| 离线测试向量 | 组帧、解析、校验错、越界断言全部通过 |

## 4. 失败尝试与修正速查

| 现象 | 原因 | 解决 |
|---|---|---|
| nRF Connect 只显示 `Generic Access` | 在 SERVER 标签看的是手机自己的服务 | 切到 CLIENT 标签 |
| `settings put global bluetooth_hci_log 1` 后没有完整日志 | 没走系统 API 真正开启 | 开发者选项 UI 选“已启用”，再关开蓝牙 |
| bugreport 里日志包只有 `btsnooz_*`，ATT 值不全 | `btsnooz` 是截断快照，ACL 只留前 10 字节 | root 直接读 `btsnoop_hci_*.log` |
| `adb bugreport` 180s 超时 | 小米 dumpstate 慢 | 加大超时（600s），或直接用 root 读日志 |
| ATT 句柄/数据错乱 | 解析时 L2CAP length 多减了 4 | 改为 `att = l2cap_payload[4:4+l2len]` |
| 点“振动”标签无写入 | 它是状态标签，不是按钮 | 加热需点右侧“加热”按钮；手动强度需拖动圆钮 |
| 点击滑条或上方区域无写入 | 指划遥控的滑杆是底部圆钮本身 | 按住圆钮上下拖动 |
| 断开重连后状态“还在震” | 设备断开保持震动 | 停止必须显式发 `07 00` |
| PC 扫描时有时无 TF-ROCK | 电脑侧信号弱（约 -94 dBm）；蓝牙栈状态异常 | 关闭再打开 Windows 蓝牙 radio；`Toy` 改为边扫边匹配、拿到 BLEDevice 立刻连接；命令间隔留 2–8 秒 |
| PC 扫描不到但手机 nRF Connect 看得到 | PC 蓝牙栈/信号问题，不是玩具关机 | 用手机确认广播；重开 PC 蓝牙 radio 后重扫 |

## 5. 收尾与清理

- 手机：关闭“打开蓝牙数据包日志”（恢复“已停用”），删除本次抓包生成的 HCI 日志文件和 289 MB bugreport zip，关闭 KernelSU 给 `com.android.shell` 的超级用户授权。
- PC：Windows 蓝牙连接开关保持打开（接口需要）；临时脚本、日志、bugreport 副本全部删除。

## 6. 未确认 / 可继续的方向

见 [PROTOCOL.md](PROTOCOL.md) 第 7 节：电量字段 `0x00` 未与 App 数值对照；`0x01`/`0x02`/`0x13` 含义不明；`0x07=2` 的确切语义；`0x07 02` 是否只有“退出指划”；`0xFF00`/`0xFF01` 用途；`0x20` 握手的含义；档位量化规则未逐一穷举；“声音共鸣”功能未展开。
