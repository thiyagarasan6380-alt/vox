//! The gate every action passes before it runs. Speech and AI can only *describe* an
//! `Action`; running one needs an `Approved`, which only this module can create.
//! There is deliberately no "run a shell command" action.
use serde::Serialize;
use std::{
    path::{Component, Path, PathBuf},
    sync::{Mutex, PoisonError},
    time::{Duration, Instant},
};

const CONFIRM_WITHIN: Duration = Duration::from_secs(60);
/// Opening one of these can run a program, so it needs a confirmation.
const RUNNABLE: [&str; 11] = [
    "appimage", "bat", "cmd", "deb", "desktop", "exe", "jar", "msi", "ps1", "py", "sh",
];

/// Everything Neo is able to ask for. Step 9 adds the code that carries these out.
#[derive(Clone, Debug, PartialEq)]
#[allow(dead_code)] // Shutdown has no voice command yet.
pub enum Action {
    OpenApp(String),
    OpenUrl(String),
    ChangeVolume {
        up: bool,
    },
    Mute(bool),
    TakeScreenshot,
    LockScreen,
    CreateFolder(PathBuf),
    OpenFile(PathBuf),
    Move {
        from: PathBuf,
        to: PathBuf,
    },
    Delete(PathBuf),
    Shutdown,
    ClearData,
    ClearHistory,
    /// A Python program, run only in the sandbox and only after the user read it.
    RunCode(String),
}

/// Proof that an action passed the gate. The field is private on purpose.
#[derive(Debug)]
pub struct Approved(Action);

impl Approved {
    pub fn action(&self) -> &Action {
        &self.0
    }
}

/// A question waiting for the user's click.
#[derive(Clone, Debug, Serialize)]
pub struct Prompt {
    pub id: u64,
    pub summary: String,
}

#[derive(Debug)]
pub enum Decision {
    Run(Approved),
    /// Show `summary` to the user. Only their click may call `confirm(id)`.
    Ask {
        id: u64,
        summary: String,
    },
}

struct Pending {
    id: u64,
    action: Action,
    folders: Vec<PathBuf>,
    asked: Instant,
}

#[derive(Default)]
struct Inner {
    last_id: u64,
    pending: Option<Pending>,
}

#[derive(Default)]
pub struct Gate(Mutex<Inner>);

impl Gate {
    fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// `folders` are the only places where file actions may happen.
    pub fn request(&self, action: Action, folders: &[PathBuf]) -> Result<Decision, String> {
        validate(&action, folders)?;
        let mut inner = self.lock();
        // A new request always cancels an unanswered one.
        inner.pending = None;
        let Some(summary) = confirmation(&action) else {
            return Ok(Decision::Run(Approved(action)));
        };
        inner.last_id += 1;
        let id = inner.last_id;
        inner.pending = Some(Pending {
            id,
            action,
            folders: folders.to_vec(),
            asked: Instant::now(),
        });
        Ok(Decision::Ask { id, summary })
    }

    /// Works once, for the newest request only, and checks the action again.
    pub fn confirm(&self, id: u64) -> Result<Approved, String> {
        self.confirm_at(id, Instant::now())
    }

    fn confirm_at(&self, id: u64, now: Instant) -> Result<Approved, String> {
        let expired = || "That confirmation is no longer valid. Please try again.".to_string();
        let pending = {
            let mut inner = self.lock();
            if inner.pending.as_ref().map(|p| p.id) != Some(id) {
                return Err(expired());
            }
            inner.pending.take().ok_or_else(expired)?
        };
        if now.duration_since(pending.asked) > CONFIRM_WITHIN {
            return Err(expired());
        }
        // The files may have changed while the question was on screen.
        validate(&pending.action, &pending.folders)?;
        Ok(Approved(pending.action))
    }

    pub fn cancel(&self, id: u64) {
        let mut inner = self.lock();
        if inner.pending.as_ref().map(|p| p.id) == Some(id) {
            inner.pending = None;
        }
    }
}

/// The question to ask, or `None` if the action is harmless enough to run at once.
fn confirmation(action: &Action) -> Option<String> {
    Some(match action {
        Action::Delete(path) => format!("Move {} to the Trash?", path.display()),
        Action::Move { from, to } => format!("Move {} to {}?", from.display(), to.display()),
        Action::OpenFile(path) if is_runnable(path) => {
            format!("{} can run a program. Open it?", path.display())
        }
        Action::Shutdown => "Shut down this computer?".into(),
        Action::ClearData => "Delete all Neo settings, history, speech models and API keys?".into(),
        Action::ClearHistory => "Delete the whole command history?".into(),
        // The text after the first blank line is shown as code and not read aloud.
        Action::RunCode(code) => format!(
            "Run this program? It gets no internet and none of your files, for at most 10 \
             seconds.\n\n{code}"
        ),
        _ => return None,
    })
}

