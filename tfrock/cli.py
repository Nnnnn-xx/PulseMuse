"""命令行入口：python -m tfrock <命令>。"""

from __future__ import annotations

import argparse
import asyncio
import json
import sys
import time

from bleak import BleakScanner

from . import protocol
from .toy import DEFAULT_NAME, Toy


def _add_common(p: argparse.ArgumentParser) -> None:
    p.add_argument("--address", help="设备地址（跳过扫描）")
    p.add_argument("--name", default=DEFAULT_NAME, help=f"设备名（默认 {DEFAULT_NAME}）")


def _open(args) -> Toy:
    return Toy(address=args.address, name=args.name).connect()


def _dump(toy: Toy) -> str:
    return json.dumps(toy.status_dict(), ensure_ascii=False)


def _cmd_scan(_args) -> int:
    async def go() -> None:
        res = await BleakScanner.discover(timeout=8.0, return_adv=True)
        rows = [(adv.rssi, dev.name or "", addr) for addr, (dev, adv) in res.items()]
        rows.sort(reverse=True)
        for rssi, name, addr in rows:
            print(f"{rssi:>4}  {name:<24}  {addr}")
        if not rows:
            print("(没有发现 BLE 设备)")

    asyncio.run(go())
    return 0


def _cmd_status(args) -> int:
    toy = _open(args)
    try:
        print(_dump(toy))
    finally:
        toy.disconnect()
    return 0


def _cmd_vibrate(args) -> int:
    protocol.check_level(args.level)
    toy = _open(args)
    try:
        toy.vibrate(args.level)
        print("已发送:", _dump(toy))
        if args.keep:
            print("--keep: 已退出。玩具会继续震动；停止请运行 `python -m tfrock stop` 或关机。")
            return 0
        print(f"保持 {args.seconds:g} 秒（Ctrl+C 提前停止）...")
        try:
            time.sleep(args.seconds)
        except KeyboardInterrupt:
            print("\n中断")
        toy.stop()
        print("已停止:", _dump(toy))
    finally:
        toy.disconnect()
    return 0


def _cmd_mode(args) -> int:
    protocol.check_mode(args.mode)
    toy = _open(args)
    try:
        toy.set_mode(args.mode)
        print("已发送:", _dump(toy))
        if args.keep:
            print("--keep: 已退出。玩具会继续运行；停止请运行 `python -m tfrock stop` 或关机。")
            return 0
        print(f"保持 {args.seconds:g} 秒（Ctrl+C 提前停止）...")
        try:
            time.sleep(args.seconds)
        except KeyboardInterrupt:
            print("\n中断")
        toy.stop()
        print("已停止:", _dump(toy))
    finally:
        toy.disconnect()
    return 0


def _cmd_stop(args) -> int:
    toy = _open(args)
    try:
        toy.stop()
        print("已停止:", _dump(toy))
    finally:
        toy.disconnect()
    return 0


def _cmd_heat(args) -> int:
    toy = _open(args)
    try:
        toy.heat(args.state == "on")
        print("已发送:", _dump(toy))
    finally:
        toy.disconnect()
    return 0


def _cmd_serve(args) -> int:
    from .server import serve

    serve(host=args.host, port=args.port, address=args.address, name=args.name)
    return 0


def build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(
        prog="tfrock", description="TF-ROCK（网易春风）蓝牙震动玩具控制接口"
    )
    sub = parser.add_subparsers(dest="cmd", required=True)

    common = argparse.ArgumentParser(add_help=False)
    _add_common(common)

    sub.add_parser("scan", help="扫描附近的 BLE 设备")

    sub.add_parser("status", parents=[common], help="连接并打印当前状态")

    p = sub.add_parser("vibrate", parents=[common], help="设置手动强度 0..50")
    p.add_argument("level", type=int, help="强度 0..50")
    p.add_argument("--seconds", type=float, default=10.0, help="保持秒数（默认 10）")
    p.add_argument("--keep", action="store_true", help="发送后立刻退出、不停止")

    p = sub.add_parser("mode", parents=[common], help="启动预设模式 1..10")
    p.add_argument("mode", type=int, help="模式 1..10")
    p.add_argument("--seconds", type=float, default=10.0, help="保持秒数（默认 10）")
    p.add_argument("--keep", action="store_true", help="发送后立刻退出、不停止")

    sub.add_parser("stop", parents=[common], help="停止震动")

    p = sub.add_parser("heat", parents=[common], help="加热开关")
    p.add_argument("state", choices=["on", "off"])

    p = sub.add_parser("serve", parents=[common], help="启动本地 HTTP JSON API")
    p.add_argument("--host", default="127.0.0.1", help="监听地址（默认 127.0.0.1）")
    p.add_argument("--port", type=int, default=8765, help="监听端口（默认 8765）")

    return parser


_HANDLERS = {
    "scan": _cmd_scan,
    "status": _cmd_status,
    "vibrate": _cmd_vibrate,
    "mode": _cmd_mode,
    "stop": _cmd_stop,
    "heat": _cmd_heat,
    "serve": _cmd_serve,
}


def main(argv=None) -> int:
    args = build_parser().parse_args(argv)
    try:
        return _HANDLERS[args.cmd](args)
    except Exception as e:
        print(f"错误: {e}", file=sys.stderr)
        return 2


if __name__ == "__main__":
    raise SystemExit(main())
