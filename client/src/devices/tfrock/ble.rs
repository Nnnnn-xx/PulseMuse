use std::collections::HashMap;
use std::pin::Pin;
use std::time::Duration;

use btleplug::api::{
    Central, Characteristic, Manager as _, Peripheral as _, ScanFilter, ValueNotification, WriteType,
};
use btleplug::platform::{Manager, Peripheral};
use futures::stream::Stream;
use futures::{FutureExt, StreamExt};
use uuid::Uuid;

use super::protocol::{self, Status};
use crate::device::DiscoveredDevice;

pub struct Toy {
    peripheral: Peripheral,
    cmd_char: Characteristic,
    stream_char: Characteristic,
    notify_char: Characteristic,
    notifications: Pin<Box<dyn Stream<Item = ValueNotification> + Send>>,
    seq: u8,
}

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

/// 扫描附近有名称的 BLE 设备，按信号强度从强到弱返回。
pub async fn scan_devices(timeout_secs: u64) -> Result<Vec<DiscoveredDevice>, String> {
    let manager = Manager::new()
        .await
        .map_err(|e| format!("蓝牙初始化失败：{e}"))?;
    let adapters = manager
        .adapters()
        .await
        .map_err(|e| format!("获取蓝牙适配器失败：{e}"))?;
    let adapter = adapters
        .into_iter()
        .next()
        .ok_or_else(|| "未找到蓝牙适配器；请确认 Windows 蓝牙已打开".to_string())?;
    adapter
        .start_scan(ScanFilter::default())
        .await
        .map_err(|e| format!("蓝牙扫描失败：{e}"))?;
    let deadline = tokio::time::Instant::now() + Duration::from_secs(timeout_secs);
    let mut found: HashMap<String, DiscoveredDevice> = HashMap::new();
    loop {
        if let Ok(list) = adapter.peripherals().await {
            for peripheral in list {
                let Ok(Some(props)) = peripheral.properties().await else {
                    continue;
                };
                let Some(name) = props.local_name.filter(|name| !name.trim().is_empty()) else {
                    continue;
                };
                let address = props.address.to_string();
                let entry = DiscoveredDevice {
                    address: address.clone(),
                    name,
                    rssi: props.rssi,
                };
                found
                    .entry(address)
                    .and_modify(|existing| {
                        if entry.rssi.unwrap_or(i16::MIN) > existing.rssi.unwrap_or(i16::MIN) {
                            *existing = entry.clone();
                        }
                    })
                    .or_insert(entry);
            }
        }
        if tokio::time::Instant::now() >= deadline {
            break;
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    let _ = adapter.stop_scan().await;
    let mut devices: Vec<DiscoveredDevice> = found.into_values().collect();
    devices.sort_by(|a, b| {
        b.rssi
            .unwrap_or(i16::MIN)
            .cmp(&a.rssi.unwrap_or(i16::MIN))
    });
    Ok(devices)
}

impl Toy {
    pub async fn connect(
        address: Option<&str>,
        name: &str,
        timeout_secs: u64,
    ) -> Result<(Toy, Option<Status>), String> {
        let manager = Manager::new().await.map_err(|e| format!("蓝牙初始化失败：{e}"))?;
        let adapters = manager
            .adapters()
            .await
            .map_err(|e| format!("获取蓝牙适配器失败：{e}"))?;
        let adapter = adapters
            .into_iter()
            .next()
            .ok_or_else(|| "未找到蓝牙适配器；请确认 Windows 蓝牙已打开".to_string())?;

        adapter
            .start_scan(ScanFilter::default())
            .await
            .map_err(|e| format!("蓝牙扫描失败：{e}"))?;

        let deadline = tokio::time::Instant::now() + Duration::from_secs(timeout_secs);
        let mut found: Option<Peripheral> = None;
        loop {
            if let Ok(list) = adapter.peripherals().await {
                let mut best: Option<(i16, Peripheral)> = None;
                for p in list {
                    let Ok(Some(props)) = p.properties().await else {
                        continue;
                    };
                    let matched = match address {
                        Some(addr) => props.address.to_string().eq_ignore_ascii_case(addr),
                        None => props
                            .local_name
                            .as_deref()
                            .map(|n| n.eq_ignore_ascii_case(name))
                            .unwrap_or(false),
                    };
                    if matched {
                        let rssi = props.rssi.unwrap_or(i16::MIN);
                        if best.as_ref().map(|(r, _)| rssi > *r).unwrap_or(true) {
                            best = Some((rssi, p));
                        }
                    }
                }
                if let Some((_, p)) = best {
                    found = Some(p);
                    break;
                }
            }
            if tokio::time::Instant::now() >= deadline {
                break;
            }
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
        let _ = adapter.stop_scan().await;

        let peripheral = found.ok_or_else(|| match address {
            Some(addr) => format!("未找到地址为 {addr} 的设备；确认玩具已开机并靠近电脑"),
            None => format!(
                "未找到名为 {name:?} 的设备；确认玩具已开机，或关闭手机上的春风元力 App 后重试"
            ),
        })?;

        peripheral
            .connect()
            .await
            .map_err(|e| format!("连接设备失败：{e}"))?;
        peripheral
            .discover_services()
            .await
            .map_err(|e| format!("发现 GATT 服务失败：{e}"))?;

        let chars = peripheral.characteristics();
        let find = |uuid: Uuid| -> Result<Characteristic, String> {
            chars
                .iter()
                .find(|c| c.uuid == uuid)
                .cloned()
                .ok_or_else(|| format!("设备缺少特征 {uuid}"))
        };
        let status_char = find(protocol::CHAR_STATUS_READ)?;
        let cmd_char = find(protocol::CHAR_COMMAND)?;
        let stream_char = find(protocol::CHAR_STREAM)?;
        let notify_char = find(protocol::CHAR_NOTIFY)?;

        peripheral
            .subscribe(&notify_char)
            .await
            .map_err(|e| format!("订阅状态通知失败：{e}"))?;
        let notifications = peripheral
            .notifications()
            .await
            .map_err(|e| format!("获取通知流失败：{e}"))?;

        let status = match peripheral.read(&status_char).await {
            Ok(raw) => protocol::parse_status(&raw),
            Err(_) => None,
        };

        Ok((
            Toy {
                peripheral,
                cmd_char,
                stream_char,
                notify_char,
                notifications,
                seq: 0,
            },
            status,
        ))
    }

    pub async fn is_connected(&self) -> bool {
        self.peripheral.is_connected().await.unwrap_or(false)
    }

    pub async fn disconnect(&self) {
        let _ = self.peripheral.disconnect().await;
    }

    pub fn drain_statuses(&mut self) -> Vec<Status> {
        let notify_uuid = self.notify_char.uuid;
        let mut out = Vec::new();
        loop {
            match self.notifications.as_mut().next().now_or_never() {
                Some(Some(note)) => {
                    if note.uuid == notify_uuid {
                        if let Some(st) = protocol::parse_status(&note.value) {
                            out.push(st);
                        }
                    }
                }
                Some(None) => break,
                None => break,
            }
        }
        out
    }

    fn next_frame(&mut self, cmd: u8, arg: u8) -> [u8; 7] {
        self.seq = self.seq.wrapping_add(1);
        protocol::build_command(cmd, arg, self.seq)
    }

    async fn write(&self, frame: [u8; 7], fast: bool) -> Result<(), String> {
        if fast {
            self.peripheral
                .write(&self.stream_char, &frame, WriteType::WithoutResponse)
                .await
        } else {
            self.peripheral
                .write(&self.cmd_char, &frame, WriteType::WithResponse)
                .await
        }
        .map_err(err)
    }

    pub async fn vibrate(&mut self, level: u8, fast: bool) -> Result<(), String> {
        let frame = self.next_frame(protocol::CMD_LEVEL, level);
        self.write(frame, fast).await
    }

    pub async fn set_mode(&mut self, mode: u8) -> Result<(), String> {
        let frame = self.next_frame(protocol::CMD_MODE, mode);
        self.write(frame, false).await
    }

    pub async fn stop(&mut self) -> Result<(), String> {
        let frame = self.next_frame(protocol::CMD_STATE, 0);
        self.write(frame, false).await
    }

    pub async fn heat(&mut self, on: bool) -> Result<(), String> {
        let frame = self.next_frame(protocol::CMD_HEAT, if on { 1 } else { 0 });
        self.write(frame, false).await
    }
}
