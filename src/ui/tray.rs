use crate::ui::state::{BackendCommand, SharedState};
use ksni::menu::{StandardItem, SubMenu};
use ksni::{MenuItem, Tray, TrayService};
use std::sync::{Arc, Mutex};
use tokio::sync::mpsc::UnboundedSender;

/// Events sent from the system tray thread back to the GTK4 main loop.
#[derive(Debug, Clone, Copy)]
pub enum TrayUiAction {
    ShowWindow,
    QuitApp,
}

struct SmartFanTray {
    shared: Arc<Mutex<SharedState>>,
    backend_tx: UnboundedSender<BackendCommand>,
    ui_tx: std::sync::mpsc::Sender<TrayUiAction>,
}

impl Tray for SmartFanTray {
    fn id(&self) -> String {
        "io.github.minh_quann.SmartFanCooling".to_string()
    }

    fn icon_name(&self) -> String {
        "sensors-temperature-symbolic".to_string()
    }

    fn title(&self) -> String {
        "Smart Fan Cooling".to_string()
    }

    fn tool_tip(&self) -> ksni::ToolTip {
        let s = self.shared.lock().unwrap();
        let conn = if s.serial_connected {
            format!("USB {}", s.active_port.as_deref().unwrap_or(""))
        } else if s.ble_connected {
            "BLE".to_string()
        } else {
            "Chưa kết nối".to_string()
        };
        ksni::ToolTip {
            icon_name: "sensors-temperature-symbolic".to_string(),
            icon_pixmap: Vec::new(),
            title: format!("Smart Fan Cooling ({conn})"),
            description: format!(
                "CPU: {:.0}°C | GPU: {:.0}°C | Quạt: {} RPM",
                s.telemetry.cpu_temp, s.telemetry.gpu_temp, s.esp_rpm
            ),
        }
    }

    fn activate(&mut self, _x: i32, _y: i32) {
        let _ = self.ui_tx.send(TrayUiAction::ShowWindow);
    }

    fn menu(&self) -> Vec<MenuItem<Self>> {
        let backend = self.backend_tx.clone();
        let backend_q = self.backend_tx.clone();
        let backend_b = self.backend_tx.clone();
        let backend_t = self.backend_tx.clone();
        let backend_m = self.backend_tx.clone();

        vec![
            MenuItem::Standard(StandardItem {
                label: "Mở cửa sổ Smart Fan".to_string(),
                activate: Box::new(|this: &mut Self| {
                    let _ = this.ui_tx.send(TrayUiAction::ShowWindow);
                }),
                ..Default::default()
            }),
            MenuItem::Separator,
            MenuItem::SubMenu(SubMenu {
                label: "Chế độ quạt nhanh".to_string(),
                submenu: vec![
                    MenuItem::Standard(StandardItem {
                        label: "Tắt quạt (0 RPM)".to_string(),
                        activate: Box::new(move |_| {
                            let _ = backend.send(BackendCommand::SetFanOn(false));
                        }),
                        ..Default::default()
                    }),
                    MenuItem::Standard(StandardItem {
                        label: "Yên tĩnh (Quiet)".to_string(),
                        activate: Box::new(move |_| {
                            let _ = backend_q.send(BackendCommand::ApplyPresetMode("Quiet".to_string()));
                        }),
                        ..Default::default()
                    }),
                    MenuItem::Standard(StandardItem {
                        label: "Cân bằng (Balanced)".to_string(),
                        activate: Box::new(move |_| {
                            let _ = backend_b.send(BackendCommand::ApplyPresetMode("Balanced".to_string()));
                        }),
                        ..Default::default()
                    }),
                    MenuItem::Standard(StandardItem {
                        label: "Hiệu năng cao (Turbo)".to_string(),
                        activate: Box::new(move |_| {
                            let _ = backend_t.send(BackendCommand::ApplyPresetMode("Turbo".to_string()));
                        }),
                        ..Default::default()
                    }),
                    MenuItem::Standard(StandardItem {
                        label: "Tối đa (2800 RPM)".to_string(),
                        activate: Box::new(move |_| {
                            let _ = backend_m.send(BackendCommand::SetManualRpm(2800));
                        }),
                        ..Default::default()
                    }),
                ],
                ..Default::default()
            }),
            MenuItem::Separator,
            MenuItem::Standard(StandardItem {
                label: "Thoát hoàn toàn".to_string(),
                activate: Box::new(|this: &mut Self| {
                    let _ = this.ui_tx.send(TrayUiAction::QuitApp);
                }),
                ..Default::default()
            }),
        ]
    }
}

/// Starts the StatusNotifierItem tray icon in a background thread and returns a receiver for UI actions.
pub fn spawn_tray(
    shared: Arc<Mutex<SharedState>>,
    backend_tx: UnboundedSender<BackendCommand>,
) -> std::sync::mpsc::Receiver<TrayUiAction> {
    let (ui_tx, ui_rx) = std::sync::mpsc::channel();
    let tray = SmartFanTray {
        shared,
        backend_tx,
        ui_tx,
    };
    let service = TrayService::new(tray);
    service.spawn();
    ui_rx
}
