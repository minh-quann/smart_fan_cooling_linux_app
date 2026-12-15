# Smart Fan Cooling (Linux Native - Rust + GTK4 / Libadwaita)

Native Linux desktop controller for the **ESP32-S3 Smart Fan Cooling** hardware (firmware located in `smart_fan_cooling_windows_app/firmware/smart_fan_firmware/`).

## Features

- **Native GNOME / Wayland UI** built with **GTK4** and **Libadwaita** (`AdwNavigationSplitView`).
- **Hardware Telemetry** via Linux `sysfs` (`hwmon`, `cpufreq`, `intel-rapl`), `/proc/stat`, `/proc/meminfo`, and NVIDIA **NVML** (`nvml-wrapper`).
- **ESP32-S3 Connectivity**:
  - **USB Serial** (`/dev/ttyACM*`, `/dev/ttyUSB*`) with 2s ping heartbeat and full JSON protocol.
  - **Bluetooth Low Energy** (`BlueZ` via `bluer`) for wireless fan/LED/telemetry control.
- **Interactive Fan Curve Editor** (Cairo `DrawingArea` + `GestureDrag`) with `Quiet`, `Balanced`, `Turbo`, `Custom` presets and downward hysteresis.
- **16-Mode ARGB Lighting** & **Dual-OLED (128×64) Layout Studio** with live monochrome preview.
- **App Profiles** scanning `/proc` to switch fan profiles automatically when games or heavy apps launch.
- **System Tray** (`StatusNotifierItem` via `ksni`) with quick fan presets and minimize-to-tray support.

## Build & Run

```bash
cargo run --release
```

## Install as Desktop App

Build the release binary and install the binary, icon, and `.desktop` launcher into `~/.local`:

```bash
./install.sh
```

To uninstall:

```bash
./install.sh --uninstall
```

Run unit tests:

```bash
cargo test
```
