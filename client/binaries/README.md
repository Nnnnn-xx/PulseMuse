# 内置 Tailscale sidecar

远程分享使用随包内置、固定版本且官方签名的 Tailscale 客户端与守护进程，以用户态网络模式运行专用实例（独立状态目录与本地控制管道，不安装系统服务、不触发 UAC、不使用系统已安装的 Tailscale）。

## 版本与校验

- 固定版本：Tailscale `1.106.6`（Windows amd64）
- 官方包：`https://pkgs.tailscale.com/stable/tailscale-setup-1.106.6-amd64.msi`
- SHA-256：`9b7bef47bc3b6eb717118fc591413321eb0737c59b801c5347ec71dd25cab38b`

Windows 官方发布只提供安装包/安装器，没有独立 zip；`client/scripts/fetch-tailscale.ps1` 下载 MSI，校验 SHA-256 与 Authenticode 数字签名（Tailscale Inc.），再用 `msiexec /a` 做管理解包（不安装、不写系统目录、不触发 UAC），提取 `tailscale.exe` 与 `tailscaled.exe` 到本目录。

二进制不提交到仓库，因此 `cargo test` 在缺少 sidecar 时仍可编译运行；应用在 sidecar 缺失时给出明确错误与登录/准备指引。许可声明见 `LICENSE.tailscale`，第三方组件清单见 `THIRD_PARTY_COMPONENTS.md`。

## 准备与打包

```powershell
# 1. 下载、校验并提取 sidecar（需在 Windows 上执行）
pwsh client/scripts/fetch-tailscale.ps1

# 2. 开发运行：将内置程序放到应用可执行文件旁，或设置 TFROCK_TAILSCALE_DIR
$env:TFROCK_TAILSCALE_DIR = "$PWD/client/binaries"
cargo run --manifest-path client/Cargo.toml

# 3. 发布打包：合并 sidecar externalBin 配置
cd client && cargo tauri build --config tauri.sidecar.conf.json
```

`tauri.sidecar.conf.json` 单独声明 `bundle.externalBin`，这样源码仓库在未准备二进制时仍能正常编译与运行测试；发布时需要先执行准备脚本再带该配置构建。
