# 内置 Tailscale 第三方组件清单

随应用分发的官方 Tailscale 客户端与守护进程（`tailscale.exe`、`tailscaled.exe`）固定为 **Tailscale 1.106.6**（Windows amd64），不自动更新。二进制由 `client/scripts/fetch-tailscale.ps1` 从官方发布源下载、校验 SHA-256 与数字签名后提取，不提交到源码仓库。

## 内置组件

| 组件 | 版本 | 许可 | 来源 |
| --- | --- | --- | --- |
| Tailscale（`tailscale` 客户端与 `tailscaled` 守护进程） | 1.106.6 | BSD-3-Clause（见 `LICENSE.tailscale`） | https://pkgs.tailscale.com/stable/tailscale-setup-1.106.6-amd64.msi |
| Go 运行时与标准库（内嵌于 Tailscale 二进制） | 随 Tailscale 1.106.6 构建 | BSD-3-Clause | https://go.dev/ |

## 主要第三方依赖（内嵌于 Tailscale 二进制）

| 组件 | 许可 | 来源 |
| --- | --- | --- |
| golang.org/x/crypto、golang.org/x/net、golang.org/x/sys、golang.org/x/time | BSD-3-Clause | https://cs.opensource.google/go/x/ |
| golang.zx2c4.com/wireguard | MIT | https://git.zx2c4.com/wireguard-go/ |
| gvisor.dev/gvisor | Apache-2.0 | https://github.com/google/gvisor |
| github.com/klauspost/compress | BSD-3-Clause | https://github.com/klauspost/compress |
| github.com/gorilla/websocket | BSD-2-Clause | https://github.com/gorilla/websocket |
| github.com/fxamacker/cbor/v2 | MIT | https://github.com/fxamacker/cbor |
| github.com/mdlayher/netlink | MIT | https://github.com/mdlayher/netlink |

完整依赖树与对应许可文本以 Tailscale 1.106.6 源码仓库 `go.mod` 及各依赖仓库的 `LICENSE` 为准：

- https://github.com/tailscale/tailscale/tree/v1.106.6
