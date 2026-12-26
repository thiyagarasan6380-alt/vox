//! Windows adapter. The built-in global shortcut works here.
use super::{ShortcutMethod, ShortcutStatus};

pub fn session() -> &'static str {
    "desktop"
}

pub fn shortcut_method() -> ShortcutMethod {
    ShortcutMethod::Builtin
}

pub fn activate_command() -> String {
    std::env::current_exe()
        .map(|p| format!("\"{}\" --activate", p.display()))
        .unwrap_or_else(|_| "vox --activate".into())
}

pub fn gnome_status(_accelerator: &str) -> ShortcutStatus {
    ShortcutStatus::new("error", "Not available on Windows.")
}

pub fn install_gnome_shortcut(_accelerator: &str) -> Result<(), String> {
    Err("Not available on Windows.".into())
}

pub fn remove_gnome_shortcut() -> Result<(), String> {
    Ok(())
}
