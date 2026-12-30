# PulseMuse Design System — Noir Rose

方向：**Noir Rose · 墨玫**。私密、安静、有质感的成人玩具控制 + AI 角色扮演客户端。浅色是白底画廊，深色是墨黑底配柔和玫瑰粉主色；主题色可在粉色与浅蓝之间切换。不借用音乐、香水、酒吧等别的品类比喻，也不使用通用后台模板的蓝白卡片外观。

## Color tokens

两端（桌面 CSS 变量 / 安卓 `NightstandPalette`）共用同一组色值。

| token | Light（白底） | Dark（墨黑） | 用途 |
|---|---|---|---|
| bg | `#ffffff` | `#0b0a0d` | 页面底 |
| surface | `#ffffff` | `#141217` | 顶栏、卡片、面板 |
| surface2 | `#f6f4f7` | `#1c1920` | 输入框、次级表面、hover |
| surface3 | `#ece8ef` | `#26222c` | 选中/按下 |
| border | `#ebe6ee` | `#2b2632` | 1px 细线 |
| borderSoft | `#f2eef4` | `#1f1b24` | 弱分隔 |
| borderStrong | `#d2cad8` | `#443d4e` | 强边框 |
| fg | `#151217` | `#f6f2f8` | 主文字 |
| muted | `#6f6878` | `#a79fb0` | 次文字 |
| accent | `#b51f55` | `#d59cb5` | 玫瑰主色：主操作、选中、进度、焦点 |
| accentHover | `#991844` | `#e0adc3` | 主按钮 hover |
| accentSoft | `rgba(181,31,85,.08)` | `rgba(213,156,181,.16)` | 选中底 |
| accentBorder | `rgba(181,31,85,.28)` | `rgba(213,156,181,.40)` | 选中描边 |
| onAccent | `#ffffff` | `#1a0610` | 玫瑰底上的文字 |
| ok | `#2e7d5b` | `#7fd1a8` | 已连接/成功 |
| warn | `#a66a12` | `#f0c36a` | 警告 |
| err | `#c0392b` | `#ff6b6b` | 错误/停止 |
| track | `#efe9f1` | `#2c2632` | 滑轨/进度底 |
| overlay | `rgba(21,18,23,.35)` | `rgba(5,4,6,.70)` | 弹窗遮罩 |

### 主题色可选（粉 / 浅蓝）

外观设置里可单独选择主题色，与浅色 / 深色模式互不影响；持久化在 `config.json` 的 `appearance.accent`（`pink` 默认 / `blue`）。桌面通过 `data-accent="blue"` 覆盖 CSS 变量，安卓通过 `AccentChoice` 切换 `NightstandPalette` 的 accent 系列字段。主题色选择器为两个圆形色块（粉 / 浅蓝各一个圆）：圆按该主题的颜色数量分块——左半圆是主题色，右半圆按辅助色数量等分（3 色时右半分两块，4 色时等分三块）；选中圆内显示带半透明底的白色对勾并加外圈描边。

| token | Light 蓝 | Dark 蓝 |
|---|---|---|
| accent | `#2563eb` | `#6ea8ff` |
| accentHover | `#1d4ed8` | `#8bc0ff` |
| accentSoft | `rgba(37,99,235,.08)` | `rgba(110,168,255,.14)` |
| accentBorder | `rgba(37,99,235,.30)` | `rgba(110,168,255,.42)` |
| onAccent | `#ffffff` | `#0a1424` |
| glow / hero-glow | `rgba(37,99,235,.28/.10)` | `rgba(110,168,255,.42/.16)` |

## Typography

- 中文与正文：系统无衬线（桌面 `Segoe UI Variable Text` / `Microsoft YaHei UI`；安卓 Roboto + Noto Sans SC）。
- 大数字与拉丁展示（强度、时长、计数、百分比）：衬线 `Georgia, "Noto Serif SC", serif`（安卓 `FontFamily.Serif`），`tabular-nums`。
- 桌面：正文 14px、辅助 12px、卡片标题 15px/600、顶部强度数字 44px；安卓沿用 Material 3 type scale，大强度数字 40sp。
- 不用网络字体；不把中文设为全大写。

## Shape & depth

