use crate::config::settings::OledLayoutConfig;
use crate::hardware::sensors::TelemetrySnapshot;
use serde::Deserialize;
use serde_json::json;

pub const BLE_DEVICE_NAME: &str = "Llano Smart Fan";
pub const SERVICE_UUID: &str = "4fafc201-1fb5-459e-8fcc-c5c9c331914b";
pub const CHAR_FAN_SPEED_UUID: &str = "beb5483e-36e1-4688-b7f5-ea07361b26a8";
pub const CHAR_FAN_STATE_UUID: &str = "beb5483e-36e1-4688-b7f5-ea07361b26a9";
pub const CHAR_LED_MODE_UUID: &str = "beb5483e-36e1-4688-b7f5-ea07361b26aa";
pub const CHAR_LED_COLOR_UUID: &str = "beb5483e-36e1-4688-b7f5-ea07361b26ab";
pub const CHAR_LED_BRIGHT_UUID: &str = "beb5483e-36e1-4688-b7f5-ea07361b26ac";
pub const CHAR_RPM_UUID: &str = "beb5483e-36e1-4688-b7f5-ea07361b26ad";
pub const CHAR_STATUS_UUID: &str = "beb5483e-36e1-4688-b7f5-ea07361b26ae";
pub const CHAR_TEMP_UUID: &str = "beb5483e-36e1-4688-b7f5-ea07361b26af";
pub const CHAR_WIFI_CONFIG_UUID: &str = "beb5483e-36e1-4688-b7f5-ea07361b26b0";

/// Firmware LED effect modes matching LedMode enum in config.h (0..=15).
pub const LED_MODE_NAMES: [&str; 16] = [
    "0 - Tắt (Off)",
    "1 - Tĩnh (Static)",
    "2 - Cầu vồng (Rainbow)",
    "3 - Nhịp thở (Breathing)",
    "4 - Đồng bộ tốc độ (Speed Sync)",
    "5 - Sóng (Wave)",
    "6 - Lửa (Fire)",
    "7 - Sao chổi (Comet)",
    "8 - Xung nhịp (Pulse)",
    "9 - Xoay kép (Dual Spin)",
    "10 - Mưa sao băng (Meteor)",
    "11 - Lấp lánh (Twinkle)",
    "12 - Quét màu (Color Wipe)",
    "13 - Đuổi rạp (Theater)",
    "14 - Máy quét (Scanner)",
    "15 - Dải chuyển sắc (Gradient)",
];

/// Firmware OLED row widget types matching OledWidget enum in oled_display.h (0..=8).
pub const OLED_WIDGET_NAMES: [&str; 9] = [
    "0 - Tiêu đề (Header Title)",
    "1 - CPU (Nhiệt & Tải)",
    "2 - GPU (Nhiệt & Tải)",
    "3 - Quạt (RPM & PWM)",
    "4 - Phần trăm PWM",
    "5 - RAM (Đã dùng / Tổng)",
    "6 - Công suất (CPU / GPU W)",
    "7 - Xung nhịp (CPU / GPU)",
    "8 - Đồng hồ (Giờ:Phút)",
];

/// Converts PWM percentage (0..=100) to target RPM matching fan_controller.cpp.
pub fn rpm_from_percent(pct: u8) -> u16 {
    if pct == 0 {
        return 0;
    }
    let raw = (pct.min(100) as u32) * 28;
    let rounded = ((raw + 49) / 100) * 100;
    (rounded as u16).min(2800)
}

/// Converts target RPM to PWM percentage (0..=100) matching fan_controller.cpp inverse formula.
pub fn percent_from_rpm(rpm: u16) -> u8 {
    if rpm == 0 {
        return 0;
    }
    let pct = ((rpm as u32) + 14) / 28;
    (pct as u8).clamp(1, 100)
}

pub fn cmd_ping() -> String {
    r#"{"cmd":"ping"}"#.to_string()
}

pub fn cmd_shutdown() -> String {
    r#"{"cmd":"shutdown"}"#.to_string()
}

