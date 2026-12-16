# Smart Fan Cooling for Linux

Ứng dụng Linux dùng Rust, GTK4 và Libadwaita để theo dõi phần cứng và điều khiển bộ tản nhiệt ngoài qua ESP32-S3. Ứng dụng đọc nhiệt độ CPU và GPU, tính tốc độ quạt theo hồ sơ đang dùng, rồi gửi lệnh tới bộ điều khiển qua USB hoặc Bluetooth Low Energy. [Bản Windows](https://github.com/minh-quann/smart_fan_cooling_windows_app) · [Firmware ESP32-S3](https://github.com/minh-quann/smart_fan_cooling_windows_app/tree/main/firmware/smart_fan_firmware)

## Mục lục

- [Tính năng](#tính-năng)
- [Kiến trúc](#kiến-trúc)
- [Cài đặt và chạy](#cài-đặt-và-chạy)
- [Kết nối ESP32-S3](#kết-nối-esp32-s3)
- [Khởi động vào system tray](#khởi-động-vào-system-tray)
- [Khắc phục sự cố](#khắc-phục-sự-cố)
- [Cấu trúc mã nguồn](#cấu-trúc-mã-nguồn)

## Tính năng

| Màn hình | Tính năng |
| --- | --- |
| **Tổng quan** | Xem nhiệt độ, tải, bộ nhớ, tốc độ quạt và trạng thái kết nối. |
| **Đường cong quạt** | Chỉnh RPM thủ công hoặc dùng các chế độ Quiet, Balanced, Turbo và đường cong tùy chỉnh. |
| **Đèn RGB** | Chọn trong 16 hiệu ứng ARGB và điều chỉnh màu, độ sáng hoặc tốc độ theo hiệu ứng. |
| **Màn hình OLED** | Thiết kế bố cục cho hai màn hình 128×64, xem trước và gửi cấu hình qua USB. |
| **Hồ sơ ứng dụng** | Gán hồ sơ làm mát cho tên tiến trình. Hồ sơ được áp dụng tự động khi tiến trình tương ứng chạy. |
| **Kết nối ESP32** | Chọn cổng USB, quét BLE, xem nhật ký Serial và mở công cụ kiểm tra phần cứng. |
| **Cài đặt** | Bật tự khởi động, khởi động ẩn, kết nối USB tự động và chọn nhóm cảm biến cần đọc. |

Ở chế độ tự động, ứng dụng dùng nhiệt độ cao hơn giữa CPU và GPU để tính PWM. Đường cong tùy chỉnh nội suy tuyến tính giữa các điểm nhiệt độ và PWM. Khi nhiệt độ giảm, bộ điều khiển dùng hysteresis 2 °C để hạn chế dao động vòng tua quanh ngưỡng. [Mã nguồn đường cong quạt](src/fan/curve.rs)

## Kiến trúc

```mermaid
flowchart LR
    sensors["Linux hwmon, procfs và NVIDIA NVML"] --> worker["Tokio worker"]
    processes["Tiến trình trong /proc"] --> worker
    window["Cửa sổ GTK4 và Libadwaita"] <--> worker
    tray["System tray qua D-Bus"] <--> worker
    worker <-->|USB Serial hoặc BlueZ BLE| esp["ESP32-S3"]
    esp --> devices["Quạt PWM, ARGB và OLED"]
```

- **Giao diện** dùng GTK4 và Libadwaita, với Cairo cho đường cong quạt và bản xem trước. Luồng giao diện ngừng cập nhật các trang khi cửa sổ ẩn.
- **Tiến trình nền** dùng Tokio để đọc cảm biến, theo dõi hồ sơ ứng dụng và giao tiếp với ESP32-S3. Chu kỳ đọc cảm biến có thể đặt từ 500 đến 3000 ms.
- **Cảm biến** lấy dữ liệu từ `hwmon`, `sysfs` và `/proc`. GPU NVIDIA dùng NVML khi có sẵn. Với các GPU khác, ứng dụng đọc dữ liệu trình điều khiển Linux cung cấp. Số liệu thực tế phụ thuộc vào thiết bị và trình điều khiển. [Mã nguồn đọc cảm biến](src/hardware/sensors.rs)

## Cài đặt và chạy

Cần Rust và Cargo, trình biên dịch C, `pkg-config` và thư viện phát triển cho **GTK 4.14+**, **Libadwaita 1.5+**, D-Bus và libudev. Kết nối BLE cần BlueZ và bộ điều hợp Bluetooth đang bật.

Trên Fedora, cài các gói phát triển sau nếu máy chưa có:

```bash
sudo dnf install gcc pkgconf-pkg-config gtk4-devel libadwaita-devel dbus-devel systemd-devel
```

Clone và chạy ứng dụng:

```bash
git clone https://github.com/minh-quann/smart_fan_cooling_linux_app.git
cd smart_fan_cooling_linux_app
cargo run --release
```

Để cài ứng dụng cho tài khoản hiện tại, chạy `./install.sh`. Script build bản release, cài binary vào `~/.local/bin`, rồi thêm biểu tượng và mục **Smart Fan Cooling** vào menu ứng dụng. Gỡ bằng `./install.sh --uninstall`. [Script cài đặt](install.sh)

Chạy kiểm thử bằng `cargo test`.

## Kết nối ESP32-S3

| Kết nối | Cách dùng | Giao thức |
| --- | --- | --- |
| **USB Serial** | Cắm cáp USB có truyền dữ liệu. Trong **Kết nối ESP32**, chọn `/dev/ttyACM*` hoặc `/dev/ttyUSB*`, để baud mặc định **115200** và chọn **Kết nối**. | JSON mỗi dòng, có ping định kỳ. Hỗ trợ điều khiển quạt, ARGB, OLED và chẩn đoán Serial. |
| **Bluetooth Low Energy** | Bật Bluetooth và BlueZ rồi chọn **Quét thiết bị BLE (5s)**. Chọn **Llano Smart Fan** trong kết quả. | GATT qua BlueZ, hỗ trợ điều khiển quạt, một số tùy chọn ARGB và trao đổi thông số cảm biến. |

Ứng dụng gửi thông số cảm biến qua USB nếu đang kết nối, hoặc qua BLE nếu chỉ có BLE. Với sơ đồ chân, cách đấu dây và quy trình nạp firmware, xem tài liệu phần cứng của dự án. [Giao thức Linux](src/protocol/) · [Hướng dẫn đấu dây](https://github.com/minh-quann/smart_fan_cooling_windows_app/blob/main/docs/WIRING_GUIDE.md)

## Khởi động vào system tray

Vào **Cài đặt → Hệ thống & Khởi động** để chọn cách chạy:

| Tùy chọn | Hành vi |
| --- | --- |
| **Khởi động vào System Tray** | Từ lần chạy sau, ứng dụng chạy nền với cửa sổ ẩn. |
| **Khởi động cùng Linux (~/.config/autostart)** | Tự chạy khi đăng nhập. Bật cùng tùy chọn trên để đăng nhập mà cửa sổ không bật lên. |
| **Thu nhỏ xuống System Tray khi đóng cửa sổ** | Giữ ứng dụng chạy nền khi bấm đóng cửa sổ. |

Chọn **Mở cửa sổ Smart Fan** từ menu tray hoặc chạy ứng dụng lần nữa để mở cửa sổ đang ẩn. Dùng **Thoát hoàn toàn** từ tray hoặc **Ctrl+Q** trong cửa sổ để thoát ứng dụng.

Biểu tượng tray cần panel hỗ trợ StatusNotifierItem. Trên GNOME, bật một extension hỗ trợ AppIndicator. Ứng dụng lưu tùy chọn trong `${XDG_CONFIG_HOME:-~/.config}/smart-fan-cooling/settings.json`.

## Khắc phục sự cố

| Hiện tượng | Kiểm tra |
| --- | --- |
| Không có cổng USB | Thử cáp truyền dữ liệu, cắm lại rồi kiểm tra thiết bị có xuất hiện trong `/dev` hay chưa. |
| Mở cổng USB báo thiếu quyền | Kiểm tra chủ sở hữu và nhóm của thiết bị bằng `ls -l /dev/ttyACM0` hoặc dùng đường dẫn cổng thực tế. Tài khoản chạy ứng dụng cần quyền đọc và ghi cổng đó. |
| Không thấy ESP32 khi quét BLE | Kiểm tra BlueZ, trạng thái Bluetooth và firmware ESP32-S3. |
| App đang chạy nền nhưng không thấy tray | Chạy lại app để mở cửa sổ. Kiểm tra hỗ trợ StatusNotifierItem hoặc AppIndicator của panel trước khi bật khởi động ẩn. |
| Thiếu số liệu CPU, GPU hoặc quạt | Kiểm tra nhóm cảm biến trong **Cài đặt** và các dữ liệu trình điều khiển cung cấp qua `hwmon` hoặc NVML. |

## Cấu trúc mã nguồn

| Đường dẫn | Vai trò |
| --- | --- |
| [src/main.rs](src/main.rs), [src/ui/](src/ui/) | Vòng đời ứng dụng, cửa sổ, menu tray và tiến trình nền. |
| [src/config/](src/config/) | Tùy chọn JSON, hồ sơ quạt và mục XDG autostart. |
| [src/fan/](src/fan/) | Các chế độ quạt, nội suy đường cong và hysteresis. |
| [src/hardware/](src/hardware/) | Đọc cảm biến Linux và tìm tiến trình để áp dụng hồ sơ. |
| [src/protocol/](src/protocol/) | Mã hóa lệnh ESP32-S3, USB Serial và BLE GATT. |
| [data/](data/), [assets/](assets/), [install.sh](install.sh) | Launcher, biểu tượng và script cài đặt ứng dụng. |
