# PulseMuse 多邻国激励（浏览器扩展）

答对多邻国题目时向 PulseMuse 本地接口下发衰减震动波形：每答对一题强度 +10，之后每秒衰减 3 点直至归零自动停止（全部可配）。波形整条下发，由 PulseMuse 核心本地按秒推进并在结束后自动停震，扩展不依赖秒级定时器。

## 安装

1. 打开 `chrome://extensions`（Edge 用 `edge://extensions`），开启「开发者模式」。
2. 点「加载已解压的扩展程序」，选择本目录 `plugin/duolingo`。
3. 在 PulseMuse 客户端「接口」页开启接口服务，复制接口地址（默认 `http://127.0.0.1:8765`）和鉴权密钥。
4. 点扩展图标，展开弹窗里的「接口」，填接口地址与鉴权密钥，点「测试连接」，再「保存」。
5. 打开多邻国网页版开始答题；每答对一题弹窗 HUD 会显示当前强度与预计剩余时间，右上角开关可随时停用。
6. 加载或重新加载扩展后，刷新已打开的多邻国标签页（内容脚本只在页面加载时注入）。

## 检测方式

- **主来源（DOM）**：监听答题反馈横幅 `[data-test="blame blame-correct"]` / `[data-test="blame blame-incorrect"]`。覆盖 `*.duolingo.com` 与国区 `*.duolingo.cn`。已验证 2027-01 的 zh-cn 网页端（`https://*.duolingo.com/lesson`）。
- **备用来源（网络）**：MAIN world 钩子旁听 `POST https://www.duolingo.com/api/1/sync/batch` 埋点里的 `delphi_correct` / `delphi_wrong` 事件（带 `challenge_id`）。同一答案两个来源只计一次。
- 多邻国的实时判题在浏览器本地完成，不存在每题一次的服务端判分请求；`POST /2023-05-23/sessions` 只返回题目与标准答案，不能用来判断用户是否答对。

## 参数

| 字段 | 默认 | 说明 |
|---|---|---|
| 接口地址 `apiBase` | `http://127.0.0.1:8765` | PulseMuse 接口地址，非本机地址首次保存会申请访问授权 |
| 鉴权密钥 `apiKey` | 空 | 请求头 `X-API-Key` |
| 答对加强度 `gainStrength` | 20 | 每答对一题增加强度（0–100 刻度，核心映射到设备 0–50） |
| 每秒衰减强度 `decayPerSecond` | 2 | 强度随时间线性衰减，降到 0 自动停止；最小 0.1，避免永不停止 |
| 强度上限 `maxStrength` | 100 | |
| 曲线精细度 `stepsPerSecond` | 1 | 每秒更新几档强度，范围 1–10；数值越大，强度下降越光滑（1 = 每秒一档，10 = 每 0.1 秒一档） |
| 答错归零 `resetOnWrong` | 关 | 打开后答错立即停震并清零 |

单次答对（默认 20，衰减 2/秒）约持续 10 秒；连续答对会叠加，强度封顶 100（约 50 秒）。弹窗里的「预计剩余」由当前强度 ÷ 衰减速率实时推算。

## 与 PulseMuse 接口的交互

- `GET /status`：弹窗「测试连接」以及弹窗顶部的设备连接状态（每 3 秒刷新一次；鉴权失败后停止自动探测，避免触发服务端失败限流）。
- `POST /wave`：`{"steps":[{"strength":20,"seconds":1},{"strength":18,"seconds":1},...,{"strength":2,"seconds":1}],"loop":false}`，一次请求下完整条衰减曲线，末步时长截到强度归零。
- `POST /stop`：弹窗「急停」或答错归零。
- 设备未连接（503）时答对不会增加强度，弹窗提示「设备未连接」；其它下发失败（网络/服务端错误）会保留状态并在 30 秒后重试；`401/429`（鉴权失败）会暂停下发，等重新保存配置或测试连接成功后再恢复，避免触发服务端按 IP 的失败限流。

## 开发与测试

```bash
cd plugin/duolingo
node --test tests/engine.test.mjs tests/service.test.mjs
```

- `background/engine.js`：纯状态机与波形生成（单测覆盖）。
- `background/service.js`：service worker，负责存储、下发、重试与角标；`tests/service.test.mjs` 用本地假接口做端到端验证。
- `content/hook.js` + `content/detect.js`：答题检测与双来源去重。
- `popup/`：配置、实时 HUD、测试连接、模拟答对、急停。
