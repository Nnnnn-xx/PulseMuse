"""同步高层客户端：把 bleak 的 asyncio 细节藏在一个后台事件循环线程里。

用法：
    from tfrock import Toy

    with Toy() as toy:          # 自动扫描名字 TF-ROCK（取信号最强的）
        toy.vibrate(30)         # 0..50
        print(toy.status)
    # with 退出时自动发 stop 并断开

注意：disconnect() 只断链路，不会让玩具停震；要停止请先调 stop()。
"""

from __future__ import annotations

import asyncio
import threading
from typing import Callable, Optional

from bleak import BleakClient, BleakScanner

from . import protocol

DEFAULT_NAME = "TF-ROCK"
SCAN_TIMEOUT = 20.0
ACK_TIMEOUT = 1.0


class ToyError(RuntimeError):
    pass


class Toy:
    def __init__(
        self,
        address: Optional[str] = None,
        name: str = DEFAULT_NAME,
        timeout: float = 20.0,
    ) -> None:
        self.address = address
        self.name = name
        self.timeout = timeout

        self.status: Optional[protocol.Status] = None
        self.last_error: Optional[protocol.DeviceError] = None
        # 回调签名: (Status | DeviceError | RawNotification) -> None；在 BLE 线程执行
        self.on_notification: Optional[Callable[[object], None]] = None

        self._client: Optional[BleakClient] = None
        self._loop: Optional[asyncio.AbstractEventLoop] = None
        self._thread: Optional[threading.Thread] = None
        self._seq = 0
        self._waiting_seq: Optional[int] = None
        self._ack_event: Optional[asyncio.Event] = None

    # ------------------------------------------------------------ 连接管理

    @property
    def connected(self) -> bool:
        client = self._client
        return client is not None and client.is_connected

    def connect(self) -> "Toy":
        if self.connected:
            return self
        self._ensure_loop()
        self._call(self._connect(), timeout=SCAN_TIMEOUT + self.timeout + 15)
        return self

    def disconnect(self) -> None:
        """断开蓝牙链路（不发送停止命令；玩具会保持当前震动状态）。"""
        loop, thread, client = self._loop, self._thread, self._client
        if loop is not None:
            try:
                if client is not None and client.is_connected:
                    self._call(client.disconnect(), timeout=self.timeout + 5)
            except Exception:
                pass
            self._loop = None
            self._thread = None
            self._client = None
            loop.call_soon_threadsafe(loop.stop)
            if thread is not None:
                thread.join(timeout=5)
            loop.close()
        else:
            self._client = None

    def __enter__(self) -> "Toy":
        return self.connect()

    def __exit__(self, exc_type, exc, tb) -> None:
        try:
            if self.connected:
                self.stop()
        except Exception:
            pass
        self.disconnect()

    # ------------------------------------------------------------ 控制命令

    def vibrate(self, level: int, fast: bool = False) -> None:
        """设置手动震动强度（0..50）。fast=True 走无响应通道，适合高频连续更新。"""
        protocol.check_level(level)
        self._call(self._send(protocol.CMD_LEVEL, level, fast))

    def set_mode(self, mode: int) -> None:
        """启动预设模式（1..10）。"""
        protocol.check_mode(mode)
        self._call(self._send(protocol.CMD_MODE, mode, False))

    def stop(self) -> None:
        """停止震动。"""
        self._call(self._send(protocol.CMD_STATE, 0, False))

    def heat(self, on: bool = True) -> None:
        """打开/关闭加热。"""
        self._call(self._send(protocol.CMD_HEAT, 1 if on else 0, False))

    def status_dict(self) -> dict:
        s, err = self.status, self.last_error
        return {
            "connected": self.connected,
            "battery": s.battery if s else None,
            "state": s.state if s else None,
            "running": s.running if s else None,
            "mode": s.mode if s else None,
            "heating": s.heating if s else None,
            "fields": dict(s.fields) if s else None,
            "last_error": err.code if err else None,
        }

    # ------------------------------------------------------------ 内部

    def _ensure_loop(self) -> None:
        if self._loop is not None:
            return
        loop = asyncio.new_event_loop()

        def run() -> None:
            asyncio.set_event_loop(loop)
            loop.run_forever()

        self._loop = loop
        self._thread = threading.Thread(target=run, name="tfrock-ble", daemon=True)
        self._thread.start()

    def _call(self, coro, timeout: Optional[float] = None):
        loop = self._loop
        if loop is None:
            raise ToyError("未连接：先调用 connect()")
        fut = asyncio.run_coroutine_threadsafe(coro, loop)
        return fut.result(timeout if timeout is not None else self.timeout + 10)

    async def _discover(self):
        """边扫边等，发现目标就立刻返回 BLEDevice（不留固定扫描时间）。"""
        if self.address:
            target = self.address.upper()

            def match(dev, _adv):
                return bool(dev.address) and dev.address.upper() == target
        else:
            want = self.name.casefold()

            def match(dev, _adv):
                return bool(dev.name) and dev.name.casefold() == want

        dev = await BleakScanner.find_device_by_filter(match, timeout=SCAN_TIMEOUT)
        if dev is None:
            if self.address:
                raise ToyError(
                    f"未找到地址为 {self.address} 的设备；确认玩具已开机并靠近电脑"
                )
            raise ToyError(
                f"未找到名为 {self.name!r} 的设备；确认玩具已开机，"
                "或用 address 参数直接指定地址"
            )
        return dev

    async def _connect(self) -> None:
        device = await self._discover()
        self.address = device.address
        client = BleakClient(device, timeout=self.timeout)
        await client.connect()
        await client.start_notify(protocol.CHAR_NOTIFY, self._on_notify)
        try:
            raw = await client.read_gatt_char(protocol.CHAR_STATUS_READ)
            note = protocol.parse_notification(bytes(raw))
            if isinstance(note, protocol.Status):
                self.status = note
        except Exception:
            pass
        self._client = client

    def _on_notify(self, _sender, data) -> None:
        try:
            note = protocol.parse_notification(bytes(data))
        except Exception:
            return
        if isinstance(note, protocol.Status):
            self.status = note
        elif isinstance(note, protocol.DeviceError):
            self.last_error = note
        ev = self._ack_event
        if ev is not None and not ev.is_set():
            if isinstance(note, protocol.DeviceError):
                ev.set()
            elif isinstance(note, protocol.Status) and note.seq == self._waiting_seq:
                ev.set()
        cb = self.on_notification
        if cb is not None:
            try:
                cb(note)
            except Exception:
                pass

    def _next_seq(self) -> int:
        self._seq = (self._seq + 1) & 0xFF
        return self._seq

    async def _send(self, cmd: int, arg: int, fast: bool) -> None:
        client = self._client
        if client is None or not client.is_connected:
            raise ToyError("设备未连接：先调用 connect()")
        seq = self._next_seq()
        frame = protocol.build_command(cmd, arg, seq)
        if fast:
            await client.write_gatt_char(protocol.CHAR_STREAM, frame, response=False)
            return
        self.last_error = None
        self._waiting_seq = seq
        self._ack_event = asyncio.Event()
        await client.write_gatt_char(protocol.CHAR_COMMAND, frame, response=True)
        try:
            await asyncio.wait_for(self._ack_event.wait(), timeout=ACK_TIMEOUT)
        except asyncio.TimeoutError:
            pass
