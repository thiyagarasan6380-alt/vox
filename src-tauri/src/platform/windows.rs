//! Windows adapter. The built-in global shortcut works here.
use super::{ShortcutMethod, ShortcutStatus};
use crate::automation::App;
use std::path::PathBuf;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    keybd_event, KEYEVENTF_KEYUP, VIRTUAL_KEY, VK_VOLUME_DOWN, VK_VOLUME_MUTE, VK_VOLUME_UP,
};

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

/// Start Menu shortcuts for everyone and for this user.
pub fn installed_apps() -> Vec<App> {
    let mut folders: Vec<PathBuf> = ["ProgramData", "APPDATA"]
        .iter()
        .filter_map(std::env::var_os)
        .map(|base| PathBuf::from(base).join(r"Microsoft\Windows\Start Menu\Programs"))
        .collect();
    let mut apps = Vec::new();
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
            let path = entry.path();
            if path.is_dir() {
                folders.push(path);
            } else if path
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("lnk"))
            {
                if let Some(name) = path.file_stem().and_then(|n| n.to_str()) {
                    apps.push(App {
                        name: name.into(),
                        target: path.clone(),
                    });
                }
            }
        }
    }
    apps
}

/// Starts a fixed system program. Arguments are passed directly, never through a shell.
fn start(program: &str, args: &[&std::ffi::OsStr]) -> Result<(), String> {
    let mut child = std::process::Command::new(program)
        .args(args)
        .spawn()
        .map_err(|e| {
            eprintln!("{program}: {e}");
            format!("Could not run {program}.")
        })?;
    std::thread::spawn(move || child.wait());
    Ok(())
}

pub fn read_clipboard() -> Result<String, String> {
    let output = std::process::Command::new("powershell")
        .args(["-NoProfile", "-Command", "Get-Clipboard -Raw"])
        .output()
        .map_err(|e| format!("The clipboard could not be read: {e}"))?;
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

pub fn launch(app: &App) -> Result<(), String> {
    start("explorer.exe", &[app.target.as_os_str()])
}

pub fn open_file(path: &std::path::Path) -> Result<(), String> {
    start("explorer.exe", &[path.as_os_str()])
}

pub fn take_screenshot() -> Result<(), String> {
    start("explorer.exe", &["ms-screenclip:".as_ref()])
}

pub fn open_url(url: &str) -> Result<(), String> {
    start(
        "rundll32.exe",
        &["url.dll,FileProtocolHandler".as_ref(), url.as_ref()],
    )
}

/// Presses one of the keyboard's volume keys.
fn press(key: VIRTUAL_KEY) {
    // SAFETY: keybd_event takes plain values and has no memory requirements.
    unsafe {
        keybd_event(key as u8, 0, 0, 0);
        keybd_event(key as u8, 0, KEYEVENTF_KEYUP, 0);
    }
}

pub fn change_volume(up: bool) -> Result<(), String> {
    let key = if up { VK_VOLUME_UP } else { VK_VOLUME_DOWN };
    // Each press is 2%.
    for _ in 0..3 {
        press(key);
    }
    Ok(())
}

pub fn mute(_on: bool) -> Result<(), String> {
    // Windows only offers a toggle, so Ultron cannot promise the requested state.
    press(VK_VOLUME_MUTE);
    Ok(())
}

pub fn lock_screen() -> Result<(), String> {
    start("rundll32.exe", &["user32.dll,LockWorkStation".as_ref()])
}
