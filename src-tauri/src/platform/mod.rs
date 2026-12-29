//! Operating-system differences live behind this module.
use serde::Serialize;

pub mod autostart;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
pub use linux::{
    activate_command, change_volume, gnome_status, install_gnome_shortcut, installed_apps, launch,
    lock_screen, mute, open_file, open_url, read_clipboard, remove_gnome_shortcut, session,
    shortcut_method, take_screenshot,
};

#[cfg(target_os = "windows")]
mod windows;
#[cfg(target_os = "windows")]
pub use windows::{
    activate_command, change_volume, gnome_status, install_gnome_shortcut, installed_apps, launch,
    lock_screen, mute, open_file, open_url, read_clipboard, remove_gnome_shortcut, session,
    shortcut_method, take_screenshot,
};

#[allow(dead_code)] // Each platform only constructs the variants it needs.
pub enum ShortcutMethod {
    /// The app grabs the key itself (Windows, Linux X11).
    Builtin,
    /// GNOME on Wayland: a desktop keyboard shortcut runs `vox --activate`.
    Gnome,
    /// Other Wayland desktops: the user adds that command by hand.
    Manual,
}

#[derive(Clone, Serialize)]
pub struct ShortcutStatus {
    pub method: &'static str,
    pub message: String,
    pub command: String,
}

impl ShortcutStatus {
    pub fn new(method: &'static str, message: &str) -> Self {
        Self {
            method,
            message: message.into(),
            command: activate_command(),
        }
    }
}
