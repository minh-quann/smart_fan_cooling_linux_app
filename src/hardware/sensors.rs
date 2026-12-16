use chrono::Local;
use nvml_wrapper::enum_wrappers::device::{Clock, TemperatureSensor};
use nvml_wrapper::Nvml;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;

/// Snapshot of system hardware telemetry collected for UI display and ESP32 updates.
#[derive(Debug, Clone, Default)]
pub struct TelemetrySnapshot {
    pub cpu_temp: f32,
    pub cpu_usage: f32,
    pub cpu_clock_ghz: f32,
    pub cpu_power_w: f32,
    pub cpu_fan_rpm: u16,
    pub gpu_temp: f32,
    pub gpu_usage: f32,
    pub gpu_clock_mhz: f32,
    pub gpu_power_w: f32,
    pub gpu_vram_used_gb: f32,
    pub gpu_vram_total_gb: f32,
    pub gpu_fan_rpm: u16,
    #[allow(dead_code)]
    pub gpu_name: String,
    #[allow(dead_code)]
    pub cpu_name: String,
    pub ram_used_gb: f32,
    pub ram_total_gb: f32,
    pub ssd_temp: f32,
    pub board_temp: f32,
    pub timestamp_hhmm: String,
}

/// Filter flags controlling which sensor groups are actively polled.
#[derive(Debug, Clone, Copy)]
pub struct SensorPollMask {
    pub cpu: bool,
    pub gpu: bool,
    pub ram: bool,
    pub storage: bool,
    pub board: bool,
    pub laptop_fans: bool,
}

impl Default for SensorPollMask {
    fn default() -> Self {
        Self {
            cpu: true,
            gpu: true,
            ram: true,
            storage: true,
            board: true,
            laptop_fans: true,
        }
    }
}

/// Polls Linux sysfs, procfs, and NVML for hardware telemetry.
pub struct HardwareMonitor {
    nvml: Option<Nvml>,
    cpu_name: String,
    gpu_name: String,
    hwmon_dirs: HashMap<String, Vec<PathBuf>>,
    cpu_freq_paths: Vec<PathBuf>,
    prev_cpu_idle: u64,
    prev_cpu_total: u64,
    prev_rapl_uj: Option<u64>,
    prev_rapl_time: Option<Instant>,
}

impl HardwareMonitor {
    /// Initializes the hardware monitor and caches static CPU/GPU/sysfs paths.
    pub fn new() -> Self {
        let nvml = Nvml::init().ok();
        let gpu_name = nvml
            .as_ref()
            .and_then(|n| n.device_by_index(0).ok())
            .and_then(|d| d.name().ok())
            .unwrap_or_else(|| "Integrated / Unknown GPU".to_string());

        let cpu_name = read_cpu_model_name();
        let hwmon_dirs = discover_hwmon_by_name();
        let cpu_freq_paths = discover_cpu_freq_paths();

        Self {
            nvml,
            cpu_name,
            gpu_name,
            hwmon_dirs,
            cpu_freq_paths,
            prev_cpu_idle: 0,
            prev_cpu_total: 0,
            prev_rapl_uj: None,
            prev_rapl_time: None,
        }
    }

    /// Samples current hardware metrics according to the provided sensor mask.
    pub fn sample(&mut self, mask: SensorPollMask) -> TelemetrySnapshot {
        let mut snap = TelemetrySnapshot {
            cpu_name: self.cpu_name.clone(),
            gpu_name: self.gpu_name.clone(),
            timestamp_hhmm: Local::now().format("%H:%M").to_string(),
            ..Default::default()
        };

        if mask.cpu {
            snap.cpu_temp = read_cpu_temp(&self.hwmon_dirs);
            snap.cpu_usage = self.read_cpu_usage();
            snap.cpu_clock_ghz = read_cpu_clock_ghz(&self.cpu_freq_paths);
            snap.cpu_power_w = self.read_cpu_power_w();
        }

        if mask.laptop_fans {
            let (cpu_fan, gpu_fan) = read_laptop_fans(&self.hwmon_dirs);
            snap.cpu_fan_rpm = cpu_fan;
            snap.gpu_fan_rpm = gpu_fan;
        }

        if mask.gpu {
            self.fill_gpu_metrics(&self.hwmon_dirs, &mut snap);
        }

        if mask.ram {
            let (used, total) = read_ram_gb();
            snap.ram_used_gb = used;
            snap.ram_total_gb = total;
        }

        if mask.storage {
            snap.ssd_temp = read_nvme_max_temp(&self.hwmon_dirs);
        }

        if mask.board {
            snap.board_temp = read_board_temp(&self.hwmon_dirs);
        }

        snap
    }

