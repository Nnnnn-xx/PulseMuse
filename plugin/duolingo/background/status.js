// Shared device/interface status derivation for the popup and the in-page overlay.
// `config` is the sanitized config, `runtime` the stored runtime state, `live` the
// latest GET /status result (or null) with the timestamp `liveAt` it was fetched.

export function deriveDeviceStatus({ config, runtime, live, liveAt = 0 } = {}) {
  const rt = runtime && typeof runtime === "object" ? runtime : {};
  const cfg = config && typeof config === "object" ? config : {};
  const freshError =
    rt.lastError && typeof rt.lastError.at === "number" && rt.lastError.at > liveAt
      ? rt.lastError
      : null;

  if (!cfg.apiKey) {
    return { tone: "err", label: "API 未配置：请在扩展设置中填写鉴权密钥" };
  }
  if (rt.authBlocked) {
    return { tone: "err", label: "鉴权失败：请检查接口密钥后重新保存" };
  }
  if (live && live.ok && live.connected) {
    if (rt.dirty) return { tone: "err", label: "有波形待重试下发…" };
    if (freshError) {
      return {
        tone: "err",
        label:
          freshError.status === 503
            ? "设备未连接，答题不会增加强度"
            : `下发失败：${freshError.message || "未知错误"}`,
      };
    }
    return { tone: "ok", label: "设备已连接" };
  }
  if (live && live.ok && !live.connected) {
    return { tone: "err", label: "设备未连接，答题不会增加强度" };
  }
  if (live && (live.auth || live.status === 401 || live.status === 429)) {
    return { tone: "err", label: "鉴权失败：检查接口密钥" };
  }
  if (live && live.status === 0) {
    return { tone: "err", label: "接口服务未连接" };
  }
  if (live) {
    return { tone: "err", label: live.error || "设备状态获取失败" };
  }
  return { tone: "wait", label: "设备状态：检测中…" };
}

/** True when the PulseMuse interface is reachable but the device itself is not connected. */
export function isDeviceDisconnected({ runtime, live, liveAt = 0 } = {}) {
  const rt = runtime && typeof runtime === "object" ? runtime : {};
  if (live && live.ok && !live.connected) return true;
  const freshError =
    rt.lastError && typeof rt.lastError.at === "number" && rt.lastError.at > liveAt
      ? rt.lastError
      : null;
  return Boolean(freshError && freshError.status === 503);
}
