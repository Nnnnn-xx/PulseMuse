# Afterkiss BLE 协议逆向记录

适用：Afterkiss（官方 App：Sistalk「Monster Hub」`com.sistalk.monster.hub` v1.4.5，BLE 设备名 `AfterKiss`）。
数据来源：Xiaomi 15 真机 + 官方 App 实际交互，通过 Android「蓝牙数据包日志（HCI snoop）」抓取 `btsnoop_hci`，按 ATT 协议解析；并与 App 界面百分比逐一对照。未依赖官方 App 内部实现（Flutter AOT，加固/混淆）。

设备无配对、无加密（bond_type UNKNOWN，SecureConn=F），直接 BLE GATT 连接即可控制。广播名 `AfterKiss`，官方 App 用 `DeviceName=AfterKiss` 过滤设备（同 App 还支持 MonsterHub、Ankni 等约 20 个同厂型号）。

## 1. GATT

连接后在真机抓到的完整服务表（按实际句柄）：

| 范围 / 句柄 | UUID | 属性 | 说明 |
|---|---|---|---|
| 0x0001–0x0007 | `0x1800` Generic Access | — | 标准服务 |
| 0x0008–0x000B | `0x1801` Generic Attribute | — | 标准服务 |
| 0x000C–0x0012 | `0x9000` | — | 厂商控制服务 |
| 声明 0x000D / 值 **0x000E** | `0x9001` | `0x1A` = Read + Write + Notify | **命令/查询通道**，CCCD = 0x000F |
| 声明 0x0010 / 值 **0x0011** | `0x9002` | `0x16` = Write + Write Without Response + Notify | **实时控制通道**（滑块），CCCD = 0x0012 |
| 0x0013–0x0016 | `0xFFF0` | — | 另一厂商服务；官方 App 连接后**未订阅、未使用** |
| 声明 0x0014 / 值 0x0015 | `0xFFF1` | `0x1A` = Read + Write + Notify | 用途未知（可能 OTA/调试），CCCD = 0x0016 |

标准服务 0x1800/0x1801 略。下文指出 UUID 时同时给出抓包中的 ATT 值句柄（不同固件句柄可能变，代码请按 UUID）。

## 2. 官方 App 连接流程

抓包观察（连接后约 600 ms 内完成）：

1. 服务发现（发现上方服务与特征）。
2. MTU 交换：App 请求 185（`MTU_REQ 05 02`），设备回 512。
3. 订阅通知（Write Request 到 CCCD）：
   - `0x000F = 01 00`（开启 `0x9001` Notify）
   - `0x0012 = 01 00`（开启 `0x9002` Notify）
4. 向 `0x9001` 依次写 8 条 2 字节查询（Write Request，`[cmd][0x00]`）：
   `05 00`、`08 00`、`07 00`、`09 00`、`01 00`、`03 00`、`02 00`、`04 00`
   每条约 60 ms 内收到一条 `0x9001` 通知作为应答（见第 3 节）。
5. 之后不再轮询；只等设备推送，并在用户拖滑块时写 `0x9002`。

未验证：跳过第 3/4 步直接写 `0x9002` 是否同样可控（建议实现时保守照做：订阅两个 CCCD，连接后发查询做兼容，但不等应答也可控制）。

## 3. 命令/查询通道：`0x9001`（值句柄 0x000E）

### 3.1 请求（主机 → 设备）

Write Request（有响应），固定 2 字节：

```
[cmd][0x00]
```

### 3.2 应答（`0x9001` 通知，设备 → 主机）

通知载荷格式：

```
[cmd][type][payload...]
```

- `cmd`：回显请求的命令号
- `type`：载荷类型标签
  - `0x10` → 2 字节小端整数（u16 LE）
  - `0x20` → 4 字节小端整数（u32 LE）
  - `0x30` → 6 字节数组（MAC，小端）
  - `0x58` → ASCII 字符串（到包尾，长度不固定）

实测命令表：

