# Product

<!-- impeccable:product-schema 1 -->

## Platform

adaptive

## Users

中文个人用户，在 Windows 11 桌面端与 Android 手机端之间使用同一产品：控制蓝牙互动设备 TF-ROCK（网易春风“岩石训练器”），并用内置 AI 做角色扮演对话与记忆管理。单人自用；夜晚与白天场景都会使用（用户确认：both）。

## Product Purpose

PulseMuse 把 BLE 设备控制与 AI 角色扮演放在同一个客户端里：恒定强度、预设模式、加热、波形序列、声音共鸣，加上流式对话、多会话、人设/主角卡/世界书、10 张记忆表与 WebDAV 同步。桌面端与安卓端都提供本地 HTTP/MCP 接口服务，让外部 AI 也能驱动设备。成功标准是功能全部可用、控制直接、对话与设备状态同时可见。

## Positioning

AI 不只是聊天：内置工具与共享/设备控制规则让主对话直接驱动设备（vibrate / wave / stop 等），右侧 HUD 实时呈现震动波形、时长与记忆表；两端都可通过本地 HTTP/MCP 接口被外部 AI 调用。设备控制与角色扮演闭环是同类产品无法直接复制的。

## Operating Context

- 桌面端：Rust + Tauri 2 + WebView2，单 EXE；主窗口默认 1795×1144（最小 1180×760）；独立记忆表窗口 1180×800。
- 安卓端：Kotlin/Compose UI + Rust 核心（UniFFI）；最低 Android 10，target 35；前台服务维持 BLE、声音共鸣与波形播放。
- 使用逻辑两端尽量一致：设置项分类两端保持同一套划分，不出现桌面端把 A/B/C 合为一组、手机端又拆成两类的分歧。
- 单人私用，无账号体系；数据保存在本地（config.json / ai.db），同步走用户自己的 WebDAV。

## Capabilities and Constraints

- 桌面端功能：设备扫描/连接、恒定强度、预设模式 1–10、加热、波形序列、声音共鸣、AI 角色扮演（流式、Markdown、多会话、人设、主角卡、世界书、AI 写卡、系统提示词、共享控制规则、设备控制规则、记忆表、上下文用量、思考强度、HUD）、模型配置（供应商/模型/角色分配）、HTTP + MCP 接口服务、WebDAV 同步、外观主题。
- 安卓端功能：控制、接口服务（HTTP + MCP、鉴权密钥）、AI 对话与 HUD、设置（模型、角色、提示词、Skill、角色库、同步、设备状态栏、外观等）。
- 本次换新约束：整个布局构造可以大改；所有现有功能必须保持可用；两端使用逻辑与设置分类保持一致（用户确认）。
- 技术约束：桌面端为纯 HTML/CSS/JS（无框架）运行在 WebView2；安卓端为 Jetpack Compose + Material 3；两端各自保留现有测试（cargo test、Android 单元测试、smoke_ai.mjs）。

## Brand Commitments

- 产品名 PulseMuse，中文界面；未确立其他品牌资产或视觉承诺。
- 用户明确的负面约束：最怕结果像通用网页模板 / 后台管理模板（avoid: template）。

## Evidence on Hand

- 代码即产品证据：`client/ui/`（桌面界面）、`android/app/src/main/java/com/pulsemuse/android/ui/`（安卓界面）。
- 文档：`README.md`、`GLOSSARY.md`、`docs/PROTOCOL.md`、`docs/adr/0004-android-client-kotlin-ui-rust-core.md`。
- 无外部图片、营销素材或用户提供资产；界面所需图形需自行绘制或使用平台图标库。

## Product Principles

- 功能可用优先于视觉表达。
- 桌面端与安卓端使用逻辑一致，设置分类共用同一套结构。
- 设备控制要快：常用操作（强度、停止、预设模式）不藏在层级深处。
- AI 对话与设备状态同时可见，HUD 是核心工作区的一部分。
- 拒绝通用模板感：界面必须像为这个产品专门做的。