    fn read_cpu_usage(&mut self) -> f32 {
        let Ok(content) = fs::read_to_string("/proc/stat") else {
            return 0.0;
        };
        let Some(first_line) = content.lines().next() else {
            return 0.0;
        };
        let mut parts = first_line.split_whitespace();
        if parts.next() != Some("cpu") {
            return 0.0;
        }

        let nums: Vec<u64> = parts.filter_map(|s| s.parse::<u64>().ok()).collect();
        if nums.len() < 4 {
            return 0.0;
        }

        let idle = nums[3] + nums.get(4).copied().unwrap_or(0);
        let total: u64 = nums.iter().sum();

        if self.prev_cpu_total == 0 {
            self.prev_cpu_idle = idle;
            self.prev_cpu_total = total;
            return 0.0;
        }

        let delta_total = total.saturating_sub(self.prev_cpu_total);
        let delta_idle = idle.saturating_sub(self.prev_cpu_idle);
        self.prev_cpu_idle = idle;
        self.prev_cpu_total = total;

        if delta_total == 0 {
            return 0.0;
        }
        let active = delta_total.saturating_sub(delta_idle) as f32;
        ((active / delta_total as f32) * 100.0).clamp(0.0, 100.0)
    }

    fn read_cpu_power_w(&mut self) -> f32 {
        let path = Path::new("/sys/class/powercap/intel-rapl:0/energy_uj");
        let Ok(raw) = fs::read_to_string(path) else {
            return 0.0;
        };
        let Ok(uj) = raw.trim().parse::<u64>() else {
            return 0.0;
        };
        let now = Instant::now();

        let watts = match (self.prev_rapl_uj, self.prev_rapl_time) {
            (Some(prev_uj), Some(prev_t)) if uj >= prev_uj => {
                let dt = now.duration_since(prev_t).as_secs_f32();
                if dt > 0.05 {
                    ((uj - prev_uj) as f32 / 1_000_000.0) / dt
                } else {
                    0.0
                }
            }
            _ => 0.0,
        };

        self.prev_rapl_uj = Some(uj);
        self.prev_rapl_time = Some(now);
        watts.clamp(0.0, 400.0)
    }

    fn fill_gpu_metrics(&self, hwmon_dirs: &HashMap<String, Vec<PathBuf>>, snap: &mut TelemetrySnapshot) {
        if let Some(nvml) = &self.nvml {
            if let Ok(dev) = nvml.device_by_index(0) {
                if let Ok(temp) = dev.temperature(TemperatureSensor::Gpu) {
                    snap.gpu_temp = temp as f32;
                }
                if let Ok(util) = dev.utilization_rates() {
                    snap.gpu_usage = util.gpu as f32;
                }
                if let Ok(power_mw) = dev.power_usage() {
                    snap.gpu_power_w = power_mw as f32 / 1000.0;
                }
                if let Ok(clock) = dev.clock_info(Clock::Graphics) {
                    snap.gpu_clock_mhz = clock as f32;
                }
                if let Ok(mem) = dev.memory_info() {
                    snap.gpu_vram_used_gb = mem.used as f32 / (1024.0 * 1024.0 * 1024.0);
                    snap.gpu_vram_total_gb = mem.total as f32 / (1024.0 * 1024.0 * 1024.0);
                }
                if snap.gpu_fan_rpm == 0 {
                    if let Ok(fan_pct) = dev.fan_speed(0) {
                        // NVML returns percentage when hardware fan RPM is not exposed
                        snap.gpu_fan_rpm = (fan_pct as u16).saturating_mul(30);
                    }
                }
                return;
            }
        }

        // Fallback to amdgpu / i915 / xe hwmon entries
        for name in ["amdgpu", "xe", "i915"] {
            if let Some(paths) = hwmon_dirs.get(name) {
                for dir in paths {
                    if let Some(temp) = read_millidegree(&dir.join("temp1_input")) {
                        snap.gpu_temp = temp;
                        return;
                    }
                }
            }
        }
    }
}

