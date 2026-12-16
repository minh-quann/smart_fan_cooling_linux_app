use crate::config::settings::{
    sync_autostart, AppMapping, AppSettings, FanProfile, OledLayoutConfig,
};
use crate::fan::curve::FanCurveController;
use crate::hardware::processes::find_active_mapping;
use crate::hardware::sensors::{HardwareMonitor, SensorPollMask, TelemetrySnapshot};
use crate::protocol::ble::{BleClient, BleDeviceInfo};
use crate::protocol::commands::{
    self, percent_from_rpm, rpm_from_percent, EspResponse,
};
use crate::protocol::serial::{list_serial_ports, SerialClient};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::mpsc;

/// Shared application state read by the GTK4 UI and tray service, updated by the Tokio worker.
#[derive(Debug, Clone)]
pub struct SharedState {
    pub revision: u64,
    pub settings: AppSettings,
    pub telemetry: TelemetrySnapshot,
    pub esp_rpm: u16,
    pub esp_target_rpm: u16,
    pub esp_fan_pct: u8,
    pub esp_fan_on: bool,
    pub esp_led_mode: u8,
    pub esp_led_on: bool,
    pub serial_connected: bool,
    pub ble_connected: bool,
    pub active_port: Option<String>,
    pub active_ble_name: Option<String>,
    pub ble_scanning: bool,
    pub discovered_ble: Vec<BleDeviceInfo>,
    pub serial_logs: Vec<String>,
    pub active_app_override: Option<String>,
    pub wifi_status_text: String,
    pub pin_test_text: String,
    pub status_message: Option<String>,
}

impl SharedState {
    pub fn new(settings: AppSettings) -> Self {
        let active = settings.active_profile().clone();
        Self {
            revision: 1,
            settings,
            telemetry: TelemetrySnapshot::default(),
            esp_rpm: 0,
            esp_target_rpm: active.target_rpm,
            esp_fan_pct: active.fan_pwm,
            esp_fan_on: active.fan_on,
            esp_led_mode: active.led_mode,
            esp_led_on: active.led_mode != 0,
            serial_connected: false,
            ble_connected: false,
            active_port: None,
            active_ble_name: None,
            ble_scanning: false,
            discovered_ble: Vec::new(),
            serial_logs: Vec::new(),
            active_app_override: None,
            wifi_status_text: "Chưa kiểm tra".to_string(),
            pin_test_text: "Chưa kiểm tra".to_string(),
            status_message: None,
        }
    }

    /// Increments the state revision counter so the UI refreshes only on actual changes.
    pub fn bump(&mut self) {
        self.revision = self.revision.wrapping_add(1);
    }
}

/// Commands dispatched from the GTK4 UI or system tray to the Tokio backend worker.
#[derive(Debug, Clone)]
pub enum BackendCommand {
    ConnectSerial { port: String, baud_rate: u32 },
    DisconnectSerial,
    ScanBle,
    ConnectBle { address: String },
    DisconnectBle,
    SetFanOn(bool),
    SetAutoMode(bool),
    SetManualRpm(u16),
    #[allow(dead_code)]
    SetManualPwm(u8),
    SelectProfile(String),
    ApplyPresetMode(String),
    UpdateCurvePoints { profile_id: String, points: Vec<(i32, i32)> },
    UpdateCurvePreset { profile_id: String, preset: String },
    AddProfile(FanProfile),
    DeleteProfile(String),
    SetLedOn(bool),
    SetLedMode(u8),
    SetLedColor(u8, u8, u8),
    SetLedBrightness(u8),
    SetLedSpeed(u8),
    SetLedReverse(bool),
    SetRainbowCount(u8),
    SetLedCount(u16),
    ApplyOledConfig { disp: u8, config: OledLayoutConfig },
    ResetOledConfig { disp: u8 },
    #[allow(dead_code)]
    SetCustomOledMode { disp: u8, enable: bool },
    AddAppMapping(AppMapping),
    ToggleAppMapping { index: usize, enabled: bool },
    DeleteAppMapping(usize),
    SendWifiConfig { ssid: String, pass: String },
    RequestWifiStatus,
    RunPinTest,
    UpdateSettings(AppSettings),
    Shutdown,
}

