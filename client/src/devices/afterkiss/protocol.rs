use uuid::Uuid;

pub use pulsemuse_core::afterkiss::{build_levels_frame, parse_notification, stop_frame, Status};

/// 0x9001：命令/查询通道（Read/Write/Notify），设备状态推送也走这里。
pub const CHAR_STATUS: Uuid = Uuid::from_u128(0x00009001_0000_1000_8000_00805f9b34fb);
/// 0x9002：实时三通道控制通道（Write/Write Without Response/Notify）。
pub const CHAR_CONTROL: Uuid = Uuid::from_u128(0x00009002_0000_1000_8000_00805f9b34fb);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn control_frame_matches_protocol_doc() {
        assert_eq!(build_levels_frame(24, 14, 14), [0xa0, 0xa0, 0x03, 24, 14, 14]);
        assert_eq!(stop_frame(), [0xa0, 0xa0, 0x03, 0, 0, 0]);
    }
}
