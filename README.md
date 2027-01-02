<h1 align="center">
  <img src="./assets/readme/hero.svg" width="100%" alt="PulseMuse：让每一次震动都随心所欲，支持 TF-ROCK 蓝牙设备控制与 AI 角色扮演">
</h1>

PulseMuse 是一款简洁优雅的蓝牙互动设备控制器，支持 Windows 与安卓。你可以直接掌控每一次震动，也可以接入 AI，让触感随故事而来。

## 截图

**桌面端**

<p>
  <img src="docs/screenshots/desktop-dark-control.png" width="49%" alt="桌面端控制页：仪表盘与强度面板">
  <img src="docs/screenshots/desktop-dark-ai-control.png" width="49%" alt="桌面端 AI 页：对话与控制指令详情">
  <img src="docs/screenshots/desktop-dark-api.png" width="49%" alt="桌面端接口页：接口服务与远程分享">
  <img src="docs/screenshots/desktop-dark-skill.png" width="49%" alt="桌面端设置：按设备类型管理控制规则">
</p>

**安卓端**

<p>
  <img src="docs/screenshots/android-dark-control.png" width="32%" alt="安卓端控制页">
  <img src="docs/screenshots/android-dark-ai.png" width="32%" alt="安卓端 AI 页">
  <img src="docs/screenshots/android-dark-api.png" width="32%" alt="安卓端接口页">
</p>

## 快速开始

- **桌面端**：从 [Releases](https://github.com/Nnnnn-xx/PulseMuse/releases) 下载 `PulseMuse.exe` 运行（或从源码构建：`cd client && cargo build --release`，产物在 `client/target/release/PulseMuse.exe`）。
- **安卓端**：从 [Releases](https://github.com/Nnnnn-xx/PulseMuse/releases) 下载 `PulseMuse-android.apk` 安装（或从源码构建：`cd android && gradlew.bat :app:assembleRelease`，产物在 `android/app/build/outputs/apk/release/app-release.apk`）。
- 使用前请确保设备未被其他设备连接（例如手机 App），否则可能无法扫描或连接。设备无配对、无加密。

## 功能

- **设备控制**：扫描并连接设备。连接后顶部设备区变为仪表盘，显示震动曲线与大字进度，并列显示强度、当前阶段剩余时间、模式和循环状态，可启动/停止或断开连接，并可在仪表盘开关加热。下方控制台用「恒定 / 序列 / 声音共鸣 / 指滑遥控」切换：恒定页包含强度调节与预设模式 1–10；序列页支持多步波形（可循环）；声音共鸣跟随系统音量输出；指滑遥控可在画布上上下滑动控制强度，松手即停。
- **AI 角色扮演**：支持流式对话、多会话、人设与开场白、主角卡、世界书、AI 辅助写卡；可编辑系统提示词、共享控制规则，以及按设备类型分别保存的设备控制规则（带搜索的设备下拉框，注入提示词时按当前连接的设备类型自动匹配）；内置记忆表自动整理、上下文用量管理，以及显示当前震动状态的侧边面板。回复上的「已触发设备控制」可点击，查看 AI 实际发出的控制指令（强度、时长、波形步骤与循环），以可读方式呈现。
- **模型配置**：支持添加多个 OpenAI 兼容供应商，并分别为对话、记忆整理、辅助写卡选择模型和思考强度。
- **接口服务**：同一端口提供普通 HTTP 接口和 MCP 接口，方便接入外部 AI 工具；桌面端与安卓端均可开启，支持本机或局域网监听与鉴权密钥。
- **远程分享**（桌面端）：通过内置 Tailscale Funnel 生成临时 HTTPS 分享链接，访客用浏览器即可控制设备（恒定、序列、声音共鸣、指滑遥控）。使用前需在 Tailscale 管理后台开启 MagicDNS、HTTPS 与 Funnel 节点属性，配置步骤见 [远程分享与 Tailscale 配置指南](docs/remote-share-tailscale.md)。
- **外观**：支持浅色、深色、跟随系统；主题色可选粉色或浅蓝；桌面端支持调整窗口大小与 AI 页栏宽。

## 插件

| 插件 | 说明 |
|---|---|
| [多邻国激励](docs/plugins.md#多邻国激励) | 浏览器扩展：答对多邻国题目时向 PulseMuse 下发衰减震动波形，答对提升强度并随时间衰减至停止；页面右下角悬浮仪表盘显示震动曲线、强度与剩余时长，弹窗配置接口地址、鉴权密钥与激励参数，设备未连接时不会累计强度。 |

插件在仓库的 `plugin` 目录中（多邻国激励为 `plugin/duolingo`）：下载整个项目后，按 [插件文档](docs/plugins.md) 从 `plugin` 目录加载对应扩展。

## 支持的设备

| 设备 | 连接方式 | 功能 |
|---|---|---|
| TF-ROCK（岩石训练器） | 蓝牙 BLE | 震动、预设模式、加热、波形序列、声音共鸣 |

目前仅支持 TF-ROCK。

## 架构简介

- **桌面端**：Rust + Tauri 2 + WebView2，打包为单个 EXE；远程分享通过内置 Tailscale 用户态实例与 Funnel 对外提供访客页面。
- **安卓端**：Kotlin + Jetpack Compose 界面，共用同一套 Rust 核心，负责设备控制、接口服务、AI 对话与数据存储。
- **数据**：保存在本地的 `config.json` 与 `ai.db`；桌面端位于程序目录，安卓端使用应用私有目录。

## 已知行为

- 蓝牙断开不会让设备自动停止震动，需要发送停止或关机；退出桌面端时会主动发送停止。设备意外断开时，桌面端与安卓端会弹出提示。
- 声音共鸣采集系统默认播放设备，切换输出设备后可重新开关声音共鸣。
- 扫描不到设备时，先确认系统蓝牙已打开；刚断开后设备可能需要几秒才会重新广播。
- 安卓端接口服务依赖应用进程存活，切到后台可能被系统暂停或回收；需要持续对外服务时请保持应用在前台。
- 详细文档：[协议记录](docs/PROTOCOL.md)、[分析过程](docs/ANALYSIS.md)、[术语表](GLOSSARY.md)。

## 致谢

- [Tauri](https://tauri.app/)：桌面端框架
- [Jetpack Compose](https://developer.android.com/jetpack/compose) 与 Material 3：安卓端界面
- [UniFFI](https://mozilla.github.io/uniffi-rs/)：Rust 核心与安卓端的绑定
- [btleplug](https://github.com/deviceplug/btleplug)：蓝牙连接

## 许可协议

本项目采用 [GNU Affero General Public License v3.0](LICENSE)（AGPL-3.0）授权。您可以自由使用、修改和分发，但分发衍生作品或通过网络提供服务时，需要以相同协议公开源代码。

## TODO

- [ ] 适配更多型号
- [ ] 完善世界书功能
- [ ] 导入酒馆角色卡
- [ ] 更好的 UI
- [ ] 虚拟角色互动
- [ ] 趣味互动游戏
- [ ] 自由调整记忆表结构
