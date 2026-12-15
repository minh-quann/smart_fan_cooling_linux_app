use crate::config::settings::AppMapping;
use crate::hardware::processes::list_running_processes;
use crate::ui::state::{BackendCommand, SharedState};
use gtk4::glib;
use gtk4::prelude::*;
use libadwaita as adw;
use libadwaita::prelude::*;
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use tokio::sync::mpsc::UnboundedSender;

pub struct ProfilesPage {
    pub widget: gtk4::ScrolledWindow,
    refresh_fn: Box<dyn Fn(&SharedState)>,
}

impl ProfilesPage {
    pub fn refresh(&self, state: &SharedState) {
        (self.refresh_fn)(state);
    }
}

pub fn build_profiles_page(
    shared: Arc<Mutex<SharedState>>,
    tx: UnboundedSender<BackendCommand>,
) -> ProfilesPage {
    let container = gtk4::Box::new(gtk4::Orientation::Vertical, 18);
    container.set_margin_top(18);
    container.set_margin_bottom(24);
    container.set_margin_start(18);
    container.set_margin_end(18);

    let override_banner = adw::Banner::builder()
        .title("Chưa có ứng dụng nào đang kích hoạt ghi đè hồ sơ")
        .revealed(false)
        .build();
    container.append(&override_banner);

    // Add new AppMapping form
    let add_group = adw::PreferencesGroup::builder()
        .title("Tự động đổi hồ sơ theo ứng dụng (/proc)")
        .description("Khi tiến trình được chỉ định đang chạy, quạt sẽ tự chuyển sang hồ sơ tương ứng")
        .build();

    let scanned_procs: Rc<RefCell<Vec<String>>> = Rc::new(RefCell::new(list_running_processes()));

    let proc_model = gtk4::StringList::new(
        &scanned_procs
            .borrow()
            .iter()
            .map(|s| s.as_str())
            .collect::<Vec<_>>(),
    );
    let proc_dropdown = gtk4::DropDown::new(Some(proc_model.clone()), gtk4::Expression::NONE);
    proc_dropdown.set_enable_search(true);
    proc_dropdown.set_valign(gtk4::Align::Center);

    let scan_btn = gtk4::Button::with_label("Quét /proc");
    scan_btn.set_valign(gtk4::Align::Center);
    {
        let procs_ref = Rc::clone(&scanned_procs);
        let model = proc_model.clone();
        scan_btn.connect_clicked(move |_| {
            let latest = list_running_processes();
            let refs: Vec<&str> = latest.iter().map(|s| s.as_str()).collect();
            model.splice(0, model.n_items(), &refs);
            *procs_ref.borrow_mut() = latest;
        });
    }

    let proc_box = gtk4::Box::new(gtk4::Orientation::Horizontal, 8);
    proc_box.set_valign(gtk4::Align::Center);
    proc_box.append(&proc_dropdown);
    proc_box.append(&scan_btn);

    let proc_row = adw::ActionRow::builder()
        .title("Chọn tiến trình đang chạy")
        .build();
    proc_row.add_suffix(&proc_box);

    let custom_proc_entry = gtk4::Entry::builder()
        .placeholder_text("Hoặc nhập tên tiến trình (vd: cyberpunk2077, blender)")
        .valign(gtk4::Align::Center)
        .width_chars(28)
        .build();
    let custom_proc_row = adw::ActionRow::builder()
        .title("Tên tiến trình tùy chỉnh")
        .build();
    custom_proc_row.add_suffix(&custom_proc_entry);

    let prof_names: Vec<String> = shared
        .lock()
        .unwrap()
        .settings
        .profiles
        .iter()
        .map(|p| p.name.clone())
        .collect();
    let prof_model = gtk4::StringList::new(
        &prof_names.iter().map(|s| s.as_str()).collect::<Vec<_>>(),
    );
    let prof_row = adw::ComboRow::builder()
        .title("Hồ sơ áp dụng")
        .model(&prof_model)
        .build();

    let add_btn = gtk4::Button::with_label("Thêm quy tắc");
    add_btn.add_css_class("suggested-action");
    add_btn.set_halign(gtk4::Align::End);

    {
        let tx_c = tx.clone();
        let shared_c = Arc::clone(&shared);
        let procs_ref = Rc::clone(&scanned_procs);
        let dd = proc_dropdown.clone();
        let entry = custom_proc_entry.clone();
        let prof_r = prof_row.clone();
        add_btn.connect_clicked(move |_| {
            let typed = entry.text().trim().to_string();
            let proc_name = if !typed.is_empty() {
                typed
            } else {
                let idx = dd.selected() as usize;
                procs_ref
                    .borrow()
                    .get(idx)
                    .cloned()
                    .unwrap_or_default()
            };
            if proc_name.is_empty() {
                return;
            }
            let pidx = prof_r.selected() as usize;
            let profile_id = shared_c
                .lock()
                .unwrap()
                .settings
                .profiles
                .get(pidx)
                .map(|p| p.id.clone())
                .unwrap_or_else(|| "turbo".to_string());

            let _ = tx_c.send(BackendCommand::AddAppMapping(AppMapping {
                app_name: proc_name.clone(),
                process_name: proc_name,
                profile_id,
                enabled: true,
            }));
            entry.set_text("");
        });
    }

    add_group.add(&proc_row);
    add_group.add(&custom_proc_row);
    add_group.add(&prof_row);
    container.append(&add_group);
    container.append(&add_btn);

    // Configured rules list
    let list_group = adw::PreferencesGroup::builder()
        .title("Danh sách quy tắc đã cấu hình")
        .build();
    let list_box = gtk4::ListBox::new();
    list_box.add_css_class("boxed-list");
    list_box.set_selection_mode(gtk4::SelectionMode::None);
    list_group.add(&list_box);
    container.append(&list_group);

    let last_hash: Rc<RefCell<String>> = Rc::new(RefCell::new(String::new()));

    let scrolled = gtk4::ScrolledWindow::builder()
        .hscrollbar_policy(gtk4::PolicyType::Never)
        .child(&container)
        .build();

    let refresh_fn = Box::new(move |state: &SharedState| {
        if let Some(ov) = &state.active_app_override {
            override_banner.set_title(&format!("Đang tự động áp dụng: {ov}"));
            override_banner.set_revealed(true);
        } else {
            override_banner.set_revealed(false);
        }

        let signature = state
            .settings
            .app_mappings
            .iter()
            .map(|m| format!("{}:{}:{}", m.process_name, m.profile_id, m.enabled))
            .collect::<Vec<_>>()
            .join("|");

        if *last_hash.borrow() == signature {
            return;
        }
        *last_hash.borrow_mut() = signature;

        while let Some(child) = list_box.first_child() {
            list_box.remove(&child);
        }

        for (idx, mapping) in state.settings.app_mappings.iter().enumerate() {
            let prof_label = state
                .settings
                .profiles
                .iter()
                .find(|p| p.id == mapping.profile_id)
                .map(|p| p.name.as_str())
                .unwrap_or(&mapping.profile_id);

            let row = adw::ActionRow::builder()
                .title(&mapping.process_name)
                .subtitle(&format!("Hồ sơ: {prof_label}"))
                .build();

            let toggle = gtk4::Switch::builder()
                .active(mapping.enabled)
                .valign(gtk4::Align::Center)
                .build();
            let tx_t = tx.clone();
            toggle.connect_state_set(move |_, active| {
                let _ = tx_t.send(BackendCommand::ToggleAppMapping {
                    index: idx,
                    enabled: active,
                });
                glib::Propagation::Proceed
            });

            let del = gtk4::Button::from_icon_name("user-trash-symbolic");
            del.add_css_class("flat");
            del.set_valign(gtk4::Align::Center);
            let tx_d = tx.clone();
            del.connect_clicked(move |_| {
                let _ = tx_d.send(BackendCommand::DeleteAppMapping(idx));
            });

            row.add_suffix(&toggle);
            row.add_suffix(&del);
            list_box.append(&row);
        }
    });

    ProfilesPage {
        widget: scrolled,
        refresh_fn,
    }
}
