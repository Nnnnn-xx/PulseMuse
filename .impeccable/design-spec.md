# PulseMuse UI refresh — shared design spec (Nightstand)

方向：**Nightstand · 床头夜灯**。私密、安静、有质感的成人玩具控制 + AI 角色扮演客户端。深色 = 关灯后的卧室；浅色 = 白天的亚麻与胡桃木。禁止蓝紫渐变、白底卡片+蓝按钮的模板外观，禁止音乐/香水/酒吧等别的品类比喻。

## 1. Tokens（两端必须使用同一组色值）

### Dark（夜）
| token | hex | 用途 |
|---|---|---|
| bg | `#14110e` | 页面底 |
| surface | `#1d1915` | 卡片/面板 |
| surface2 | `#26211b` | 输入框、次级表面、hover |
| surface3 | `#2f2922` | 选中/按下 |
| border | `#352e26` | 1px 细线 |
| borderSoft | `#2a241d` | 弱分隔 |
| borderStrong | `#4a4034` | 强边框 |
| fg | `#f2e9da` | 主文字 |
| muted | `#a89a86` | 次文字（对比 ≥4.5:1 于 surface） |
| accent | `#e0a458` | 床头灯琥珀：主操作、进度、焦点、活跃 |
| accentHover | `#ecb56e` | |
| accentSoft | `rgba(224,164,88,0.14)` | 选中底 |
| accentBorder | `rgba(224,164,88,0.38)` | 选中描边 |
| onAccent | `#1b140c` | 琥珀底上的文字 |
| ok | `#8fae7e` | 已连接/成功 |
| warn | `#d9a441` | 警告 |
| err | `#d96a5a` | 错误/停止 |
| track | `#3a2f22` | 滑轨/进度底 |
| overlay | `rgba(8,6,4,0.62)` | 弹窗遮罩 |

### Light（昼）
| token | hex | 用途 |
|---|---|---|
| bg | `#f4efe6` | 亚麻底 |
| surface | `#fbf7f0` | 卡片/面板 |
| surface2 | `#efe8dc` | 输入框、次级表面 |
| surface3 | `#e6ddd0` | 选中/按下 |
| border | `#d8ccba` | 1px 细线 |
| borderSoft | `#e6dccd` | 弱分隔 |
| borderStrong | `#bfb09a` | 强边框 |
| fg | `#241c15` | 胡桃墨字 |
| muted | `#74675a` | 次文字 |
| accent | `#8f5a1a` | 琥珀墨（文字/描边/主按钮底） |
| accentHover | `#7a4b12` | |
| accentSoft | `rgba(143,90,26,0.10)` | 选中底 |
| accentBorder | `rgba(143,90,26,0.35)` | 选中描边 |
| onAccent | `#fff8ee` | 主按钮文字 |
| ok | `#4f7a45` | |
| warn | `#9a6a1c` | |
| err | `#b3453a` | |
| track | `#e2d6c4` | |
| overlay | `rgba(36,28,21,0.42)` | |

## 2. 字体
- 中文/正文：系统无衬线（桌面 `Segoe UI Variable Text` / `Microsoft YaHei UI`；安卓 Roboto + Noto Sans SC）。
- 大数字与拉丁展示（强度数值、计数、百分比、时长）：衬线 `Georgia, "Noto Serif SC", serif`（安卓 `FontFamily.Serif`），`font-variant-numeric: tabular-nums`。
- 字号：桌面正文 14px、辅助 12px、卡片标题 15px/600、大强度数字 44–56px 衬线；安卓 Material 3 type scale（headlineMedium 28sp、titleMedium 16sp、bodyMedium 14sp、labelMedium 12sp），大数字 40sp 衬线。
- 禁止全大写中文；英文小标签可用 `letter-spacing: 0.08em`、12px。

