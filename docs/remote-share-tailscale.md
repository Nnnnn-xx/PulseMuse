# 远程分享与 Tailscale 配置指南

> 仅桌面端支持远程分享。安卓端暂不支持作为分享主机。

PulseMuse 的「远程分享」通过内置的 Tailscale 用户态实例 + Funnel 生成公网 HTTPS 分享链接，访客只需要浏览器，不需要安装 PulseMuse 或 Tailscale。

## 前置条件

- 一个 Tailscale 账号（免费 Personal 计划即可）。
- 桌面端已开启「接口服务」，并保持监听地址为「仅本机（127.0.0.1）」即可，无需改成「所有网卡」。
- 首次开启远程分享时需要在浏览器登录 Tailscale 账号；登录状态保存在本机，后续无需重复登录。

## 第一步：在 Tailscale 管理后台开启 MagicDNS 和 HTTPS

1. 登录 <https://console.tailscale.com/admin>。
2. 打开左侧 **Network → DNS**。
3. 开启 **MagicDNS**。
4. 在 HTTPS 证书区域开启 **HTTPS Certificates**（按钮通常显示为 Enable HTTPS Certificates）。

这两项是 Funnel 下发证书和解析 `*.ts.net` 域名的前提。

## 第二步：给节点添加 Funnel 属性

1. 在管理后台打开 **Access controls**（访问控制）。
2. 切到 **JSON editor**（JSON 编辑器）。
3. 在顶层 JSON 对象中加入 `nodeAttrs`（如果已有其他顶层字段，注意用逗号分隔，不要覆盖原有配置）：

```json
"nodeAttrs": [
  {
    "target": ["autogroup:member"],
    "attr": ["funnel"]
  }
],
```

参考截图（只需关注开头的 `nodeAttrs` 部分；`target` 也可换成具体的电脑节点名）：

![Tailscale Access controls JSON editor 中添加 funnel 属性](screenshots/remote-share-tailscale-acl.png)

4. 点击 **Save** 保存。

> `autogroup:member` 表示你自己 tailnet 下的所有成员设备；如果只想允许某一台电脑，也可以把 `target` 改成该电脑的设备名。

## 第三步：在 PulseMuse 中开启远程分享

1. 打开桌面端 PulseMuse，进入 **接口服务** 标签页，先开启「接口服务」。
2. 在下方「远程分享」卡片打开「分享控制」开关。
3. 首次使用会显示 Tailscale 登录链接：点击「打开浏览器登录」，在浏览器中完成 Tailscale 登录。
4. 登录完成后应用会自动继续启动内置 Tailscale 并生成分享链接，形如：

```text
https://<机器名>.<tailnet>.ts.net/share#t=<分享票据>
```

5. 把链接发给访客即可。访客用浏览器打开后可使用四种模式：
   - **手动强度**：拖动强度滑块、立即/定时震动、预设模式 1–10；
   - **序列**：编辑步骤并播放波形序列；
   - **声音共鸣**：开启后按分享者电脑的系统音量实时输出，可调敏感度；
   - **指滑遥控**：在画布上上下滑动控制强度，松手停止。

### 分享控制规则

- 同一时间只允许一名访客在线，第二名访客会被拒绝。
- 访客在线时本机仍可随时控制设备；本机操作立即生效。
- 点击「断开访客」会立即作废当前访客会话；关闭「分享控制」会立即作废票据并关闭 Funnel。
- 分享不会跨应用重启恢复；应用异常退出后，下次启动会清理残留的内置 Tailscale 实例。
- 应用退出后分享链接失效，如需再次分享请重新开启。

## 常见问题

### 提示需要开启 HTTPS 或 Funnel 未启用

回到管理后台确认 **Network → DNS** 已开启 MagicDNS 和 HTTPS Certificates，以及 **Access controls → JSON editor** 中已保存 `nodeAttrs` 里的 `funnel` 属性。保存后点击应用中的「重试」。首次修改后 `.ts.net` 的 DNS 生效可能有最长约 10 分钟延迟。

### 提示登录超时或需要重新登录

点击「重试」重新获取登录链接，并在浏览器完成登录。登录状态保存在程序目录下的 `pulsemuse-share` 状态目录中，不会影响你系统里已安装的 Tailscale。

### 分享后本机还能控制吗？

可以。访客和本机共用同一条设备连接，本机的停止、改强度、切换模式和断开设备操作始终优先可用。

### 为什么要求使用内置 Tailscale，而不是系统里的 Tailscale？

应用内置固定版本的官方 Tailscale 客户端，以用户态网络模式运行独立实例（独立状态目录与控制管道），不安装系统服务、不触发 UAC、不读写系统级 Tailscale 配置，也不会和你电脑上已有的 Tailscale 冲突。

## 相关文档

- [远程分享冒烟清单](remote-share-smoke.md)
- [架构决策：内置 Tailscale Funnel 远程分享](adr/0005-remote-share-via-bundled-tailscale-funnel.md)