/// Spawns the background Tokio runtime that owns hardware polling, auto curve, and ESP32 I/O.
pub fn spawn_backend(
    shared: Arc<Mutex<SharedState>>,
) -> mpsc::UnboundedSender<BackendCommand> {
    let (tx, mut rx) = mpsc::unbounded_channel::<BackendCommand>();

    std::thread::spawn(move || {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("Failed to create Tokio runtime");

        rt.block_on(async move {
            let mut monitor = HardwareMonitor::new();
            let mut curve_ctrl = FanCurveController::new(2.0);
            let mut serial_client: Option<SerialClient> = None;
            let ble_client = Arc::new(BleClient::new());

            // Auto-connect to last or first available serial port if enabled
            let (auto_conn, last_port, baud) = {
                let s = shared.lock().unwrap();
                (
                    s.settings.auto_connect_serial,
                    s.settings.last_serial_port.clone(),
                    s.settings.baud_rate,
                )
            };
            if auto_conn {
                let candidate = last_port.or_else(|| {
                    list_serial_ports().into_iter().next().map(|p| p.port_name)
                });
                if let Some(port) = candidate {
                    connect_serial_inner(&shared, &mut serial_client, &port, baud).await;
                }
            }

            let mut last_auto_pwm: Option<u8> = None;
            let mut tick_count: u64 = 0;

            loop {
                let interval_ms = {
                    shared
                        .lock()
                        .unwrap()
                        .settings
                        .refresh_interval_ms
                        .clamp(500, 3000)
                };

                tokio::select! {
                    Some(cmd) = rx.recv() => {
                        if matches!(cmd, BackendCommand::Shutdown) {
                            if let Some(mut c) = serial_client.take() {
                                c.disconnect();
                            }
                            ble_client.disconnect().await;
                            break;
                        }
                        handle_command(
                            cmd,
                            &shared,
                            &mut serial_client,
                            &ble_client,
                            &mut curve_ctrl,
                            &mut last_auto_pwm,
                        ).await;
                    }
                    _ = tokio::time::sleep(Duration::from_millis(interval_ms)) => {
                        // Drain any queued commands before running periodic tick
                        while let Ok(cmd) = rx.try_recv() {
                            if matches!(cmd, BackendCommand::Shutdown) {
                                if let Some(mut c) = serial_client.take() {
                                    c.disconnect();
                                }
                                ble_client.disconnect().await;
                                return;
                            }
                            handle_command(
                                cmd,
                                &shared,
                                &mut serial_client,
                                &ble_client,
                                &mut curve_ctrl,
                                &mut last_auto_pwm,
                            ).await;
                        }

                        // Poll hardware sensors
                        tick_count = tick_count.wrapping_add(1);
                        let mask = {
                            let s = shared.lock().unwrap();
                            SensorPollMask {
                                cpu: s.settings.enable_cpu,
                                gpu: s.settings.enable_gpu,
                                ram: s.settings.enable_ram,
                                storage: s.settings.enable_storage,
                                board: s.settings.enable_board,
                                laptop_fans: s.settings.enable_laptop_fans,
                            }
                        };
                        let snap = monitor.sample(mask);

                        // Determine effective profile (throttle /proc scan to every 3rd tick)
                        let (effective_profile, override_label, serial_logs_snap, serial_alive) = {
                            let mut s = shared.lock().unwrap();
                            s.telemetry = snap.clone();

                            if tick_count % 3 == 1 {
                                let active_map = find_active_mapping(&s.settings.app_mappings);
                                s.active_app_override = active_map.map(|m| {
                                    let prof_name = s
                                        .settings
                                        .profiles
                                        .iter()
                                        .find(|p| p.id == m.profile_id)
                                        .map(|p| p.name.as_str())
                                        .unwrap_or(&m.profile_id);
                                    format!("{} -> {}", m.process_name, prof_name)
                                });
                            }

                            let (profile, override_name) = match &s.active_app_override {
                                Some(ov) => {
                                    let proc_key = ov.split(" -> ").next().unwrap_or("");
                                    let prof_id = s
                                        .settings
                                        .app_mappings
                                        .iter()
                                        .find(|m| m.enabled && m.process_name == proc_key)
                                        .map(|m| m.profile_id.as_str());
                                    let prof = prof_id
                                        .and_then(|id| s.settings.profiles.iter().find(|p| p.id == id))
                                        .cloned()
                                        .unwrap_or_else(|| s.settings.active_profile().clone());
                                    (prof, Some(ov.clone()))
                                }
                                None => (s.settings.active_profile().clone(), None),
                            };

                            let (logs, alive) = match &serial_client {
                                Some(c) => (c.recent_logs(), c.is_connected()),
                                None => (Vec::new(), false),
                            };
                            s.serial_connected = alive;
                            if !alive && s.active_port.is_some() {
                                s.active_port = None;
                            }
                            if !logs.is_empty() {
                                s.serial_logs = logs.clone();
                            }
                            s.bump();
                            (profile, override_name, logs, alive)
                        };
                        let _ = (override_label, serial_logs_snap);

                        // Send telemetry to ESP32
                        if serial_alive {
                            if let Some(c) = &serial_client {
                                c.send_command(commands::cmd_temp(&snap));
                            }
                        } else if ble_client.is_connected().await {
                            ble_client.write_temps(snap.cpu_temp, snap.gpu_temp).await;
                        }

                        // Evaluate auto fan curve if enabled
                        if effective_profile.fan_on && effective_profile.is_auto_mode {
                            let max_temp = snap.cpu_temp.max(snap.gpu_temp);
                            let desired_pwm = curve_ctrl.update(
                                max_temp,
                                &effective_profile.curve_preset,
                                &effective_profile.curve_points,
                            );
                            if last_auto_pwm != Some(desired_pwm) {
                                last_auto_pwm = Some(desired_pwm);
                                let target_rpm = rpm_from_percent(desired_pwm);
                                {
                                    let mut s = shared.lock().unwrap();
                                    s.esp_fan_pct = desired_pwm;
                                    s.esp_target_rpm = target_rpm;
                                }
                                if serial_alive {
                                    if let Some(c) = &serial_client {
                                        c.send_command(commands::cmd_fan_speed(desired_pwm));
                                    }
                                } else if ble_client.is_connected().await {
                                    ble_client.write_fan_speed(desired_pwm).await;
                                }
                            }
                        }

                        // Refresh BLE connection flag
                        let ble_alive = ble_client.is_connected().await;
                        let mut s = shared.lock().unwrap();
                        s.ble_connected = ble_alive;
                        if !ble_alive {
                            s.active_ble_name = None;
                        }
                    }
                }
            }
        });
    });

    tx
}

