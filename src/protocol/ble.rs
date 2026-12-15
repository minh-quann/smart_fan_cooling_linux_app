use crate::protocol::commands::{
    BLE_DEVICE_NAME, CHAR_FAN_SPEED_UUID, CHAR_FAN_STATE_UUID, CHAR_LED_BRIGHT_UUID,
    CHAR_LED_COLOR_UUID, CHAR_LED_MODE_UUID, CHAR_RPM_UUID, CHAR_STATUS_UUID, CHAR_TEMP_UUID,
    CHAR_WIFI_CONFIG_UUID, SERVICE_UUID,
};
use bluer::gatt::remote::Characteristic;
use bluer::{Adapter, AdapterEvent, Address, Device};
use futures::StreamExt;
use std::collections::HashMap;
use std::str::FromStr;
use std::sync::Arc;
use tokio::sync::Mutex;
use tokio::time::{timeout, Duration};

/// Discovered Bluetooth Low Energy device summary.
#[derive(Debug, Clone)]
pub struct BleDeviceInfo {
    pub name: String,
    pub address: String,
    pub rssi: Option<i16>,
}

struct BleConnectedHandles {
    device: Device,
    fan_speed: Option<Characteristic>,
    fan_state: Option<Characteristic>,
    led_mode: Option<Characteristic>,
    led_color: Option<Characteristic>,
    led_brightness: Option<Characteristic>,
    temp: Option<Characteristic>,
    wifi_config: Option<Characteristic>,
}

/// Manages BlueZ BLE scanning and GATT characteristic writes for the ESP32-S3 fan.
pub struct BleClient {
    handles: Arc<Mutex<Option<BleConnectedHandles>>>,
}

impl BleClient {
    pub fn new() -> Self {
        Self {
            handles: Arc::new(Mutex::new(None)),
        }
    }

    pub async fn is_connected(&self) -> bool {
        let guard = self.handles.lock().await;
        if let Some(h) = &*guard {
            h.device.is_connected().await.unwrap_or(false)
        } else {
            false
        }
    }

    /// Scans for nearby BLE devices for the specified duration, prioritizing Llano Smart Fan.
    pub async fn scan_devices(duration_secs: u64) -> Result<Vec<BleDeviceInfo>, String> {
        let session = bluer::Session::new()
            .await
            .map_err(|e| format!("BlueZ session error: {e}"))?;
        let adapter = session
            .default_adapter()
            .await
            .map_err(|e| format!("No Bluetooth adapter found: {e}"))?;

        if !adapter.is_powered().await.unwrap_or(false) {
            return Err("Bluetooth adapter is powered off".to_string());
        }

        let mut discovered: HashMap<Address, BleDeviceInfo> = HashMap::new();
        let mut events = adapter
            .discover_devices()
            .await
            .map_err(|e| format!("Failed to start BLE scan: {e}"))?;

        let _ = timeout(Duration::from_secs(duration_secs), async {
            while let Some(ev) = events.next().await {
                if let AdapterEvent::DeviceAdded(addr) = ev {
                    if let Some(info) = inspect_device(&adapter, addr).await {
                        discovered.insert(addr, info);
                    }
                }
            }
        })
        .await;

        let mut list: Vec<BleDeviceInfo> = discovered.into_values().collect();
        list.sort_by(|a, b| {
            let a_match = a.name.contains(BLE_DEVICE_NAME);
            let b_match = b.name.contains(BLE_DEVICE_NAME);
            b_match
                .cmp(&a_match)
                .then_with(|| b.rssi.unwrap_or(-120).cmp(&a.rssi.unwrap_or(-120)))
        });
        Ok(list)
    }