fn is_runnable(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| RUNNABLE.contains(&e.to_ascii_lowercase().as_str()))
}

fn validate(action: &Action, folders: &[PathBuf]) -> Result<(), String> {
    match action {
        Action::OpenApp(name) => app_name(name),
        Action::OpenUrl(url) => web_address(url),
        Action::CreateFolder(path) | Action::Delete(path) => inside(path, folders),
        Action::Move { from, to } => inside(from, folders).and_then(|()| inside(to, folders)),
        Action::OpenFile(path) => {
            inside(path, folders)?;
            // A link named like a document may lead to a program.
            match path.canonicalize() {
                Ok(real) if is_runnable(&real) && !is_runnable(path) => {
                    Err("That file is a link to a program, so Neo will not open it.".into())
                }
                _ => Ok(()),
            }
        }
        Action::ChangeVolume { .. }
        | Action::Mute(_)
        | Action::TakeScreenshot
        | Action::LockScreen
        | Action::Shutdown
        | Action::ClearData
        | Action::ClearHistory => Ok(()),
        Action::RunCode(code) => program(code),
    }
}

/// Short enough to read, with no invisible characters that could disguise what it does.
pub(crate) fn program(code: &str) -> Result<(), String> {
    let hidden = |c: char| {
        (c.is_control() && c != '\n' && c != '\t')
            || matches!(c, '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{2069}' | '\u{feff}')
    };
    if code.trim().is_empty() || code.len() > 6000 {
        Err("That program is empty or too long to review.".into())
    } else if code.chars().any(hidden) {
        Err("That program contains hidden characters, so Neo will not run it.".into())
    } else {
        Ok(())
    }
}

/// A plain name such as "Firefox" or "Visual Studio Code": no paths, options or symbols.
fn app_name(name: &str) -> Result<(), String> {
    let plain = |c: char| c.is_alphanumeric() || " ._+-".contains(c);
    if name.trim().is_empty()
        || name.len() > 64
        || name.starts_with(['-', '.'])
        || !name.chars().all(plain)
    {
        return Err("That is not a valid application name.".into());
    }
    Ok(())
}

fn web_address(url: &str) -> Result<(), String> {
    let refused = || Err("Neo only opens ordinary http and https web addresses.".to_string());
    let Some(rest) = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))
    else {
        return refused();
    };
    let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
    // "@" would let an address pretend to be a different site.
    if host.is_empty()
        || host.contains(['@', '\\'])
        || url.chars().any(|c| c.is_whitespace() || c.is_control())
    {
        return refused();
    }
    Ok(())
}

