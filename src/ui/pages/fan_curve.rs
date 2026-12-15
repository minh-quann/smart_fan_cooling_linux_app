use crate::config::settings::FanProfile;
use crate::fan::curve::evaluate_curve;
use crate::ui::state::{BackendCommand, SharedState};
use gtk4::prelude::*;
use libadwaita as adw;
use libadwaita::prelude::*;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use tokio::sync::mpsc::UnboundedSender;

const MIN_TEMP: f64 = 30.0;
const MAX_TEMP: f64 = 95.0;
const PAD_L: f64 = 48.0;
const PAD_R: f64 = 20.0;
const PAD_T: f64 = 20.0;
const PAD_B: f64 = 34.0;

pub struct FanCurvePage {
    pub widget: gtk4::ScrolledWindow,
    refresh_fn: Box<dyn Fn(&SharedState)>,
}

impl FanCurvePage {
    pub fn refresh(&self, state: &SharedState) {
        (self.refresh_fn)(state);
    }
}

pub fn build_fan_curve_page(
    shared: Arc<Mutex<SharedState>>,
    tx: UnboundedSender<BackendCommand>,
) -> FanCurvePage {
    let container = gtk4::Box::new(gtk4::Orientation::Vertical, 16);
    container.set_margin_top(18);
    container.set_margin_bottom(24);
    container.set_margin_start(18);
    container.set_margin_end(18);

    let guard = Rc::new(Cell::new(false));
    let dragged_idx: Rc<Cell<Option<usize>>> = Rc::new(Cell::new(None));
    let local_points: Rc<RefCell<Vec<(i32, i32)>>> = Rc::new(RefCell::new(
        shared.lock().unwrap().settings.active_profile().curve_points.clone(),
    ));
    let live_temp = Rc::new(Cell::new(45.0_f32));
    let current_preset = Rc::new(RefCell::new(
        shared.lock().unwrap().settings.active_profile().curve_preset.clone(),
    ));

    // Profile & preset selector group
    let top_group = adw::PreferencesGroup::builder()
        .title("Đường cong tốc độ quạt (Fan Curve)")
        .description("Kéo các điểm trên đồ thị để chỉnh % PWM theo nhiệt độ CPU/GPU")
        .build();

    let preset_row = adw::ActionRow::builder()
        .title("Chế độ đường cong")
        .build();
    let preset_box = gtk4::Box::new(gtk4::Orientation::Horizontal, 6);
    preset_box.set_valign(gtk4::Align::Center);
    for preset in ["Quiet", "Balanced", "Turbo", "Custom"] {
        let btn = gtk4::Button::with_label(preset);
        btn.add_css_class("pill");
        let tx_c = tx.clone();
        let shared_c = Arc::clone(&shared);
        let preset_name = preset.to_string();
        btn.connect_clicked(move |_| {
            let profile_id = shared_c.lock().unwrap().settings.active_profile_id.clone();
            let _ = tx_c.send(BackendCommand::UpdateCurvePreset {
                profile_id,
                preset: preset_name.clone(),
            });
        });
        preset_box.append(&btn);
    }
    preset_row.add_suffix(&preset_box);
    top_group.add(&preset_row);

    // Add / delete custom profile bar
    let new_profile_entry = gtk4::Entry::builder()
        .placeholder_text("Tên hồ sơ mới...")
        .hexpand(true)
        .build();
    let add_btn = gtk4::Button::with_label("Thêm hồ sơ");
    add_btn.add_css_class("suggested-action");
    let del_btn = gtk4::Button::with_label("Xoá hồ sơ hiện tại");
    del_btn.add_css_class("destructive-action");

    {
        let entry = new_profile_entry.clone();
        let tx_c = tx.clone();
        add_btn.connect_clicked(move |_| {
            let name = entry.text().trim().to_string();
            if name.is_empty() {
                return;
            }
            let id = format!(
                "custom-{}",
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_secs())
                    .unwrap_or(0)
            );
            let prof = FanProfile {
                id,
                name,
                description: "Hồ sơ tùy chỉnh".to_string(),
                curve_preset: "Custom".to_string(),
                ..Default::default()
            };
            let _ = tx_c.send(BackendCommand::AddProfile(prof));
            entry.set_text("");
        });
    }
    {
        let shared_c = Arc::clone(&shared);
        let tx_c = tx.clone();
        del_btn.connect_clicked(move |_| {
            let id = shared_c.lock().unwrap().settings.active_profile_id.clone();
            let _ = tx_c.send(BackendCommand::DeleteProfile(id));
        });
    }

    let manage_box = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
    manage_box.set_margin_top(6);
    manage_box.append(&new_profile_entry);
    manage_box.append(&add_btn);
    manage_box.append(&del_btn);

    container.append(&top_group);

    // Interactive Cairo DrawingArea inside a card
    let card = gtk4::Box::new(gtk4::Orientation::Vertical, 0);
    card.add_css_class("card");
    let area = gtk4::DrawingArea::new();
    area.set_content_width(640);
    area.set_content_height(320);
    area.set_hexpand(true);

    {
        let pts_ref = Rc::clone(&local_points);
        let temp_ref = Rc::clone(&live_temp);
        let preset_ref = Rc::clone(&current_preset);
        let dragged_ref = Rc::clone(&dragged_idx);

        area.set_draw_func(move |_, cr, width, height| {
            let w = width as f64;
            let h = height as f64;
            let plot_w = (w - PAD_L - PAD_R).max(10.0);
            let plot_h = (h - PAD_T - PAD_B).max(10.0);

            // Background
            cr.set_source_rgba(0.11, 0.12, 0.14, 1.0);
            let _ = cr.paint();

            // Grid lines & axis labels
            cr.set_line_width(1.0);
            cr.set_font_size(11.0);
            for pwm in (0..=100).step_by(20) {
                let y = PAD_T + plot_h * (1.0 - pwm as f64 / 100.0);
                cr.set_source_rgba(1.0, 1.0, 1.0, 0.10);
                cr.move_to(PAD_L, y);
                cr.line_to(PAD_L + plot_w, y);
                let _ = cr.stroke();

                cr.set_source_rgba(0.85, 0.88, 0.92, 0.75);
                cr.move_to(8.0, y + 4.0);
                let _ = cr.show_text(&format!("{pwm}%"));
            }

            for temp in (30..=95).step_by(10) {
                let x = PAD_L + plot_w * ((temp as f64 - MIN_TEMP) / (MAX_TEMP - MIN_TEMP));
                cr.set_source_rgba(1.0, 1.0, 1.0, 0.10);
                cr.move_to(x, PAD_T);
                cr.line_to(x, PAD_T + plot_h);
                let _ = cr.stroke();

                cr.set_source_rgba(0.85, 0.88, 0.92, 0.75);
                cr.move_to(x - 10.0, PAD_T + plot_h + 18.0);
                let _ = cr.show_text(&format!("{temp}°C"));
            }

            let preset = preset_ref.borrow().clone();
            let pts = pts_ref.borrow().clone();

            // Draw evaluated curve polyline
            cr.set_source_rgba(0.20, 0.78, 0.95, 1.0);
            cr.set_line_width(2.5);
            for step in 0..=65 {
                let t = MIN_TEMP as f32 + step as f32;
                let pwm = evaluate_curve(t, &preset, &pts) as f64;
                let x = PAD_L + plot_w * ((t as f64 - MIN_TEMP) / (MAX_TEMP - MIN_TEMP));
                let y = PAD_T + plot_h * (1.0 - pwm / 100.0);
                if step == 0 {
                    cr.move_to(x, y);
                } else {
                    cr.line_to(x, y);
                }
            }
            let _ = cr.stroke();

            // Draw draggable control points
            for (idx, (t, p)) in pts.iter().enumerate() {
                let x = PAD_L + plot_w * ((*t as f64 - MIN_TEMP) / (MAX_TEMP - MIN_TEMP));
                let y = PAD_T + plot_h * (1.0 - *p as f64 / 100.0);
                let is_dragged = dragged_ref.get() == Some(idx);

                cr.arc(x, y, if is_dragged { 8.0 } else { 6.0 }, 0.0, std::f64::consts::TAU);
                if is_dragged {
                    cr.set_source_rgba(1.0, 0.65, 0.15, 1.0);
                } else {
                    cr.set_source_rgba(0.20, 0.78, 0.95, 1.0);
                }
                let _ = cr.fill_preserve();
                cr.set_source_rgba(1.0, 1.0, 1.0, 0.9);
                cr.set_line_width(1.5);
                let _ = cr.stroke();
            }

            // Live max temperature vertical marker
            let cur_t = (temp_ref.get() as f64).clamp(MIN_TEMP, MAX_TEMP);
            let tx = PAD_L + plot_w * ((cur_t - MIN_TEMP) / (MAX_TEMP - MIN_TEMP));
            cr.set_source_rgba(0.95, 0.35, 0.35, 0.85);
            cr.set_line_width(1.5);
            cr.move_to(tx, PAD_T);
            cr.line_to(tx, PAD_T + plot_h);
            let _ = cr.stroke();
        });
    }

    // GestureDrag for moving custom curve points
    let drag = gtk4::GestureDrag::new();
    let drag_start_xy = Rc::new(Cell::new((0.0_f64, 0.0_f64)));

    {
        let area_c = area.clone();
        let pts_ref = Rc::clone(&local_points);
        let dragged_ref = Rc::clone(&dragged_idx);
        let start_xy = Rc::clone(&drag_start_xy);

        drag.connect_drag_begin(move |_, x, y| {
            start_xy.set((x, y));
            let w = area_c.width() as f64;
            let h = area_c.height() as f64;
            let plot_w = (w - PAD_L - PAD_R).max(10.0);
            let plot_h = (h - PAD_T - PAD_B).max(10.0);

            let pts = pts_ref.borrow();
            let mut best: Option<(usize, f64)> = None;
            for (i, (t, p)) in pts.iter().enumerate() {
                let px = PAD_L + plot_w * ((*t as f64 - MIN_TEMP) / (MAX_TEMP - MIN_TEMP));
                let py = PAD_T + plot_h * (1.0 - *p as f64 / 100.0);
                let dist = ((px - x).powi(2) + (py - y).powi(2)).sqrt();
                if dist <= 18.0 && best.map_or(true, |(_, d)| dist < d) {
                    best = Some((i, dist));
                }
            }
            dragged_ref.set(best.map(|(i, _)| i));
            area_c.queue_draw();
        });
    }

    {
        let area_c = area.clone();
        let pts_ref = Rc::clone(&local_points);
        let dragged_ref = Rc::clone(&dragged_idx);
        let start_xy = Rc::clone(&drag_start_xy);
        let preset_ref = Rc::clone(&current_preset);

        drag.connect_drag_update(move |_, dx, dy| {
            let Some(idx) = dragged_ref.get() else {
                return;
            };
            let (sx, sy) = start_xy.get();
            let x = sx + dx;
            let y = sy + dy;

            let w = area_c.width() as f64;
            let h = area_c.height() as f64;
            let plot_w = (w - PAD_L - PAD_R).max(10.0);
            let plot_h = (h - PAD_T - PAD_B).max(10.0);

            let new_temp = (MIN_TEMP + ((x - PAD_L) / plot_w) * (MAX_TEMP - MIN_TEMP))
                .round()
                .clamp(MIN_TEMP, MAX_TEMP) as i32;
            let new_pwm = ((1.0 - (y - PAD_T) / plot_h) * 100.0)
                .round()
                .clamp(0.0, 100.0) as i32;

            let mut pts = pts_ref.borrow_mut();
            if idx < pts.len() {
                pts[idx] = (new_temp, new_pwm);
            }
            *preset_ref.borrow_mut() = "Custom".to_string();
            area_c.queue_draw();
        });
    }

    {
        let area_c = area.clone();
        let pts_ref = Rc::clone(&local_points);
        let dragged_ref = Rc::clone(&dragged_idx);
        let shared_c = Arc::clone(&shared);
        let tx_c = tx.clone();

        drag.connect_drag_end(move |_, _, _| {
            if dragged_ref.take().is_some() {
                let mut pts = pts_ref.borrow().clone();
                pts.sort_by_key(|(t, _)| *t);
                *pts_ref.borrow_mut() = pts.clone();
                let profile_id = shared_c.lock().unwrap().settings.active_profile_id.clone();
                let _ = tx_c.send(BackendCommand::UpdateCurvePoints {
                    profile_id,
                    points: pts,
                });
                area_c.queue_draw();
            }
        });
    }

    area.add_controller(drag);
    card.append(&area);
    container.append(&card);
    container.append(&manage_box);

    let scrolled = gtk4::ScrolledWindow::builder()
        .hscrollbar_policy(gtk4::PolicyType::Never)
        .child(&container)
        .build();

    let refresh_fn = Box::new(move |state: &SharedState| {
        guard.set(true);
        let active = state.settings.active_profile();
        if dragged_idx.get().is_none() {
            *local_points.borrow_mut() = active.curve_points.clone();
            *current_preset.borrow_mut() = active.curve_preset.clone();
        }
        live_temp.set(state.telemetry.cpu_temp.max(state.telemetry.gpu_temp));
        del_btn.set_sensitive(state.settings.profiles.len() > 1);
        area.queue_draw();
        guard.set(false);
    });

    FanCurvePage {
        widget: scrolled,
        refresh_fn,
    }
}
