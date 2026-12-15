use crate::config::settings::AppMapping;
use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

/// Lists unique running user-space process names from /proc.
pub fn list_running_processes() -> Vec<String> {
    let mut names = BTreeSet::new();
    let Ok(entries) = fs::read_dir("/proc") else {
        return Vec::new();
    };

    for entry in entries.flatten() {
        let fname = entry.file_name();
        let pid_str = fname.to_string_lossy();
        if !pid_str.chars().all(|c| c.is_ascii_digit()) {
            continue;
        }
        if let Some(name) = read_process_name(&entry.path()) {
            // Skip kernel worker threads enclosed in brackets or empty names
            if !name.is_empty() && !name.starts_with('[') && !name.starts_with("kworker") {
                names.insert(name);
            }
        }
    }

    names.into_iter().collect()
}

/// Returns the first enabled AppMapping whose process_name matches a currently running process.
pub fn find_active_mapping(mappings: &[AppMapping]) -> Option<AppMapping> {
    let enabled: Vec<&AppMapping> = mappings
        .iter()
        .filter(|m| m.enabled && !m.process_name.trim().is_empty())
        .collect();
    if enabled.is_empty() {
        return None;
    }

    let running = list_running_processes();
    for mapping in enabled {
        let needle = mapping.process_name.trim().to_lowercase();
        if running.iter().any(|proc_name| {
            let p = proc_name.to_lowercase();
            p == needle || p.contains(&needle)
        }) {
            return Some(mapping.clone());
        }
    }
    None
}

fn read_process_name(proc_dir: &Path) -> Option<String> {
    if let Ok(comm) = fs::read_to_string(proc_dir.join("comm")) {
        let trimmed = comm.trim();
        if !trimmed.is_empty() {
            return Some(trimmed.to_string());
        }
    }

    let cmdline = fs::read(proc_dir.join("cmdline")).ok()?;
    let first = cmdline.split(|&b| b == 0).next()?;
    let raw = String::from_utf8_lossy(first);
    Path::new(raw.as_ref())
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
}
