"""本地 HTTP JSON API：任何语言都可以通过 HTTP 控制玩具。

独立运行:
    python -m tfrock serve --port 8765 [--key <密钥>]

接口（配置了密钥时需请求头 X-API-Key: <密钥>，兼容 Authorization: Bearer <密钥>）:
    GET  /status
    POST /vibrate  {"level": 30}     level 0..50
    POST /mode     {"mode": 3}       mode 1..10
    POST /wave     {"steps": [{"strength": 30, "seconds": 5}, ...], "loop": false}
                   也可传单个步骤 {"strength": 30, "seconds": 10}；0..100% 对应设备强度 0..50
    POST /stop     {}                停止震动并取消波形
    POST /heat     {"on": true}

返回 JSON {"ok": true, ...状态字段}；参数错误 400；鉴权失败 401；连不上设备 503。
"""

from __future__ import annotations

import hmac
import json
import socket
import sys
import threading
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from typing import Optional

from . import protocol
from .toy import DEFAULT_NAME, Toy
from .wave import WaveSequencer, parse_loop, parse_steps

_POST_PATHS = ("/vibrate", "/mode", "/wave", "/stop", "/heat")


class _WavePlayer:
    """后台线程播放波形；与请求线程共用 toy 和 lock。"""

    def __init__(self, toy: Toy, lock: threading.RLock) -> None:
        self.toy = toy
        self.lock = lock
        self._seq = WaveSequencer()
        self._stop_evt = threading.Event()
        self._thread: Optional[threading.Thread] = None

    def start(self, steps, loop: bool) -> None:
        evt = threading.Event()
        with self.lock:
            self._stop_evt.set()
            self._seq.stop()
            first = self._seq.start(steps, loop, time.monotonic())
            self.toy.vibrate(first.level, fast=True)
            self._stop_evt = evt
            thread = threading.Thread(
                target=self._run, args=(evt,), name="tfrock-wave", daemon=True
            )
            self._thread = thread
        thread.start()

    def cancel(self, stop: bool = True) -> None:
        with self.lock:
            self._stop_evt.set()
            was_active = self._seq.active
            self._seq.stop()
            if stop and was_active:
                self.toy.stop()

    def _run(self, evt: threading.Event) -> None:
        while not evt.wait(0.05):
            with self.lock:
                if evt.is_set() or not self._seq.active:
                    break
                step, alive = self._seq.tick(time.monotonic())
                try:
                    if not alive:
                        self._seq.stop()
                        self.toy.stop()
                        break
                    if step is not None:
                        self.toy.vibrate(step.level, fast=True)
                except Exception:
                    self._seq.stop()
                    break


class _ToyBackend:
    """独立 serve 模式的后端：直接持有一个 Toy。"""

    def __init__(self, toy: Toy, lock: threading.RLock) -> None:
        self.toy = toy
        self.lock = lock
        self.player = _WavePlayer(toy, lock)

    def _ensure(self) -> None:
        if not self.toy.connected:
            self.toy.connect()

    def status(self) -> dict:
        with self.lock:
            self._ensure()
            return self.toy.status_dict()

    def vibrate(self, level: int) -> dict:
        with self.lock:
            self._ensure()
            self.player.cancel()
            self.toy.vibrate(level)
            return self.toy.status_dict()

    def set_mode(self, mode: int) -> dict:
        with self.lock:
            self._ensure()
            self.player.cancel()
            self.toy.set_mode(mode)
            return self.toy.status_dict()

    def stop(self) -> dict:
        with self.lock:
            self._ensure()
            self.player.cancel()
            self.toy.stop()
            return self.toy.status_dict()

    def heat(self, on: bool) -> dict:
        with self.lock:
            self._ensure()
            self.toy.heat(on)
            return self.toy.status_dict()

    def wave(self, steps, loop: bool) -> dict:
        with self.lock:
            self._ensure()
            self.player.start(steps, loop)
            return self.toy.status_dict()

    def close(self) -> None:
        self.player.cancel(stop=True)


