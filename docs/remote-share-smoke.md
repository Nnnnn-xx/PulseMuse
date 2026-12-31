# 远程分享手动冒烟清单（待真实账号执行）

> **状态：Pending —— 尚未执行。**
> 当前开发/CI 环境无法完成真实 Tailscale 账号登录与公网 Funnel 验证，本清单全部条目标记为待人工执行，不表示已通过。执行人完成后在对应条目的「结果」处记录，并保留实际观察到的现象。

## 前置条件

- 使用随包构建或已运行 `client/scripts/fetch-tailscale.ps1` 准备好内置 sidecar（`tailscale` / `tailscaled`）的 Windows 11 桌面端。
- 使用真实 Tailscale 账号；tailnet 已按提示开启 **HTTPS 证书**、**MagicDNS** 与节点 **Funnel 属性**（应用错误态会给出对应管理后台链接）。
- 接口服务已开启并只监听 `127.0.0.1`；准备另一台不在此 tailnet 的设备（或手机蜂窝网络）作为公网访客。

## 手动检查项

| # | 场景 | 步骤与预期 | 结果 |
|---|---|---|---|
| 1 | **首次真实登录** | 在「接口服务 → 远程分享」打开开关。预期：显示 Tailscale 登录链接与「打开浏览器登录」按钮；浏览器完成真实登录后无需重启应用，状态自动从等待登录进入运行中。 | 待执行 |
| 2 | **登录态复用** | 关闭分享后再次开启。预期：不再要求登录，直接启动隧道并生成新链接。 | 待执行 |
| 3 | **Funnel 前置条件提示** | 使用未开启 HTTPS / MagicDNS / Funnel 属性的 tailnet（或临时构造）。预期：错误区显示具体原因、可点击管理后台链接与重试按钮；补齐条件后点重试恢复运行中。 | 待执行 |
| 4 | **公网链接格式与票据保护** | 查看分享链接应为 `https://<host>.<tailnet>.ts.net/share#t=<票据>`。打开浏览器 DevTools 确认会话交换成功后地址栏 fragment 被清除、票据不出现在后续请求 URL/Referer/服务端日志中。 | 待执行 |
| 5 | **公网入口仅限访客路径** | 在公网域名上请求 `/status`、`/mcp`、`/vibrate`、`/wave`、`/heat`、`/share/api/heat` 等，预期均不可用（Funnel 未挂载这些路径 / 服务端拒绝）；只有 `/share`、`/share/session`、`/share/api/*` 可达。 | 待执行 |
| 6 | **访客控制与状态字段** | 公网打开分享链接。预期：仅看到连接状态、运行状态、强度、模式；无电量/加热/设置入口；提供手动强度、序列、声音共鸣、指滑遥控四种模式与停止。 | 待执行 |
| 7 | **票据重试可用** | 在已有访客在线时用第二个浏览器/隐身窗口打开同一链接，预期提示 409「已有其他访客在线，请稍后再试」，地址栏仍保留票据并可点「重试」或刷新；原访客断开后重试成功并清除 fragment。模拟接口服务不可达/429 时同样保留票据可重试。 | 待执行 |
| 8 | **单访客限制与断线重连** | 已在线访客刷新页面或同浏览器重新打开链接，预期复用名额；第二人仍被拒绝；桌面点「断开访客」后旧会话立即失效，新访客可重新换取名额。 | 待执行 |
| 9 | **本机优先与抢占** | 访客控制期间，在桌面本机操作强度/停止/预设。预期立即生效并覆盖访客指令，无锁定期；桌面「停止设备」「结束分享」「断开访客」始终可用。 | 待执行 |
| 10 | **关闭分享立即失效** | 桌面关闭分享。预期 Funnel 关闭、票据和访客会话立即作废；访客下一次请求收到失效提示且无法继续控制。 | 待执行 |
| 11 | **关闭接口服务 / 退出应用** | 关闭接口服务或退出应用。预期分享一并结束、Funnel 关闭、访客页面不可继续控制；重新打开应用不会恢复旧分享。 | 待执行 |
| 12 | **异常残留清理** | 强制结束应用（保留内置 tailscaled 与 pid 文件）后重新启动。预期启动时清理残留实例与 Funnel，不影响系统已安装的 Tailscale；若 pid 文件指向被复用的无关进程，只删除 pid 文件而不终止该进程。 | 待执行 |
| 13 | **Windows 控制管道隔离** | 检查内置实例使用按状态目录派生的独立命名管道（非全局固定名），不同状态目录互不干扰；本机系统 Tailscale 正常运行且未被改写。 | 待执行 |

## 自动化测试覆盖（当前已覆盖，不等同于真实账号验证）

在 `client/` 运行 `cargo test`，对应覆盖如下：

- **分享链接 / 票据 / 访客会话**：`client/src/share.rs` 的 `share_link_uses_guest_path_and_ticket_fragment`、`share_ticket_is_single_use_for_one_guest_and_reused_by_same_session`、`disconnect_frees_slot_and_stop_invalidates_ticket_and_sessions`。
- **Funnel 路径挂载与错误分类**：`client/src/tunnel.rs` 的 `funnel_only_mounts_guest_share_path`、`classifies_funnel_path_mount_failures`、`classifies_funnel_preconditions_with_admin_console_links`、`extracts_origin_from_funnel_cli_output`、`rejects_non_ts_net_funnel_origins`。
- **状态目录隔离管道**：`client/src/tunnel.rs` 的 `control_socket_is_isolated_per_state_dir`。
- **残留 PID 校验与清理**：`client/src/tunnel.rs` 的 `pid_verification_only_accepts_expected_bundled_daemon`、`cleanup_removes_stale_pid_file_when_process_is_not_verified`。
- **访客路由权限与状态字段裁剪**：`client/src/service.rs` 的 `share_page_and_ticket_exchange_issue_httponly_samesite_cookie`、`guest_session_can_only_use_status_vibrate_timed_stop_and_presets`、`second_guest_is_rejected_while_existing_session_reconnects_and_disconnect_frees_slot`、`closing_share_invalidates_ticket_and_sessions_immediately`、`wrong_ticket_rate_limit_is_isolated_from_local_api_key_access`、`guest_status_reports_disconnected_device_clearly_and_stop_still_rejects`。
- **分享生命周期 / 链接投影 / 重试 / 关闭清理**：`client/src/controller.rs` 的 `share_requires_service_is_volatile_and_ends_with_service_or_shutdown`、`first_share_waits_for_login_then_continues_running`、`login_state_persists_and_second_share_skips_login`、`tunnel_start_failure_enters_error_and_retry_recovers_then_close_cleans_up`、`login_start_failure_enters_error_with_sidecar_guidance`、`login_poll_failure_enters_error_and_closing_while_waiting_cancels_polling`、`funnel_precondition_failure_shows_reason_help_url_and_retry_recovers`、`funnel_origin_resolution_failure_clears_funnel_and_does_not_expose_link`、`startup_cleans_orphan_tunnel_instance_and_funnel`。

## 执行记录

- 执行日期：待填写
- 执行人 / 环境：待填写
- 结果：**未执行（Pending）**
- 备注：待填写
