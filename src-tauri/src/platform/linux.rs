//! Linux adapter. `gsettings` is called with fixed argument lists, never through a shell.
use super::{ShortcutMethod, ShortcutStatus};
use crate::automation::App;
use gtk::{gdk, gio, gio::prelude::*, glib};
use std::path::PathBuf;
use std::{env, process::Command};

const LIST_SCHEMA: &str = "org.gnome.settings-daemon.plugins.media-keys";
const ENTRY: &str = "/org/gnome/settings-daemon/plugins/media-keys/custom-keybindings/vox/";

pub fn session() -> &'static str {
    let wayland = env::var("XDG_SESSION_TYPE").is_ok_and(|v| v == "wayland")
        || env::var_os("WAYLAND_DISPLAY").is_some();
    if wayland {
        "Wayland"
    } else {
        "X11"
    }
}

pub fn shortcut_method() -> ShortcutMethod {
    if session() != "Wayland" {
        ShortcutMethod::Builtin
    } else if env::var("XDG_CURRENT_DESKTOP").is_ok_and(|d| d.to_uppercase().contains("GNOME")) {
        ShortcutMethod::Gnome
    } else {
        ShortcutMethod::Manual
    }
}

pub fn activate_command() -> String {
    // Inside an AppImage the executable path is temporary, so prefer $APPIMAGE.
    let path = env::var("APPIMAGE")
        .ok()
        .or_else(|| env::current_exe().ok().map(|p| p.display().to_string()))
        .unwrap_or_else(|| "vox".into());
    format!("'{}' --activate", path.replace('\'', r"'\''"))
}

fn gsettings(args: &[&str]) -> Result<String, String> {
    let output = Command::new("gsettings")
        .args(args)
        .output()
        .map_err(|_| "The gsettings tool is not available.".to_string())?;
    if !output.status.success() {
        eprintln!("gsettings: {}", String::from_utf8_lossy(&output.stderr));
        return Err("Ubuntu rejected the shortcut change.".into());
    }
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
}

/// gsettings reads a value starting with a quote as a string literal, so quote it explicitly.
fn quote_value(value: &str) -> String {
    format!("\"{}\"", value.replace('\\', r"\\").replace('"', "\\\""))
}

/// Parses gsettings output such as `['/a/', '/b/']` or `@as []`.
fn parse_list(raw: &str) -> Vec<String> {
    raw.split('\'')
        .skip(1)
        .step_by(2)
        .map(String::from)
        .collect()
}

fn format_list(items: &[String]) -> String {
    let quoted: Vec<String> = items.iter().map(|i| format!("'{i}'")).collect();
    format!("[{}]", quoted.join(", "))
}

/// Converts `Ctrl+Alt+G` to GNOME's `<Control><Alt>g`.
fn to_gnome(accelerator: &str) -> Result<String, String> {
    let mut parts: Vec<&str> = accelerator.split('+').map(str::trim).collect();
    let key = parts
        .pop()
        .filter(|k| !k.is_empty())
        .ok_or("Enter a key.")?;
    let mut out = String::new();
    for part in parts {
        out.push_str(match part.to_lowercase().as_str() {
            "ctrl" | "control" => "<Control>",
            "alt" => "<Alt>",
            "shift" => "<Shift>",
            "super" | "win" | "meta" => "<Super>",
            _ => return Err(format!("Unknown modifier: {part}")),
        });
    }
    if key.len() == 1 {
        out.push_str(&key.to_lowercase());
    } else {
        out.push_str(key); // F1..F12, space and other key names.
    }
    Ok(out)
}

fn entry_schema() -> String {
    format!("{LIST_SCHEMA}.custom-keybinding:{ENTRY}")
}

/// Reports whether GNOME already holds exactly this Ultron shortcut.
pub fn gnome_status(accelerator: &str) -> ShortcutStatus {
    let installed = gsettings(&["get", LIST_SCHEMA, "custom-keybindings"])
        .is_ok_and(|l| parse_list(&l).iter().any(|p| p == ENTRY))
        && to_gnome(accelerator).is_ok_and(|want| {
            gsettings(&["get", &entry_schema(), "binding"])
                .is_ok_and(|have| have == format!("'{want}'"))
        });
    let message = if installed {
        "Ubuntu shortcut is set up."
    } else {
        "Wayland: press the button to add this shortcut to Ubuntu."
    };
    ShortcutStatus::new("gnome", message)
}

/// Adds or updates only the Ultron entry; the user's other shortcuts are kept.
pub fn install_gnome_shortcut(accelerator: &str) -> Result<(), String> {
    let binding = to_gnome(accelerator)?;
    let schema = entry_schema();
    gsettings(&["set", &schema, "name", "Ultron"])?;
    gsettings(&["set", &schema, "command", &quote_value(&activate_command())])?;
    gsettings(&["set", &schema, "binding", &binding])?;
    let mut list = parse_list(&gsettings(&["get", LIST_SCHEMA, "custom-keybindings"])?);
    if !list.iter().any(|p| p == ENTRY) {
        list.push(ENTRY.into());
        gsettings(&[
            "set",
            LIST_SCHEMA,
            "custom-keybindings",
            &format_list(&list),
        ])?;
    }
    Ok(())
}

