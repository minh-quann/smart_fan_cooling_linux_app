use crate::protocol::commands::percent_from_rpm;
use crate::ui::state::{BackendCommand, SharedState};
use gtk4::prelude::*;
use libadwaita as adw;
use libadwaita::prelude::*;
use std::cell::Cell;
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use tokio::sync::mpsc::UnboundedSender;

pub struct DashboardPage {
    pub widget: gtk4::ScrolledWindow,
    refresh_fn: Box<dyn Fn(&SharedState)>,
}

impl DashboardPage {
    pub fn refresh(&self, state: &SharedState) {
        (self.refresh_fn)(state);
    }
}

pub fn build_dashboard_page(
    shared: Arc<Mutex<SharedState>>,
    tx: UnboundedSender<BackendCommand>,
) -> DashboardPage {
    let container = gtk4::Box::new(gtk4::Orientation::Vertical, 18);
    container.set_margin_top(18);
    container.set_margin_bottom(24);
    container.set_margin_start(18);
    container.set_margin_end(18);

    // Hardware telemetry grid (2 columns via FlowBox)
    let flow = gtk4::FlowBox::new();
    flow.set_selection_mode(gtk4::SelectionMode::None);
    flow.set_min_children_per_line(2);
    flow.set_max_children_per_line(3);
    flow.set_column_spacing(12);
    flow.set_row_spacing(12);
    flow.set_homogeneous(true);

    let (cpu_card, cpu_val, cpu_sub) = make_metric_card("CPU", "0.0 °C", "0% | 0.00 GHz");
    let (gpu_card, gpu_val, gpu_sub) = make_metric_card("GPU", "0.0 °C", "0% | 0 W");
    let (esp_card, esp_val, esp_sub) = make_metric_card("Đế tản nhiệt ESP32", "0 RPM", "PWM 0%");
    let (ram_card, ram_val, ram_sub) = make_metric_card("RAM", "0.0 GB", "Tổng 0.0 GB");
    let (storage_card, storage_val, storage_sub) =
        make_metric_card("SSD / Bo mạch", "0.0 °C", "Board 0.0 °C");
    let (laptop_fan_card, laptop_fan_val, laptop_fan_sub) =
        make_metric_card("Quạt Laptop", "0 RPM", "GPU Fan 0 RPM");

    for card in [
        &cpu_card,
        &gpu_card,
        &esp_card,
        &ram_card,
        &storage_card,
        &laptop_fan_card,
    ] {
        flow.insert(card, -1);
    }
    container.append(&flow);

    // Fan control PreferencesGroup
    let fan_group = adw::PreferencesGroup::builder()
        .title("Điều khiển quạt tản nhiệt")
        .description("Chuyển đổi giữa điều khiển thủ công và đường cong tự động theo nhiệt độ")
        .build();

    let guard = Rc::new(Cell::new(false));

    let fan_power_row = adw::SwitchRow::builder()
        .title("Bật quạt (Fan Power)")
        .subtitle("Tắt để đưa tốc độ quạt về 0 RPM")
        .build();

    let auto_mode_row = adw::SwitchRow::builder()
        .title("Tự động theo nhiệt độ (Auto Curve)")
        .subtitle("Tự điều tốc dựa trên nhiệt độ cao nhất giữa CPU và GPU")
        .build();

    let profile_row = adw::ComboRow::builder()
        .title("Hồ sơ đang dùng (Active Profile)")
        .build();

    let initial_profiles: Vec<String> = {
        let s = shared.lock().unwrap();
        s.settings
            .profiles
            .iter()
            .map(|p| p.name.clone())
            .collect()
    };
    let profile_model = gtk4::StringList::new(
        &initial_profiles
            .iter()
            .map(|s| s.as_str())
            .collect::<Vec<_>>(),
    );
    profile_row.set_model(Some(&profile_model));

    // Manual RPM slider row
    let rpm_adj = gtk4::Adjustment::new(1400.0, 500.0, 2800.0, 100.0, 200.0, 0.0);
    let rpm_scale = gtk4::Scale::new(gtk4::Orientation::Horizontal, Some(&rpm_adj));
    rpm_scale.set_hexpand(true);
    rpm_scale.set_draw_value(false);
    rpm_scale.set_size_request(220, -1);

    let rpm_value_label = gtk4::Label::new(Some("1400 RPM (50%)"));
    rpm_value_label.add_css_class("numeric");
    rpm_value_label.set_width_chars(16);

    let rpm_box = gtk4::Box::new(gtk4::Orientation::Horizontal, 10);
    rpm_box.set_valign(gtk4::Align::Center);
    rpm_box.append(&rpm_scale);
    rpm_box.append(&rpm_value_label);

    let rpm_row = adw::ActionRow::builder()
        .title("Tốc độ mục tiêu (RPM / PWM)")
        .subtitle("Kéo thanh trượt để chuyển sang chế độ thủ công")
        .build();
    rpm_row.add_suffix(&rpm_box);

    // Quick RPM presets
    let preset_box = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
    preset_box.set_valign(gtk4::Align::Center);
    for (label, rpm) in [
        ("Tắt", 0u16),
        ("800", 800),
        ("1400", 1400),
        ("2000", 2000),
        ("2800", 2800),
    ] {
        let btn = gtk4::Button::with_label(label);
        btn.add_css_class("pill");
        let tx_c = tx.clone();
        btn.connect_clicked(move |_| {
            if rpm == 0 {
                let _ = tx_c.send(BackendCommand::SetFanOn(false));
            } else {
                let _ = tx_c.send(BackendCommand::SetManualRpm(rpm));
            }
        });
        preset_box.append(&btn);
    }

    let preset_row = adw::ActionRow::builder()
        .title("Mức tốc độ nhanh")
        .build();
    preset_row.add_suffix(&preset_box);

    fan_group.add(&fan_power_row);
    fan_group.add(&auto_mode_row);
    fan_group.add(&profile_row);
    fan_group.add(&rpm_row);
    fan_group.add(&preset_row);
    container.append(&fan_group);

    // Wire signals with programmatic-update guard
    {
        let g = Rc::clone(&guard);
        let tx_c = tx.clone();
        fan_power_row.connect_active_notify(move |row| {
            if g.get() {
                return;
            }
            let _ = tx_c.send(BackendCommand::SetFanOn(row.is_active()));
        });
    }
    {
        let g = Rc::clone(&guard);
        let tx_c = tx.clone();
        auto_mode_row.connect_active_notify(move |row| {
            if g.get() {
                return;
            }
            let _ = tx_c.send(BackendCommand::SetAutoMode(row.is_active()));
        });
    }
    {
        let g = Rc::clone(&guard);
        let tx_c = tx.clone();
        let shared_c = Arc::clone(&shared);
        profile_row.connect_selected_notify(move |row| {
            if g.get() {
                return;
            }
            let idx = row.selected() as usize;
            let id_opt = shared_c
                .lock()
                .unwrap()
                .settings
                .profiles
                .get(idx)
                .map(|p| p.id.clone());
            if let Some(id) = id_opt {
                let _ = tx_c.send(BackendCommand::SelectProfile(id));
            }
        });
    }
    {
        let g = Rc::clone(&guard);
        let tx_c = tx.clone();
        let lbl = rpm_value_label.clone();
        rpm_scale.connect_value_changed(move |scale| {
            let rpm = ((scale.value() / 100.0).round() as u16) * 100;
            let rpm = rpm.clamp(500, 2800);
            let pct = percent_from_rpm(rpm);
            lbl.set_text(&format!("{rpm} RPM ({pct}%)"));
            if g.get() {
                return;
            }
            let _ = tx_c.send(BackendCommand::SetManualRpm(rpm));
        });
    }

    let scrolled = gtk4::ScrolledWindow::builder()
        .hscrollbar_policy(gtk4::PolicyType::Never)
        .child(&container)
        .build();

    let guard_r = Rc::clone(&guard);
    let refresh_fn = Box::new(move |state: &SharedState| {
        let t = &state.telemetry;
        cpu_val.set_text(&format!("{:.1} °C", t.cpu_temp));
        cpu_sub.set_text(&format!(
            "{:.0}% | {:.2} GHz | {:.1} W",
            t.cpu_usage, t.cpu_clock_ghz, t.cpu_power_w
        ));

        gpu_val.set_text(&format!("{:.1} °C", t.gpu_temp));
        gpu_sub.set_text(&format!(
            "{:.0}% | {:.0} W | {:.1}/{:.1} GB",
            t.gpu_usage, t.gpu_power_w, t.gpu_vram_used_gb, t.gpu_vram_total_gb
        ));

        esp_val.set_text(&format!("{} RPM", state.esp_rpm));
        esp_sub.set_text(&format!(
            "PWM {}% | Mục tiêu {} RPM",
            state.esp_fan_pct, state.esp_target_rpm
        ));

        ram_val.set_text(&format!("{:.1} GB", t.ram_used_gb));
        ram_sub.set_text(&format!("Tổng {:.1} GB", t.ram_total_gb));

        storage_val.set_text(&format!("{:.1} °C", t.ssd_temp));
        storage_sub.set_text(&format!("Bo mạch {:.1} °C", t.board_temp));

        laptop_fan_val.set_text(&format!("{} RPM", t.cpu_fan_rpm));
        laptop_fan_sub.set_text(&format!("GPU Fan {} RPM", t.gpu_fan_rpm));

        guard_r.set(true);
        let active = state.settings.active_profile();
        fan_power_row.set_active(active.fan_on);
        auto_mode_row.set_active(active.is_auto_mode);
        rpm_row.set_sensitive(active.fan_on);

        let target_rpm = if active.is_auto_mode {
            state.esp_target_rpm.clamp(500, 2800)
        } else {
            active.target_rpm.clamp(500, 2800)
        };
        rpm_adj.set_value(target_rpm as f64);
        let pct = percent_from_rpm(target_rpm);
        rpm_value_label.set_text(&format!("{target_rpm} RPM ({pct}%)"));

        if let Some(idx) = state
            .settings
            .profiles
            .iter()
            .position(|p| p.id == state.settings.active_profile_id)
        {
            if profile_row.selected() != idx as u32 {
                profile_row.set_selected(idx as u32);
            }
        }
        guard_r.set(false);
    });

    DashboardPage {
        widget: scrolled,
        refresh_fn,
    }
}

