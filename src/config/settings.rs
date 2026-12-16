use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

/// Layout configuration for an individual ESP32 OLED display.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct OledLayoutConfig {
    pub row_count: u8,
    pub rows: [u8; 4],
    pub top_div: bool,
    pub bot_div: bool,
    pub pwm_bar: bool,
    pub custom_title: String,
}

impl Default for OledLayoutConfig {
    fn default() -> Self {
        Self {
            row_count: 4,
            rows: [0, 1, 2, 3],
            top_div: true,
            bot_div: true,
            pwm_bar: true,
            custom_title: "LLANO SMART FAN".to_string(),
        }
    }
}

/// Fan, curve, and RGB configuration for a named profile.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct FanProfile {
    pub id: String,
    pub name: String,
    pub description: String,
    pub is_auto_mode: bool,
    pub curve_preset: String,
    pub target_rpm: u16,
    pub fan_pwm: u8,
    pub fan_on: bool,
    pub led_mode: u8,
    pub led_color: [u8; 3],
    pub led_brightness: u8,
    pub led_speed: u8,
    pub led_reverse: bool,
    pub rainbow_count: u8,
    pub led_count: u16,
    pub curve_points: Vec<(i32, i32)>,
}

impl Default for FanProfile {
    fn default() -> Self {
        Self {
            id: "balanced".to_string(),
            name: "Balanced".to_string(),
            description: "Balanced cooling and acoustics".to_string(),
            is_auto_mode: true,
            curve_preset: "Balanced".to_string(),
            target_rpm: 1400,
            fan_pwm: 50,
            fan_on: true,
            led_mode: 1,
            led_color: [0, 188, 212],
            led_brightness: 180,
            led_speed: 50,
            led_reverse: false,
            rainbow_count: 0,
            led_count: 64,
            curve_points: vec![
                (30, 20),
                (40, 30),
                (50, 45),
                (60, 60),
                (70, 75),
                (80, 90),
                (90, 100),
            ],
        }
    }
}

/// Rule mapping a running Linux process name to a fan profile.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppMapping {
    pub app_name: String,
    pub process_name: String,
    pub profile_id: String,
    pub enabled: bool,
}

impl Default for AppMapping {
    fn default() -> Self {
        Self {
            app_name: String::new(),
            process_name: String::new(),
            profile_id: "turbo".to_string(),
            enabled: true,
        }
    }
}

/// Persistent application settings stored under ~/.config/smart-fan-cooling/settings.json.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppSettings {
    pub start_with_linux: bool,
    pub start_in_tray: bool,
    pub minimize_to_tray: bool,
    pub baud_rate: u32,
    pub last_serial_port: Option<String>,
    pub auto_connect_serial: bool,
    pub refresh_interval_ms: u64,
    pub enable_cpu: bool,
    pub enable_gpu: bool,
    pub enable_ram: bool,
    pub enable_storage: bool,
    pub enable_board: bool,
    pub enable_laptop_fans: bool,
    pub active_profile_id: String,
    pub profiles: Vec<FanProfile>,
    pub app_mappings: Vec<AppMapping>,
    pub oled_display_1: OledLayoutConfig,
    pub oled_display_2: OledLayoutConfig,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            start_with_linux: false,
            start_in_tray: false,
            minimize_to_tray: true,
            baud_rate: 115200,
            last_serial_port: None,
            auto_connect_serial: true,
            refresh_interval_ms: 1000,
            enable_cpu: true,
            enable_gpu: true,
            enable_ram: true,
            enable_storage: true,
            enable_board: true,
            enable_laptop_fans: true,
            active_profile_id: "balanced".to_string(),
            profiles: default_profiles(),
            app_mappings: Vec::new(),
            oled_display_1: OledLayoutConfig::default(),
            oled_display_2: OledLayoutConfig {
                row_count: 4,
                rows: [1, 2, 3, 8],
                top_div: true,
                bot_div: true,
                pwm_bar: true,
                custom_title: "SYSTEM TELEMETRY".to_string(),
            },
        }
    }
}