async fn connect_serial_inner(
    shared: &Arc<Mutex<SharedState>>,
    serial_client: &mut Option<SerialClient>,
    port: &str,
    baud_rate: u32,
) {
    if let Some(mut old) = serial_client.take() {
        old.disconnect();
    }

    let shared_cb = Arc::clone(shared);
    match SerialClient::connect(port, baud_rate, move |resp| {
        let mut s = shared_cb.lock().unwrap();
        s.bump();
        match resp {
            EspResponse::Telemetry {
                fan_pct,
                fan_on,
                led_mode,
                led_on,
                rpm,
                target_rpm,
                ..
            } => {
                s.esp_fan_pct = fan_pct;
                s.esp_fan_on = fan_on;
                s.esp_led_mode = led_mode;
                s.esp_led_on = led_on;
                s.esp_rpm = rpm;
                if target_rpm > 0 {
                    s.esp_target_rpm = target_rpm;
                }
            }
            EspResponse::WifiStatus {
                sta_connected,
                sta_ip,
                sta_ssid,
                ap_ip,
            } => {
                s.wifi_status_text = if sta_connected {
                    format!("Đã kết nối {sta_ssid} (IP: {sta_ip}) | AP: {ap_ip}")
                } else {
                    format!("Chưa nối STA | AP Hotspot: {ap_ip}")
                };
            }
            EspResponse::WifiConfigResult { status, ip } => {
                s.wifi_status_text = match ip {
                    Some(addr) if status == "ok" => format!("Kết nối Wi-Fi OK: {addr}"),
                    _ => format!("Cấu hình Wi-Fi: {status}"),
                };
            }
            EspResponse::PinTest {
                enc_a,
                enc_b,
                enc2_count,
                btn_psh,
                btn_con,
                btn_bak,
            } => {
                s.pin_test_text = format!(
                    "ENC1(A={enc_a}, B={enc_b}) | ENC2={enc2_count} | BTN(PSH={btn_psh}, CON={btn_con}, BAK={btn_bak})"
                );
            }
            EspResponse::Pong => {}
        }
    }) {
        Ok(client) => {
            let mut s = shared.lock().unwrap();
            s.serial_connected = true;
            s.active_port = Some(port.to_string());
            s.settings.last_serial_port = Some(port.to_string());
            s.status_message = Some(format!("Đã kết nối USB Serial {port}"));
            let _ = s.settings.save();
            drop(s);

            // Sync active profile state onto newly connected ESP32
            let prof = shared.lock().unwrap().settings.active_profile().clone();
            client.send_command(commands::cmd_fan_state(prof.fan_on));
            if !prof.is_auto_mode && prof.fan_on {
                client.send_command(commands::cmd_fan_target_rpm(prof.target_rpm));
            }
            client.send_command(commands::cmd_led_on(prof.led_mode != 0));
            client.send_command(commands::cmd_led_mode(prof.led_mode));
            client.send_command(commands::cmd_led_color(
                prof.led_color[0],
                prof.led_color[1],
                prof.led_color[2],
            ));
            client.send_command(commands::cmd_led_brightness(prof.led_brightness));
            client.send_command(commands::cmd_led_speed(prof.led_speed));
            client.send_command(commands::cmd_led_direction(prof.led_reverse));

            *serial_client = Some(client);
        }
        Err(err) => {
            let mut s = shared.lock().unwrap();
            s.serial_connected = false;
            s.active_port = None;
            s.status_message = Some(err);
        }
    }
}

