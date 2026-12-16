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
    let app = adw::Application::builder().application_id(APP_ID).build();
    app.connect_activate(|app| {
        if let Some(window) = app.windows().first() {
            window.present();
            return;
        }

        let settings = AppSettings::load();
        let start_in_tray = settings.start_in_tray;
        let shared = Arc::new(Mutex::new(SharedState::new(settings)));
        let backend_tx = spawn_backend(Arc::clone(&shared));
        let window = build_main_window(app, shared, backend_tx);
        if !start_in_tray {
            window.present();
        }
    });

    app.run();
}