pub fn remove_gnome_shortcut() -> Result<(), String> {
    let mut list = parse_list(&gsettings(&["get", LIST_SCHEMA, "custom-keybindings"])?);
    if list.iter().any(|p| p == ENTRY) {
        list.retain(|p| p != ENTRY);
        gsettings(&[
            "set",
            LIST_SCHEMA,
            "custom-keybindings",
            &format_list(&list),
        ])?;
        gsettings(&["reset-recursively", &entry_schema()])?;
    }
    Ok(())
}

/// Runs a fixed system program. Arguments are passed directly, never through a shell.
fn tool(program: &str, args: &[&str]) -> bool {
    std::process::Command::new(program)
        .args(args)
        .status()
        .is_ok_and(|s| s.success())
}

/// Folders that hold `.desktop` files, the user's own first.
fn application_dirs() -> Vec<PathBuf> {
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_default();
    let user = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join(".local/share"));
    let system =
        std::env::var("XDG_DATA_DIRS").unwrap_or_else(|_| "/usr/local/share:/usr/share".into());
    let mut dirs = vec![user.clone(), user.join("flatpak/exports/share")];
    dirs.extend(
        system
            .split(':')
            .filter(|d| !d.is_empty())
            .map(PathBuf::from),
    );
    dirs.push("/var/lib/flatpak/exports/share".into());
    dirs.push("/var/lib/snapd/desktop".into());
    dirs.into_iter().map(|d| d.join("applications")).collect()
}

/// The visible app name in a `.desktop` file, or `None` if menus would not show it.
fn desktop_name(content: &str) -> Option<String> {
    let mut lines = content.lines().map(str::trim);
    lines.find(|l| *l == "[Desktop Entry]")?;
    let (mut name, mut is_app) = (None, false);
    for line in lines.take_while(|l| !l.starts_with('[')) {
        match line.split_once('=') {
            Some(("Name", value)) => name = Some(value.trim().to_string()),
            Some(("Type", value)) => is_app = value.trim() == "Application",
            Some(("NoDisplay" | "Hidden", value)) if value.trim() == "true" => return None,
            _ => {}
        }
    }
    name.filter(|_| is_app)
}

pub fn installed_apps() -> Vec<App> {
    apps_in(&application_dirs())
}

fn apps_in(dirs: &[PathBuf]) -> Vec<App> {
    let mut seen = std::collections::HashSet::new();
    let mut apps = Vec::new();
    for entry in dirs
        .iter()
        .filter_map(|d| std::fs::read_dir(d).ok())
        .flatten()
    {
        let Ok(entry) = entry else { continue };
        let target = entry.path();
        // An earlier folder overrides a later one, even to hide an app.
        if target.extension().is_none_or(|e| e != "desktop") || !seen.insert(entry.file_name()) {
            continue;
        }
        if let Some(name) = std::fs::read_to_string(&target)
            .ok()
            .and_then(|c| desktop_name(&c))
        {
            apps.push(App { name, target });
        }
    }
    apps
}

/// Runs `work` on the interface thread and waits for its result. Apps are started from
/// inside Ultron because a short-lived helper such as `gio launch` can exit before the request
/// for a bus-activated app (Settings, for example) is delivered.
fn on_main_thread(
    work: impl FnOnce(Option<gdk::AppLaunchContext>) -> Result<(), glib::Error> + Send + 'static,
) -> Result<(), String> {
    let (tx, rx) = std::sync::mpsc::channel();
    glib::MainContext::default().invoke(move || {
        // The context lets the desktop give the new window focus.
        let context = gtk::is_initialized_main_thread()
            .then(gdk::Display::default)
            .flatten()
            .and_then(|d| d.app_launch_context());
        let _ = tx.send(work(context).map_err(|e| e.to_string()));
    });
    rx.recv_timeout(std::time::Duration::from_secs(5))
        .map_err(|_| "Opening it took too long.".to_string())?
        .map_err(|e| {
            eprintln!("launch: {e}");
            "The system could not open it.".into()
        })
}

/// Ubuntu's Wayland lets an app read the clipboard only while its window has focus.
pub fn read_clipboard() -> Result<String, String> {
    let (tx, rx) = std::sync::mpsc::channel();
    glib::MainContext::default().invoke(move || {
        let clipboard = gtk::Clipboard::get(&gdk::SELECTION_CLIPBOARD);
        let _ = tx.send(clipboard.wait_for_text().map(|t| t.to_string()));
    });
    rx.recv_timeout(std::time::Duration::from_secs(5))
        .map_err(|_| "Reading the clipboard took too long.".to_string())?
        .ok_or_else(|| {
            "I found no text on the clipboard. Copy the error, keep the Ultron window in front and ask again."
                .into()
        })
}

