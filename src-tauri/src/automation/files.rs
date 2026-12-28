//! File commands. Names are looked up only inside the approved folders; the result is an
//! `Action` that still has to pass the gate.
use crate::{assistant::intent::FileRequest, security::permissions::Action};
use std::{
    ffi::OsStr,
    fs,
    path::{Path, PathBuf},
};

const MAX_DEPTH: usize = 5;
const MAX_ENTRIES: usize = 20_000;
const SHOWN: usize = 5;

#[derive(Debug)]
pub enum Plan {
    Act(Action),
    Reply(String),
}

pub fn plan(request: FileRequest, folders: &[PathBuf]) -> Result<Plan, String> {
    Ok(match request {
        FileRequest::CreateFolder { name, place } => {
            let parent = match place {
                Some(place) => folder_named(&place, folders)?,
                None => folders
                    .first()
                    .ok_or("No folders are approved in Settings.")?
                    .clone(),
            };
            Plan::Act(Action::CreateFolder(parent.join(plain_name(&name)?)))
        }
        FileRequest::Find(name) => {
            let found = search(&name, None, folders);
            Plan::Reply(if found.is_empty() {
                format!("Nothing called \"{name}\" in your approved folders.")
            } else {
                format!("Found {}: {}", found.len(), list(&found))
            })
        }
        FileRequest::Open { name, folder } => {
            let found = search(&name, Some(folder), folders);
            let best = found
                .into_iter()
                .next()
                .ok_or_else(|| missing(&name, folder))?;
            Plan::Act(Action::OpenFile(best.path))
        }
        FileRequest::Delete { name, folder } => {
            Plan::Act(Action::Delete(only_exact(&name, folder, folders)?))
        }
        FileRequest::Rename { name, to } => {
            let from = only_exact(&name, false, folders)?;
            let mut new = plain_name(&to)?;
            // "Rename notes to ideas" keeps the .txt ending.
            if Path::new(&new).extension().is_none() {
                if let Some(extension) = from.extension().and_then(OsStr::to_str) {
                    new = format!("{new}.{extension}");
                }
            }
            let to = from.with_file_name(new);
            Plan::Act(Action::Move { from, to })
        }
        FileRequest::Move { name, place } => {
            let from = only_exact(&name, false, folders)?;
            let file_name = from.file_name().ok_or("That file has no name.")?;
            let to = folder_named(&place, folders)?.join(file_name);
            Plan::Act(Action::Move { from, to })
        }
    })
}

fn missing(name: &str, folder: bool) -> String {
    let kind = if folder { "folder" } else { "file" };
    format!("I could not find a {kind} called \"{name}\" in your approved folders.")
}

/// A new name must be a single, visible path component.
fn plain_name(name: &str) -> Result<String, String> {
    let name = name.trim();
    if name.is_empty()
        || name.len() > 64
        || name.starts_with(['.', '-'])
        || name.contains(['/', '\\', ':'])
        || name.chars().any(char::is_control)
    {
        return Err("That name cannot be used for a file or folder.".into());
    }
    Ok(name.to_string())
}

fn folder_named(place: &str, folders: &[PathBuf]) -> Result<PathBuf, String> {
    folders
        .iter()
        .find(|f| {
            f.file_name()
                .and_then(OsStr::to_str)
                .is_some_and(|n| n.eq_ignore_ascii_case(place))
        })
        .cloned()
        .ok_or_else(|| format!("\"{place}\" is not one of the approved folders in Settings."))
}

#[derive(Debug)]
struct Found {
    path: PathBuf,
    /// The spoken name is the whole name, not just part of it.
    exact: bool,
}

fn words(text: &str) -> Vec<String> {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_lowercase)
        .collect()
}