impl Default for HardwareMonitor {
    fn default() -> Self {
        Self::new()
    }
}

fn discover_hwmon_by_name() -> HashMap<String, Vec<PathBuf>> {
    let mut map: HashMap<String, Vec<PathBuf>> = HashMap::new();
    let Ok(entries) = fs::read_dir("/sys/class/hwmon") else {
        return map;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if let Ok(name) = fs::read_to_string(path.join("name")) {
            map.entry(name.trim().to_string()).or_default().push(path);
        }
    }
    map
}

fn read_millidegree(path: &Path) -> Option<f32> {
    let raw = fs::read_to_string(path).ok()?;
    let val = raw.trim().parse::<f32>().ok()?;
    Some(val / 1000.0)
}

fn read_cpu_temp(hwmon_dirs: &HashMap<String, Vec<PathBuf>>) -> f32 {
    if let Some(paths) = hwmon_dirs.get("coretemp") {
        for dir in paths {
            // Prefer Package id 0 if present
            if let Some(temp) = find_labeled_temp(dir, &["Package id 0", "Tctl", "Tdie"]) {
                return temp;
            }
            if let Some(temp) = read_millidegree(&dir.join("temp1_input")) {
                return temp;
            }
        }
    }

    for driver in ["k10temp", "zenpower", "acpitz"] {
        if let Some(paths) = hwmon_dirs.get(driver) {
            for dir in paths {
                if let Some(temp) = find_labeled_temp(dir, &["Tctl", "Tdie", "Package id 0"]) {
                    return temp;
                }
                if let Some(temp) = read_millidegree(&dir.join("temp1_input")) {
                    return temp;
                }
            }
        }
    }
    0.0
}

fn find_labeled_temp(dir: &Path, preferred_labels: &[&str]) -> Option<f32> {
    let entries = fs::read_dir(dir).ok()?;
    for entry in entries.flatten() {
        let name = entry.file_name();
        let name_str = name.to_string_lossy();
        if name_str.starts_with("temp") && name_str.ends_with("_label") {
            let Ok(label) = fs::read_to_string(entry.path()) else {
                continue;
            };
            let label = label.trim();
            if preferred_labels.iter().any(|p| p.eq_ignore_ascii_case(label)) {
                let input_name = name_str.replace("_label", "_input");
                if let Some(t) = read_millidegree(&dir.join(input_name)) {
                    return Some(t);
                }
            }
        }
    }
    None
}

fn read_laptop_fans(hwmon_dirs: &HashMap<String, Vec<PathBuf>>) -> (u16, u16) {
    let mut cpu_fan = 0u16;
    let mut gpu_fan = 0u16;

    for driver in ["asus", "asus-nb-wmi", "thinkpad", "dell_smm", "hp"] {
        let Some(paths) = hwmon_dirs.get(driver) else {
            continue;
        };
        for dir in paths {
            for idx in 1..=4 {
                let input = dir.join(format!("fan{idx}_input"));
                let Ok(raw) = fs::read_to_string(&input) else {
                    continue;
                };
                let rpm = raw.trim().parse::<u16>().unwrap_or(0);
                let label = fs::read_to_string(dir.join(format!("fan{idx}_label")))
                    .unwrap_or_default()
                    .trim()
                    .to_lowercase();

                if label.contains("gpu") {
                    gpu_fan = rpm;
                } else if label.contains("cpu") || idx == 1 {
                    cpu_fan = rpm;
                } else if idx == 2 && gpu_fan == 0 {
                    gpu_fan = rpm;
                }
            }
        }
    }

    (cpu_fan, gpu_fan)
}

