mod config;
mod fan;
mod hardware;
mod protocol;
mod ui;

use config::settings::AppSettings;
use gtk4::prelude::*;
use libadwaita as adw;
use std::sync::{Arc, Mutex};
use ui::state::{spawn_backend, SharedState};
use ui::window::build_main_window;

const APP_ID: &str = "io.github.minh_quann.SmartFanCooling";

fn main() {
    // Avoid loading Vulkan/NVIDIA GPU shader stacks for a lightweight tray/dashboard app
    if std::env::var_os("GSK_RENDERER").is_none() {
        std::env::set_var("GSK_RENDERER", "cairo");
    }
    if std::env::var_os("GDK_DISABLE").is_none() {
        std::env::set_var("GDK_DISABLE", "vulkan");
    }

    let settings = AppSettings::load();
    let shared = Arc::new(Mutex::new(SharedState::new(settings)));
    let backend_tx = spawn_backend(Arc::clone(&shared));

    let app = adw::Application::builder().application_id(APP_ID).build();
    app.connect_activate(move |app| {
        gtk4::Window::set_default_icon_name(APP_ID);
        build_main_window(app, Arc::clone(&shared), backend_tx.clone());
    });

    app.run();
}
