//! Linux adapter. `gsettings` is called with fixed argument lists, never through a shell.
use super::{ShortcutMethod, ShortcutStatus};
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

/// Reports whether GNOME already holds exactly this VOX shortcut.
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

/// Adds or updates only the VOX entry; the user's other shortcuts are kept.
pub fn install_gnome_shortcut(accelerator: &str) -> Result<(), String> {
    let binding = to_gnome(accelerator)?;
    let schema = entry_schema();
    gsettings(&["set", &schema, "name", "VOX"])?;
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
