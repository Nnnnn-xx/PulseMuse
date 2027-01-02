//! AfterKiss 协议编解码：桌面端与 Android 端共用，平台层只负责 GATT I/O。
//!
//! 控制帧（写入 0x9002，ATT Write Command）为固定 6 字节：
//! `A0 A0 03 [伸缩%] [震动1%] [震动2%]`，每通道 0..=100，直接等于界面百分比。
//! 通知（0x9001）为 `[cmd][tag][value...]`；`14 88 xx` 推测为电量百分比。

pub const HEADER: [u8; 3] = [0xA0, 0xA0, 0x03];

pub fn build_levels_frame(stretch: u8, vibration_a: u8, vibration_b: u8) -> [u8; 6] {
    [
        HEADER[0],
        HEADER[1],
        HEADER[2],
        stretch.min(100),
        vibration_a.min(100),
        vibration_b.min(100),
    ]
}

pub fn stop_frame() -> [u8; 6] {
    build_levels_frame(0, 0, 0)
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Status {
    pub battery: Option<u8>,
}

/// 解析 0x9001 通知。`14 88 xx` 视为电量百分比；其余推送（如 `15 88 00` 心跳）忽略。
pub fn parse_notification(data: &[u8]) -> Option<Status> {
    if data.len() >= 3 && data[0] == 0x14 && data[1] == 0x88 {
        return Some(Status {
            battery: Some(data[2].min(100)),
        });
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames_match_capture() {
        assert_eq!(build_levels_frame(0, 50, 0), [0xA0, 0xA0, 0x03, 0, 50, 0]);
        assert_eq!(build_levels_frame(24, 14, 14), [0xA0, 0xA0, 0x03, 24, 14, 14]);
        assert_eq!(build_levels_frame(0, 100, 0), [0xA0, 0xA0, 0x03, 0, 100, 0]);
        assert_eq!(stop_frame(), [0xA0, 0xA0, 0x03, 0, 0, 0]);
        // 上限截断
        assert_eq!(build_levels_frame(200, 101, 255), [0xA0, 0xA0, 0x03, 100, 100, 100]);
    }

    #[test]
    fn parses_battery_and_ignores_heartbeat() {
        assert_eq!(
            parse_notification(&[0x14, 0x88, 0x60]),
            Some(Status { battery: Some(96) })
        );
        assert_eq!(parse_notification(&[0x15, 0x88, 0x00]), None);
        assert_eq!(parse_notification(&[0x02, 0x58, b'A']), None);
        assert_eq!(parse_notification(&[0x14, 0x88]), None);
        // 超过 100 的读数按 100 截断
        assert_eq!(
            parse_notification(&[0x14, 0x88, 0xFF]),
            Some(Status { battery: Some(100) })
        );
    }
}