fn read_nvme_max_temp(hwmon_dirs: &HashMap<String, Vec<PathBuf>>) -> f32 {
    let mut max_temp = 0.0f32;
    if let Some(paths) = hwmon_dirs.get("nvme") {
        for dir in paths {
            if let Some(t) = read_millidegree(&dir.join("temp1_input")) {
                if t > max_temp {
                    max_temp = t;
                }
            }
        }
    }
    max_temp
}

fn read_board_temp(hwmon_dirs: &HashMap<String, Vec<PathBuf>>) -> f32 {
    for driver in ["acpitz", "spd5118"] {
        if let Some(paths) = hwmon_dirs.get(driver) {
            for dir in paths {
                if let Some(t) = read_millidegree(&dir.join("temp1_input")) {
                    return t;
                }
            }
        }
    }
    0.0
}

fn discover_cpu_freq_paths() -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir("/sys/devices/system/cpu") else {
        return Vec::new();
    };
    let mut paths = Vec::new();
    for entry in entries.flatten() {
        let name = entry.file_name();
        let s = name.to_string_lossy();
        if s.starts_with("cpu") && s[3..].chars().all(|c| c.is_ascii_digit()) {
            let freq_path = entry.path().join("cpufreq/scaling_cur_freq");
            if freq_path.exists() {
                paths.push(freq_path);
            }
        }
    }
    paths
}

fn read_cpu_clock_ghz(freq_paths: &[PathBuf]) -> f32 {
    let mut sum_khz = 0.0f64;
    let mut count = 0u32;

    for freq_path in freq_paths {
        if let Ok(raw) = fs::read_to_string(freq_path) {
            if let Ok(khz) = raw.trim().parse::<f64>() {
                sum_khz += khz;
                count += 1;
            }
        }
    }

    if count == 0 {
        0.0
    } else {
        ((sum_khz / count as f64) / 1_000_000.0) as f32
    }
}

fn read_ram_gb() -> (f32, f32) {
    let Ok(content) = fs::read_to_string("/proc/meminfo") else {
        return (0.0, 0.0);
    };
    let mut total_kb = 0.0f64;
    let mut avail_kb = 0.0f64;

    for line in content.lines() {
        if let Some(rest) = line.strip_prefix("MemTotal:") {
            total_kb = rest
                .split_whitespace()
                .next()
                .and_then(|v| v.parse::<f64>().ok())
                .unwrap_or(0.0);
        } else if let Some(rest) = line.strip_prefix("MemAvailable:") {
            avail_kb = rest
                .split_whitespace()
                .next()
                .and_then(|v| v.parse::<f64>().ok())
                .unwrap_or(0.0);
        }
    }

    let total_gb = (total_kb / (1024.0 * 1024.0)) as f32;
    let used_gb = ((total_kb - avail_kb).max(0.0) / (1024.0 * 1024.0)) as f32;
    (used_gb, total_gb)
}

fn read_cpu_model_name() -> String {
    let Ok(content) = fs::read_to_string("/proc/cpuinfo") else {
        return "Unknown CPU".to_string();
    };
    for line in content.lines() {
        if let Some((k, v)) = line.split_once(':') {
            if k.trim() == "model name" {
                return v.trim().to_string();
            }
        }
    }
    "Unknown CPU".to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sample_linux_sensors_returns_valid_memory_and_temp() {
        let mut monitor = HardwareMonitor::new();
        let snap = monitor.sample(SensorPollMask::default());
        assert!(snap.ram_total_gb > 0.5, "expected non-zero RAM total");
        assert!(snap.ram_used_gb > 0.0, "expected non-zero RAM used");
        assert!(snap.cpu_temp > 0.0, "expected positive CPU temperature on Linux host");
    }
}
