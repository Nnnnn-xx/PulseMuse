use uuid::Uuid;

pub use pulsemuse_core::tfrock::{
    build_command, parse_status, Status, CMD_HEAT, CMD_LEVEL, CMD_MODE, CMD_STATE,
};

pub const CHAR_STATUS_READ: Uuid = Uuid::from_u128(0x0000ffb4_0000_1000_8000_00805f9b34fb);
pub const CHAR_COMMAND: Uuid = Uuid::from_u128(0x0000ffb5_0000_1000_8000_00805f9b34fb);
pub const CHAR_STREAM: Uuid = Uuid::from_u128(0x0000ffb7_0000_1000_8000_00805f9b34fb);
pub const CHAR_NOTIFY: Uuid = Uuid::from_u128(0x0000ffb8_0000_1000_8000_00805f9b34fb);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_frame_matches_protocol_doc() {
        assert_eq!(
            build_command(CMD_LEVEL, 30, 3),
            [3, 0x02, 0x00, 0x03, 0x09, 0x1e, 0xd9]
        );
        assert_eq!(
            build_command(CMD_STATE, 0, 0x0e),
            [0x0e, 0x02, 0x00, 0x03, 0x07, 0x00, 0xf9]
        );
    }

    #[test]
    fn parses_status_frame() {
        // 补齐到 7 组字段（14 字节）
        let mut body = vec![0x00, 55, 0x05, 1, 0x07, 1, 0x08, 3];
        body.resize(14, 0);
        let sum = body.iter().fold(0u8, |a, b| a.wrapping_add(*b));
        let frame = [
            &[1u8, 0x03, 0x00, 0x0f][..],
            body.as_slice(),
            &[0u8.wrapping_sub(sum)],
        ]
        .concat();
        let st = parse_status(&frame).expect("status");
        assert_eq!(st.battery, Some(55));
        assert_eq!(st.state, Some(1));
        assert_eq!(st.mode, Some(3));
        assert_eq!(st.heating, Some(true));
        assert!(st.state == Some(1));
        // 校验错误时拒绝
        let mut bad = frame.clone();
        bad[4] = 1;
        assert!(parse_status(&bad).is_none());
    }
}
