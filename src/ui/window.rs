use crate::ui::pages::connection::build_connection_page;
use crate::ui::pages::dashboard::build_dashboard_page;
use crate::ui::pages::fan_curve::build_fan_curve_page;
use crate::ui::pages::oled::build_oled_page;
use crate::ui::pages::profiles::build_profiles_page;
use crate::ui::pages::rgb::build_rgb_page;
use crate::ui::pages::settings::build_settings_page;
use crate::ui::state::{BackendCommand, SharedState};
use crate::ui::tray::{spawn_tray, TrayUiAction};
use gtk4::{gdk, glib};
use gtk4::prelude::*;
use libadwaita as adw;
use libadwaita::prelude::*;
use std::cell::Cell;
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::mpsc::UnboundedSender;

pub fn build_main_window(
    app: &adw::Application,
    shared: Arc<Mutex<SharedState>>,
    tx: UnboundedSender<BackendCommand>,
) {
    load_css();

    let tray_rx = spawn_tray(Arc::clone(&shared), tx.clone());
    let force_quit = Rc::new(Cell::new(false));
    let last_seen_revision = Rc::new(Cell::new(0u64));

    // Sidebar navigation list
    let nav_items = [
        ("dashboard", "Tổng quan", "utilities-system-monitor-symbolic"),
        ("fan-curve", "Đường cong quạt", "weather-windy-symbolic"),
        ("rgb", "Đèn RGB", "preferences-color-symbolic"),
        ("oled", "Màn hình OLED", "video-display-symbolic"),
        ("profiles", "Hồ sơ ứng dụng", "application-x-executable-symbolic"),
        ("connection", "Kết nối ESP32", "network-wired-symbolic"),
        ("settings", "Cài đặt", "emblem-system-symbolic"),
    ];

    let sidebar_list = gtk4::ListBox::new();
    sidebar_list.add_css_class("navigation-sidebar");
    for (_, title, icon) in &nav_items {
        let row_box = gtk4::Box::new(gtk4::Orientation::Horizontal, 10);
        row_box.set_margin_top(8);
        row_box.set_margin_bottom(8);
        row_box.set_margin_start(6);
        row_box.set_margin_end(6);
        let img = gtk4::Image::from_icon_name(icon);
        let lbl = gtk4::Label::new(Some(title));
        lbl.set_halign(gtk4::Align::Start);
        row_box.append(&img);
        row_box.append(&lbl);
        sidebar_list.append(&row_box);
    }

    let sidebar_header = adw::HeaderBar::new();
    let sidebar_toolbar = adw::ToolbarView::new();
    sidebar_toolbar.add_top_bar(&sidebar_header);
    sidebar_toolbar.set_content(Some(&sidebar_list));

    let sidebar_page = adw::NavigationPage::builder()
        .title("Smart Fan Cooling")
        .child(&sidebar_toolbar)
        .build();

    // Content stack + pages
    let stack = gtk4::Stack::new();
    stack.set_transition_type(gtk4::StackTransitionType::Crossfade);

    let dashboard_page = build_dashboard_page(Arc::clone(&shared), tx.clone());
    let fan_curve_page = build_fan_curve_page(Arc::clone(&shared), tx.clone());
    let rgb_page = build_rgb_page(Arc::clone(&shared), tx.clone());
    let oled_page = build_oled_page(Arc::clone(&shared), tx.clone());
    let profiles_page = build_profiles_page(Arc::clone(&shared), tx.clone());
    let connection_page = build_connection_page(Arc::clone(&shared), tx.clone());
    let settings_page = build_settings_page(Arc::clone(&shared), tx.clone());

    stack.add_named(&dashboard_page.widget, Some("dashboard"));
    stack.add_named(&fan_curve_page.widget, Some("fan-curve"));
    stack.add_named(&rgb_page.widget, Some("rgb"));
    stack.add_named(&oled_page.widget, Some("oled"));
    stack.add_named(&profiles_page.widget, Some("profiles"));
    stack.add_named(&connection_page.widget, Some("connection"));
    stack.add_named(&settings_page.widget, Some("settings"));

    // Content header bar with live connection badge and RPM pill
    let conn_badge = gtk4::Label::new(Some("Chưa kết nối"));
    conn_badge.add_css_class("status-pill-disconnected");
    let rpm_badge = gtk4::Label::new(Some("0 RPM"));
    rpm_badge.add_css_class("rpm-pill");

    let content_header = adw::HeaderBar::new();
    content_header.pack_end(&rpm_badge);
    content_header.pack_end(&conn_badge);

    let content_toolbar = adw::ToolbarView::new();
    content_toolbar.add_top_bar(&content_header);
    content_toolbar.set_content(Some(&stack));

    let content_page = adw::NavigationPage::builder()
        .title("Tổng quan")
        .child(&content_toolbar)
        .build();

    let split_view = adw::NavigationSplitView::builder()
        .sidebar(&sidebar_page)
        .content(&content_page)
        .min_sidebar_width(220.0)
        .max_sidebar_width(260.0)
        .build();

    let window = adw::ApplicationWindow::builder()
        .application(app)
        .title("Smart Fan Cooling")
        .default_width(1060)
        .default_height(700)
        .content(&split_view)
        .build();

    // Switch active stack page when sidebar item is selected
    {
        let stack_c = stack.clone();
        let content_p = content_page.clone();
        let split_c = split_view.clone();
        let rev_c = Rc::clone(&last_seen_revision);
        sidebar_list.connect_row_selected(move |_, row| {
            let Some(row) = row else { return };
            let idx = row.index() as usize;
            if let Some((name, title, _)) = nav_items.get(idx) {
                stack_c.set_visible_child_name(name);
                content_p.set_title(title);
                split_c.set_show_content(true);
                rev_c.set(0);
            }
        });
    }
    if let Some(first_row) = sidebar_list.row_at_index(0) {
        sidebar_list.select_row(Some(&first_row));
    }

    // Minimize to tray on close when enabled
    {
        let shared_c = Arc::clone(&shared);
        let fq = Rc::clone(&force_quit);
        let tx_c = tx.clone();
        window.connect_close_request(move |win| {
            if !fq.get() && shared_c.lock().unwrap().settings.minimize_to_tray {
                win.set_visible(false);
                return glib::Propagation::Stop;
            }
            let _ = tx_c.send(BackendCommand::Shutdown);
            glib::Propagation::Proceed
        });
    }

    // Ctrl+Q cleanly shuts down the app and ESP32 connection
    let quit_action = gtk4::gio::SimpleAction::new("quit", None);
    {
        let fq = Rc::clone(&force_quit);
        let win = window.clone();
        let tx_c = tx.clone();
        quit_action.connect_activate(move |_, _| {
            fq.set(true);
            let _ = tx_c.send(BackendCommand::Shutdown);
            win.close();
        });
    }
    app.add_action(&quit_action);
    app.set_accels_for_action("app.quit", &["<Ctrl>q"]);

    // Periodic 250ms UI refresh & tray command polling (skips work when minimized or unchanged)
    {
        let shared_c = Arc::clone(&shared);
        let win_c = window.clone();
        let stack_c = stack.clone();
        let fq = Rc::clone(&force_quit);
        let tx_c = tx.clone();
        let rev_c = Rc::clone(&last_seen_revision);
        glib::timeout_add_local(Duration::from_millis(250), move || {
            while let Ok(action) = tray_rx.try_recv() {
                match action {
                    TrayUiAction::ShowWindow => {
                        rev_c.set(0);
                        win_c.set_visible(true);
                        win_c.present();
                    }
                    TrayUiAction::QuitApp => {
                        fq.set(true);
                        let _ = tx_c.send(BackendCommand::Shutdown);
                        win_c.close();
                        return glib::ControlFlow::Break;
                    }
                }
            }

            if !win_c.is_visible() {
                return glib::ControlFlow::Continue;
            }

            let snapshot = {
                let guard = shared_c.lock().unwrap();
                if guard.revision == rev_c.get() {
                    return glib::ControlFlow::Continue;
                }
                rev_c.set(guard.revision);
                guard.clone()
            };

            if snapshot.serial_connected {
                let port = snapshot.active_port.as_deref().unwrap_or("USB");
                conn_badge.set_text(&format!("USB: {port}"));
                conn_badge.remove_css_class("status-pill-disconnected");
                conn_badge.add_css_class("status-pill-connected");
            } else if snapshot.ble_connected {
                let name = snapshot.active_ble_name.as_deref().unwrap_or("BLE");
                conn_badge.set_text(&format!("BLE: {name}"));
                conn_badge.remove_css_class("status-pill-disconnected");
                conn_badge.add_css_class("status-pill-connected");
            } else {
                conn_badge.set_text("Chưa kết nối");
                conn_badge.remove_css_class("status-pill-connected");
                conn_badge.add_css_class("status-pill-disconnected");
            }
            rpm_badge.set_text(&format!("{} RPM", snapshot.esp_rpm));

            match stack_c.visible_child_name().as_deref() {
                Some("dashboard") => dashboard_page.refresh(&snapshot),
                Some("fan-curve") => fan_curve_page.refresh(&snapshot),
                Some("rgb") => rgb_page.refresh(&snapshot),
                Some("oled") => oled_page.refresh(&snapshot),
                Some("profiles") => profiles_page.refresh(&snapshot),
                Some("connection") => connection_page.refresh(&snapshot),
                Some("settings") => settings_page.refresh(&snapshot),
                _ => {}
            }

            glib::ControlFlow::Continue
        });
    }

    window.present();
}

fn load_css() {
    let provider = gtk4::CssProvider::new();
    provider.load_from_string(include_str!("style.css"));
    if let Some(display) = gdk::Display::default() {
        gtk4::style_context_add_provider_for_display(
            &display,
            &provider,
            gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
    }
}
