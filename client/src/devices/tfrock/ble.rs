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
    DeviceLink, DeviceSelection, DeviceStatus, DeviceTransport, DiscoveredDevice,
};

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

/// 扫描附近有名称的 BLE 设备，按信号强度从强到弱返回。
pub async fn scan_devices(timeout_secs: u64) -> Result<Vec<DiscoveredDevice>, String> {
    let (_manager, _adapter, scanned) = scan_peripherals(timeout_secs, |_| false).await?;
    let mut devices: Vec<DiscoveredDevice> = scanned
        .into_iter()
        .filter_map(|item| {
            let name = item.name.filter(|name| !name.trim().is_empty())?;
            Some(DiscoveredDevice {
                address: item.address,
                name,
                rssi: item.rssi,
            })
        })
        .collect();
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

    pub async fn is_connected(&mut self) -> Result<bool, String> {
        self.peripheral.is_connected().await.map_err(err)
    }

    pub async fn disconnect(&mut self) {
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

    async fn write(&mut self, frame: [u8; 7], fast: bool) -> Result<(), String> {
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
        let fast = self.write(frame, true).await;
        let slow = self.write(frame, false).await;
        match (fast, slow) {
            (Ok(()), _) | (_, Ok(())) => Ok(()),
            (Err(fast_err), Err(slow_err)) => Err(format!("{fast_err}; {slow_err}")),
        }
    }

    pub async fn heat(&mut self, on: bool) -> Result<(), String> {
        let frame = self.next_frame(protocol::CMD_HEAT, if on { 1 } else { 0 });
        self.write(frame, false).await
    }
}

impl From<Status> for DeviceStatus {
    fn from(status: Status) -> Self {
        DeviceStatus {
            battery: status.battery,
            state: status.state,
            mode: status.mode,
            heating: status.heating,
        }
    }
}

/// 桌面端 BLE 传输适配器：把 btleplug 的 TF-ROCK 连接注入核心控制状态机。
pub struct TfRockTransport;

impl DeviceTransport for TfRockTransport {
    fn connect<'a>(
        &'a self,
        selection: &'a DeviceSelection,
        timeout_secs: u64,
    ) -> BoxFuture<'a, Result<(Box<dyn DeviceLink>, Option<DeviceStatus>), String>> {
        Box::pin(async move {
            let (toy, status) = Toy::connect(
                selection.address.as_deref(),
                &selection.name,
                timeout_secs,
            )
            .await?;
            let link: Box<dyn DeviceLink> = Box::new(TfRockLink(toy));
            Ok((link, status.map(DeviceStatus::from)))
        })
    }
}

pub struct TfRockLink(Toy);

impl DeviceLink for TfRockLink {
    fn vibrate<'a>(&'a mut self, level: u8, fast: bool) -> BoxFuture<'a, Result<(), String>> {
        Box::pin(self.0.vibrate(level, fast))
    }

    fn set_mode<'a>(&'a mut self, mode: u8) -> BoxFuture<'a, Result<(), String>> {
        Box::pin(self.0.set_mode(mode))
    }

    fn heat<'a>(&'a mut self, on: bool) -> BoxFuture<'a, Result<(), String>> {
        Box::pin(self.0.heat(on))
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
            .map(DeviceStatus::from)
            .collect()
    }
}
