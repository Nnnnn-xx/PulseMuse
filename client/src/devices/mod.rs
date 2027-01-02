pub mod afterkiss;
pub mod tfrock;

use futures::future::BoxFuture;
use pulsemuse_core::device::{
    DeviceKind, DeviceLink, DeviceSelection, DeviceStatus, DeviceTransport,
};

/// 桌面端按设备类型路由到具体 BLE 传输实现。
pub struct DesktopTransport;

impl DeviceTransport for DesktopTransport {
    fn connect<'a>(
        &'a self,
        selection: &'a DeviceSelection,
        timeout_secs: u64,
    ) -> BoxFuture<'a, Result<(Box<dyn DeviceLink>, Option<DeviceStatus>), String>> {
        Box::pin(async move {
            match selection.kind {
                DeviceKind::TfRock => {
                    tfrock::TfRockTransport.connect(selection, timeout_secs).await
                }
                DeviceKind::AfterKiss => {
                    afterkiss::ble::AfterKissTransport
                        .connect(selection, timeout_secs)
                        .await
                }
            }
        })
    }
}
