# Smart Fan Cooling for Linux

A native GTK4 and Libadwaita desktop app for the ESP32-S3 Smart Fan Cooling controller. Connect over USB or Bluetooth Low Energy to control the fan, ARGB lighting, and OLED displays. [ESP32-S3 firmware](https://github.com/minh-quann/smart_fan_cooling_windows_app/tree/main/firmware/smart_fan_firmware)

## Features

- Monitor CPU, GPU, RAM, and other sensors available through Linux `sysfs`, `/proc`, and NVIDIA NVML.
- Control fan speed manually, select a preset, or edit a temperature-based fan curve.
- Assign cooling profiles to applications so they activate when matching processes run.
- Choose from 16 ARGB lighting modes and preview layouts for two 128×64 OLED displays.
- Open the dashboard, change fan presets, or quit from the system tray.

## Build and install

Build dependencies include Rust and Cargo, a C toolchain, `pkg-config`, and development libraries for GTK **4.14+**, Libadwaita **1.5+**, D-Bus, and libudev. Bluetooth requires a running BlueZ service. USB serial requires read and write access to the controller's `/dev/ttyACM*` or `/dev/ttyUSB*` device.

Run from a checkout of this repository:

```bash
cargo run --release
```

To add Smart Fan Cooling to the desktop app launcher, install the release binary, icon, and launcher into `~/.local`:

```bash
./install.sh
```

To uninstall:

```bash
./install.sh --uninstall
```

## Connect the controller

Open **Kết nối ESP32** in the sidebar. For USB, select the serial port and click **Kết nối**. The default baud rate is **115200**. For Bluetooth, click **Quét thiết bị BLE (5s)** and connect to the controller from the results.

## Start in the system tray

Open **Cài đặt → Hệ thống & Khởi động** and enable **Khởi động vào System Tray**. The next time the app starts, it will run in the background with the window hidden. To start it this way when you sign in to Linux, also enable **Khởi động cùng Linux (~/.config/autostart)**.

Choose **Mở cửa sổ Smart Fan** from the tray menu to open the dashboard. You can also launch the app again to open the running instance. **Thu nhỏ xuống System Tray khi đóng cửa sổ** controls what happens when you close the window. Use **Thoát hoàn toàn** from the tray menu or **Ctrl+Q** in the app to quit.

The tray icon requires a desktop panel with StatusNotifierItem support. On GNOME, enable an AppIndicator extension to show the icon. Settings are saved in `${XDG_CONFIG_HOME:-~/.config}/smart-fan-cooling/settings.json`.

## Tests

```bash
cargo test
```
