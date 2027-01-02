//! The tools. `run` accepts only an `Approved`, so nothing gets here without passing the gate.
pub mod files;
mod sandbox;

use crate::{
    platform,
    security::permissions::{Action, Approved},
};
use std::path::PathBuf;

#[derive(Debug)]
pub struct App {
    pub name: String,
    /// A `.desktop` file on Linux, a Start Menu shortcut on Windows.
    pub target: PathBuf,
}

/// Sites that can be opened by name when no app of that name is installed.
const SITES: [(&str, &str); 5] = [
    ("youtube", "https://www.youtube.com"),
    ("google", "https://www.google.com"),
    ("github", "https://github.com"),
    ("gmail", "https://mail.google.com"),
    ("whatsapp", "https://web.whatsapp.com"),
];

/// Turns "open youtube" into a web address if there is no such app. Runs before the gate.
pub fn resolve(action: Action) -> Action {
    let Action::OpenApp(name) = &action else {
        return action;
    };
    if find(name, platform::installed_apps()).is_some() {
        return action;
    }
    let joined = squash(name);
    match SITES.iter().find(|(site, _)| *site == joined) {
        Some((_, url)) => Action::OpenUrl((*url).into()),
        None => action,
    }
}

/// Carries out an approved action and returns a sentence for the user.
pub fn run(approved: Approved) -> Result<String, String> {
    match approved.action() {
        Action::OpenApp(name) => {
            let app = find(name, platform::installed_apps())
                .ok_or_else(|| format!("I could not find an app called \"{name}\"."))?;
            platform::launch(&app)?;
            Ok(format!("Opening {}.", app.name))
        }
        Action::OpenUrl(url) => {
            platform::open_url(url)?;
            Ok("Opening it in your browser.".into())
        }
        Action::ChangeVolume { up } => {
            platform::change_volume(*up)?;
            Ok(format!("Volume {}.", if *up { "up" } else { "down" }))
        }
        Action::Mute(on) => {
            platform::mute(*on)?;
            Ok(if *on { "Muted." } else { "Unmuted." }.into())
        }
        Action::TakeScreenshot => {
            platform::take_screenshot()?;
            Ok("Choose what to capture in the screenshot tool.".into())
        }
        Action::LockScreen => {
            platform::lock_screen()?;
            Ok("Locking the screen.".into())
        }
        Action::CreateFolder(path) => {
            std::fs::create_dir(path).map_err(|e| match e.kind() {
                std::io::ErrorKind::AlreadyExists => "That folder already exists.".to_string(),
                _ => "Could not create the folder.".to_string(),
            })?;
            Ok(format!("Created {}.", path.display()))
        }
        Action::OpenFile(path) => {
            platform::open_file(path)?;
            Ok(format!("Opening {}.", path.display()))
        }
        Action::Move { from, to } => {
            // `rename` would silently replace a file that is already there.
            if to.symlink_metadata().is_ok() {
                return Err(format!(
                    "{} already exists, so nothing was changed.",
                    to.display()
                ));
            }
            std::fs::rename(from, to).map_err(|e| {
                eprintln!("move: {e}");
                "Could not move it.".to_string()
            })?;
            Ok(format!("Moved to {}.", to.display()))
        }
        Action::Delete(path) => {
            trash::delete(path).map_err(|e| {
                eprintln!("trash: {e}");
                "Could not move it to the Trash.".to_string()
            })?;
            Ok(format!("Moved {} to the Trash.", path.display()))
        }
        Action::RunCode(code) => sandbox::run(code),
        _ => Err("Neo cannot do that yet.".into()),
    }
}

fn words(text: &str) -> Vec<String> {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_lowercase)
        .collect()
}

fn squash(text: &str) -> String {
    words(text).concat()
}

/// Exact name first ("fire fox" counts), then the shortest name containing every word.
fn find(spoken: &str, apps: Vec<App>) -> Option<App> {
    let spoken = match squash(spoken).as_str() {
        "vscode" => "visual studio code".to_string(),
        _ => spoken.to_string(),
    };
    let (joined, wanted) = (squash(&spoken), words(&spoken));
    if wanted.is_empty() {
        return None;
    }
    apps.into_iter()
        .filter_map(|app| {
            let rank = if squash(&app.name) == joined {
                0
            } else {
                let have = words(&app.name);
                wanted.iter().all(|w| have.contains(w)).then_some(1)?
            };
            Some(((rank, app.name.len()), app))
        })
        .min_by_key(|(rank, _)| *rank)
        .map(|(_, app)| app)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(spoken: &str) -> Option<String> {
        let apps = [
            "Firefox",
            "Google Chrome",
            "Visual Studio Code",
            "Code Reader Pro",
            "Calculator",
        ]
        .map(|n| App {
            name: n.into(),
            target: PathBuf::new(),
        });
        find(spoken, apps.into()).map(|a| a.name)
    }

    // Changes real volume and starts a program, so it only runs in a throwaway session.
    #[cfg(target_os = "linux")]
    #[test]
    #[ignore]
    fn runs_approved_actions_for_real() {
        use crate::security::permissions::{Decision, Gate};
        let marker = std::env::var("VOX_MARKER").unwrap();
        let go = |action| match Gate::default().request(resolve(action), &[]).unwrap() {
            Decision::Run(approved) => run(approved),
            Decision::Ask { .. } => panic!("unexpected question"),
        };
        println!("{:?}", go(Action::OpenApp("marker test".into())));
        println!("{:?}", go(Action::ChangeVolume { up: false }));
        println!("{:?}", go(Action::Mute(true)));
        println!("{:?}", go(Action::OpenApp("no such thing".into())));
        std::thread::sleep(std::time::Duration::from_secs(2));
        assert!(
            std::path::Path::new(&marker).exists(),
            "the app did not start"
        );
    }

    // Watch the session bus while this runs: the request must reach it.
    #[cfg(target_os = "linux")]
    #[test]
    #[ignore]
    fn opens_a_bus_activated_app() {
        let app = find("bus test", platform::installed_apps()).unwrap();
        platform::launch(&app).unwrap();
        std::thread::sleep(std::time::Duration::from_secs(2));
    }

    #[test]
    fn matches_spoken_names_to_apps() {
        assert_eq!(found("fire fox").as_deref(), Some("Firefox"));
        assert_eq!(found("chrome").as_deref(), Some("Google Chrome"));
        assert_eq!(found("vs code").as_deref(), Some("Visual Studio Code"));
        assert_eq!(found("calculator").as_deref(), Some("Calculator"));
        assert_eq!(found("photoshop"), None);
        assert_eq!(found("fire"), None, "half a word must not launch anything");
    }
}