## 3. 形状与质感
- 圆角：卡片 12px、输入/按钮 8px、胶囊 999px（安卓 12dp / 10dp / 50%）。
- 无重阴影：深色靠 tonal 层级 + 1px 细线；浅色卡片最多 `0 1px 2px rgba(36,28,21,0.06)`。弹窗可有一层柔和阴影。
- 卡片不加渐变、不加左侧色条。状态只用色点/描边/文字色表达。
- 焦点环：`0 0 0 3px var(--accent-ring)`（安卓 focus 用 accent 描边）。

## 4. 签名动作：床头灯带
- 强度控制是一条「灯带」：水平轨道 6px，底色 track，已填充部分从暗琥珀过渡到亮琥珀并带轻微光晕；圆形滑块 18px，琥珀描边、内填 surface。数值越大光晕越强（`box-shadow: 0 0 12px rgba(224,164,88,.35)`）。
- 状态带里的大号强度数字用衬线体，旁边跟一条细灯带（宽度 = 强度百分比）。
- 桌面用 `--fill` 变量（`paintRange` 已设置）实现 `linear-gradient(90deg, var(--accent-dim), var(--accent) var(--fill), var(--track) var(--fill))`。
- 安卓用 Compose Slider 自定义 track/thumb 或 Canvas 画灯带，保持同一视觉。

## 5. 布局（两端使用逻辑一致）
- 桌面：左侧 224px 竖栏（品牌「PulseMuse」+ 副标题「设备控制 · AI 角色扮演」；导航：控制 / 接口服务 / AI；底部：连接状态按钮 `#statusPill` + 设置按钮 `#globalSettingsBtn`）。主区为面板，留白 24–28px。
  - 控制页：顶部通栏「当前强度」卡（大号强度数字、灯带 slider、应用强度 / 停止 / 加热）；下方两列：左列「设备连接」「预设模式（1–10 编号行）」，右列「播放序列」「声音共鸣」。
  - 接口服务页：两列卡片（服务配置 / 接口说明 + AI 接入提示词）。
  - AI 页：保留三栏结构（会话侧栏 / 对话 / HUD），全部换新皮；HUD 用琥珀波形与 tonal 面板。
  - 设置弹窗：左侧分类导航，分类顺序与名称必须与安卓端一致。
- 安卓：底部导航三项：控制 / AI / 设置（Material NavigationBar，48dp 触控区）。控制页顶部「当前强度」灯带卡，下面依次设备连接、预设模式、播放序列、声音共鸣（单列滚动）。AI 页沿用现有结构换皮。设置页分组顺序与桌面端设置弹窗一致：
  1. 通用：外观
  2. 模型与角色：供应商、模型列表、角色分配
  3. 对话与记忆：上下文与记忆、系统提示词、共享控制规则、控制规则
  4. 同步：WebDAV 同步（桌面端有；安卓端按现有功能保留）
  5. 内容：主角卡、人设、世界书、AI 写卡
  6. 设备：设备状态栏（安卓端现有分组保留，桌面端无此项）
  7. 接口服务：仅桌面端。
- 设置分类名称两端逐字一致；不得一端合并、一端拆分。

## 6. 组件
- 主按钮：实心 accent + onAccent 文字；次按钮：surface2 + border + fg；幽灵按钮：透明 + hover surface2；危险：err 描边/文字。
- 开关：Material Switch（安卓）/ 自绘 switch（桌面），开启 = accent。
- 分段/页签：选中 = accentSoft 底 + accent 文字/描边；未选中 = muted。
- 列表行（预设模式、波形步骤、会话）：1px 细线分隔，hover surface2，选中/播放中整行 accentSoft + accent 文字（不加边框、不加左侧色条）。
- 弹窗：桌面居中遮罩；安卓沿用 Dialog/BottomSheet 现有形式，换成新配色。
- 图标：桌面用现有内联 SVG 线性图标（1.8 描边）；安卓用 Material Icons Outlined。
- 记忆表窗口（memory.html/memory.css）同样换新 token 与卡片/表格样式。

## 7. 禁止
- 不要改任何 JS 业务逻辑、ID、testTag、文案含义、后端调用、数据格式。
- 不要删除现有功能入口；不要新增功能。
- 不要用网络字体/图片；不要硬编码蓝色（#2563eb 等）残留。