pub fn launch(app: &App) -> Result<(), String> {
    let target = app.target.clone();
    on_main_thread(move |context| {
        gio_unix::DesktopAppInfo::from_filename(&target)
            .ok_or_else(|| glib::Error::new(gio::IOErrorEnum::NotFound, "bad desktop entry"))?
            .launch(&[], context.as_ref())
    })
}

pub fn open_url(url: &str) -> Result<(), String> {
    let url = url.to_string();
    on_main_thread(move |context| gio::AppInfo::launch_default_for_uri(&url, context.as_ref()))
}

pub fn open_file(path: &std::path::Path) -> Result<(), String> {
    let uri = glib::filename_to_uri(path, None).map_err(|_| "That path cannot be opened.")?;
    open_url(&uri)
}

/// Asks the desktop portal to open the system's screenshot tool. The user picks the area,
/// and the desktop saves the picture. Ultron never sees the screen.
pub fn take_screenshot() -> Result<(), String> {
    let failed = |e: glib::Error| {
        eprintln!("screenshot: {e}");
        "The screenshot tool could not be opened. Press Print Screen instead.".to_string()
    };
    let bus = gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE).map_err(failed)?;
    let options = glib::VariantDict::new(None);
    options.insert("interactive", true);
    let parameters = glib::Variant::tuple_from_iter(["".to_variant(), options.end()]);
    bus.call_sync(
        Some("org.freedesktop.portal.Desktop"),
        "/org/freedesktop/portal/desktop",
        "org.freedesktop.portal.Screenshot",
        "Screenshot",
        Some(&parameters),
        None,
        gio::DBusCallFlags::NONE,
        5000,
        gio::Cancellable::NONE,
    )
    .map_err(failed)?;
    Ok(())
}

/// PipeWire's `wpctl` first, then `pactl` for PulseAudio systems.
fn audio(wpctl: &[&str], pactl: &[&str]) -> Result<(), String> {
    if tool("wpctl", wpctl) || tool("pactl", pactl) {
        Ok(())
    } else {
        Err("Could not change the volume.".into())
    }
}

pub fn change_volume(up: bool) -> Result<(), String> {
    let step = if up { "5%+" } else { "5%-" };
    let delta = if up { "+5%" } else { "-5%" };
    audio(
        &["set-volume", "-l", "1.0", "@DEFAULT_AUDIO_SINK@", step],
        &["set-sink-volume", "@DEFAULT_SINK@", delta],
    )
}

pub fn mute(on: bool) -> Result<(), String> {
    let value = if on { "1" } else { "0" };
    audio(
        &["set-mute", "@DEFAULT_AUDIO_SINK@", value],
        &["set-sink-mute", "@DEFAULT_SINK@", value],
    )
}

pub fn lock_screen() -> Result<(), String> {
    if tool("loginctl", &["lock-session"]) {
        Ok(())
    } else {
        Err("Could not lock the screen.".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_accelerators() {
        assert_eq!(to_gnome("Ctrl+Alt+G").unwrap(), "<Control><Alt>g");
        assert_eq!(to_gnome("Super+F8").unwrap(), "<Super>F8");
        assert!(to_gnome("Hyper+G").is_err());
        assert!(to_gnome("Ctrl+").is_err());
    }

    #[test]
    fn keeps_existing_shortcuts_when_listing() {
        assert!(parse_list("@as []").is_empty());
        let list = parse_list("['/a/', '/b/']");
        assert_eq!(format_list(&list), "['/a/', '/b/']");
    }

    // Writes real settings. Run only against a throwaway store:
    // GSETTINGS_BACKEND=keyfile XDG_CONFIG_HOME=$(mktemp -d) cargo test -- --ignored gnome
    #[test]
    #[ignore]
    fn gnome_install_and_remove_keep_other_shortcuts() {
        let list = || parse_list(&gsettings(&["get", LIST_SCHEMA, "custom-keybindings"]).unwrap());
        gsettings(&[
            "set",
            LIST_SCHEMA,
            "custom-keybindings",
            "['/org/existing/']",
        ])
        .unwrap();
        install_gnome_shortcut("Ctrl+Alt+G").unwrap();
        install_gnome_shortcut("Ctrl+Alt+G").unwrap();
        assert_eq!(list(), ["/org/existing/", ENTRY]);
        let stored = gsettings(&["get", &entry_schema(), "command"]).unwrap();
        assert!(stored.ends_with("--activate\""), "{stored}");
        assert_eq!(
            gnome_status("Ctrl+Alt+G").message,
            "Ubuntu shortcut is set up."
        );
        remove_gnome_shortcut().unwrap();
        assert_eq!(list(), ["/org/existing/"]);
    }
}