| cmd | type | 实测 payload | 含义（推测） |
|---|---|---|---|
| `0x01` | `0x20` | `68 56 17 00` → u32 `0x00175668` = 1529448 | 未知（累计使用时长/计数？未确认） |
| `0x02` | `0x58` | ASCII `2.0.4_1.1.0` | **固件版本**（`2.0.4_1.1.0`） |
| `0x03` | `0x30` | `17 50 3F 73 CD 3C`（小端 6 字节） | **设备 BLE MAC**（反序即连接地址，末尾 `...:50:17`） |
| `0x04` | `0x58` | ASCII `D0B80E02010` | 型号/序列号字符串 |
| `0x05` | `0x10` | `B5 00` → 181 | 未知（电量？电压？未与 App 显示对照） |
| `0x07` | `0x10` | `00 00` → 0 | 未知 |
| `0x08` | `0x10` | `00 00` → 0 | 未知 |
| `0x09` | `0x10` | `01 00` → 1 | 未知 |

真机抓包示例（连接后）：

```
TX(host) WRITE_REQ h=0x0e 05 00   → RX DEV NOTIFY h=0x0e 05 10 b5 00
TX(host) WRITE_REQ h=0x0e 08 00   → RX DEV NOTIFY h=0x0e 08 10 00 00
TX(host) WRITE_REQ h=0x0e 07 00   → RX DEV NOTIFY h=0x0e 07 10 00 00
TX(host) WRITE_REQ h=0x0e 09 00   → RX DEV NOTIFY h=0x0e 09 10 01 00
TX(host) WRITE_REQ h=0x0e 01 00   → RX DEV NOTIFY h=0x0e 01 20 68 56 17 00
TX(host) WRITE_REQ h=0x0e 03 00   → RX DEV NOTIFY h=0x0e 03 30 17 50 3f 73 cd 3c
TX(host) WRITE_REQ h=0x0e 02 00   → RX DEV NOTIFY h=0x0e 02 58 32 2e 30 2e 34 5f 31 2e 31 2e 30
TX(host) WRITE_REQ h=0x0e 04 00   → RX DEV NOTIFY h=0x0e 04 58 44 30 42 38 30 45 30 32 30 31 30
```

### 3.3 设备主动推送（`0x9001` 通知）

| 载荷 | 频率/时机 | 说明 |
|---|---|---|
| `15 88 00` | 约每 1 秒 1 条（全程 495 条 / 494 秒） | 心跳/状态，第 3 字节恒为 0（含义未确认，可能是充电状态等） |
| `14 88 xx` | 偶发；测试中 `0x60 → 0x5f → 0x5e → 0x5d → 0x5c`（96→92）逐渐下降 | 推测为电量百分比（或电压换算值）；开关电机时下降更快。格式同 `[cmd][type][1 字节值]`，`0x88` 为事件型标签 |

`0x9002` 虽也支持 Notify，官方 App 虽订阅了 CCCD，但抓包中设备从未在 `0x9002` 发过通知（全部通知都在 `0x9001`）。

## 4. 实时控制通道：`0x9002`（值句柄 0x0011）

写方式：ATT **Write Command**（无响应，`0x52`）。载荷固定 **6 字节**：

```
A0 A0 03 [伸缩] [震动1] [震动2]
```

| 字节 | 取值 | 含义 |
|---|---|---|
| 0–1 | `A0 A0` | 固定帧头 |
| 2 | `03` | 固定（疑似通道数） |
| 3 | `0x00–0x64`（0–100） | **伸缩**强度，直接等于界面百分比 |
| 4 | `0x00–0x64`（0–100） | **震动 1**（界面中间那个「震动」滑块）百分比 |
| 5 | `0x00–0x64`（0–100） | **震动 2**（界面右侧那个「震动」滑块）百分比 |

