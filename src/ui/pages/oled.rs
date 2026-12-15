use crate::config::settings::OledLayoutConfig;
use crate::hardware::sensors::TelemetrySnapshot;
use crate::protocol::commands::OLED_WIDGET_NAMES;
use crate::ui::state::{BackendCommand, SharedState};
use gtk4::cairo;
use gtk4::prelude::*;
use libadwaita as adw;
use libadwaita::prelude::*;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use tokio::sync::mpsc::UnboundedSender;

pub struct OledPage {
    pub widget: gtk4::ScrolledWindow,
    refresh_fn: Box<dyn Fn(&SharedState)>,
}

impl OledPage {
    pub fn refresh(&self, state: &SharedState) {
        (self.refresh_fn)(state);
    }
}

pub fn build_oled_page(
    shared: Arc<Mutex<SharedState>>,
    tx: UnboundedSender<BackendCommand>,
) -> OledPage {
    let container = gtk4::Box::new(gtk4::Orientation::Vertical, 18);
    container.set_margin_top(18);
    container.set_margin_bottom(24);
    container.set_margin_start(18);
    container.set_margin_end(18);

    let guard = Rc::new(Cell::new(false));
    let selected_disp = Rc::new(Cell::new(1u8));
    let local_cfg: Rc<RefCell<OledLayoutConfig>> = Rc::new(RefCell::new(
        shared.lock().unwrap().settings.oled_display_1.clone(),
    ));
    let snap_preview: Rc<RefCell<TelemetrySnapshot>> =
        Rc::new(RefCell::new(TelemetrySnapshot::default()));
    let preview_rpm = Rc::new(Cell::new(1400u16));
    let preview_pwm = Rc::new(Cell::new(50u8));

    // Display selector
    let disp_group = adw::PreferencesGroup::builder()
        .title("Cấu hình màn hình OLED trên ESP32-S3")
        .description("Chọn màn hình OLED 1 (1.3\" SH1106) hoặc OLED 2 (0.96\" SSD1306)")
        .build();

    let disp_model = gtk4::StringList::new(&[
        "OLED 1 - Màn hình chính 1.3\" (SH1106)",
        "OLED 2 - Màn hình phụ 0.96\" (SSD1306)",
    ]);
    let disp_row = adw::ComboRow::builder()
        .title("Màn hình đang chỉnh")
        .model(&disp_model)
        .build();
    disp_group.add(&disp_row);
    container.append(&disp_group);

    // Live 128x64 monochrome preview (3x scale = 384x192)
    let preview_card = gtk4::Box::new(gtk4::Orientation::Vertical, 8);
    preview_card.add_css_class("card");
    preview_card.set_halign(gtk4::Align::Center);
    preview_card.set_margin_top(4);

    let preview_area = gtk4::DrawingArea::new();
    preview_area.set_content_width(384);
    preview_area.set_content_height(192);
    {
        let cfg_ref = Rc::clone(&local_cfg);
        let snap_ref = Rc::clone(&snap_preview);
        let rpm_ref = Rc::clone(&preview_rpm);
        let pwm_ref = Rc::clone(&preview_pwm);
        preview_area.set_draw_func(move |_, cr, width, height| {
            let w = width as f64;
            let h = height as f64;
            let cfg = cfg_ref.borrow();
            let snap = snap_ref.borrow();
            let rpm = rpm_ref.get();
            let pwm = pwm_ref.get();

            // Monochrome OLED background
            cr.set_source_rgb(0.02, 0.03, 0.04);
            let _ = cr.paint();

            // Subtle OLED bezel border
            cr.set_source_rgb(0.18, 0.24, 0.30);
            cr.set_line_width(2.0);
            cr.rectangle(1.0, 1.0, w - 2.0, h - 2.0);
            let _ = cr.stroke();

            // Render rows using crisp cyan-white OLED phosphor tint
            cr.set_source_rgb(0.78, 0.96, 1.0);
            cr.select_font_face("monospace", cairo::FontSlant::Normal, cairo::FontWeight::Bold);
            cr.set_font_size(14.0);

            let row_count = cfg.row_count.clamp(2, 4) as usize;
            let bar_reserved = if cfg.pwm_bar { 22.0 } else { 6.0 };
            let usable_h = h - 16.0 - bar_reserved;
            let step_y = usable_h / row_count as f64;

            for i in 0..row_count {
                let text = format_widget_preview(
                    cfg.rows[i],
                    &cfg.custom_title,
                    &snap,
                    rpm,
                    pwm,
                );
                let y = 14.0 + step_y * (i as f64 + 0.65);
                cr.move_to(14.0, y);
                let _ = cr.show_text(&text);

                if i == 0 && cfg.top_div {
                    let div_y = 14.0 + step_y;
                    cr.set_line_width(1.0);
                    cr.move_to(10.0, div_y);
                    cr.line_to(w - 10.0, div_y);
                    let _ = cr.stroke();
                }
                if i + 2 == row_count && cfg.bot_div {
                    let div_y = 14.0 + step_y * (i as f64 + 1.0);
                    cr.set_line_width(1.0);
                    cr.move_to(10.0, div_y);
                    cr.line_to(w - 10.0, div_y);
                    let _ = cr.stroke();
                }
            }

            if cfg.pwm_bar {
                let bx = 14.0;
                let by = h - 18.0;
                let bw = w - 28.0;
                let bh = 10.0;
                cr.set_line_width(1.5);
                cr.rectangle(bx, by, bw, bh);
                let _ = cr.stroke();
                cr.rectangle(bx + 2.0, by + 2.0, (bw - 4.0) * (pwm as f64 / 100.0), bh - 4.0);
                let _ = cr.fill();
            }
        });
    }
    preview_card.append(&preview_area);
    container.append(&preview_card);

    // Layout configuration controls
    let cfg_group = adw::PreferencesGroup::builder()
        .title("Bố cục hiển thị (NVS Layout)")
        .build();

    let row_count_adj = gtk4::Adjustment::new(4.0, 2.0, 4.0, 1.0, 1.0, 0.0);
    let row_count_spin = gtk4::SpinButton::new(Some(&row_count_adj), 1.0, 0);
    row_count_spin.set_valign(gtk4::Align::Center);
    let row_count_row = adw::ActionRow::builder()
        .title("Số dòng hiển thị (2 - 4 dòng)")
        .build();
    row_count_row.add_suffix(&row_count_spin);
    cfg_group.add(&row_count_row);

    let title_entry = gtk4::Entry::builder()
        .max_length(23)
        .text(&local_cfg.borrow().custom_title)
        .valign(gtk4::Align::Center)
        .build();
    let title_row = adw::ActionRow::builder()
        .title("Tiêu đề tùy chỉnh (Header Title)")
        .subtitle("Tối đa 23 ký tự ASCII")
        .build();
    title_row.add_suffix(&title_entry);
    cfg_group.add(&title_row);

    let mut row_combos = Vec::with_capacity(4);
    for idx in 0..4 {
        let model = gtk4::StringList::new(&OLED_WIDGET_NAMES);
        let combo = adw::ComboRow::builder()
            .title(format!("Nội dung dòng {}", idx + 1))
            .model(&model)
            .build();
        combo.set_selected(local_cfg.borrow().rows[idx] as u32);
        cfg_group.add(&combo);
        row_combos.push(combo);
    }

    let top_div_row = adw::SwitchRow::builder()
        .title("Đường kẻ ngăn trên (Top Divider)")
        .active(local_cfg.borrow().top_div)
        .build();
    let bot_div_row = adw::SwitchRow::builder()
        .title("Đường kẻ ngăn dưới (Bottom Divider)")
        .active(local_cfg.borrow().bot_div)
        .build();
    let pwm_bar_row = adw::SwitchRow::builder()
        .title("Thanh PWM ở đáy màn hình")
        .active(local_cfg.borrow().pwm_bar)
        .build();
    cfg_group.add(&top_div_row);
    cfg_group.add(&bot_div_row);
    cfg_group.add(&pwm_bar_row);
    container.append(&cfg_group);

    // Apply / Reset actions
    let btn_box = gtk4::Box::new(gtk4::Orientation::Horizontal, 10);
    btn_box.set_halign(gtk4::Align::End);
    let reset_btn = gtk4::Button::with_label("Khôi phục mặc định");
    let apply_btn = gtk4::Button::with_label("Áp dụng lên ESP32");
    apply_btn.add_css_class("suggested-action");
    btn_box.append(&reset_btn);
    btn_box.append(&apply_btn);
    container.append(&btn_box);

    // Wire UI -> local_cfg + preview redraw
    let sync_ui_to_cfg = {
        let cfg_ref = Rc::clone(&local_cfg);
        let area = preview_area.clone();
        let row_combos_c = row_combos.clone();
        let row_spin_c = row_count_spin.clone();
        let title_c = title_entry.clone();
        let top_c = top_div_row.clone();
        let bot_c = bot_div_row.clone();
        let pwm_c = pwm_bar_row.clone();
        Rc::new(move || {
            let mut c = cfg_ref.borrow_mut();
            c.row_count = row_spin_c.value() as u8;
            c.custom_title = title_c.text().chars().take(23).collect();
            for i in 0..4 {
                c.rows[i] = row_combos_c[i].selected().min(8) as u8;
                row_combos_c[i].set_visible(i < c.row_count as usize);
            }
            c.top_div = top_c.is_active();
            c.bot_div = bot_c.is_active();
            c.pwm_bar = pwm_c.is_active();
            area.queue_draw();
        })
    };

    let populate_from_cfg = {
        let g = Rc::clone(&guard);
        let cfg_ref = Rc::clone(&local_cfg);
        let area = preview_area.clone();
        let row_combos_c = row_combos.clone();
        let row_adj_c = row_count_adj.clone();
        let title_c = title_entry.clone();
        let top_c = top_div_row.clone();
        let bot_c = bot_div_row.clone();
        let pwm_c = pwm_bar_row.clone();
        Rc::new(move || {
            g.set(true);
            let c = cfg_ref.borrow().clone();
            row_adj_c.set_value(c.row_count as f64);
            title_c.set_text(&c.custom_title);
            for i in 0..4 {
                row_combos_c[i].set_selected(c.rows[i].min(8) as u32);
                row_combos_c[i].set_visible(i < c.row_count as usize);
            }
            top_c.set_active(c.top_div);
            bot_c.set_active(c.bot_div);
            pwm_c.set_active(c.pwm_bar);
            area.queue_draw();
            g.set(false);
        })
    };

    {
        let g = Rc::clone(&guard);
        let disp_ref = Rc::clone(&selected_disp);
        let cfg_ref = Rc::clone(&local_cfg);
        let shared_c = Arc::clone(&shared);
        let pop = Rc::clone(&populate_from_cfg);
        disp_row.connect_selected_notify(move |row| {
            if g.get() {
                return;
            }
            let disp = if row.selected() == 0 { 1 } else { 2 };
            disp_ref.set(disp);
            let s = shared_c.lock().unwrap();
            *cfg_ref.borrow_mut() = if disp == 1 {
                s.settings.oled_display_1.clone()
            } else {
                s.settings.oled_display_2.clone()
            };
            drop(s);
            pop();
        });
    }

    {
        let g = Rc::clone(&guard);
        let sync = Rc::clone(&sync_ui_to_cfg);
        row_count_spin.connect_value_changed(move |_| {
            if !g.get() {
                sync();
            }
        });
    }
    {
        let g = Rc::clone(&guard);
        let sync = Rc::clone(&sync_ui_to_cfg);
        title_entry.connect_changed(move |_| {
            if !g.get() {
                sync();
            }
        });
    }
    for combo in &row_combos {
        let g = Rc::clone(&guard);
        let sync = Rc::clone(&sync_ui_to_cfg);
        combo.connect_selected_notify(move |_| {
            if !g.get() {
                sync();
            }
        });
    }
    for sw in [&top_div_row, &bot_div_row, &pwm_bar_row] {
        let g = Rc::clone(&guard);
        let sync = Rc::clone(&sync_ui_to_cfg);
        sw.connect_active_notify(move |_| {
            if !g.get() {
                sync();
            }
        });
    }

    {
        let tx_c = tx.clone();
        let disp_ref = Rc::clone(&selected_disp);
        let cfg_ref = Rc::clone(&local_cfg);
        apply_btn.connect_clicked(move |_| {
            let _ = tx_c.send(BackendCommand::ApplyOledConfig {
                disp: disp_ref.get(),
                config: cfg_ref.borrow().clone(),
            });
        });
    }
    {
        let tx_c = tx.clone();
        let disp_ref = Rc::clone(&selected_disp);
        let cfg_ref = Rc::clone(&local_cfg);
        let pop = Rc::clone(&populate_from_cfg);
        reset_btn.connect_clicked(move |_| {
            let disp = disp_ref.get();
            *cfg_ref.borrow_mut() = OledLayoutConfig::default();
            pop();
            let _ = tx_c.send(BackendCommand::ResetOledConfig { disp });
        });
    }

    let scrolled = gtk4::ScrolledWindow::builder()
        .hscrollbar_policy(gtk4::PolicyType::Never)
        .child(&container)
        .build();

    let refresh_fn = Box::new(move |state: &SharedState| {
        *snap_preview.borrow_mut() = state.telemetry.clone();
        preview_rpm.set(state.esp_rpm);
        preview_pwm.set(state.esp_fan_pct);
        preview_area.queue_draw();
    });

    OledPage {
        widget: scrolled,
        refresh_fn,
    }
}

fn format_widget_preview(
    widget_id: u8,
    custom_title: &str,
    snap: &TelemetrySnapshot,
    rpm: u16,
    pwm: u8,
) -> String {
    match widget_id {
        0 => custom_title.to_string(),
        1 => format!("CPU: {:.0}C | {:.0}%", snap.cpu_temp, snap.cpu_usage),
        2 => format!("GPU: {:.0}C | {:.0}%", snap.gpu_temp, snap.gpu_usage),
        3 => format!("{rpm} RPM | PWM: {pwm}%"),
        4 => format!("PWM: {pwm}%"),
        5 => format!("RAM: {:.1}/{:.1}GB", snap.ram_used_gb, snap.ram_total_gb),
        6 => format!("PWR: {:.0}W / {:.0}W", snap.cpu_power_w, snap.gpu_power_w),
        7 => format!("CLK: {:.1}G / {:.0}M", snap.cpu_clock_ghz, snap.gpu_clock_mhz),
        8 => format!("TIME: {}", snap.timestamp_hhmm),
        _ => "UNKNOWN".to_string(),
    }
}
