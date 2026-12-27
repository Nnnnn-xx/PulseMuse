# TF-ROCK BLE 协议逆向记录

适用：TF-ROCK（网易春风 App 内名“岩石训练器”），BLE 广播名 `TF-ROCK`。
数据来自官方 App（`com.tryfun.intelligent`）、Android 完整 HCI snoop 日志和 PC 直连（bleak）实测。
设备无配对、无加密，直接 BLE GATT 连接即可控制。完整逆向分析过程见 [ANALYSIS.md](ANALYSIS.md)。

## 1. GATT

| 服务/特征 | UUID | 属性 | 说明 |
|---|---|---|---|
| 服务 `0xFFAC` | `0000ffac-0000-1000-8000-00805f9b34fb` | — | 控制服务 |
| `0xFFB4` | `0000ffb4-0000-1000-8000-00805f9b34fb` | Read | 读当前状态：19 字节，格式同 3.1 状态帧（type 0x01） |
| `0xFFB5` | `0000ffb5-0000-1000-8000-00805f9b34fb` | Read / Write | 命令通道，用 **ATT Write Request**（有响应） |
| `0xFFB7` | `0000ffb7-0000-1000-8000-00805f9b34fb` | Read / Write Without Response | 高频强度流，用 **ATT Write Command**（无响应）；与 0xFFB5 帧格式相同 |
| `0xFFB8` | `0000ffb8-0000-1000-8000-00805f9b34fb` | Read / Notify | 设备状态、命令回执、错误帧 |
| `0xFFB8` CCCD | `0x2902` | Write | 写 `01 00` 开启通知（用 BLE 库的 enable-notify 即可） |
| 服务 `0xFF00` | `0000ff00-0000-1000-8000-00805f9b34fb` | — | 另一厂商服务；官方 App 未使用 |
| `0xFF01` | `0000ff01-0000-1000-8000-00805f9b34fb` | Read / Write / Write Without Response | 实测写命令帧无效，用途未知 |

标准服务 `0x1800 Generic Access`、`0x1801 Generic Attribute`、`0x180A Device Information` 略。
设备信息：Model `BLE-MODEL-001`，Serial `BLE-001`。

Android 一次实测的属性句柄（仅排查日志时参考，代码请按 UUID）：
`0xFFB4=0x001D`、`0xFFB5=0x001F`、`0xFFB7=0x0021`、`0xFFB8=0x0023`、CCCD=`0x0024`、`0xFF01=0x0027`。

## 2. 连接流程

官方 App 连接后做四件事：
1. 订阅 `0xFFB8`（写 CCCD `01 00`）→ 立刻收到一条状态推送（type `0x01`）
2. 读 `0xFFB4`（同样返回状态帧）
3. 交换 MTU（23；非必需，帧远小于默认 MTU）
4. 写 `0xFFB5 = 00 20 00 01 00` 握手 → 收到 `0xFFB8` 通知 `00 21 00 05 00 02 00 01 00`

**实测 PC 直连跳过第 4 步握手，只订阅 `0xFFB8` 后直接发命令帧即可控制并收到回执。**

## 3. 下行（主机 → 玩具）

### 3.1 命令帧（7 字节）

写到 `0xFFB5`（Write Request）或 `0xFFB7`（Write Command，无响应），值就是 7 字节帧：

| offset | 字段 | 值 | 说明 |
|---|---|---|---|
| 0 | `seq` | 0x00–0xFF | 序号，自增回绕；设备回执会回显（错误帧除外） |
| 1 | `type` | `0x02` | 命令帧 |
| 2–3 | `length` | `0x00 0x03` | 大端，固定 3 |
| 4 | `cmd` | 见下表 | 命令 ID |
| 5 | `arg` | 见下表 | 参数 |
| 6 | `checksum` | `(-(cmd + arg)) & 0xFF` | 即 `(256 - cmd - arg) & 0xFF` |

### 3.2 命令表

| cmd | arg | 含义 | 实测帧示例（含 seq） |
|---|---|---|---|
| `0x08` | `1..10` | 启动预设模式 | `01 02 00 03 08 01 f7` = 模式1；模式10：`01 02 00 03 08 0a ee` |
| `0x09` | `0..50` | 手动震动强度 | `03 02 00 03 09 1e d9` = 强度 30；`0e 02 00 03 09 32 c5` = 强度 50 |
| `0x07` | `0x00` | 停止震动 | `02 02 00 03 07 00 f9` |
| `0x07` | `0x02` | 退出“指划”手动控制（官方 App 返回上级时发；回执 state=2） | `0f 02 00 03 07 02 f7` |
| `0x05` | `1` / `0` | 打开 / 关闭加热 | `0b 02 00 03 05 01 fa`（开）；`0c 02 00 03 05 00 fb`（关） |
| 握手 `0x20` | — | `00 20 00 01 00`：官方 App 连接后发，非必需；应答见 4.3 | `00 20 00 01 00` |