- 每帧都是**三路完整快照**：拖某个滑块时，只改对应字节，其余两路保持当前值。
- 拖动中约 **30 Hz**（30–35 ms 一帧，Write Command 无响应）；松手后发一帧最终值。
- 点击/触摸滑轨会立即把该通道跳到对应百分比并下发（Android 连续拖动时由 App 换算成 0–100 整数）。
- 全 0 帧 `A0 A0 03 00 00 00` 即全部停止。实测无校验、无应答、无加密。
- 边界实测：界面 100% → 发送 `A0 A0 03 00 64 00`（`0x64`）；界面 0% → `00`。数值 1:1 对应，未见缩放。

### 4.1 真机对照实测（均已抓包验证）

| 操作（App 界面） | 抓到的写入（`0x9002` / handle 0x11） |
|---|---|
| 初始化全 0 | `a0 a0 03 00 00 00` |
| 中间「震动」触摸到 14%，上拖到 37% | `a0 a0 03 00 0e 00` → … → `a0 a0 03 00 25 00` |
| 右侧「震动」从 14% 拖到 37% | `a0 a0 03 00 0e 0e` → … → `a0 a0 03 00 0e 25` |
| 左侧「伸缩」从 24% 拖到 42% | `a0 a0 03 18 0e 0e` → … → `a0 a0 03 2a 0e 0e` |
| 中间「震动」拉到 100% | `a0 a0 03 00 64 00` |
| 全部归零（三路依次拖到底） | `a0 a0 03 18 0e 0e` → `00 0e 0e` → `00 00 0e` → `a0 a0 03 00 00 00` |

抓包里的三路变化与 App 界面显示的 `23% / 14% / 14%`、`0% / 0% / 0%`、`100%` 逐字节吻合。

## 5. 最小示例（bleak）

```python
import asyncio
from bleak import BleakClient, BleakScanner

def frame(stretch: int, vib1: int, vib2: int) -> bytes:
    return bytes([0xA0, 0xA0, 0x03, stretch & 0xFF, vib1 & 0xFF, vib2 & 0xFF])

async def main():
    found = await BleakScanner.discover(timeout=8.0, return_adv=True)
    addr = next(a for a, (d, _) in found.items() if d.name == "AfterKiss")
    async with BleakClient(addr) as c:
        # 可选：订阅 0x9001 通知（看推送/回执）
        await c.start_notify("00009001-0000-1000-8000-00805f9b34fb",
                              lambda _s, d: print("N", bytes(d).hex(" ")))
        # 订阅控制通道 CCCD（官方 App 会做；可直接写 CC CD）
        await c.write_gatt_char("00009001-0000-1000-8000-00805f9b34fb",
                                bytes([0x02, 0x00]), response=True)  # 查询固件版本
        await asyncio.sleep(0.2)
        ctrl = c.services.get_characteristic("00009002-0000-1000-8000-00805f9b34fb")
        await c.write_gatt_char(ctrl, frame(0, 50, 0), response=False)  # 震动1 50%
        await asyncio.sleep(1.0)
        await c.write_gatt_char(ctrl, frame(0, 0, 0), response=False)   # 停止

asyncio.run(main())
```

## 6. 未确认 / 待验证

- 跳过 `0x9001` 握手查询是否可以直接用 `0x9002` 控制（官方 App 连接后总会查询一次；推荐实现也先订阅 + 查询）。
- `0x9001` 命令 `01`（u32 `0x175668`）、`05`（181）、`07`/`08`/`09`（0/0/1）的含义；`0x05` 可能为电量/电压，需在 App 界面或连续读数中对照。
- 主动推送 `0x14 88 xx`、`0x15 88 00` 的确切含义（推测电量/心跳）。
- 断开 BLE 后电机是否继续运行、是否有自动停止超时（TF-ROCK 断开不会停；Afterkiss 未测）。
- 服务 `0xFFF0` / 特征 `0xFFF1` 的用途（官方 App 未使用）。
- 设备是否有模式/预设（App 左上角有「1」和右上角「滑块模式」/播放按钮，切换模式时是否发 `0x9001` 命令或 `0x9002` 其他帧，未测）。
