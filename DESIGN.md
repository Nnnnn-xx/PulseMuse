# PulseMuse Design System — Nightstand

方向：**Nightstand · 床头夜灯**。私密、安静、有质感的成人玩具控制 + AI 角色扮演客户端。深色是关灯后的卧室，浅色是白天的亚麻与胡桃木。界面不借用音乐、香水、酒吧等别的品类比喻，也不使用通用后台模板的蓝白卡片外观。

## Color tokens

两端（桌面 CSS 变量 / 安卓 `NightstandPalette`）共用同一组色值。

| token | Dark（夜） | Light（昼） | 用途 |
|---|---|---|---|
| bg | `#14110e` | `#f4efe6` | 页面底 |
| surface | `#1d1915` | `#fbf7f0` | 卡片/面板 |
| surface2 | `#26211b` | `#efe8dc` | 输入框、次级表面、hover |
| surface3 | `#2f2922` | `#e6ddd0` | 选中/按下 |
| border | `#352e26` | `#d8ccba` | 1px 细线 |
| borderSoft | `#2a241d` | `#e6dccd` | 弱分隔 |
| borderStrong | `#4a4034` | `#bfb09a` | 强边框 |
| fg | `#f2e9da` | `#241c15` | 主文字 |
| muted | `#a89a86` | `#74675a` | 次文字 |
| accent | `#e0a458` | `#8f5a1a` | 床头灯琥珀：主操作、进度、焦点、活跃 |
| accentHover | `#ecb56e` | `#7a4b12` | 主按钮 hover |
| accentSoft | `rgba(224,164,88,.14)` | `rgba(143,90,26,.10)` | 选中底 |
| accentBorder | `rgba(224,164,88,.38)` | `rgba(143,90,26,.35)` | 选中描边 |
| onAccent | `#1b140c` | `#fff8ee` | 琥珀底上的文字 |
| ok | `#8fae7e` | `#4f7a45` | 已连接/成功 |
| warn | `#d9a441` | `#9a6a1c` | 警告 |
| err | `#d96a5a` | `#b3453a` | 错误/停止 |
| track | `#3a2f22` | `#e2d6c4` | 滑轨/进度底 |
| overlay | `rgba(8,6,4,.62)` | `rgba(36,28,21,.42)` | 弹窗遮罩 |

## Typography

- 中文与正文：系统无衬线（桌面 `Segoe UI Variable Text` / `Microsoft YaHei UI`；安卓 Roboto + Noto Sans SC）。
- 大数字与拉丁展示（强度、时长、计数、百分比）：衬线 `Georgia, "Noto Serif SC", serif`（安卓 `FontFamily.Serif`），`tabular-nums`。
- 桌面：正文 14px、辅助 12px、卡片标题 15px/600、顶部强度数字 44px；安卓沿用 Material 3 type scale，大强度数字 40sp。
- 不用网络字体；不把中文设为全大写。

## Shape & depth

- 圆角：卡片 12px/12dp、输入与按钮 8px/8dp、胶囊 999px。
- 无重阴影：深色靠 tonal 层级 + 1px 细线；浅色卡片最多 `0 1px 2px rgba(36,28,21,.06)`；弹窗一层柔和阴影。
- 卡片无渐变、无左侧色条；状态只用色点、描边、文字色表达。
- 焦点环：`0 0 0 3px accent-ring`（安卓 accent 描边）。

## Signature move — 床头灯带

- 强度滑轨是一条灯带：轨道 6px，已填充部分由暗琥珀过渡到亮琥珀并带光晕；圆形滑块 18px，琥珀描边、内填 surface。
- 桌面通过 `--fill`（`paintRange` 设置）绘制渐变轨道；安卓用 Compose Slider 自定义 track/thumb。
- 波形预览与 HUD 波形统一使用 accent（`--accent-rgb` / `--hud-wave-line`）。

## Layout

- 桌面：左侧 220px 竖栏（品牌、导航：控制/接口服务/AI、底部连接状态与设置）。控制页顶部通栏「手动强度」灯带卡，下方两列：左列设备连接 + 预设模式 1–10，右列播放序列 + 声音共鸣。接口服务页两列。AI 页三栏（会话侧栏 / 对话 / HUD），HUD 为 tonal 面板 + 琥珀波形。设置弹窗左侧分类导航。
- 安卓：底部 `NavigationBar` 三项（控制 / AI / 设置）；控制页顶部「当前强度」灯带卡，下面单列滚动。
- 设置分类两端一致：通用（外观）、模型与角色（供应商/模型列表/角色分配）、对话与记忆（上下文与记忆/系统提示词/共享控制规则/控制规则）、同步（WebDAV 同步）、内容（主角卡/人设/世界书/AI 写卡）；安卓另有 设备（设备状态栏）、关于；桌面另有 接口服务页签。

## Components

- 主按钮：实心 accent + onAccent；次按钮：surface2 + 1px border；幽灵按钮：透明 + hover surface2；危险：err 描边/文字。
- 选中态：accentSoft 底 + accent 文字/描边（导航项、会话项、模式按钮、记忆表项）；播放中的波形步骤整行 accentSoft。
- 列表行：1px 细线或 6–8px 间距分隔，hover surface2。
- 弹窗：桌面居中遮罩；安卓沿用现有 Dialog/BottomSheet，换新 token。
- 图标：桌面内联 SVG 1.8 描边；安卓 Material Icons Outlined。

## Do / Don't

- Do：保持两端设置分类与使用逻辑一致；改动后跑桌面 `cargo test`、`smoke_ai.mjs` 与安卓 `:app:testDebugUnitTest`。
- Don't：不要引入蓝色残留（`#2563eb` 等）或重渐变；不要把文字/数据塞进装饰性容器；不要删除现有入口或 testTag。
