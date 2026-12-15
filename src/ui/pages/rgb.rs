use crate::protocol::commands::LED_MODE_NAMES;
use crate::ui::state::{BackendCommand, SharedState};
use gtk4::gdk;
use gtk4::prelude::*;
use libadwaita as adw;
use libadwaita::prelude::*;
use std::cell::Cell;
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use tokio::sync::mpsc::UnboundedSender;

pub struct RgbPage {
    pub widget: gtk4::ScrolledWindow,
    refresh_fn: Box<dyn Fn(&SharedState)>,
}

impl RgbPage {
    pub fn refresh(&self, state: &SharedState) {
        (self.refresh_fn)(state);
    }
}

pub fn build_rgb_page(
    shared: Arc<Mutex<SharedState>>,
    tx: UnboundedSender<BackendCommand>,
) -> RgbPage {
    let container = gtk4::Box::new(gtk4::Orientation::Vertical, 18);
    container.set_margin_top(18);
    container.set_margin_bottom(24);
    container.set_margin_start(18);
    container.set_margin_end(18);

    let guard = Rc::new(Cell::new(false));

    let group = adw::PreferencesGroup::builder()
        .title("Điều khiển LED ARGB (64 LEDs WS2812B)")
        .description("Tùy chỉnh hiệu ứng ánh sáng, màu sắc, độ sáng và tốc độ trên đế tản nhiệt")
        .build();

    let led_switch_row = adw::SwitchRow::builder()
        .title("Bật dải LED ARGB")
        .subtitle("Tắt để đưa LED về chế độ nghỉ (Off)")
        .build();

    let mode_model = gtk4::StringList::new(&LED_MODE_NAMES);
    let mode_row = adw::ComboRow::builder()
        .title("Hiệu ứng LED (Firmware Modes)")
        .model(&mode_model)
        .build();

    // Color picker dialog button + quick swatches
    let color_dialog = gtk4::ColorDialog::new();
    color_dialog.set_with_alpha(false);
    let color_btn = gtk4::ColorDialogButton::new(Some(color_dialog));
    color_btn.set_valign(gtk4::Align::Center);

    let swatch_box = gtk4::Box::new(gtk4::Orientation::Horizontal, 6);
    swatch_box.set_valign(gtk4::Align::Center);
    for (label, r, g, b) in [
        ("Cyan", 0u8, 188u8, 212u8),
        ("Đỏ", 244, 67, 54),
        ("Xanh lá", 76, 175, 80),
        ("Tím", 156, 39, 176),
        ("Cam", 255, 152, 0),
        ("Trắng", 255, 255, 255),
    ] {
        let btn = gtk4::Button::with_label(label);
        btn.add_css_class("pill");
        let tx_c = tx.clone();
        btn.connect_clicked(move |_| {
            let _ = tx_c.send(BackendCommand::SetLedColor(r, g, b));
        });
        swatch_box.append(&btn);
    }
    swatch_box.append(&color_btn);

    let color_row = adw::ActionRow::builder()
        .title("Màu chủ đạo (RGB)")
        .build();
    color_row.add_suffix(&swatch_box);

    // Brightness slider (0..=255)
    let bright_adj = gtk4::Adjustment::new(180.0, 0.0, 255.0, 5.0, 25.0, 0.0);
    let bright_scale = gtk4::Scale::new(gtk4::Orientation::Horizontal, Some(&bright_adj));
    bright_scale.set_size_request(200, -1);
    bright_scale.set_draw_value(true);
    bright_scale.set_digits(0);

    let bright_row = adw::ActionRow::builder()
        .title("Độ sáng (Brightness)")
        .build();
    bright_row.add_suffix(&bright_scale);

    // Speed slider (0..=100)
    let speed_adj = gtk4::Adjustment::new(50.0, 0.0, 100.0, 5.0, 15.0, 0.0);
    let speed_scale = gtk4::Scale::new(gtk4::Orientation::Horizontal, Some(&speed_adj));
    speed_scale.set_size_request(200, -1);
    speed_scale.set_draw_value(true);
    speed_scale.set_digits(0);

    let speed_row = adw::ActionRow::builder()
        .title("Tốc độ hiệu ứng (Speed)")
        .build();
    speed_row.add_suffix(&speed_scale);

    let reverse_row = adw::SwitchRow::builder()
        .title("Đảo chiều hiệu ứng (Reverse Direction)")
        .build();

    let rainbow_adj = gtk4::Adjustment::new(0.0, 0.0, 16.0, 1.0, 2.0, 0.0);
    let rainbow_spin = gtk4::SpinButton::new(Some(&rainbow_adj), 1.0, 0);
    rainbow_spin.set_valign(gtk4::Align::Center);
    let rainbow_row = adw::ActionRow::builder()
        .title("Số màu Rainbow (0 = mặc định)")
        .build();
    rainbow_row.add_suffix(&rainbow_spin);

    let led_count_adj = gtk4::Adjustment::new(64.0, 1.0, 256.0, 1.0, 8.0, 0.0);
    let led_count_spin = gtk4::SpinButton::new(Some(&led_count_adj), 1.0, 0);
    led_count_spin.set_valign(gtk4::Align::Center);
    let led_count_row = adw::ActionRow::builder()
        .title("Số bóng LED trên dải (NUM_LEDS)")
        .build();
    led_count_row.add_suffix(&led_count_spin);

    group.add(&led_switch_row);
    group.add(&mode_row);
    group.add(&color_row);
    group.add(&bright_row);
    group.add(&speed_row);
    group.add(&reverse_row);
    group.add(&rainbow_row);
    group.add(&led_count_row);
    container.append(&group);

    // Signal handlers
    {
        let g = Rc::clone(&guard);
        let tx_c = tx.clone();
        led_switch_row.connect_active_notify(move |row| {
            if g.get() {
                return;
            }
            let _ = tx_c.send(BackendCommand::SetLedOn(row.is_active()));
        });
    }
    {
        let g = Rc::clone(&guard);
        let tx_c = tx.clone();
        mode_row.connect_selected_notify(move |row| {
            if g.get() {
                return;
            }
            let _ = tx_c.send(BackendCommand::SetLedMode(row.selected().min(15) as u8));
        });
    }
    {
        let g = Rc::clone(&guard);
        let tx_c = tx.clone();
        color_btn.connect_rgba_notify(move |btn| {
            if g.get() {
                return;
            }
            let rgba = btn.rgba();
            let r = (rgba.red() * 255.0).round().clamp(0.0, 255.0) as u8;
            let g_c = (rgba.green() * 255.0).round().clamp(0.0, 255.0) as u8;
            let b = (rgba.blue() * 255.0).round().clamp(0.0, 255.0) as u8;
            let _ = tx_c.send(BackendCommand::SetLedColor(r, g_c, b));
        });
    }
    {
        let g = Rc::clone(&guard);
        let tx_c = tx.clone();
        bright_scale.connect_value_changed(move |scale| {
            if g.get() {
                return;
            }
            let _ = tx_c.send(BackendCommand::SetLedBrightness(
                scale.value().round().clamp(0.0, 255.0) as u8,
            ));
        });
    }
    {
        let g = Rc::clone(&guard);
        let tx_c = tx.clone();
        speed_scale.connect_value_changed(move |scale| {
            if g.get() {
                return;
            }
            let _ = tx_c.send(BackendCommand::SetLedSpeed(
                scale.value().round().clamp(0.0, 100.0) as u8,
            ));
        });
    }
    {
        let g = Rc::clone(&guard);
        let tx_c = tx.clone();
        reverse_row.connect_active_notify(move |row| {
            if g.get() {
                return;
            }
            let _ = tx_c.send(BackendCommand::SetLedReverse(row.is_active()));
        });
    }
    {
        let g = Rc::clone(&guard);
        let tx_c = tx.clone();
        rainbow_spin.connect_value_changed(move |spin| {
            if g.get() {
                return;
            }
            let _ = tx_c.send(BackendCommand::SetRainbowCount(spin.value() as u8));
        });
    }
    {
        let g = Rc::clone(&guard);
        let tx_c = tx.clone();
        led_count_spin.connect_value_changed(move |spin| {
            if g.get() {
                return;
            }
            let _ = tx_c.send(BackendCommand::SetLedCount(spin.value() as u16));
        });
    }

    let _ = shared;

    let scrolled = gtk4::ScrolledWindow::builder()
        .hscrollbar_policy(gtk4::PolicyType::Never)
        .child(&container)
        .build();

    let refresh_fn = Box::new(move |state: &SharedState| {
        guard.set(true);
        let active = state.settings.active_profile();
        led_switch_row.set_active(active.led_mode != 0);
        if mode_row.selected() != active.led_mode as u32 {
            mode_row.set_selected(active.led_mode.min(15) as u32);
        }
        let rgba = gdk::RGBA::new(
            active.led_color[0] as f32 / 255.0,
            active.led_color[1] as f32 / 255.0,
            active.led_color[2] as f32 / 255.0,
            1.0,
        );
        color_btn.set_rgba(&rgba);
        bright_adj.set_value(active.led_brightness as f64);
        speed_adj.set_value(active.led_speed as f64);
        reverse_row.set_active(active.led_reverse);
        rainbow_adj.set_value(active.rainbow_count as f64);
        led_count_adj.set_value(active.led_count as f64);
        guard.set(false);
    });

    RgbPage {
        widget: scrolled,
        refresh_fn,
    }
}