fn make_metric_card(title: &str, value: &str, subtitle: &str) -> (gtk4::Box, gtk4::Label, gtk4::Label) {
    let card = gtk4::Box::new(gtk4::Orientation::Vertical, 6);
    card.add_css_class("card");
    card.set_margin_top(2);
    card.set_margin_bottom(2);
    card.set_margin_start(2);
    card.set_margin_end(2);

    let inner = gtk4::Box::new(gtk4::Orientation::Vertical, 4);
    inner.set_margin_top(12);
    inner.set_margin_bottom(12);
    inner.set_margin_start(14);
    inner.set_margin_end(14);

    let title_lbl = gtk4::Label::new(Some(title));
    title_lbl.set_halign(gtk4::Align::Start);
    title_lbl.add_css_class("dim-label");

    let val_lbl = gtk4::Label::new(Some(value));
    val_lbl.set_halign(gtk4::Align::Start);
    val_lbl.add_css_class("metric-value");

    let sub_lbl = gtk4::Label::new(Some(subtitle));
    sub_lbl.set_halign(gtk4::Align::Start);
    sub_lbl.add_css_class("metric-sub");

    inner.append(&title_lbl);
    inner.append(&val_lbl);
    inner.append(&sub_lbl);
    card.append(&inner);

    (card, val_lbl, sub_lbl)
}