    /// Connects to a BLE device by MAC address and resolves ESP32 GATT characteristics.
    pub async fn connect<F>(&self, addr_str: &str, on_rpm: F) -> Result<String, String>
    where
        F: Fn(u16) + Send + Sync + 'static,
    {
        self.disconnect().await;

        let addr = Address::from_str(addr_str)
            .map_err(|e| format!("Invalid BLE MAC address {addr_str}: {e}"))?;
        let session = bluer::Session::new()
            .await
            .map_err(|e| format!("BlueZ session error: {e}"))?;
        let adapter = session
            .default_adapter()
            .await
            .map_err(|e| format!("Bluetooth adapter error: {e}"))?;
        let device = adapter
            .device(addr)
            .map_err(|e| format!("BLE device lookup failed: {e}"))?;

        if !device.is_connected().await.unwrap_or(false) {
            device
                .connect()
                .await
                .map_err(|e| format!("BLE connect failed: {e}"))?;
        }

        let services = device
            .services()
            .await
            .map_err(|e| format!("Failed to discover GATT services: {e}"))?;

        let mut handles = BleConnectedHandles {
            device: device.clone(),
            fan_speed: None,
            fan_state: None,
            led_mode: None,
            led_color: None,
            led_brightness: None,
            temp: None,
            wifi_config: None,
        };

        let mut rpm_char: Option<Characteristic> = None;
        let target_svc = bluer::Uuid::from_str(SERVICE_UUID).ok();

        for svc in services {
            let svc_uuid = svc.uuid().await.ok();
            if target_svc.is_some() && svc_uuid != target_svc {
                continue;
            }
            if let Ok(chars) = svc.characteristics().await {
                for ch in chars {
                    let Ok(uuid) = ch.uuid().await else {
                        continue;
                    };
                    let u = uuid.to_string();
                    if u.eq_ignore_ascii_case(CHAR_FAN_SPEED_UUID) {
                        handles.fan_speed = Some(ch);
                    } else if u.eq_ignore_ascii_case(CHAR_FAN_STATE_UUID) {
                        handles.fan_state = Some(ch);
                    } else if u.eq_ignore_ascii_case(CHAR_LED_MODE_UUID) {
                        handles.led_mode = Some(ch);
                    } else if u.eq_ignore_ascii_case(CHAR_LED_COLOR_UUID) {
                        handles.led_color = Some(ch);
                    } else if u.eq_ignore_ascii_case(CHAR_LED_BRIGHT_UUID) {
                        handles.led_brightness = Some(ch);
                    } else if u.eq_ignore_ascii_case(CHAR_TEMP_UUID) {
                        handles.temp = Some(ch);
                    } else if u.eq_ignore_ascii_case(CHAR_WIFI_CONFIG_UUID) {
                        handles.wifi_config = Some(ch);
                    } else if u.eq_ignore_ascii_case(CHAR_RPM_UUID) {
                        rpm_char = Some(ch);
                    } else if u.eq_ignore_ascii_case(CHAR_STATUS_UUID) {
                        // Status characteristic is available for future notifications
                    }
                }
            }
        }

        if let Some(ch) = rpm_char {
            if let Ok(stream) = ch.notify().await {
                tokio::spawn(async move {
                    tokio::pin!(stream);
                    while let Some(bytes) = stream.next().await {
                        if bytes.len() >= 2 {
                            let rpm = u16::from_le_bytes([bytes[0], bytes[1]]);
                            on_rpm(rpm);
                        }
                    }
                });
            }
        }

        let name = device
            .name()
            .await
            .ok()
            .flatten()
            .unwrap_or_else(|| addr_str.to_string());

        *self.handles.lock().await = Some(handles);
        Ok(name)
    }

    pub async fn disconnect(&self) {
        if let Some(h) = self.handles.lock().await.take() {
            let _ = h.device.disconnect().await;
        }
    }

    pub async fn write_fan_speed(&self, pct: u8) {
        if let Some(h) = &*self.handles.lock().await {
            if let Some(ch) = &h.fan_speed {
                let _ = ch.write(&[pct.min(100)]).await;
            }
        }
    }

    pub async fn write_fan_state(&self, on: bool) {
        if let Some(h) = &*self.handles.lock().await {
            if let Some(ch) = &h.fan_state {
                let _ = ch.write(&[u8::from(on)]).await;
            }
        }
    }

    pub async fn write_led_mode(&self, mode: u8) {
        if let Some(h) = &*self.handles.lock().await {
            if let Some(ch) = &h.led_mode {
                let _ = ch.write(&[mode.min(15)]).await;
            }
        }
    }

    pub async fn write_led_color(&self, r: u8, g: u8, b: u8) {
        if let Some(h) = &*self.handles.lock().await {
            if let Some(ch) = &h.led_color {
                let _ = ch.write(&[r, g, b]).await;
            }
        }
    }

    pub async fn write_led_brightness(&self, brightness: u8) {
        if let Some(h) = &*self.handles.lock().await {
            if let Some(ch) = &h.led_brightness {
                let _ = ch.write(&[brightness]).await;
            }
        }
    }

    pub async fn write_temps(&self, cpu_temp: f32, gpu_temp: f32) {
        if let Some(h) = &*self.handles.lock().await {
            if let Some(ch) = &h.temp {
                let mut payload = [0u8; 8];
                payload[..4].copy_from_slice(&cpu_temp.to_le_bytes());
                payload[4..8].copy_from_slice(&gpu_temp.to_le_bytes());
                let _ = ch.write(&payload).await;
            }
        }
    }

    pub async fn write_wifi_config(&self, json_payload: &str) {
        if let Some(h) = &*self.handles.lock().await {
            if let Some(ch) = &h.wifi_config {
                let _ = ch.write(json_payload.as_bytes()).await;
            }
        }
    }
}

impl Default for BleClient {
    fn default() -> Self {
        Self::new()
    }
}

async fn inspect_device(adapter: &Adapter, addr: Address) -> Option<BleDeviceInfo> {
    let dev = adapter.device(addr).ok()?;
    let name = dev
        .name()
        .await
        .ok()
        .flatten()
        .unwrap_or_else(|| format!("BLE Device ({addr})"));
    let rssi = dev.rssi().await.ok().flatten();
    Some(BleDeviceInfo {
        name,
        address: addr.to_string(),
        rssi,
    })
}
