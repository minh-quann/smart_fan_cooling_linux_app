use crate::protocol::serial::{list_serial_ports, SerialPortInfo};
use crate::ui::state::{BackendCommand, SharedState};
use gtk4::prelude::*;
use libadwaita as adw;
use libadwaita::prelude::*;
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use tokio::sync::mpsc::UnboundedSender;

pub struct ConnectionPage {
    pub widget: gtk4::ScrolledWindow,
    refresh_fn: Box<dyn Fn(&SharedState)>,
}

impl ConnectionPage {
    pub fn refresh(&self, state: &SharedState) {
        (self.refresh_fn)(state);
    }
}

pub fn build_connection_page(
    shared: Arc<Mutex<SharedState>>,
    tx: UnboundedSender<BackendCommand>,
) -> ConnectionPage {
    let container = gtk4::Box::new(gtk4::Orientation::Vertical, 18);
    container.set_margin_top(18);
    container.set_margin_bottom(24);
    container.set_margin_start(18);
    container.set_margin_end(18);

    // 1. USB Serial section
    let serial_group = adw::PreferencesGroup::builder()
        .title("Kết nối USB Serial (ESP32-S3 Native USB / UART)")
        .description("Giao tiếp tốc độ cao qua /dev/ttyACM* hoặc /dev/ttyUSB*")
        .build();

    let ports_cache: Rc<RefCell<Vec<SerialPortInfo>>> = Rc::new(RefCell::new(list_serial_ports()));
    let port_labels: Vec<String> = if ports_cache.borrow().is_empty() {
        vec!["Không tìm thấy cổng USB Serial".to_string()]
    } else {
        ports_cache.borrow().iter().map(|p| p.label.clone()).collect()
    };
    let port_model = gtk4::StringList::new(
        &port_labels.iter().map(|s| s.as_str()).collect::<Vec<_>>(),
    );
    let port_dropdown = gtk4::DropDown::new(Some(port_model.clone()), gtk4::Expression::NONE);
    port_dropdown.set_valign(gtk4::Align::Center);

    let refresh_ports_btn = gtk4::Button::from_icon_name("view-refresh-symbolic");
    refresh_ports_btn.set_valign(gtk4::Align::Center);
    {
        let cache = Rc::clone(&ports_cache);
        let model = port_model.clone();
        refresh_ports_btn.connect_clicked(move |_| {
            let latest = list_serial_ports();
            let labels: Vec<String> = if latest.is_empty() {
                vec!["Không tìm thấy cổng USB Serial".to_string()]
            } else {
                latest.iter().map(|p| p.label.clone()).collect()
            };
            let refs: Vec<&str> = labels.iter().map(|s| s.as_str()).collect();
            model.splice(0, model.n_items(), &refs);
            *cache.borrow_mut() = latest;
        });
    }

    let serial_connect_btn = gtk4::Button::with_label("Kết nối");
    serial_connect_btn.add_css_class("suggested-action");
    serial_connect_btn.set_valign(gtk4::Align::Center);

    let port_box = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
    port_box.append(&port_dropdown);
    port_box.append(&refresh_ports_btn);
    port_box.append(&serial_connect_btn);

    let port_row = adw::ActionRow::builder()
        .title("Cổng Serial")
        .build();
    port_row.add_suffix(&port_box);

    let baud_model = gtk4::StringList::new(&["115200", "230400", "460800", "921600"]);
    let baud_row = adw::ComboRow::builder()
        .title("Baud Rate")
        .model(&baud_model)
        .build();

    {
        let tx_c = tx.clone();
        let shared_c = Arc::clone(&shared);
        let cache = Rc::clone(&ports_cache);
        let dd = port_dropdown.clone();
        let baud_r = baud_row.clone();
        serial_connect_btn.connect_clicked(move |_| {
            let is_conn = shared_c.lock().unwrap().serial_connected;
            if is_conn {
                let _ = tx_c.send(BackendCommand::DisconnectSerial);
                return;
            }
            let idx = dd.selected() as usize;
            let Some(info) = cache.borrow().get(idx).cloned() else {
                return;
            };
            let baud = match baud_r.selected() {
                1 => 230400,
                2 => 460800,
                3 => 921600,
                _ => 115200,
            };
            let _ = tx_c.send(BackendCommand::ConnectSerial {
                port: info.port_name,
                baud_rate: baud,
            });
        });
    }

    serial_group.add(&port_row);
    serial_group.add(&baud_row);
    container.append(&serial_group);

    // 2. Bluetooth Low Energy section
    let ble_group = adw::PreferencesGroup::builder()
        .title("Bluetooth Low Energy (BlueZ BLE)")
        .description("Quét và kết nối không dây tới \"Llano Smart Fan\"")
        .build();

    let scan_ble_btn = gtk4::Button::with_label("Quét thiết bị BLE (5s)");
    scan_ble_btn.set_valign(gtk4::Align::Center);
    {
        let tx_c = tx.clone();
        scan_ble_btn.connect_clicked(move |_| {
            let _ = tx_c.send(BackendCommand::ScanBle);
        });
    }

    let ble_disconnect_btn = gtk4::Button::with_label("Ngắt BLE");
    ble_disconnect_btn.set_valign(gtk4::Align::Center);
    {
        let tx_c = tx.clone();
        ble_disconnect_btn.connect_clicked(move |_| {
            let _ = tx_c.send(BackendCommand::DisconnectBle);
        });
    }

    let ble_action_row = adw::ActionRow::builder()
        .title("Điều khiển quét BLE")
        .build();
    ble_action_row.add_suffix(&scan_ble_btn);
    ble_action_row.add_suffix(&ble_disconnect_btn);
    ble_group.add(&ble_action_row);

    let ble_list = gtk4::ListBox::new();
    ble_list.add_css_class("boxed-list");
    ble_list.set_selection_mode(gtk4::SelectionMode::None);
    ble_group.add(&ble_list);
    container.append(&ble_group);

    // 3. ESP32 Wi-Fi STA & GPIO diagnostics
    let diag_group = adw::PreferencesGroup::builder()
        .title("Wi-Fi & Kiểm tra phần cứng ESP32")
        .build();

    let ssid_entry = gtk4::Entry::builder()
        .placeholder_text("Wi-Fi SSID")
        .valign(gtk4::Align::Center)
        .build();
    let pass_entry = gtk4::PasswordEntry::builder()
        .show_peek_icon(true)
        .valign(gtk4::Align::Center)
        .build();
    let wifi_send_btn = gtk4::Button::with_label("Gửi Wi-Fi");
    wifi_send_btn.set_valign(gtk4::Align::Center);
    let wifi_status_btn = gtk4::Button::with_label("Kiểm tra");
    wifi_status_btn.set_valign(gtk4::Align::Center);

    {
        let tx_c = tx.clone();
        let s_e = ssid_entry.clone();
        let p_e = pass_entry.clone();
        wifi_send_btn.connect_clicked(move |_| {
            let ssid = s_e.text().trim().to_string();
            let pass = p_e.text().to_string();
            if !ssid.is_empty() {
                let _ = tx_c.send(BackendCommand::SendWifiConfig { ssid, pass });
            }
        });
    }
    {
        let tx_c = tx.clone();
        wifi_status_btn.connect_clicked(move |_| {
            let _ = tx_c.send(BackendCommand::RequestWifiStatus);
        });
    }

    let wifi_row = adw::ActionRow::builder()
        .title("Cấu hình Wi-Fi STA cho ESP32")
        .subtitle("Chưa kiểm tra")
        .build();
    wifi_row.add_suffix(&ssid_entry);
    wifi_row.add_suffix(&pass_entry);
    wifi_row.add_suffix(&wifi_send_btn);
    wifi_row.add_suffix(&wifi_status_btn);

    let pin_btn = gtk4::Button::with_label("Đọc trạng thái GPIO / Encoder");
    pin_btn.set_valign(gtk4::Align::Center);
    {
        let tx_c = tx.clone();
        pin_btn.connect_clicked(move |_| {
            let _ = tx_c.send(BackendCommand::RunPinTest);
        });
    }
    let pin_row = adw::ActionRow::builder()
        .title("Kiểm tra nút nhấn & Rotary Encoder")
        .subtitle("Chưa kiểm tra")
        .build();
    pin_row.add_suffix(&pin_btn);

    diag_group.add(&wifi_row);
    diag_group.add(&pin_row);
    container.append(&diag_group);

    // 4. Live Serial Log viewer
    let log_group = adw::PreferencesGroup::builder()
        .title("Nhật ký giao tiếp Serial (200 dòng gần nhất)")
        .build();
    let log_view = gtk4::TextView::builder()
        .editable(false)
        .cursor_visible(false)
        .monospace(true)
        .wrap_mode(gtk4::WrapMode::WordChar)
        .build();
    log_view.add_css_class("serial-log");
    let log_scroll = gtk4::ScrolledWindow::builder()
        .min_content_height(180)
        .child(&log_view)
        .build();
    log_group.add(&log_scroll);
    container.append(&log_group);

    let last_ble_sig = Rc::new(RefCell::new(String::new()));
    let last_log_len = Rc::new(RefCell::new(0usize));

    let scrolled = gtk4::ScrolledWindow::builder()
        .hscrollbar_policy(gtk4::PolicyType::Never)
        .child(&container)
        .build();

    let refresh_fn = Box::new(move |state: &SharedState| {
        if state.serial_connected {
            serial_connect_btn.set_label("Ngắt kết nối");
            serial_connect_btn.remove_css_class("suggested-action");
            serial_connect_btn.add_css_class("destructive-action");
        } else {
            serial_connect_btn.set_label("Kết nối");
            serial_connect_btn.remove_css_class("destructive-action");
            serial_connect_btn.add_css_class("suggested-action");
        }

        scan_ble_btn.set_sensitive(!state.ble_scanning);
        scan_ble_btn.set_label(if state.ble_scanning {
            "Đang quét BLE..."
        } else {
            "Quét thiết bị BLE (5s)"
        });
        ble_disconnect_btn.set_sensitive(state.ble_connected);

        wifi_row.set_subtitle(&state.wifi_status_text);
        pin_row.set_subtitle(&state.pin_test_text);

        let ble_sig = state
            .discovered_ble
            .iter()
            .map(|d| format!("{}:{}", d.address, d.name))
            .collect::<Vec<_>>()
            .join("|");
        if *last_ble_sig.borrow() != ble_sig {
            *last_ble_sig.borrow_mut() = ble_sig;
            while let Some(child) = ble_list.first_child() {
                ble_list.remove(&child);
            }
            for dev in &state.discovered_ble {
                let rssi_str = dev
                    .rssi
                    .map(|r| format!("{r} dBm"))
                    .unwrap_or_else(|| "N/A".to_string());
                let row = adw::ActionRow::builder()
                    .title(&dev.name)
                    .subtitle(&format!("{} | RSSI: {rssi_str}", dev.address))
                    .build();
                let conn_btn = gtk4::Button::with_label("Kết nối");
                conn_btn.set_valign(gtk4::Align::Center);
                let addr = dev.address.clone();
                let tx_b = tx.clone();
                conn_btn.connect_clicked(move |_| {
                    let _ = tx_b.send(BackendCommand::ConnectBle {
                        address: addr.clone(),
                    });
                });
                row.add_suffix(&conn_btn);
                ble_list.append(&row);
            }
        }

        if state.serial_logs.len() != *last_log_len.borrow() {
            *last_log_len.borrow_mut() = state.serial_logs.len();
            let text = state.serial_logs.join("\n");
            log_view.buffer().set_text(&text);
        }
    });

    ConnectionPage {
        widget: scrolled,
        refresh_fn,
    }
}
