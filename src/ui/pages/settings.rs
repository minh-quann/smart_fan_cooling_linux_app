use crate::config::settings::AppSettings;
use crate::ui::state::{BackendCommand, SharedState};
use gtk4::prelude::*;
use libadwaita as adw;
use libadwaita::prelude::*;
use std::cell::Cell;
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use tokio::sync::mpsc::UnboundedSender;

pub struct SettingsPage {
    pub widget: gtk4::ScrolledWindow,
    refresh_fn: Box<dyn Fn(&SharedState)>,
}

impl SettingsPage {
    pub fn refresh(&self, state: &SharedState) {
        (self.refresh_fn)(state);
    }
}

pub fn build_settings_page(
    shared: Arc<Mutex<SharedState>>,
    tx: UnboundedSender<BackendCommand>,
) -> SettingsPage {
    let container = gtk4::Box::new(gtk4::Orientation::Vertical, 18);
    container.set_margin_top(18);
    container.set_margin_bottom(24);
    container.set_margin_start(18);
    container.set_margin_end(18);

    let guard = Rc::new(Cell::new(false));

    let sys_group = adw::PreferencesGroup::builder()
        .title("Hệ thống & Khởi động")
        .build();

    let autostart_row = adw::SwitchRow::builder()
        .title("Khởi động cùng Linux (~/.config/autostart)")
        .build();
    let start_in_tray_row = adw::SwitchRow::builder()
        .title("Khởi động vào System Tray")
        .subtitle("Áp dụng từ lần mở ứng dụng tiếp theo")
        .build();
    let tray_row = adw::SwitchRow::builder()
        .title("Thu nhỏ xuống System Tray khi đóng cửa sổ")
        .build();
    let auto_serial_row = adw::SwitchRow::builder()
        .title("Tự động kết nối USB Serial khi mở ứng dụng")
        .build();

    let interval_adj = gtk4::Adjustment::new(1000.0, 500.0, 3000.0, 250.0, 500.0, 0.0);
    let interval_spin = gtk4::SpinButton::new(Some(&interval_adj), 250.0, 0);
    interval_spin.set_valign(gtk4::Align::Center);
    let interval_row = adw::ActionRow::builder()
        .title("Chu kỳ đọc cảm biến (ms)")
        .subtitle("500 ms đến 3000 ms")
        .build();
    interval_row.add_suffix(&interval_spin);

    sys_group.add(&autostart_row);
    sys_group.add(&start_in_tray_row);
    sys_group.add(&tray_row);
    sys_group.add(&auto_serial_row);
    sys_group.add(&interval_row);
    container.append(&sys_group);

    let sensor_group = adw::PreferencesGroup::builder()
        .title("Cảm biến được theo dõi")
        .description("Tắt các nhóm cảm biến không dùng để giảm tối đa tải CPU")
        .build();

    let cpu_sw = adw::SwitchRow::builder().title("CPU (CoreTemp / k10temp / RAPL)").build();
    let gpu_sw = adw::SwitchRow::builder().title("GPU (NVIDIA NVML / amdgpu)").build();
    let ram_sw = adw::SwitchRow::builder().title("RAM (/proc/meminfo)").build();
    let ssd_sw = adw::SwitchRow::builder().title("Ổ cứng NVMe SSD").build();
    let board_sw = adw::SwitchRow::builder().title("Bo mạch chủ (acpitz)").build();
    let fan_sw = adw::SwitchRow::builder().title("Quạt tích hợp Laptop (asus / thinkpad)").build();

    for sw in [&cpu_sw, &gpu_sw, &ram_sw, &ssd_sw, &board_sw, &fan_sw] {
        sensor_group.add(sw);
    }
    container.append(&sensor_group);

    let path_group = adw::PreferencesGroup::builder()
        .title("Tệp cấu hình")
        .build();
    let path_row = adw::ActionRow::builder()
        .title("Đường dẫn lưu cài đặt JSON")
        .subtitle(&*AppSettings::config_path().to_string_lossy())
        .build();
    path_group.add(&path_row);
    container.append(&path_group);

    let emit_update = {
        let g = Rc::clone(&guard);
        let shared_c = Arc::clone(&shared);
        let tx_c = tx.clone();
        let autostart_r = autostart_row.clone();
        let start_in_tray_r = start_in_tray_row.clone();
        let tray_r = tray_row.clone();
        let auto_ser_r = auto_serial_row.clone();
        let int_s = interval_spin.clone();
        let cpu_r = cpu_sw.clone();
        let gpu_r = gpu_sw.clone();
        let ram_r = ram_sw.clone();
        let ssd_r = ssd_sw.clone();
        let board_r = board_sw.clone();
        let fan_r = fan_sw.clone();

        Rc::new(move || {
            if g.get() {
                return;
            }
            let mut settings = shared_c.lock().unwrap().settings.clone();
            settings.start_with_linux = autostart_r.is_active();
            settings.start_in_tray = start_in_tray_r.is_active();
            settings.minimize_to_tray = tray_r.is_active();
            settings.auto_connect_serial = auto_ser_r.is_active();
            settings.refresh_interval_ms = (int_s.value() as u64).clamp(500, 3000);
            settings.enable_cpu = cpu_r.is_active();
            settings.enable_gpu = gpu_r.is_active();
            settings.enable_ram = ram_r.is_active();
            settings.enable_storage = ssd_r.is_active();
            settings.enable_board = board_r.is_active();
            settings.enable_laptop_fans = fan_r.is_active();
            let _ = tx_c.send(BackendCommand::UpdateSettings(settings));
        })
    };

    for sw in [
        &autostart_row,
        &start_in_tray_row,
        &tray_row,
        &auto_serial_row,
        &cpu_sw,
        &gpu_sw,
        &ram_sw,
        &ssd_sw,
        &board_sw,
        &fan_sw,
    ] {
        let emit = Rc::clone(&emit_update);
        sw.connect_active_notify(move |_| emit());
    }
    {
        let emit = Rc::clone(&emit_update);
        interval_spin.connect_value_changed(move |_| emit());
    }

    let scrolled = gtk4::ScrolledWindow::builder()
        .hscrollbar_policy(gtk4::PolicyType::Never)
        .child(&container)
        .build();

    let refresh_fn = Box::new(move |state: &SharedState| {
        guard.set(true);
        let s = &state.settings;
        autostart_row.set_active(s.start_with_linux);
        start_in_tray_row.set_active(s.start_in_tray);
        tray_row.set_active(s.minimize_to_tray);
        auto_serial_row.set_active(s.auto_connect_serial);
        interval_adj.set_value(s.refresh_interval_ms as f64);
        cpu_sw.set_active(s.enable_cpu);
        gpu_sw.set_active(s.enable_gpu);
        ram_sw.set_active(s.enable_ram);
        ssd_sw.set_active(s.enable_storage);
        board_sw.set_active(s.enable_board);
        fan_sw.set_active(s.enable_laptop_fans);
        guard.set(false);
    });

    SettingsPage {
        widget: scrolled,
        refresh_fn,
    }
}