全部 10 个模式的 checksum 速查：`08 01 f7`、`08 02 f6`、`08 03 f5`、`08 04 f4`、`08 05 f3`、`08 06 f2`、`08 07 f1`、`08 08 f0`、`08 09 ef`、`08 0a ee`。

### 3.3 实测边界

- 强度有效范围 **0–50**（官方 App 界面为 0–100，底层写入值约为界面值的 1/2，取整）。写 `0x64`（100）设备不接受，会回错误帧 `00 0F 00 01 00`。
- 强度 0–50 写 `0xFFB5`（有响应）和 `0xFFB7`（无响应）都生效。官方 App 拖动强度时先发 2 帧有响应写入，随后切到 `0xFFB7` 以约 50–100ms 间隔连续写。
- 模式 `1..10`（官方 App 两页：1–4、6–9 / 2–5、7–10）。
- 模式、强度、加热命令直接生效，不需要先握手或读状态。
- 写 `0xFFB7` 无响应，不会触发状态回执；需要确认结果时用 `0xFFB5`。
- **断开 BLE 不会停止震动**（实测：写强度后断开，2 秒后重连，状态 `state=1` 仍在运行）。要停必须发 `07 00` 或让设备关机/自动关机。

## 4. 上行：`0xFFB8` 通知

所有通知值结构：`[seq:1][type:1][length:2 大端][payload:length]`。

| type | 含义 | seq |
|---|---|---|
| `0x01` | 主动状态推送（订阅后立即推、状态变化后推、运行时约 1–5 秒周期推） | 固定 `0x00` |
| `0x03` | 命令回执（对应某条命令的状态快照） | 回显该命令的 `seq` |
| `0x0F` | 错误帧 | 实测 `0x00`（不回显） |
| `0x21` | 对 `0x20` 握手的应答：`00 21 00 05 00 02 00 01 00` | `0x00` |

### 4.1 状态帧（19 字节，type `0x01` / `0x03`）

```
[seq][type][0x00 0x0F][(id,value) × 7 = 14 字节][checksum]
```

`checksum = (-sum(前 14 字节)) & 0xFF`。

示例：`01 03 00 0f 00 42 01 00 02 00 05 00 07 01 08 01 13 00 92`
（id/value：00→42、01→00、02→00、05→00、07→01、08→01、13→00；校验 `-(0x6E) = 0x92`）

| id | 观察到的值 | 含义 |
|---|---|---|
| `0x00` | 0x22–0x42，使用中下降、静置不变 | 推测为电量百分比（未确认） |
| `0x01` | 00 | 未知（恒为 0） |
| `0x02` | 00 | 未知（恒为 0） |
| `0x05` | 00 / 01 | 加热状态（开=1） |
| `0x07` | 00 / 01 / 02 | 震动状态：0=停止；1=运行；2=退出指划后/断开后又连上时见到（含义未完全确认） |
| `0x08` | 00–0a | 模式/档位：`0x08` 命令后等于模式号（1–10）；`0x09` 命令后为档位（实测 0/2/5/10→1，20→2，25/30→3，40/50→4；拟合 `clamp(ceil(level/10),1,4)`） |
| `0x13` | 00 | 未知（恒为 0） |

常用回执观察：

- `08 mode` → `state=1, 0x08=mode`
- `09 level` → `state=1, 0x08=档位（见上）`
- `07 00` → `state=0, 0x08=0`
- `07 02` → `state=2, 0x08=保持`
- `05 01/00` → 字段 `0x05` 变 1/0，其他字段不变
- 订阅后立即收到的推送（seq 0, type 0x01）就是当前状态

### 4.2 错误帧（5 字节）

```
00 0f 00 01 00
```

`type=0x0F, length=0x0001, payload=0x00`（错误码 0 = 参数非法）。实测只在强度 100 时收到。
错误帧不会回显写命令的 `seq`（固定为 0x00），解析时不能按 `seq` 匹配。

### 4.3 0x20 握手与应答（可忽略）

- 写 `0xFFB5`: `00 20 00 01 00` → `[seq=0][type=0x20][len=1][data=0x00]`
- 通知: `00 21 00 05 00 02 00 01 00` → `[seq=0][type=0x21][len=5][payload=00 02 00 01 00]`

官方 App 连接后发一次；PC 实测跳过不影响控制。

## 5. 完整示例（PC + bleak）

```python
import asyncio
from bleak import BleakClient, BleakScanner

U = "0000{u}-0000-1000-8000-00805f9b34fb"
C_B5, C_B8 = U.format(u="ffb5"), U.format(u="ffb8")

def frame(seq, cmd, arg):
    return bytes([seq & 0xFF, 0x02, 0x00, 0x03, cmd, arg, (-(cmd + arg)) & 0xFF])

async def main():
    found = await BleakScanner.discover(timeout=8.0, return_adv=True)
    addr = next(a for a, (d, _) in found.items() if d.name == "TF-ROCK")
    async with BleakClient(addr) as c:
        await c.start_notify(C_B8, lambda _s, d: print("N", bytes(d).hex()))
        await asyncio.sleep(0.5)
        await c.write_gatt_char(C_B5, frame(1, 0x09, 30), response=True)  # 强度 30
        await asyncio.sleep(1.0)
        await c.write_gatt_char(C_B5, frame(2, 0x07, 0), response=True)   # 停止
```