/// Exact matches first, then shorter names. `folder` limits the kind; `None` allows both.
/// Hidden entries and links are skipped.
fn search(name: &str, folder: Option<bool>, roots: &[PathBuf]) -> Vec<Found> {
    let wanted = words(name);
    if wanted.is_empty() {
        return Vec::new();
    }
    let joined = wanted.concat();
    let mut queue: Vec<(PathBuf, usize)> = roots.iter().rev().map(|r| (r.clone(), 0)).collect();
    let (mut found, mut seen) = (Vec::new(), 0);
    while let Some((dir, depth)) = queue.pop() {
        for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
            seen += 1;
            if seen > MAX_ENTRIES {
                break;
            }
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            let file_name = entry.file_name().to_string_lossy().into_owned();
            if file_name.starts_with('.') || kind.is_symlink() {
                continue;
            }
            let path = entry.path();
            if kind.is_dir() && depth < MAX_DEPTH {
                queue.push((path.clone(), depth + 1));
            }
            if folder.is_some_and(|f| f != kind.is_dir()) {
                continue;
            }
            let have = words(&file_name);
            let stem = path.file_stem().and_then(OsStr::to_str).unwrap_or_default();
            let exact = have.concat() == joined || words(stem).concat() == joined;
            if exact || wanted.iter().all(|w| have.contains(w)) {
                found.push(Found { path, exact });
            }
        }
    }
    found.sort_by_key(|f| (!f.exact, f.path.as_os_str().len(), f.path.clone()));
    found
}

/// For anything that changes a file: the name must match exactly one, never a guess.
fn only_exact(name: &str, folder: bool, roots: &[PathBuf]) -> Result<PathBuf, String> {
    let mut found = search(name, Some(folder), roots);
    let exact = found.iter().filter(|f| f.exact).count();
    match exact {
        1 => Ok(found.swap_remove(0).path),
        0 if found.is_empty() => Err(missing(name, folder)),
        0 => Err(format!("No exact match. Did you mean: {}", list(&found))),
        _ => {
            found.truncate(exact);
            Err(format!(
                "Several have that name, so I did nothing: {}",
                list(&found)
            ))
        }
    }
}

fn list(found: &[Found]) -> String {
    let names: Vec<String> = found
        .iter()
        .take(SHOWN)
        .map(|f| f.path.display().to_string())
        .collect();
    names.join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Tree(PathBuf);

    impl Drop for Tree {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn tree() -> Tree {
        let root = std::env::temp_dir().join(format!("vox-files-{}", std::process::id()));
        for dir in ["Documents/old", "Downloads", "Documents/.hidden"] {
            fs::create_dir_all(root.join(dir)).unwrap();
        }
        for file in [
            "Documents/notes.txt",
            "Documents/meeting notes.txt",
            "Documents/report.pdf",
            "Documents/old/report.pdf",
            "Documents/.hidden/secret.txt",
        ] {
            fs::write(root.join(file), "x").unwrap();
        }
        Tree(root)
    }

    #[test]
    fn plans_only_what_it_can_identify() {
        let tree = tree();
        let folders = [tree.0.join("Documents"), tree.0.join("Downloads")];
        let act = |request| match plan(request, &folders) {
            Ok(Plan::Act(action)) => action,
            other => panic!("{other:?}"),
        };
        let file = |f: &str| tree.0.join(f);

        assert_eq!(
            act(FileRequest::Delete {
                name: "notes".into(),
                folder: false
            }),
            Action::Delete(file("Documents/notes.txt"))
        );
        assert_eq!(
            act(FileRequest::Rename {
                name: "notes".into(),
                to: "ideas".into()
            }),
            Action::Move {
                from: file("Documents/notes.txt"),
                to: file("Documents/ideas.txt")
            }
        );
        assert_eq!(
            act(FileRequest::CreateFolder {
                name: "Projects".into(),
                place: Some("downloads".into())
            }),
            Action::CreateFolder(file("Downloads/Projects"))
        );
        assert_eq!(
            act(FileRequest::Open {
                name: "report".into(),
                folder: false
            }),
            Action::OpenFile(file("Documents/report.pdf"))
        );
        // Two files are called "report", a part of a name is not enough, hidden is invisible.
        for name in ["report", "meeting", "secret"] {
            let request = FileRequest::Delete {
                name: name.into(),
                folder: false,
            };
            assert!(plan(request, &folders).is_err(), "{name}");
        }
        for bad in ["../escape", "a/b", ".hidden", ""] {
            let request = FileRequest::CreateFolder {
                name: bad.into(),
                place: None,
            };
            assert!(plan(request, &folders).is_err(), "{bad}");
        }
    }
}