async fn handle_command(
    cmd: BackendCommand,
    shared: &Arc<Mutex<SharedState>>,
    serial_client: &mut Option<SerialClient>,
    ble_client: &Arc<BleClient>,
    curve_ctrl: &mut FanCurveController,
    last_auto_pwm: &mut Option<u8>,
) {
    handle_command_inner(
        cmd,
        shared,
        serial_client,
        ble_client,
        curve_ctrl,
        last_auto_pwm,
    )
    .await;
    shared.lock().unwrap().bump();
}

async fn handle_command_inner(
    cmd: BackendCommand,
    shared: &Arc<Mutex<SharedState>>,
    serial_client: &mut Option<SerialClient>,
    ble_client: &Arc<BleClient>,
    curve_ctrl: &mut FanCurveController,
    last_auto_pwm: &mut Option<u8>,
) {
    match cmd {
        BackendCommand::ConnectSerial { port, baud_rate } => {
            connect_serial_inner(shared, serial_client, &port, baud_rate).await;
        }
        BackendCommand::DisconnectSerial => {
            if let Some(mut c) = serial_client.take() {
                c.disconnect();
            }
            let mut s = shared.lock().unwrap();
            s.serial_connected = false;
            s.active_port = None;
            s.status_message = Some("Đã ngắt kết nối USB Serial".to_string());
        }
        BackendCommand::ScanBle => {
            shared.lock().unwrap().ble_scanning = true;
            let shared_scan = Arc::clone(shared);
            tokio::spawn(async move {
                match BleClient::scan_devices(5).await {
                    Ok(list) => {
                        let mut s = shared_scan.lock().unwrap();
                        s.discovered_ble = list;
                        s.ble_scanning = false;
                    }
                    Err(e) => {
                        let mut s = shared_scan.lock().unwrap();
                        s.ble_scanning = false;
                        s.status_message = Some(e);
                    }
                }
            });
        }
        BackendCommand::ConnectBle { address } => {
            let shared_rpm = Arc::clone(shared);
            match ble_client
                .connect(&address, move |rpm| {
                    shared_rpm.lock().unwrap().esp_rpm = rpm;
                })
                .await
            {
                Ok(name) => {
                    let mut s = shared.lock().unwrap();
                    s.ble_connected = true;
                    s.active_ble_name = Some(name.clone());
                    s.status_message = Some(format!("Đã kết nối BLE: {name}"));
                }
                Err(e) => {
                    let mut s = shared.lock().unwrap();
                    s.ble_connected = false;
                    s.status_message = Some(e);
                }
            }
        }
        BackendCommand::DisconnectBle => {
            ble_client.disconnect().await;
            let mut s = shared.lock().unwrap();
            s.ble_connected = false;
            s.active_ble_name = None;
        }
        BackendCommand::SetFanOn(on) => {
            {
                let mut s = shared.lock().unwrap();
                s.esp_fan_on = on;
                s.settings.active_profile_mut().fan_on = on;
                let _ = s.settings.save();
            }
            if let Some(c) = serial_client {
                c.send_command(commands::cmd_fan_state(on));
            } else if ble_client.is_connected().await {
                ble_client.write_fan_state(on).await;
            }
        }
        BackendCommand::SetAutoMode(auto) => {
            curve_ctrl.reset();
            *last_auto_pwm = None;
            {
                let mut s = shared.lock().unwrap();
                s.settings.active_profile_mut().is_auto_mode = auto;
                let _ = s.settings.save();
            }
        }
        BackendCommand::SetManualRpm(rpm) => {
            let pct = percent_from_rpm(rpm);
            {
                let mut s = shared.lock().unwrap();
                s.esp_target_rpm = rpm;
                s.esp_fan_pct = pct;
                s.esp_fan_on = rpm > 0;
                let p = s.settings.active_profile_mut();
                p.is_auto_mode = false;
                p.target_rpm = rpm;
                p.fan_pwm = pct;
                p.fan_on = rpm > 0;
                let _ = s.settings.save();
            }
            if let Some(c) = serial_client {
                c.send_command(commands::cmd_fan_target_rpm(rpm));
            } else if ble_client.is_connected().await {
                ble_client.write_fan_speed(pct).await;
            }
        }
        BackendCommand::SetManualPwm(pct) => {
            let rpm = rpm_from_percent(pct);
            {
                let mut s = shared.lock().unwrap();
                s.esp_fan_pct = pct;
                s.esp_target_rpm = rpm;
                s.esp_fan_on = pct > 0;
                let p = s.settings.active_profile_mut();
                p.is_auto_mode = false;
                p.fan_pwm = pct;
                p.target_rpm = rpm;
                p.fan_on = pct > 0;
                let _ = s.settings.save();
            }
            if let Some(c) = serial_client {
                c.send_command(commands::cmd_fan_speed(pct));
            } else if ble_client.is_connected().await {
                ble_client.write_fan_speed(pct).await;
            }
        }
        BackendCommand::SelectProfile(profile_id) => {
            curve_ctrl.reset();
            *last_auto_pwm = None;
            let prof = {
                let mut s = shared.lock().unwrap();
                if s.settings.profiles.iter().any(|p| p.id == profile_id) {
                    s.settings.active_profile_id = profile_id;
                    let _ = s.settings.save();
                }
                s.settings.active_profile().clone()
            };
            apply_profile_to_device(&prof, serial_client, ble_client).await;
        }
        BackendCommand::ApplyPresetMode(preset) => {
            curve_ctrl.reset();
            *last_auto_pwm = None;
            let prof = {
                let mut s = shared.lock().unwrap();
                if let Some(found) = s
                    .settings
                    .profiles
                    .iter()
                    .find(|p| p.curve_preset.eq_ignore_ascii_case(&preset))
                    .map(|p| p.id.clone())
                {
                    s.settings.active_profile_id = found;
                } else {
                    let p = s.settings.active_profile_mut();
                    p.is_auto_mode = true;
                    p.curve_preset = preset;
                    p.fan_on = true;
                }
                let _ = s.settings.save();
                s.settings.active_profile().clone()
            };
            apply_profile_to_device(&prof, serial_client, ble_client).await;
        }
        BackendCommand::UpdateCurvePoints { profile_id, points } => {
            let mut s = shared.lock().unwrap();
            if let Some(p) = s.settings.profiles.iter_mut().find(|p| p.id == profile_id) {
                let mut sorted = points;
                sorted.sort_by_key(|(t, _)| *t);
                p.curve_points = sorted;
                p.curve_preset = "Custom".to_string();
                let _ = s.settings.save();
            }
            *last_auto_pwm = None;
        }
        BackendCommand::UpdateCurvePreset { profile_id, preset } => {
            let mut s = shared.lock().unwrap();
            if let Some(p) = s.settings.profiles.iter_mut().find(|p| p.id == profile_id) {
                p.curve_preset = preset;
                let _ = s.settings.save();
            }
            curve_ctrl.reset();
            *last_auto_pwm = None;
        }
        BackendCommand::AddProfile(profile) => {
            let mut s = shared.lock().unwrap();
            let id = profile.id.clone();
            s.settings.profiles.push(profile);
            s.settings.active_profile_id = id;
            let _ = s.settings.save();
        }
        BackendCommand::DeleteProfile(profile_id) => {
            let mut s = shared.lock().unwrap();
            if s.settings.profiles.len() > 1 {
                s.settings.profiles.retain(|p| p.id != profile_id);
                if s.settings.active_profile_id == profile_id {
                    s.settings.active_profile_id = s.settings.profiles[0].id.clone();
                }
                let _ = s.settings.save();
            }
        }
        BackendCommand::SetLedOn(on) => {
            {
                let mut s = shared.lock().unwrap();
                s.esp_led_on = on;
                if !on {
                    s.settings.active_profile_mut().led_mode = 0;
                } else if s.settings.active_profile().led_mode == 0 {
                    s.settings.active_profile_mut().led_mode = 1;
                }
                let _ = s.settings.save();
            }
            if let Some(c) = serial_client {
                c.send_command(commands::cmd_led_on(on));
            }
        }
        BackendCommand::SetLedMode(mode) => {
            {
                let mut s = shared.lock().unwrap();
                s.esp_led_mode = mode;
                s.esp_led_on = mode != 0;
                s.settings.active_profile_mut().led_mode = mode;
                let _ = s.settings.save();
            }
            if let Some(c) = serial_client {
                c.send_command(commands::cmd_led_mode(mode));
            } else if ble_client.is_connected().await {
                ble_client.write_led_mode(mode).await;
            }
        }
        BackendCommand::SetLedColor(r, g, b) => {
            {
                let mut s = shared.lock().unwrap();
                s.settings.active_profile_mut().led_color = [r, g, b];
                let _ = s.settings.save();
            }
            if let Some(c) = serial_client {
                c.send_command(commands::cmd_led_color(r, g, b));
            } else if ble_client.is_connected().await {
                ble_client.write_led_color(r, g, b).await;
            }
        }
        BackendCommand::SetLedBrightness(val) => {
            {
                let mut s = shared.lock().unwrap();
                s.settings.active_profile_mut().led_brightness = val;
                let _ = s.settings.save();
            }
            if let Some(c) = serial_client {
                c.send_command(commands::cmd_led_brightness(val));
            } else if ble_client.is_connected().await {
                ble_client.write_led_brightness(val).await;
            }
        }
        BackendCommand::SetLedSpeed(val) => {
            {
                let mut s = shared.lock().unwrap();
                s.settings.active_profile_mut().led_speed = val;
                let _ = s.settings.save();
            }
            if let Some(c) = serial_client {
                c.send_command(commands::cmd_led_speed(val));
            }
        }
        BackendCommand::SetLedReverse(rev) => {
            {
                let mut s = shared.lock().unwrap();
                s.settings.active_profile_mut().led_reverse = rev;
                let _ = s.settings.save();
            }
            if let Some(c) = serial_client {
                c.send_command(commands::cmd_led_direction(rev));
            }
        }
        BackendCommand::SetRainbowCount(count) => {
            {
                let mut s = shared.lock().unwrap();
                s.settings.active_profile_mut().rainbow_count = count;
                let _ = s.settings.save();
            }
            if let Some(c) = serial_client {
                c.send_command(commands::cmd_rainbow_count(count));
            }
        }
        BackendCommand::SetLedCount(count) => {
            {
                let mut s = shared.lock().unwrap();
                s.settings.active_profile_mut().led_count = count;
                let _ = s.settings.save();
            }
            if let Some(c) = serial_client {
                c.send_command(commands::cmd_led_count(count));
            }
        }
        BackendCommand::ApplyOledConfig { disp, config } => {
            {
                let mut s = shared.lock().unwrap();
                if disp == 1 {
                    s.settings.oled_display_1 = config.clone();
                } else {
                    s.settings.oled_display_2 = config.clone();
                }
                let _ = s.settings.save();
            }
            if let Some(c) = serial_client {
                c.send_command(commands::cmd_oled_config(disp, &config));
            }
        }
        BackendCommand::ResetOledConfig { disp } => {
            let def = OledLayoutConfig::default();
            {
                let mut s = shared.lock().unwrap();
                if disp == 1 {
                    s.settings.oled_display_1 = def;
                } else {
                    s.settings.oled_display_2 = def;
                }
                let _ = s.settings.save();
            }
            if let Some(c) = serial_client {
                c.send_command(commands::cmd_oled_config_reset(disp));
            }
        }
        BackendCommand::SetCustomOledMode { disp, enable } => {
            if let Some(c) = serial_client {
                c.send_command(commands::cmd_custom_oled(disp, enable));
            }
        }
        BackendCommand::AddAppMapping(mapping) => {
            let mut s = shared.lock().unwrap();
            s.settings.app_mappings.push(mapping);
            let _ = s.settings.save();
        }
        BackendCommand::ToggleAppMapping { index, enabled } => {
            let mut s = shared.lock().unwrap();
            if let Some(m) = s.settings.app_mappings.get_mut(index) {
                m.enabled = enabled;
                let _ = s.settings.save();
            }
        }
        BackendCommand::DeleteAppMapping(index) => {
            let mut s = shared.lock().unwrap();
            if index < s.settings.app_mappings.len() {
                s.settings.app_mappings.remove(index);
                let _ = s.settings.save();
            }
        }
        BackendCommand::SendWifiConfig { ssid, pass } => {
            let json = commands::cmd_wifi_config(&ssid, &pass);
            if let Some(c) = serial_client {
                c.send_command(json);
            } else if ble_client.is_connected().await {
                let ble_json = serde_json::json!({ "ssid": ssid, "pass": pass }).to_string();
                ble_client.write_wifi_config(&ble_json).await;
            }
        }
        BackendCommand::RequestWifiStatus => {
            if let Some(c) = serial_client {
                c.send_command(commands::cmd_wifi_status());
            }
        }
        BackendCommand::RunPinTest => {
            if let Some(c) = serial_client {
                c.send_command(commands::cmd_pin_test());
            }
        }
        BackendCommand::UpdateSettings(new_settings) => {
            let _ = sync_autostart(new_settings.start_with_linux);
            let mut s = shared.lock().unwrap();
            s.settings = new_settings;
            let _ = s.settings.save();
        }
        BackendCommand::Shutdown => {}
    }
}

