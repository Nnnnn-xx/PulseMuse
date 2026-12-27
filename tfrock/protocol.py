"""TF-ROCK（网易春风“岩石训练器”）BLE 协议：纯编码/解码，不做任何 IO。

这个模块只包含协议常量、组帧与解包函数，是跨语言重写的唯一事实源。
协议细节与测试向量见 docs/PROTOCOL.md。
"""

from __future__ import annotations

from dataclasses import dataclass
from typing import Optional

# ---------------------------------------------------------------- GATT

SERVICE_CONTROL = "0000ffac-0000-1000-8000-00805f9b34fb"
CHAR_STATUS_READ = "0000ffb4-0000-1000-8000-00805f9b34fb"  # read -> 19-byte status frame
CHAR_COMMAND = "0000ffb5-0000-1000-8000-00805f9b34fb"  # write request（有响应）
CHAR_STREAM = "0000ffb7-0000-1000-8000-00805f9b34fb"  # write without response（高频强度流）
CHAR_NOTIFY = "0000ffb8-0000-1000-8000-00805f9b34fb"  # notify（状态 / 回执 / 错误）

# ---------------------------------------------------------------- 命令

CMD_HEAT = 0x05  # arg: 1=开 0=关
CMD_STATE = 0x07  # arg: 0=停止震动，2=退出指划手动控制
CMD_MODE = 0x08  # arg: 预设模式 1..10
CMD_LEVEL = 0x09  # arg: 手动强度 0..50

MIN_LEVEL = 0
MAX_LEVEL = 50
MIN_MODE = 1
MAX_MODE = 10

# ---------------------------------------------------------------- 帧类型

FRAME_COMMAND = 0x02
NOTIFY_STATUS_PUSH = 0x01  # 设备主动推送状态（seq=0）
NOTIFY_COMMAND_ACK = 0x03  # 命令回执（seq 回显命令序号）
NOTIFY_ERROR = 0x0F  # 错误帧（payload 1 字节错误码）
NOTIFY_HANDSHAKE_ACK = 0x21  # 0x20 握手的应答

ERROR_INVALID_ARG = 0x00


def command_checksum(cmd: int, arg: int) -> int:
    """7 字节命令帧末尾校验：(-(cmd + arg)) & 0xFF。"""
    return (-(cmd + arg)) & 0xFF


def build_command(cmd: int, arg: int, seq: int = 0) -> bytes:
    """构造 7 字节命令帧（写到 CHAR_COMMAND 或 CHAR_STREAM 的值）。"""
    if not (0 <= cmd <= 0xFF and 0 <= arg <= 0xFF and 0 <= seq <= 0xFF):
        raise ValueError("cmd/arg/seq 必须在 0..255")
    return bytes(
        (
            seq & 0xFF,
            FRAME_COMMAND,
            0x00,
            0x03,
            cmd,
            arg,
            command_checksum(cmd, arg),
        )
    )


def check_level(level: int) -> None:
    if isinstance(level, bool) or not isinstance(level, int):
        raise TypeError(f"level 必须是整数，收到 {level!r}")
    if not (MIN_LEVEL <= level <= MAX_LEVEL):
        raise ValueError(
            f"level 超出范围 {MIN_LEVEL}..{MAX_LEVEL}（收到 {level}）；"
            "超过 50 设备会返回 0x0F 错误帧"
        )


def check_mode(mode: int) -> None:
    if isinstance(mode, bool) or not isinstance(mode, int):
        raise TypeError(f"mode 必须是整数，收到 {mode!r}")
    if not (MIN_MODE <= mode <= MAX_MODE):
        raise ValueError(f"mode 超出范围 {MIN_MODE}..{MAX_MODE}（收到 {mode}）")


# ---------------------------------------------------------------- 通知解析


@dataclass(frozen=True)
class Status:
    """type 0x01/0x03 的 19 字节状态帧。"""

    seq: int
    fields: dict[int, int]
    raw: bytes

    @property
    def battery(self) -> Optional[int]:
        """id 0x00，推测为电量百分比（未确认）。"""
        return self.fields.get(0x00)

    @property
    def state(self) -> Optional[int]:
        """id 0x07：0=停止，1=运行，2=其他（退出指划/断开后见到）。"""
        return self.fields.get(0x07)

    @property
    def running(self) -> bool:
        return self.fields.get(0x07) == 1

    @property
    def mode(self) -> int:
        """id 0x08：0x08 命令后为模式号 1..10；0x09 命令后为档位。"""
        return self.fields.get(0x08, 0)

    @property
    def heating(self) -> Optional[bool]:
        value = self.fields.get(0x05)
        return None if value is None else bool(value)


@dataclass(frozen=True)
class DeviceError:
    seq: int
    code: Optional[int]
    raw: bytes


@dataclass(frozen=True)
class RawNotification:
    seq: int
    type: int
    payload: bytes
    raw: bytes


def parse_notification(data: bytes) -> Status | DeviceError | RawNotification:
    """解析 0xFFB8 收到的一条通知（原始字节）。"""
    data = bytes(data)
    if len(data) < 5:
        raise ValueError(f"通知太短：{data.hex()}")
    seq = data[0]
    typ = data[1]
    length = int.from_bytes(data[2:4], "big")
    if len(data) < 4 + length:
        raise ValueError(f"通知长度不足：len={length}, got={len(data) - 4}")

    payload = data[4 : 4 + length]

    if typ in (NOTIFY_STATUS_PUSH, NOTIFY_COMMAND_ACK):
        if length != 15:
            raise ValueError(f"状态帧长度应为 15（总长 19），收到 {length}")
        body = payload[:-1]
        checksum = payload[-1]
        expected = (-sum(body)) & 0xFF
        if checksum != expected:
            raise ValueError(
                f"状态帧校验错：收到 {checksum:02x}，应为 {expected:02x}（{data.hex()}）"
            )
        fields = {body[i]: body[i + 1] for i in range(0, len(body) - 1, 2)}
        return Status(seq=seq, fields=fields, raw=data)

    if typ == NOTIFY_ERROR:
        return DeviceError(seq=seq, code=payload[0] if payload else None, raw=data)

    return RawNotification(seq=seq, type=typ, payload=payload, raw=data)
