<h1><img src="docs/logo.svg" alt="PulseMuse" width="36" height="36"> PulseMuse</h1>

PulseMuse 是一个蓝牙互动设备控制软件，当前支持 TF-ROCK。它提供 Windows 桌面端和安卓端，除了直接控制设备，还内置 AI 角色扮演：AI 可以根据对话内容控制震动，并自动整理记忆表。

## 截图

桌面端（深色）：

<p>
  <img src="docs/screenshots/desktop-dark-control.png" width="49%" alt="桌面端控制页（深色）">
  <img src="docs/screenshots/desktop-dark-ai.png" width="49%" alt="桌面端 AI 页（深色）">
</p>

桌面端（浅色）：

<p>
  <img src="docs/screenshots/desktop-light-control.png" width="49%" alt="桌面端控制页（浅色）">
  <img src="docs/screenshots/desktop-light-ai.png" width="49%" alt="桌面端 AI 页（浅色）">
</p>

安卓端：

<p>
  <img src="docs/screenshots/android-light-control.png" width="32%" alt="安卓端控制页（浅色）">
  <img src="docs/screenshots/android-dark-ai.png" width="32%" alt="安卓端 AI 页（深色）">
  <img src="docs/screenshots/android-appearance.png" width="32%" alt="安卓端外观设置">
</p>

## 功能

- **设备控制**：扫描并连接设备，调节手动强度、使用预设模式 1–10、开启加热、播放多步波形序列（可循环），以及跟随系统音量变化的“声音共鸣”。
- **AI 角色扮演**：支持流式对话、多会话、人设与开场白、主角卡、世界书、AI 辅助写卡；可编辑系统提示词、共享控制规则和设备控制规则；内置记忆表自动整理、上下文用量管理，以及显示当前震动状态的侧边面板。
- **模型配置**：支持添加多个 OpenAI 兼容供应商，并分别为对话、记忆整理、辅助写卡选择模型和思考强度。
- **接口服务**（桌面端）：同一端口提供普通 HTTP 接口和 MCP 接口，方便接入外部 AI 工具。
- **外观**：支持浅色、深色、跟随系统；主题色可选粉色或浅蓝（两种模式通用）；桌面端支持调整窗口大小与 AI 页栏宽。

## 支持的设备

| 设备 | 连接方式 | 功能 |
|---|---|---|
| TF-ROCK | 蓝牙 BLE | 震动、预设模式、加热、波形序列、声音共鸣 |

目前仅支持 TF-ROCK。

## 架构简介

- **桌面端**：Rust + Tauri 2 + WebView2，打包为单个 EXE。
- **安卓端**：Kotlin + Jetpack Compose 界面，共用同一套 Rust 核心，负责设备控制、AI 对话与数据存储。
- **数据**：保存在本地的 `config.json` 与 `ai.db`。桌面端的数据位于程序所在目录；安卓端使用应用私有目录。

安卓端不包含接口服务与 MCP。

## 使用

- 桌面端：运行 `dist\PulseMuse.exe`（或从源码构建：`cd client && cargo build --release`）。
- 安卓端：安装 `dist\PulseMuse-android.apk`（或从源码构建：`cd android && gradlew.bat :app:assembleRelease`）。
- 使用前请确保设备未被其他设备连接（例如手机 App），否则可能无法扫描或连接。设备无配对、无加密。
- 详细文档：[协议记录](docs/PROTOCOL.md)、[分析过程](docs/ANALYSIS.md)、[术语表](GLOSSARY.md)。

## 已知行为

- 蓝牙断开不会让设备自动停止震动，需要发送停止或关机；退出桌面端时会主动发送停止。
- 声音共鸣采集系统默认播放设备，切换输出设备后可重新开关声音共鸣。
- 扫描不到设备时，先确认系统蓝牙已打开；刚断开后设备可能需要几秒才会重新广播。

## 致谢

- [Tauri](https://tauri.app/)：桌面端框架
- [Rust](https://www.rust-lang.org/) 及 crates：tokio、serde、rusqlite、reqwest、rustls、btleplug、uniffi、aes-gcm、tiny_http 等
- [Jetpack Compose](https://developer.android.com/jetpack/compose) 与 Material 3：安卓端界面
- [UniFFI](https://mozilla.github.io/uniffi-rs/)：Rust 核心与安卓端的绑定

## 许可协议

本项目采用 [GNU Affero General Public License v3.0](LICENSE)（AGPL-3.0）授权。您可以自由使用、修改和分发，但分发衍生作品或通过网络提供服务时，需要以相同协议公开源代码。

## TODO

- [ ] 适配更多型号
- [ ] 完善世界书功能
- [ ] 导入酒馆角色卡
- [ ] 更好的 UI
- [ ] 虚拟角色互动
- [ ] 趣味互动游戏
- [ ] 分享控制链接
