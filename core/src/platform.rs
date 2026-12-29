//! 平台能力接缝：前台服务/后台保活等由平台层注入。
//! 桌面端为空实现，Android 端由前台服务实现。

pub trait PlatformCapabilities: Send + Sync {
    /// 设备连接、声音共鸣或波形播放期间保持前台服务；桌面端无操作。
    fn set_foreground_service(&self, _active: bool) {}
}