pub fn cmd_fan_speed(percent: u8) -> String {
    format!(r#"{{"cmd":"fan_speed","value":{}}}"#, percent.min(100))
}

pub fn cmd_fan_target_rpm(rpm: u16) -> String {
    let clamped = if rpm == 0 { 0 } else { rpm.clamp(500, 2800) };
    format!(r#"{{"cmd":"fan_target_rpm","value":{clamped}}}"#)
}

pub fn cmd_fan_state(on: bool) -> String {
    format!(r#"{{"cmd":"fan_state","value":{}}}"#, u8::from(on))
}

pub fn cmd_led_on(on: bool) -> String {
    format!(r#"{{"cmd":"led_on","value":{on}}}"#)
}

pub fn cmd_led_mode(mode: u8) -> String {
    format!(r#"{{"cmd":"led_mode","value":{}}}"#, mode.min(15))
}

pub fn cmd_led_color(r: u8, g: u8, b: u8) -> String {
    format!(r#"{{"cmd":"led_color","r":{r},"g":{g},"b":{b}}}"#)
}

pub fn cmd_led_brightness(brightness: u8) -> String {
    format!(r#"{{"cmd":"led_brightness","value":{brightness}}}"#)
}

pub fn cmd_led_speed(speed: u8) -> String {
    format!(r#"{{"cmd":"led_speed","value":{}}}"#, speed.min(100))
}

pub fn cmd_led_direction(reverse: bool) -> String {
    format!(r#"{{"cmd":"led_direction","reverse":{reverse}}}"#)
}

pub fn cmd_rainbow_count(count: u8) -> String {
    format!(r#"{{"cmd":"rainbow_count","value":{count}}}"#)
}

pub fn cmd_led_count(count: u16) -> String {
    format!(r#"{{"cmd":"set_led_count","value":{count}}}"#)
}

pub fn cmd_temp(snap: &TelemetrySnapshot) -> String {
    json!({
        "cmd": "temp",
        "cpu": (snap.cpu_temp * 10.0).round() / 10.0,
        "gpu": (snap.gpu_temp * 10.0).round() / 10.0,
        "board": (snap.board_temp * 10.0).round() / 10.0,
        "cpu_fan": snap.cpu_fan_rpm,
        "gpu_fan": snap.gpu_fan_rpm,
        "cpu_usage": (snap.cpu_usage * 10.0).round() / 10.0,
        "gpu_usage": (snap.gpu_usage * 10.0).round() / 10.0,
        "cpu_power": (snap.cpu_power_w * 10.0).round() / 10.0,
        "gpu_power": (snap.gpu_power_w * 10.0).round() / 10.0,
        "cpu_clock": (snap.cpu_clock_ghz * 100.0).round() / 100.0,
        "gpu_clock": snap.gpu_clock_mhz.round(),
        "ram_used": (snap.ram_used_gb * 10.0).round() / 10.0,
        "ram_total": (snap.ram_total_gb * 10.0).round() / 10.0,
        "time": snap.timestamp_hhmm,
    })
    .to_string()
}

pub fn cmd_oled_config(disp: u8, cfg: &OledLayoutConfig) -> String {
    let truncated_title: String = cfg.custom_title.chars().take(23).collect();
    json!({
        "cmd": "oled_config",
        "disp": disp.clamp(1, 2),
        "row_count": cfg.row_count.clamp(2, 4),
        "row1": cfg.rows[0].min(8),
        "row2": cfg.rows[1].min(8),
        "row3": cfg.rows[2].min(8),
        "row4": cfg.rows[3].min(8),
        "top_div": cfg.top_div,
        "bot_div": cfg.bot_div,
        "pwm_bar": cfg.pwm_bar,
        "title": truncated_title,
    })
    .to_string()
}

pub fn cmd_oled_config_reset(disp: u8) -> String {
    format!(r#"{{"cmd":"oled_config_reset","disp":{}}}"#, disp.clamp(1, 2))
}

pub fn cmd_custom_oled(disp: u8, enable: bool) -> String {
    format!(
        r#"{{"cmd":"custom_oled","disp":{},"enable":{enable}}}"#,
        disp.clamp(1, 2)
    )
}

pub fn cmd_wifi_config(ssid: &str, pass: &str) -> String {
    json!({
        "cmd": "wifi_config",
        "ssid": ssid,
        "pass": pass,
    })
    .to_string()
}

pub fn cmd_wifi_status() -> String {
    r#"{"cmd":"wifi_status"}"#.to_string()
}

pub fn cmd_pin_test() -> String {
    r#"{"cmd":"pin_test"}"#.to_string()
}

/// Parsed response or telemetry message received from ESP32-S3.
#[derive(Debug, Clone, PartialEq)]
pub enum EspResponse {
    Telemetry {
        fan_pct: u8,
        fan_on: bool,
        led_mode: u8,
        led_on: bool,
        rpm: u16,
        target_rpm: u16,
        cpu: f32,
        gpu: f32,
    },
    Pong,
    WifiStatus {
        sta_connected: bool,
        sta_ip: String,
        sta_ssid: String,
        ap_ip: String,
    },
    WifiConfigResult {
        status: String,
        ip: Option<String>,
    },
    PinTest {
        enc_a: i32,
        enc_b: i32,
        enc2_count: i64,
        btn_psh: i32,
        btn_con: i32,
        btn_bak: i32,
    },
}

#[derive(Deserialize)]
struct RawTelemetry {
    fan_pct: u8,
    fan_on: bool,
    led_mode: u8,
    led_on: bool,
    rpm: u16,
    #[serde(default)]
    target_rpm: u16,
    #[serde(default)]
    cpu: f32,
    #[serde(default)]
    gpu: f32,
}

#[derive(Deserialize)]
struct RawCmdResponse {
    cmd: String,
    #[serde(default)]
    sta_connected: bool,
    #[serde(default)]
    sta_ip: String,
    #[serde(default)]
    sta_ssid: String,
    #[serde(default)]
    ap_ip: String,
    #[serde(default)]
    status: String,
    #[serde(default)]
    ip: Option<String>,
    #[serde(default)]
    enc_a: i32,
    #[serde(default)]
    enc_b: i32,
    #[serde(default)]
    enc2_count: i64,
    #[serde(default)]
    btn_psh: i32,
    #[serde(default)]
    btn_con: i32,
    #[serde(default)]
    btn_bak: i32,
}

/// Extracts and parses a JSON payload from a serial line, ignoring non-JSON prefixes.
pub fn parse_esp_line(line: &str) -> Option<EspResponse> {
    let start = line.find('{')?;
    let end = line.rfind('}')?;
    if end <= start {
        return None;
    }
    let json_slice = &line[start..=end];

    if let Ok(cmd_resp) = serde_json::from_str::<RawCmdResponse>(json_slice) {
        return match cmd_resp.cmd.as_str() {
            "pong" => Some(EspResponse::Pong),
            "wifi_status" => Some(EspResponse::WifiStatus {
                sta_connected: cmd_resp.sta_connected,
                sta_ip: cmd_resp.sta_ip,
                sta_ssid: cmd_resp.sta_ssid,
                ap_ip: cmd_resp.ap_ip,
            }),
            "wifi_config" => Some(EspResponse::WifiConfigResult {
                status: cmd_resp.status,
                ip: cmd_resp.ip,
            }),
            "pin_test" => Some(EspResponse::PinTest {
                enc_a: cmd_resp.enc_a,
                enc_b: cmd_resp.enc_b,
                enc2_count: cmd_resp.enc2_count,
                btn_psh: cmd_resp.btn_psh,
                btn_con: cmd_resp.btn_con,
                btn_bak: cmd_resp.btn_bak,
            }),
            _ => None,
        };
    }

    if let Ok(t) = serde_json::from_str::<RawTelemetry>(json_slice) {
        return Some(EspResponse::Telemetry {
            fan_pct: t.fan_pct,
            fan_on: t.fan_on,
            led_mode: t.led_mode,
            led_on: t.led_on,
            rpm: t.rpm,
            target_rpm: t.target_rpm,
            cpu: t.cpu,
            gpu: t.gpu,
        });
    }

    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rpm_percent_round_trip_matches_firmware() {
        assert_eq!(rpm_from_percent(0), 0);
        assert_eq!(rpm_from_percent(48), 1300);
        assert_eq!(rpm_from_percent(50), 1400);
        assert_eq!(rpm_from_percent(100), 2800);

        assert_eq!(percent_from_rpm(0), 0);
        assert_eq!(percent_from_rpm(1400), 50);
        assert_eq!(percent_from_rpm(2800), 100);
    }

    #[test]
    fn command_builders_produce_single_line_json() {
        assert_eq!(cmd_ping(), r#"{"cmd":"ping"}"#);
        assert_eq!(cmd_fan_speed(75), r#"{"cmd":"fan_speed","value":75}"#);
        assert_eq!(
            cmd_fan_target_rpm(1400),
            r#"{"cmd":"fan_target_rpm","value":1400}"#
        );
        assert_eq!(
            cmd_led_color(10, 20, 30),
            r#"{"cmd":"led_color","r":10,"g":20,"b":30}"#
        );

        let snap = TelemetrySnapshot {
            cpu_temp: 64.5,
            gpu_temp: 58.2,
            timestamp_hhmm: "11:20".to_string(),
            ..Default::default()
        };
        let temp_cmd = cmd_temp(&snap);
        assert!(!temp_cmd.contains('\n'));
        let parsed: serde_json::Value = serde_json::from_str(&temp_cmd).unwrap();
        assert_eq!(parsed["cmd"], "temp");
        assert_eq!(parsed["cpu"], 64.5);
        assert_eq!(parsed["time"], "11:20");

        let oled = OledLayoutConfig::default();
        let oled_cmd = cmd_oled_config(1, &oled);
        let parsed_oled: serde_json::Value = serde_json::from_str(&oled_cmd).unwrap();
        assert_eq!(parsed_oled["cmd"], "oled_config");
        assert_eq!(parsed_oled["disp"], 1);
        assert_eq!(parsed_oled["title"], "LLANO SMART FAN");
    }

    #[test]
    fn parse_esp_line_handles_telemetry_and_noisy_prefixes() {
        let line = r#"LOG_PREFIX: {"fan_pct":50,"fan_on":true,"led_mode":2,"led_on":true,"rpm":1400,"target_rpm":1400,"cpu":62.5,"gpu":54.0}"#;
        let resp = parse_esp_line(line).expect("should parse telemetry");
        assert_eq!(
            resp,
            EspResponse::Telemetry {
                fan_pct: 50,
                fan_on: true,
                led_mode: 2,
                led_on: true,
                rpm: 1400,
                target_rpm: 1400,
                cpu: 62.5,
                gpu: 54.0,
            }
        );

        assert_eq!(parse_esp_line(r#"{"cmd":"pong"}"#), Some(EspResponse::Pong));
        assert_eq!(parse_esp_line("USB: RX line len=12"), None);
    }
}