async fn apply_profile_to_device(
    prof: &FanProfile,
    serial_client: &Option<SerialClient>,
    ble_client: &Arc<BleClient>,
) {
    if let Some(c) = serial_client {
        c.send_command(commands::cmd_fan_state(prof.fan_on));
        if !prof.is_auto_mode && prof.fan_on {
            c.send_command(commands::cmd_fan_target_rpm(prof.target_rpm));
        }
        c.send_command(commands::cmd_led_mode(prof.led_mode));
        c.send_command(commands::cmd_led_color(
            prof.led_color[0],
            prof.led_color[1],
            prof.led_color[2],
        ));
        c.send_command(commands::cmd_led_brightness(prof.led_brightness));
        c.send_command(commands::cmd_led_speed(prof.led_speed));
        c.send_command(commands::cmd_led_direction(prof.led_reverse));
    } else if ble_client.is_connected().await {
        ble_client.write_fan_state(prof.fan_on).await;
        if !prof.is_auto_mode && prof.fan_on {
            ble_client.write_fan_speed(prof.fan_pwm).await;
        }
        ble_client.write_led_mode(prof.led_mode).await;
        ble_client
            .write_led_color(prof.led_color[0], prof.led_color[1], prof.led_color[2])
            .await;
        ble_client.write_led_brightness(prof.led_brightness).await;
    }
}
