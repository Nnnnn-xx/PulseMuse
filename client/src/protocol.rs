use uuid::Uuid;

pub const CHAR_STATUS_READ: Uuid = Uuid::from_u128(0x0000ffb4_0000_1000_8000_00805f9b34fb);
pub const CHAR_COMMAND: Uuid = Uuid::from_u128(0x0000ffb5_0000_1000_8000_00805f9b34fb);
pub const CHAR_STREAM: Uuid = Uuid::from_u128(0x0000ffb7_0000_1000_8000_00805f9b34fb);
pub const CHAR_NOTIFY: Uuid = Uuid::from_u128(0x0000ffb8_0000_1000_8000_00805f9b34fb);

pub const CMD_HEAT: u8 = 0x05;
pub const CMD_STATE: u8 = 0x07;
pub const CMD_MODE: u8 = 0x08;
pub const CMD_LEVEL: u8 = 0x09;

/// 7 字节命令帧：seq, type=0x02, len=3, cmd, arg, checksum=-(cmd+arg)
pub fn build_command(cmd: u8, arg: u8, seq: u8) -> [u8; 7] {
    [
        seq,
        0x02,
        0x00,
        0x03,
        cmd,
        arg,
        0u8.wrapping_sub(cmd.wrapping_add(arg)),
    ]
}

#[derive(Clone, Debug, Default)]
pub struct Status {
    pub battery: Option<u8>,
    pub state: Option<u8>,
    pub mode: Option<u8>,
    pub heating: Option<bool>,
}

/// 解析 0xFFB8 通知里的 19 字节状态帧（type 0x01 / 0x03）。
pub fn parse_status(data: &[u8]) -> Option<Status> {
    if data.len() < 5 {
        return None;
    }
    let typ = data[1];
    let length = u16::from_be_bytes([data[2], data[3]]) as usize;
    if !(typ == 0x01 || typ == 0x03) || length != 15 || data.len() < 4 + length {
        return None;
    }
    let payload = &data[4..4 + length];
    let body = &payload[..14];
    let checksum = payload[14];
    let sum = body.iter().fold(0u8, |acc, b| acc.wrapping_add(*b));
    if checksum != 0u8.wrapping_sub(sum) {
        return None;
    }
    let get = |id: u8| (0..7).find_map(|i| (body[i * 2] == id).then_some(body[i * 2 + 1]));
    Some(Status {
        battery: get(0x00),
        state: get(0x07),
        mode: get(0x08),
        heating: get(0x05).map(|v| v != 0),
    })
}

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
