# Surface brief — PulseMuse UI refresh (desktop + Android)

- Scope: `client/ui/`（桌面 Tauri WebView2 界面）与 `android/app/src/main/java/com/pulsemuse/android/ui/`（安卓 Compose 界面），连同各自的主题色与组件。整套换新，布局可大改。
- Mode: operate（工具型界面：先好用，再有世界）。
- Audience: 单人中文用户，成人玩具 TF-ROCK 控制 + AI 角色扮演；夜晚与白天都使用；桌面端与安卓端使用逻辑一致。
- Job: 快速控制设备（强度、停止、预设模式、波形、声音共鸣），同时看到 AI 对话与设备状态；管理模型、角色、提示词、角色库与同步。
- Proof: 现有功能全部可用；两端设置分类一致；深色与浅色两套配色都成立。
- Constraints: 不改后端/协议/数据格式；桌面 `cargo test`、`smoke_ai.mjs` 与安卓单元测试保持通过；不使用外部网络字体或图片，图标用平台图标库或内联 SVG。

## Direction contract

- **THESIS:** PulseMuse 是深夜床头的一件私人物件，而不是后台模板或别的品类 App：哑光深木、暖灯琥珀、亚麻与一点黄铜。拒绝「白底圆角卡片 + 蓝色主按钮」的通用工具外观，也拒绝用音乐/香水/酒吧等别的品类做比喻。
- **OWN-WORLD:** 深色是关灯后的卧室（#14110e 深胡桃底、#1d1915 表面、#f2e9da 暖白字、#e0a458 床头灯琥珀）；浅色是白天的亚麻与胡桃木（#f4efe6 底、#fbf7f0 表面、#241c15 胡桃墨字、#9a6320 琥珀）。界面用 tonal 层级而不是重阴影；标题与关键数字用衬线数字 + 中文无衬线；细线分隔、大留白；状态色只表达状态（ok 橄榄绿 #8fae7e、warn 琥珀 #d9a441、err 陶红 #d96a5a）。
- **STORY:** 打开就看见设备是否连着、当前强度多大、正在播什么；调强度像拧床头灯一样连续、有光感；AI 对话与右侧 HUD 同屏，HUD 用同一套琥珀光呈现震动波形与记忆表；设置按同一套分类在两端展开。
- **FIRST VIEWPORT:** 桌面端左侧窄栏（品牌、导航：控制/接口服务/AI/设置、底部连接状态与当前强度），主区顶部一条「当前状态带」：大号强度数字、状态、细波形线、停止键；下方控制区左右两列：左列强度（灯光条 + 刻度）与预设模式 1–10（编号行），右列波形序列（步骤行）与声音共鸣。安卓端顶部同一状态带，底部三导航（控制/AI/设置），控制页用同一套行式布局。
- **FORM:** Nightstand（grounded 候选第 2 位，用户在决策表单中选定）· seed:ed6011601d251c24
- **FINISH:** "unreviewed and undocumented is unfinished; this build ends with the finish review, the verdict, DESIGN.md, and every shipping raster carrying its provenance"
