use pulsemuse_core::platform::PlatformCapabilities;

/// 桌面端平台适配器：桌面应用常驻运行，不需要前台服务。
pub struct DesktopPlatform;

impl PlatformCapabilities for DesktopPlatform {}