实测最小会话（完整）：连上 → 订阅 `0xFFB8` → 收到 `0001000f0022010002000500070008001300b4`（初始状态）→ 写 `010200030801f7`（模式1）→ 收到 `0103000f0022010002000500070108011300b2`（state=1, mode=1）→ 写 `020200030700f9`（停止）→ 收到 `0203000f0022010002000500070008001300b4`（state=0, mode=0）。

## 6. 其它语言重写要点

需要：BLE GATT Central（bleak / Android `BluetoothGatt` / iOS CoreBluetooth / .NET MAUI / Web Bluetooth 等）。

1. 扫描：按名字 `TF-ROCK`（或已知地址）→ 连接；无需配对/绑定。
2. 订阅 `0xFFB8` 通知（大多数 BLE 库会自动写 CCCD `0x2902=0100`）。
3. 需要确认时读 `0xFFB4` 获取初始状态；非必需。
4. 写命令：组 7 字节帧（`build` 伪代码见下）→ 写到 `0xFFB5`（Android `writeCharacteristic` 用 `WRITE_TYPE_DEFAULT`）或 `0xFFB7`（`WRITE_TYPE_NO_RESPONSE`）。`seq` 每次 +1，回绕 0–255。
5. 等待回执：收到 type `0x03` 且 `seq` 等于刚发的 seq → 解析状态；或收到 type `0x0F` → 参数错误。超时 1 秒即可（不回执也能生效）。
6. 解析通知：
   - 先取 `length`（大端 u16），再按 type 分派；`0x01/0x03` 校验 15 字节 payload 的最后一个字节等于 `(-sum(前 14 字节)) & 0xFF`，然后按 `(id, value)` 两两解析出 7 个字段。
   - 状态里 `0x07` 表示运行状态，`0x08` 表示模式或档位，`0x05` 表示加热。
7. 参数范围：`level` 0–50、`mode` 1–10（本地先校验，避免触发错误帧）。
8. 退出前必须发送 `07 00` 停止震动：BLE 断开不会使玩具停止。
9. Web Bluetooth 注意：浏览器会隐藏 MAC 地址，只能让用户在弹出的设备列表里选 `TF-ROCK`；iOS Safari 不支持 Web Bluetooth。Android 12+ 需 `BLUETOOTH_SCAN`/`BLUETOOTH_CONNECT` 权限。

伪代码：

```
CHECKSUM(cmd, arg) = (0x100 - ((cmd + arg) & 0xFF)) & 0xFF

BUILD_COMMAND(seq, cmd, arg):
    return [seq & 0xFF, 0x02, 0x00, 0x03, cmd, arg, CHECKSUM(cmd, arg)]

WRITE_COMMAND(cmd, arg):
    seq = next_seq()
    write(0xFFB5, BUILD_COMMAND(seq, cmd, arg))       # 要回执
    # 或 write_no_response(0xFFB7, BUILD_COMMAND(seq, cmd, arg))  # 高频/无回执

PARSE_STATUS(19 bytes d):
    assert d[1] in (0x01, 0x03) and d[2:4] == [0x00, 0x0F]
    body = d[4:18]; cks = d[18]
    assert cks == (0x100 - (sum(body) & 0xFF)) & 0xFF
    fields = {body[i]: body[i+1] for i in 0,2,4,...,12}
    return {seq: d[0], battery: fields[0x00], heating: fields[0x05]==1,
            state: fields[0x07], mode: fields[0x08], raw_fields: fields}
```

## 7. 未解 / 未确认

- 字段 `0x00` 是否为电量（随使用下降但未与 App 数值对照）。
- 字段 `0x01`、`0x02`、`0x13` 始终为 0，含义不明。
- 状态 `0x07=2` 的准确含义（退出指划页面、或断开后重连时见到）。
- `0x09` 命令后 `0x08` 的档位量化规则：现有实测拟合 `clamp(ceil(level/10), 1, 4)`（0/2/5/10→1，20→2，25/30→3，40/50→4），未逐一穷举。
- `0x07 02` 是否就是“退出指划”，是否存在其他 `0x07` 参数。
- `0xFF00` 服务 / `0xFF01` 特征用途（官方 App 未使用，写命令帧无效）。
- 0x20 握手的含义（官方 App 连接后发送，跳过不影响控制）。
- 声音共鸣功能在 `0xFFB5` 上有两条写入（18:32:40 两条 7 字节帧），未展开记录（与强度控制无关，未继续分析）。