/// The path must be strictly inside an approved folder, after following every link.
fn inside(path: &Path, folders: &[PathBuf]) -> Result<(), String> {
    let refused = || {
        Err(format!(
            "{} is outside the folders Neo is allowed to use.",
            path.display()
        ))
    };
    if !path.is_absolute() || path.components().any(|c| c == Component::ParentDir) {
        return refused();
    }
    // The path may not exist yet, so resolve the closest part that does.
    let mut existing = path;
    while existing.symlink_metadata().is_err() {
        match existing.parent() {
            Some(parent) => existing = parent,
            None => return refused(),
        }
    }
    let (Ok(real), Ok(rest)) = (existing.canonicalize(), path.strip_prefix(existing)) else {
        return refused(); // Includes links that lead nowhere.
    };
    let full = real.join(rest);
    let allowed = folders
        .iter()
        .filter_map(|f| f.canonicalize().ok())
        .any(|folder| {
            full.starts_with(&folder) && full.components().count() > folder.components().count()
        });
    if allowed {
        Ok(())
    } else {
        refused()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    /// A temporary tree: `allowed/` is approved and `secret/` is not.
    struct Tree(PathBuf);

    impl Tree {
        fn new(name: &str) -> Self {
            let root = std::env::temp_dir().join(format!("vox-gate-{name}-{}", std::process::id()));
            fs::create_dir_all(root.join("allowed")).unwrap();
            fs::create_dir_all(root.join("secret")).unwrap();
            Self(root)
        }
        fn folders(&self) -> Vec<PathBuf> {
            vec![self.0.join("allowed")]
        }
        fn path(&self, relative: &str) -> PathBuf {
            self.0.join(relative)
        }
    }

    impl Drop for Tree {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn refused(tree: &Tree, action: Action) -> bool {
        Gate::default().request(action, &tree.folders()).is_err()
    }

    #[test]
    fn keeps_file_actions_inside_approved_folders() {
        let tree = Tree::new("paths");
        assert!(!refused(
            &tree,
            Action::CreateFolder(tree.path("allowed/new/deeper"))
        ));
        for bad in ["secret/x", "allowed", "allowed/../secret/x", ""] {
            assert!(refused(&tree, Action::Delete(tree.path(bad))), "{bad}");
        }
        assert!(refused(&tree, Action::Delete("relative/file".into())));
        assert!(refused(
            &tree,
            Action::Move {
                from: tree.path("allowed/a"),
                to: tree.path("secret/a"),
            }
        ));
        // With no approved folders nothing is allowed.
        let gate = Gate::default();
        assert!(gate
            .request(Action::Delete(tree.path("allowed/a")), &[])
            .is_err());
    }

    #[cfg(unix)]
    #[test]
    fn links_cannot_escape() {
        use std::os::unix::fs::symlink;
        let tree = Tree::new("links");
        symlink(tree.path("secret"), tree.path("allowed/door")).unwrap();
        symlink(tree.path("secret/missing"), tree.path("allowed/dangling")).unwrap();
        fs::write(tree.path("allowed/run.sh"), "").unwrap();
        symlink(tree.path("allowed/run.sh"), tree.path("allowed/notes.txt")).unwrap();
        assert!(refused(
            &tree,
            Action::CreateFolder(tree.path("allowed/door/new"))
        ));
        assert!(refused(
            &tree,
            Action::CreateFolder(tree.path("allowed/dangling/new"))
        ));
        assert!(refused(
            &tree,
            Action::OpenFile(tree.path("allowed/notes.txt"))
        ));
    }

    #[test]
    fn refuses_suspicious_names_and_addresses() {
        let tree = Tree::new("names");
        assert!(!refused(
            &tree,
            Action::OpenApp("Visual Studio Code".into())
        ));
        for bad in ["", "-rf", "firefox; rm -rf ~", "/bin/sh", "a|b", "$(id)"] {
            assert!(refused(&tree, Action::OpenApp(bad.into())), "{bad}");
        }
        assert!(!refused(
            &tree,
            Action::OpenUrl("https://youtube.com/results?q=java".into())
        ));
        for bad in [
            "file:///etc/passwd",
            "javascript:alert(1)",
            "https://",
            "https://bank.com@evil.test",
            "https://a.test/ --flag",
        ] {
            assert!(refused(&tree, Action::OpenUrl(bad.into())), "{bad}");
        }
    }

    #[test]
    fn code_always_needs_a_click_and_hides_nothing() {
        let gate = Gate::default();
        let ask = gate
            .request(Action::RunCode("print(1)".into()), &[])
            .unwrap();
        assert!(matches!(ask, Decision::Ask { summary, .. } if summary.ends_with("\n\nprint(1)")));
        for bad in ["", "print(1) # \u{202e}", "a\u{7}"] {
            assert!(gate.request(Action::RunCode(bad.into()), &[]).is_err());
        }
    }

    #[test]
    fn dangerous_actions_need_one_fresh_confirmation() {
        let gate = Gate::default();
        let ask = || match gate.request(Action::Shutdown, &[]).unwrap() {
            Decision::Ask { id, .. } => id,
            Decision::Run(_) => panic!("ran without asking"),
        };
        assert!(matches!(
            gate.request(Action::LockScreen, &[]).unwrap(),
            Decision::Run(_)
        ));

        let id = ask();
        assert!(gate.confirm(id + 1).is_err());
        assert_eq!(gate.confirm(id).unwrap().action(), &Action::Shutdown);
        assert!(gate.confirm(id).is_err(), "used twice");

        let (old, new) = (ask(), ask());
        assert!(gate.confirm(old).is_err(), "replaced by a newer request");
        gate.cancel(new);
        assert!(gate.confirm(new).is_err(), "cancelled");

        let late = Instant::now() + CONFIRM_WITHIN + Duration::from_secs(1);
        assert!(gate.confirm_at(ask(), late).is_err(), "expired");
    }
}
