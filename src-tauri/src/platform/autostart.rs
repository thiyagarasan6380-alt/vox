//! Starting Ultron, hidden in the tray, when the user logs in. Ubuntu only for now.
use std::path::{Path, PathBuf};

/// The argument that keeps the window closed.
pub const BACKGROUND: &str = "--background";

pub fn set(enabled: bool) -> Result<(), String> {
    if cfg!(windows) {
        return if enabled {
            Err("Starting at login works on Ubuntu only for now.".into())
        } else {
            Ok(())
        };
    }
    let config = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| Path::new(&h).join(".config")))
        .ok_or("Your home folder could not be found.")?;
    let program = std::env::current_exe().map_err(|e| e.to_string())?;
    write(&config.join("autostart"), enabled, &program)
        .map_err(|e| format!("The login setting could not be changed: {e}"))
}

fn write(folder: &Path, enabled: bool, program: &Path) -> std::io::Result<()> {
    let file = folder.join("vox.desktop");
    if !enabled {
        return match std::fs::remove_file(file) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        };
    }
    std::fs::create_dir_all(folder)?;
    std::fs::write(
        file,
        format!(
            "[Desktop Entry]\nType=Application\nName=Ultron\nExec={} {BACKGROUND}\nTerminal=false\n",
            quote(&program.to_string_lossy())
        ),
    )
}

/// Quoting for the `Exec` line of a desktop file, where `%` starts a placeholder.
fn quote(path: &str) -> String {
    let mut quoted = String::from("\"");
    for c in path.chars() {
        match c {
            // Escaped once for the quoted argument and once for the file format.
            '"' | '`' | '$' => quoted.push_str(r"\\"),
            '\\' => quoted.push_str(r"\\\"),
            '%' => quoted.push('%'),
            _ => {}
        }
        quoted.push(c);
    }
    quoted.push('"');
    quoted
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adds_and_removes_the_login_entry() {
        let folder = std::env::temp_dir().join(format!("vox-autostart-{}", std::process::id()));
        write(&folder, true, Path::new("/opt/my apps/vox 100%")).unwrap();
        let text = std::fs::read_to_string(folder.join("vox.desktop")).unwrap();
        assert!(text.contains("Exec=\"/opt/my apps/vox 100%%\" --background\n"));
        write(&folder, false, Path::new("unused")).unwrap();
        write(&folder, false, Path::new("unused")).unwrap();
        assert!(!folder.join("vox.desktop").exists());
        std::fs::remove_dir_all(folder).unwrap();
    }
}
