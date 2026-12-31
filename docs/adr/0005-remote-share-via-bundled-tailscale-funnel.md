# 远程分享采用内置用户态 Tailscale sidecar 与 Funnel，分享票据放 URL fragment

桌面端远程分享通过 Tailscale Funnel 暴露访客页面：随应用分发官方签名、固定版本（当前 1.106.6，不自动更新）的 Tailscale 客户端与守护进程，以用户态网络模式拉起独立实例，状态目录放在应用数据目录、使用专用本地控制管道与端口，不安装系统服务、不触发 UAC、不读写系统级 Tailscale，也不调用系统已安装的 Tailscale；登录态保存在本地状态目录，分享本身不跨重启保留。Funnel 不直接指向本机接口服务，而是指向一个只监听回环的限时转发网关：网关对每个访客连接施加整体读写超时、请求头/请求体大小上限、固定 worker 数与有界等待队列（满则 503），再转发到本机接口服务，避免公网慢连接永久挂死访客入口或无限堆积连接。分享链接固定为 `https://<host>.<tailnet>.ts.net/share#t=<票据>`，把**分享票据**放在 URL fragment 中：浏览器不会把 fragment 发给服务端，也不会进入 Referer 或服务端访问日志；访客页面读取后向同源服务端换取 HttpOnly、SameSite 会话 Cookie，并在换取会话成功后从地址栏抹掉票据（失败时保留以便重试）。

## Considered Options

- **系统已安装 Tailscale**：无需分发二进制，但会读写用户系统级 Tailscale 配置、可能与用户自己的节点和 Funnel 状态互相干扰，也要求用户预先安装并登录。
- **EasyTier / 其它组网隧道**：可自选节点，但没有开箱即用的公网 HTTPS 入口与浏览器信任证书，仍需自建中继或额外域名配置，访客体验和运维成本更高。
- **自建中继/服务器**：完全可控，但要求用户或项目维护公网服务器、域名与证书，违背“无需自建服务器、无需端口映射”的目标。
- **票据放路径或查询串**：实现更直接，但票据会进入浏览器历史、Referer、服务端访问日志与代理日志，泄露面更大；放 fragment 并换取 HttpOnly Cookie 可避免这些问题。

## Consequences

- Funnel 仍是 beta，依赖用户 tailnet 已开启 HTTPS、MagicDNS 与节点 Funnel 属性；应用只检测并提示，不代改用户 tailnet 配置。
- Tailscale 版本固定，升级需要人工更新下载脚本中的版本与校验和、许可声明和第三方组件清单。
- sidecar 二进制不提交仓库，发布前需运行 `client/scripts/fetch-tailscale.ps1` 校验下载并用 `client/tauri.sidecar.conf.json` 打包；缺少 sidecar 时应用进入错误态并给出明确指引，`cargo test` 使用假隧道仍可运行。
- 分享控制生命周期绑定内置实例：应用退出终止实例，下次启动清理异常残留实例。