- 圆角：桌面卡片 20px、主强度卡 24px、弹窗 24px、输入 12px、按钮/模式/表签胶囊 999px；安卓卡片 20dp、大卡 24–28dp、输入 14dp、按钮胶囊 999dp。
- 浅色：白卡片 + 1px 细线 + 很轻的双层阴影；深色：tonal 层级 + 1px 细线，无阴影。
- 卡片无渐变；仅品牌图标、滑轨填充、选中胶囊带玫瑰微光（`--glow` / `--hero-glow`）。
- 焦点环：`0 0 0 3px accent-ring`。

## Signature move — 玫瑰灯带

- 强度滑轨是一条玫瑰灯带：轨道 6px，已填充部分由淡玫瑰过渡到主色；圆形滑块 22px，玫瑰描边、内填 surface、带柔和玫瑰光晕。
- 桌面通过 `--fill`（`paintRange` 设置）绘制渐变轨道；安卓用 Compose Slider 自定义 track/thumb。
- 波形预览与 HUD 波形统一使用玫瑰色（`--accent-rgb` / `--hud-wave-line`）。

## Layout

- 桌面：顶部 68px 横栏，左侧品牌，中间胶囊式页签（控制 / 接口服务 / AI，选中为玫瑰实心胶囊），右侧连接状态胶囊与设置。内容区居中（最大 1280px），控制页顶部通栏「手动强度」灯带卡（56px 衬线大数字 + 26px 光晕滑块），下方两列：左列设备连接 + 预设模式 1–10（胶囊按钮），右列播放序列（卡片式步骤行）+ 声音共鸣。接口服务页两列。AI 页三栏（会话侧栏 / 对话 / HUD），HUD 为 20px 圆角 tonal 面板 + 玫瑰波形，记忆表为胶囊标签与卡片行。设置弹窗左侧分类导航（胶囊导航项）。
- 安卓：悬浮胶囊式底部导航（三项：控制 / AI / 设置），不贴边；控制页顶部「当前强度」灯带卡（衬线大数字 + 灯带滑轨），下面单列卡片。AI 页迷你状态栏为圆角浮卡（大数字强度 + 平滑震动曲线 + 模式/倒计时），展开后为圆角底部面板（震动区 + 四格统计 + 记忆表卡片）。记忆表页为胶囊标签页签、进度条与圆角卡片编辑器。
- 设置分类两端一致：通用（外观）、模型与角色（供应商/模型列表/角色分配）、对话与记忆（上下文与记忆/系统提示词/共享控制规则/控制规则）、同步（WebDAV 同步）、内容（主角卡/人设/世界书/AI 写卡）；安卓另有 设备（设备状态栏）、关于；桌面另有 接口服务页签。

## Components

- 主按钮：胶囊实心玫瑰 + onAccent + 柔和玫瑰投影；次按钮：胶囊 surface2 + 1px border；幽灵按钮：透明 + hover；危险：err 描边/文字。
- 选中态：实心玫瑰（页签、安卓预设按钮、记忆表胶囊）或 accentSoft 底 + accent 描边（会话项、播放中的波形步骤、注入方式）；模式按钮 hover 带玫瑰微光。
- 列表行：卡片式圆角行（14–16px）+ 1px 细线；hover surface2。
- 弹窗：桌面 24px 圆角居中遮罩；安卓沿用现有 Dialog/BottomSheet，换新 token。
- 震动曲线：极简细线图——平滑贝塞尔曲线（1.75px）+ 曲线下方自上而下渐隐的柔和阴影，仅保留水平淡网格线；末端小圆点带微弱光晕，空闲时退化为底部细线。
- 图标：桌面内联 SVG 1.8 描边；安卓 Material Icons Outlined。
- 品牌 Logo：深墨圆角方块（`#1C1318`）内是柔和玫瑰色圆角 M，谷底一颗象牙色圆点（`docs/logo.svg`）；桌面顶栏、安卓启动图标与通知图标共用。
- Windows 11 窗口使用 Mica 材质：窗口透明，页面底色与卡片改为半透明白 / 半透明墨色，顶栏与主面板透明，让壁纸色调透出整个应用。

## Do / Don't

- Do：保持两端设置分类与使用逻辑一致；改动后跑桌面 `cargo test`、`smoke_ai.mjs` 与安卓 `:app:testDebugUnitTest`。
- Don't：不要引入蓝色残留或重渐变；不要把文字/数据塞进装饰性容器；不要删除现有入口或 testTag。
