"""本地 HTTP JSON API：任何语言都可以通过 HTTP 控制玩具。

启动:
    python -m tfrock serve --port 8765

接口:
    GET  /status
    POST /vibrate  {"level": 30}     level 0..50
    POST /mode     {"mode": 3}       mode 1..10
    POST /stop     {}
    POST /heat     {"on": true}

返回 JSON {"ok": true, ...状态字段}；参数错误 400；连不上玩具 503。
"""

from __future__ import annotations

import json
import sys
import threading
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from typing import Optional

from .toy import DEFAULT_NAME, Toy

_POST_PATHS = ("/vibrate", "/mode", "/stop", "/heat")


class _Handler(BaseHTTPRequestHandler):
    toy: Toy
    lock: threading.RLock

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

    def _with_toy(self, fn) -> None:
        try:
            with self.lock:
                if not self.toy.connected:
                    self.toy.connect()
                fn(self.toy)
                result = {"ok": True, **self.toy.status_dict()}
            self._json(200, result)
        except ValueError as e:
            self._json(400, {"ok": False, "error": str(e)})
        except Exception as e:  # ToyError / BLE 异常
            self._json(503, {"ok": False, "error": str(e)})

    # ---- HTTP ----
    def do_GET(self) -> None:
        path = self.path.split("?", 1)[0]
        if path != "/status":
            self._json(404, {"ok": False, "error": "未知接口"})
            return
        self._with_toy(lambda _toy: None)

    def do_POST(self) -> None:
        path = self.path.split("?", 1)[0]
        if path not in _POST_PATHS:
            self._json(404, {"ok": False, "error": "未知接口"})
            return
        try:
            body = self._body()
        except ValueError as e:
            self._json(400, {"ok": False, "error": str(e)})
            return

        def action(toy: Toy) -> None:
            if path == "/vibrate":
                level = body.get("level")
                if isinstance(level, bool) or not isinstance(level, int):
                    raise ValueError('"level" 必须是 0..50 的整数')
                toy.vibrate(level)
            elif path == "/mode":
                mode = body.get("mode")
                if isinstance(mode, bool) or not isinstance(mode, int):
                    raise ValueError('"mode" 必须是 1..10 的整数')
                toy.set_mode(mode)
            elif path == "/stop":
                toy.stop()
            elif path == "/heat":
                on = body.get("on")
                if not isinstance(on, bool):
                    raise ValueError('"on" 必须是 true 或 false')
                toy.heat(on)

        self._with_toy(action)


def serve(
    host: str = "127.0.0.1",
    port: int = 8765,
    address: Optional[str] = None,
    name: str = DEFAULT_NAME,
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

    handler = type(
        "ToyHandler",
        (_Handler,),
        {"toy": toy, "lock": threading.RLock()},
    )
    httpd = ThreadingHTTPServer((host, port), handler)
    print(f"TF-ROCK HTTP API: http://{host}:{port}  (Ctrl+C 退出)")
    try:
        httpd.serve_forever()
    except KeyboardInterrupt:
        pass
    finally:
        httpd.server_close()
        try:
            if toy.connected:
                toy.stop()
        except Exception:
            pass
        toy.disconnect()
