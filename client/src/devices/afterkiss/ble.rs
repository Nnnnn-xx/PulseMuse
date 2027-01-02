use std::collections::HashMap;
use std::pin::Pin;
use std::time::Duration;

use btleplug::api::{
    Central, Characteristic, Manager as _, Peripheral as _, ScanFilter, ValueNotification, WriteType,
};
use btleplug::platform::{Adapter, Manager, Peripheral};
use futures::future::BoxFuture;
use futures::stream::Stream;
use futures::{FutureExt, StreamExt};
use uuid::Uuid;

use super::protocol::{self, Status};
use pulsemuse_core::device::{
    DeviceLink, DeviceSelection, DeviceStatus, DeviceTransport, Levels,
};

pub struct AfterKissToy {
    peripheral: Peripheral,
    control_char: Characteristic,
    status_char: Characteristic,
    notifications: Pin<Box<dyn Stream<Item = ValueNotification> + Send>>,
}

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

struct ScannedPeripheral {
    peripheral: Peripheral,
    address: String,
    name: Option<String>,
    rssi: Option<i16>,
}

async fn open_adapter() -> Result<(Manager, Adapter), String> {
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
    Ok((manager, adapter))
}

async fn scan_peripherals<F>(
    timeout_secs: u64,
    mut stop_when: F,
) -> Result<(Manager, Adapter, Vec<ScannedPeripheral>), String>
where
    F: FnMut(&HashMap<String, ScannedPeripheral>) -> bool,
{
    let (manager, adapter) = open_adapter().await?;
    adapter
        .start_scan(ScanFilter::default())
        .await
        .map_err(|e| format!("蓝牙扫描失败：{e}"))?;
    let deadline = tokio::time::Instant::now() + Duration::from_secs(timeout_secs);
    let mut found: HashMap<String, ScannedPeripheral> = HashMap::new();
    loop {
        if let Ok(list) = adapter.peripherals().await {
            for peripheral in list {
                let Ok(Some(props)) = peripheral.properties().await else {
                    continue;
                };
                let address = props.address.to_string();
                let entry = ScannedPeripheral {
                    peripheral,
                    address: address.clone(),
                    name: props.local_name,
                    rssi: props.rssi,
                };
                let replace = found
                    .get(&address)
                    .map(|existing| {
                        entry.rssi.unwrap_or(i16::MIN) > existing.rssi.unwrap_or(i16::MIN)
                    })
                    .unwrap_or(true);
                if replace {
                    found.insert(address, entry);
                }
            }
        }
        if stop_when(&found) || tokio::time::Instant::now() >= deadline {
            break;
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    let _ = adapter.stop_scan().await;
    Ok((manager, adapter, found.into_values().collect()))
}

impl AfterKissToy {
    pub async fn connect(
        address: Option<&str>,
        name: &str,
        timeout_secs: u64,
    ) -> Result<(AfterKissToy, Option<Status>), String> {
        let matches = |item: &ScannedPeripheral| match address {
            Some(addr) => item.address.eq_ignore_ascii_case(addr),
            None => item
                .name
                .as_deref()
                .map(|candidate| candidate.eq_ignore_ascii_case(name))
                .unwrap_or(false),
        };
        let (_manager, _adapter, scanned) = scan_peripherals(timeout_secs, |found| {
            found.values().any(&matches)
        })
        .await?;
        let peripheral = scanned
            .into_iter()
            .filter(matches)
            .max_by_key(|item| item.rssi.unwrap_or(i16::MIN))
            .map(|item| item.peripheral)
            .ok_or_else(|| match address {
                Some(addr) => format!("未找到设备（{addr}）；请确认设备已开机并靠近电脑后重试"),
                None => "未找到设备；请确认设备已开机并断开手机蓝牙连接后重试".to_string(),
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
        let status_char = find(protocol::CHAR_STATUS)?;
        let control_char = find(protocol::CHAR_CONTROL)?;

        peripheral
            .subscribe(&status_char)
            .await
            .map_err(|e| format!("订阅状态通知失败：{e}"))?;
        let notifications = peripheral
            .notifications()
            .await
            .map_err(|e| format!("获取通知流失败：{e}"))?;

        Ok((
            AfterKissToy {
                peripheral,
                control_char,
                status_char,
                notifications,
            },
            None,
        ))
    }

    pub async fn is_connected(&mut self) -> Result<bool, String> {
        self.peripheral.is_connected().await.map_err(err)
    }

    pub async fn disconnect(&mut self) {
        let _ = self.peripheral.disconnect().await;
    }

    pub fn drain_statuses(&mut self) -> Vec<Status> {
        let status_uuid = self.status_char.uuid;
        let mut out = Vec::new();
        loop {
            match self.notifications.as_mut().next().now_or_never() {
                Some(Some(note)) => {
                    if note.uuid == status_uuid {
                        if let Some(st) = protocol::parse_notification(&note.value) {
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

    async fn write_control(&mut self, frame: [u8; 6]) -> Result<(), String> {
        self.peripheral
            .write(&self.control_char, &frame, WriteType::WithoutResponse)
            .await
            .map_err(err)
    }

    pub async fn set_levels(&mut self, levels: Levels) -> Result<(), String> {
        let frame = protocol::build_levels_frame(levels[0], levels[1], levels[2]);
        self.write_control(frame).await
    }

    pub async fn vibrate(&mut self, level: u8, _fast: bool) -> Result<(), String> {
        let pct = (level as u16 * 2).min(100) as u8;
        self.set_levels([pct, pct, pct]).await
    }

    pub async fn stop(&mut self) -> Result<(), String> {
        self.write_control(protocol::stop_frame()).await
    }
}

fn to_device_status(status: Status) -> DeviceStatus {
    DeviceStatus {
        battery: status.battery,
        state: None,
        mode: None,
        heating: None,
    }
}

/// 桌面端 AfterKiss BLE 传输适配器。
pub struct AfterKissTransport;

impl DeviceTransport for AfterKissTransport {
    fn connect<'a>(
        &'a self,
        selection: &'a DeviceSelection,
        timeout_secs: u64,
    ) -> BoxFuture<'a, Result<(Box<dyn DeviceLink>, Option<DeviceStatus>), String>> {
        Box::pin(async move {
            let (toy, status) = AfterKissToy::connect(
                selection.address.as_deref(),
                &selection.name,
                timeout_secs,
            )
            .await?;
            let link: Box<dyn DeviceLink> = Box::new(AfterKissLink(toy));
            Ok((link, status.map(to_device_status)))
        })
    }
}

pub struct AfterKissLink(AfterKissToy);

impl DeviceLink for AfterKissLink {
    fn set_levels<'a>(&'a mut self, levels: Levels, _fast: bool) -> BoxFuture<'a, Result<(), String>> {
        Box::pin(self.0.set_levels(levels))
    }

    fn vibrate<'a>(&'a mut self, level: u8, fast: bool) -> BoxFuture<'a, Result<(), String>> {
        Box::pin(self.0.vibrate(level, fast))
    }

    fn set_mode<'a>(&'a mut self, _mode: u8) -> BoxFuture<'a, Result<(), String>> {
        Box::pin(async { Err("AfterKiss 不支持预设模式".to_string()) })
    }

    fn heat<'a>(&'a mut self, _on: bool) -> BoxFuture<'a, Result<(), String>> {
        Box::pin(async { Err("AfterKiss 不支持加热".to_string()) })
    }

    fn stop<'a>(&'a mut self) -> BoxFuture<'a, Result<(), String>> {
        Box::pin(self.0.stop())
    }

    fn is_connected<'a>(&'a mut self) -> BoxFuture<'a, Result<bool, String>> {
        Box::pin(self.0.is_connected())
    }

    fn disconnect<'a>(&'a mut self) -> BoxFuture<'a, ()> {
        Box::pin(self.0.disconnect())
    }

    fn drain_statuses(&mut self) -> Vec<DeviceStatus> {
        self.0
            .drain_statuses()
            .into_iter()
            .map(to_device_status)
            .collect()
    }
}
