# Android 客户端采用 Kotlin/Compose UI + Rust 核心，并移除对外接口服务

移动端先做独立 Android 客户端：UI 与平台能力用 Kotlin/Compose（BLE、MediaProjection 系统音频采集、前台服务、安全存储），AI 对话、记忆表、提示词、工具层、波形、模型客户端、会话/卡片/配置、WebDAV 同步与加密、SQLite 继续用 Rust，通过 UniFFI 暴露给 Kotlin。桌面端保持 Tauri 2 + Rust + Web UI，并继续提供普通接口与 MCP 接口；移动端移除接口服务、MCP 与接口密钥，但内置 AI 的工具调用和 Skill 保留。Android 最低 API 29（Android 10），target 35；BLE、声音共鸣与波形播放由前台服务维持，声音共鸣使用 `MediaProjection + AudioPlaybackCapture`，不自动降级麦克风。WebDAV 同步采用两端共用的加密 JSON 格式，以**会话记录**为同步单位，支持冲突副本与删除传播；同步密码用于加密所有同步文件，不随 WebDAV 上传。首版以 release APK 侧载分发。

## Considered Options

- Tauri 2 移动端复用现有 Web UI 与 Rust 核心：工作量最小，但 UI 不是 Kotlin 原生，且 BLE/音频/前台服务仍需 Kotlin 插件；在“Kotlin 原生 UI”作为硬要求时放弃。
- 全 Kotlin 重写：Android 平台层最顺，但 AI、记忆表、工具层、提示词与波形逻辑会和桌面端分叉，维护成本高。
- Flutter + Rust 核心：跨平台 UI 成熟，但需要重写现有 Web UI 并增加 Flutter/Rust 桥接层，首版收益不足。

## Consequences

- 需要把当前 `client/src` 中与 Tauri 命令耦合的业务逻辑抽成可复用的 Rust 核心库，桌面端与 Android 端共用。
- 移动端 UI 独立实现，现有 `client/ui` 只服务桌面端；两端共享同步文件格式与 Rust 核心行为。
- iOS 后续可复用同一 Rust 核心与 SwiftUI 平台层，但不提供系统音频采集与后台 HTTP/MCP 服务。
- WebDAV 同步的加密、冲突副本、删除标记与快照兜底成为跨端协议的一部分，需要版本号与迁移策略。
