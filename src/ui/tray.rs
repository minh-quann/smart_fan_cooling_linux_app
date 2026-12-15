use crate::ui::state::{BackendCommand, SharedState};
use gtk4::gdk_pixbuf::prelude::PixbufLoaderExt;
use gtk4::gdk_pixbuf::{InterpType, Pixbuf, PixbufLoader};
use ksni::menu::{StandardItem, SubMenu};
use ksni::{MenuItem, Tray, TrayService};
use std::sync::{Arc, Mutex};
use tokio::sync::mpsc::UnboundedSender;

const APP_ICON_PNG: &[u8] = include_bytes!("../../assets/icons/app_icon.png");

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
    icons: Vec<ksni::Icon>,
}

impl Tray for SmartFanTray {
    fn id(&self) -> String {
        "io.github.minh_quann.SmartFanCooling".to_string()
    }

    fn icon_name(&self) -> String {
        if self.icons.is_empty() {
            "io.github.minh_quann.SmartFanCooling".to_string()
        } else {
            // Empty icon_name forces GNOME AppIndicator to render icon_pixmap directly
            String::new()
        }
    }

    fn icon_pixmap(&self) -> Vec<ksni::Icon> {
        self.icons.clone()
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
            icon_name: String::new(),
            icon_pixmap: self.icons.clone(),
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
                            let _ = backend_q
                                .send(BackendCommand::ApplyPresetMode("Quiet".to_string()));
                        }),
                        ..Default::default()
                    }),
                    MenuItem::Standard(StandardItem {
                        label: "Cân bằng (Balanced)".to_string(),
                        activate: Box::new(move |_| {
                            let _ = backend_b
                                .send(BackendCommand::ApplyPresetMode("Balanced".to_string()));
                        }),
                        ..Default::default()
                    }),
                    MenuItem::Standard(StandardItem {
                        label: "Hiệu năng cao (Turbo)".to_string(),
                        activate: Box::new(move |_| {
                            let _ = backend_t
                                .send(BackendCommand::ApplyPresetMode("Turbo".to_string()));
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

/// Decodes the embedded PNG icon into 32x32 and 64x64 ARGB32 StatusNotifierItem pixmaps.
fn load_tray_icons() -> Vec<ksni::Icon> {
    let Ok(loader) = PixbufLoader::with_type("png") else {
        return Vec::new();
    };
    if loader.write(APP_ICON_PNG).is_err() || loader.close().is_err() {
        return Vec::new();
    }
    let Some(base) = loader.pixbuf() else {
        return Vec::new();
    };

    [32, 64]
        .into_iter()
        .filter_map(|size| {
            let scaled = base.scale_simple(size, size, InterpType::Bilinear)?;
            let rgba = scaled.add_alpha(false, 0, 0, 0).unwrap_or(scaled);
            pixbuf_to_argb32(&rgba)
        })
        .collect()
}

fn pixbuf_to_argb32(pixbuf: &Pixbuf) -> Option<ksni::Icon> {
    let width = pixbuf.width();
    let height = pixbuf.height();
    let n_channels = pixbuf.n_channels() as usize;
    if width <= 0 || height <= 0 || n_channels < 3 {
        return None;
    }

    let stride = pixbuf.rowstride() as usize;
    let bytes = pixbuf.read_pixel_bytes();
    let src = bytes.as_ref();
    let mut argb = Vec::with_capacity((width * height * 4) as usize);

    for y in 0..height as usize {
        let row_start = y * stride;
        for x in 0..width as usize {
            let idx = row_start + x * n_channels;
            let r = src[idx];
            let g = src[idx + 1];
            let b = src[idx + 2];
            let a = if n_channels >= 4 { src[idx + 3] } else { 255 };
            argb.extend_from_slice(&[a, r, g, b]);
        }
    }

    Some(ksni::Icon {
        width,
        height,
        data: argb,
    })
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
        icons: load_tray_icons(),
    };
    let service = TrayService::new(tray);
    service.spawn();
    ui_rx
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tray_icons_decode_to_argb32_pixmaps() {
        let icons = load_tray_icons();
        assert_eq!(icons.len(), 2);
        assert_eq!((icons[0].width, icons[0].height), (32, 32));
        assert_eq!(icons[0].data.len(), 32 * 32 * 4);
        assert_eq!((icons[1].width, icons[1].height), (64, 64));
        assert_eq!(icons[1].data.len(), 64 * 64 * 4);
        assert!(icons[0].data.iter().any(|&b| b != 0));
    }
}