/// Returns the default built-in fan profiles.
pub fn default_profiles() -> Vec<FanProfile> {
    vec![
        FanProfile {
            id: "quiet".to_string(),
            name: "Quiet".to_string(),
            description: "Low-noise profile for light desktop tasks".to_string(),
            is_auto_mode: true,
            curve_preset: "Quiet".to_string(),
            target_rpm: 900,
            fan_pwm: 32,
            fan_on: true,
            led_mode: 3,
            led_color: [0, 150, 136],
            led_brightness: 120,
            led_speed: 35,
            ..Default::default()
        },
        FanProfile {
            id: "balanced".to_string(),
            name: "Balanced".to_string(),
            description: "Balanced cooling and acoustics".to_string(),
            is_auto_mode: true,
            curve_preset: "Balanced".to_string(),
            target_rpm: 1400,
            fan_pwm: 50,
            fan_on: true,
            led_mode: 1,
            led_color: [0, 188, 212],
            led_brightness: 180,
            led_speed: 50,
            ..Default::default()
        },
        FanProfile {
            id: "turbo".to_string(),
            name: "Turbo".to_string(),
            description: "Aggressive cooling for gaming and heavy loads".to_string(),
            is_auto_mode: true,
            curve_preset: "Turbo".to_string(),
            target_rpm: 2400,
            fan_pwm: 86,
            fan_on: true,
            led_mode: 6,
            led_color: [255, 87, 34],
            led_brightness: 230,
            led_speed: 75,
            ..Default::default()
        },
        FanProfile {
            id: "custom".to_string(),
            name: "Custom".to_string(),
            description: "User-defined piecewise-linear fan curve".to_string(),
            is_auto_mode: true,
            curve_preset: "Custom".to_string(),
            target_rpm: 1400,
            fan_pwm: 50,
            fan_on: true,
            led_mode: 2,
            led_color: [124, 77, 255],
            led_brightness: 200,
            led_speed: 60,
            ..Default::default()
        },
    ]
}

impl AppSettings {
    /// Returns the path to the persistent JSON configuration file.
    pub fn config_path() -> PathBuf {
        dirs::config_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("smart-fan-cooling")
            .join("settings.json")
    }

    /// Loads settings from disk, falling back to defaults on missing or invalid files.
    pub fn load() -> Self {
        let path = Self::config_path();
        let mut settings = match fs::read_to_string(&path) {
            Ok(raw) => serde_json::from_str::<AppSettings>(&raw).unwrap_or_default(),
            Err(_) => Self::default(),
        };

        if settings.profiles.is_empty() {
            settings.profiles = default_profiles();
        }
        settings.refresh_interval_ms = settings.refresh_interval_ms.clamp(500, 3000);
        if !settings
            .profiles
            .iter()
            .any(|p| p.id == settings.active_profile_id)
        {
            settings.active_profile_id = settings.profiles[0].id.clone();
        }
        for profile in &mut settings.profiles {
            profile.curve_points.sort_by_key(|(temp, _)| *temp);
        }
        settings
    }

    /// Persists settings to disk as formatted JSON.
    pub fn save(&self) -> Result<(), String> {
        let path = Self::config_path();
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("Failed to create config dir: {e}"))?;
        }
        let json = serde_json::to_string_pretty(self)
            .map_err(|e| format!("Failed to serialize settings: {e}"))?;
        fs::write(&path, json).map_err(|e| format!("Failed to write settings: {e}"))?;
        Ok(())
    }

    /// Returns a reference to the currently active profile.
    pub fn active_profile(&self) -> &FanProfile {
        self.profiles
            .iter()
            .find(|p| p.id == self.active_profile_id)
            .unwrap_or(&self.profiles[0])
    }

    /// Returns a mutable reference to the currently active profile.
    pub fn active_profile_mut(&mut self) -> &mut FanProfile {
        let idx = self
            .profiles
            .iter()
            .position(|p| p.id == self.active_profile_id)
            .unwrap_or(0);
        &mut self.profiles[idx]
    }
}

/// Creates or removes the XDG autostart desktop entry for the current executable.
pub fn sync_autostart(enabled: bool) -> Result<(), String> {
    let autostart_dir = dirs::config_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("autostart");
    let desktop_path = autostart_dir.join("smart-fan-cooling.desktop");

    if !enabled {
        if desktop_path.exists() {
            fs::remove_file(&desktop_path)
                .map_err(|e| format!("Failed to remove autostart entry: {e}"))?;
        }
        return Ok(());
    }

    fs::create_dir_all(&autostart_dir)
        .map_err(|e| format!("Failed to create autostart dir: {e}"))?;

    let exe = std::env::current_exe()
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_else(|_| "smart-fan-cooling".to_string());

    let content = format!(
        "[Desktop Entry]\n\
         Type=Application\n\
         Name=Smart Fan Cooling\n\
         Comment=Native Linux controller for ESP32-S3 Smart Fan Cooling\n\
         Exec=\"{exe}\"\n\
         Icon=io.github.minh_quann.SmartFanCooling\n\
         Terminal=false\n\
         X-GNOME-Autostart-enabled=true\n"
    );

    fs::write(&desktop_path, content)
        .map_err(|e| format!("Failed to write autostart entry: {e}"))?;
    Ok(())
}