class _Handler(BaseHTTPRequestHandler):
    backend: object
    api_key: str = ""

    def log_message(self, format, *args) -> None:  # noqa: A002
        pass

    # ---- helpers ----
    def _json(self, code: int, obj: dict) -> None:
        body = json.dumps(obj, ensure_ascii=False).encode("utf-8")
        self.send_response(code)
        self.send_header("Content-Type", "application/json; charset=utf-8")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def _body(self) -> dict:
        n = int(self.headers.get("Content-Length") or 0)
        if n <= 0:
            return {}
        raw = self.rfile.read(n)
        try:
            data = json.loads(raw.decode("utf-8"))
        except Exception:
            raise ValueError("请求体不是合法 JSON")
        if not isinstance(data, dict):
            raise ValueError("请求体必须是 JSON 对象")
        return data

    def _require_auth(self) -> bool:
        if not self.api_key:
            return True
        given = self.headers.get("X-API-Key") or ""
        if not given:
            auth = self.headers.get("Authorization") or ""
            if auth.lower().startswith("bearer "):
                given = auth[7:].strip()
        if hmac.compare_digest(
            given.encode("utf-8"), self.api_key.encode("utf-8")
        ):
            return True
        self._json(401, {"ok": False, "error": "鉴权失败：缺少或错误的 API Key"})
        return False

    def _call(self, fn) -> None:
        try:
            result = fn(self.backend)
            payload = {"ok": True}
            if isinstance(result, dict):
                payload.update(result)
            self._json(200, payload)
        except ValueError as e:
            self._json(400, {"ok": False, "error": str(e)})
        except Exception as e:  # 设备未连接 / BLE 异常
            self._json(503, {"ok": False, "error": str(e)})

    # ---- HTTP ----
    def do_GET(self) -> None:
        if not self._require_auth():
            return
        path = self.path.split("?", 1)[0]
        if path != "/status":
            self._json(404, {"ok": False, "error": "未知接口"})
            return
        self._call(lambda backend: backend.status())

    def do_POST(self) -> None:
        if not self._require_auth():
            return
        path = self.path.split("?", 1)[0]
        if path not in _POST_PATHS:
            self._json(404, {"ok": False, "error": "未知接口"})
            return
        try:
            body = self._body()
        except ValueError as e:
            self._json(400, {"ok": False, "error": str(e)})
            return

        def action(backend):
            if path == "/vibrate":
                level = body.get("level")
                if isinstance(level, bool) or not isinstance(level, int):
                    raise ValueError('"level" 必须是 0..50 的整数')
                protocol.check_level(level)
                return backend.vibrate(level)
            elif path == "/mode":
                mode = body.get("mode")
                if isinstance(mode, bool) or not isinstance(mode, int):
                    raise ValueError('"mode" 必须是 1..10 的整数')
                protocol.check_mode(mode)
                return backend.set_mode(mode)
            elif path == "/wave":
                raw = (
                    body["steps"]
                    if "steps" in body
                    else {"strength": body.get("strength"), "seconds": body.get("seconds")}
                )
                steps = parse_steps(raw)
                loop = parse_loop(body.get("loop", False))
                return backend.wave(steps, loop)
            elif path == "/stop":
                return backend.stop()
            elif path == "/heat":
                on = body.get("on")
                if not isinstance(on, bool):
                    raise ValueError('"on" 必须是 true 或 false')
                return backend.heat(on)

        self._call(action)


class _ApiServer(ThreadingHTTPServer):
    # Windows 下 SO_REUSEADDR 允许重复占用同一端口；改用独占绑定，端口被占用时直接报错
    allow_reuse_address = False

    def server_bind(self) -> None:
        if hasattr(socket, "SO_EXCLUSIVEADDRUSE"):
            self.socket.setsockopt(socket.SOL_SOCKET, socket.SO_EXCLUSIVEADDRUSE, 1)
        super().server_bind()


def make_http_server(
    backend, host: str, port: int, api_key: str = ""
) -> ThreadingHTTPServer:
    handler = type(
        "ApiHandler",
        (_Handler,),
        {"backend": backend, "api_key": api_key},
    )
    return _ApiServer((host, port), handler)


def serve(
    host: str = "127.0.0.1",
    port: int = 8765,
    address: Optional[str] = None,
    name: str = DEFAULT_NAME,
    key: str = "",
) -> None:
    toy = Toy(address=address, name=name)
    print(f"正在连接 {name} ...")
    try:
        toy.connect()
    except Exception as e:
        print(f"连接设备失败: {e}", file=sys.stderr)
        print(
            "请确认：1) 玩具已开机；2) 手机上的春风元力 App 已关闭或断开；"
            "3) Windows 蓝牙已打开；4) 玩具靠近电脑后重试。",
            file=sys.stderr,
        )
        toy.disconnect()
        raise SystemExit(2)
    print(f"已连接: {toy.address}")

    lock = threading.RLock()
    backend = _ToyBackend(toy, lock)
    httpd = make_http_server(backend, host, port, key)
    print(f"TF-ROCK HTTP API: http://{host}:{port}  (Ctrl+C 退出)")
    if key:
        print("鉴权：请求头 X-API-Key（兼容 Authorization: Bearer）")
    else:
        print("鉴权：未启用（--key 可设置密钥）")
    try:
        httpd.serve_forever()
    except KeyboardInterrupt:
        pass
    finally:
        backend.close()
        httpd.server_close()
        try:
            if toy.connected:
                toy.stop()
        except Exception:
            pass
        toy.disconnect()
