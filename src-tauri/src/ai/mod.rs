//! Free-form commands through a local Ollama model or an online provider.
//!
//! A model cannot run anything. It only picks one entry from a fixed list, which is turned
//! into the same typed request as a spoken command and checked by the permission gate.
pub mod chat;
pub mod code;
pub mod explain;
pub mod online;
pub mod search;
pub mod vision;

use crate::{
    assistant::intent::{self, FileRequest, SystemPart},
    security::{permissions::Action, Provider},
};
use serde::Deserialize;
use serde_json::{json, Value};
use std::time::Duration;

const ACTIONS: [&str; 19] = [
    "open_app",
    "open_browser",
    "open_website",
    "web_search",
    "youtube_search",
    "volume_up",
    "volume_down",
    "mute",
    "unmute",
    "lock_screen",
    "screenshot",
    "create_folder",
    "find_file",
    "open_file",
    "delete_file",
    "rename_file",
    "move_file",
    "system_status",
    "none",
];

const INSTRUCTIONS: &str = "You turn one spoken request to a desktop assistant into JSON. \
Pick exactly one action. Use \"name\" for the app, website address, search words, or file or \
folder name, copying names exactly as spoken. Use \"to\" for the new name (rename_file) or the \
destination folder (move_file, create_folder). Leave unused fields empty. Use \"none\" for \
chat, questions, statements, negations such as \"do not\", several requests at once, or \
anything the list cannot do. \
Something being too loud means volume_down; too quiet means volume_up.";

#[derive(Debug, PartialEq)]
pub enum Understood {
    Do(Action),
    File(FileRequest),
    System(SystemPart),
    /// Words to answer with. Never produced by the command model.
    Say(String),
}

#[derive(Deserialize)]
struct Choice {
    action: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    to: String,
}

fn client(seconds: u64) -> Result<reqwest::Client, String> {
    // No proxy and no redirects: the words must stay on this computer.
    reqwest::Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(seconds))
        .build()
        .map_err(|e| e.to_string())
}

fn unreachable(error: reqwest::Error) -> String {
    if error.is_timeout() {
        "The local AI took too long. Try again, or use a smaller model.".into()
    } else {
        "Ollama is not running, so only the basic commands work.".into()
    }
}

/// The only shape an answer may take.
fn schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "action": { "type": "string", "enum": ACTIONS },
            "name": { "type": "string" },
            "to": { "type": "string" }
        },
        "required": ["action", "name", "to"],
        "additionalProperties": false
    })
}

/// Which models may be asked. Local is tried first when both are set (hybrid mode).
pub struct Setup {
    /// Ollama address and model.
    pub local: Option<(String, String)>,
    /// Online provider and model.
    pub online: Option<(Provider, String)>,
    /// What the user asked to have remembered, newest first.
    pub notes: Vec<String>,
    /// Notes go to the online provider only if the user turned this on.
    pub share_notes: bool,
}

/// What was meant by words that are not a built-in command.
pub async fn interpret(
    setup: &Setup,
    text: &str,
    sent_online: &mut bool,
) -> Result<Option<Understood>, String> {
    let mut local = Ok(None);
    if let Some((url, model)) = &setup.local {
        local = understand(url, model, text).await;
        if matches!(local, Ok(Some(_))) {
            return local;
        }
    }
    match &setup.online {
        Some((provider, model)) => ask_online(*provider, model, text, sent_online).await,
        None => local,
    }
}

async fn ask_online(
    provider: Provider,
    model: &str,
    text: &str,
    sent_online: &mut bool,
) -> Result<Option<Understood>, String> {
    let content = online::ask(provider, model, text, sent_online).await?;
    Ok(read_content(&content, text))
}

/// Sends a fixed sample command, so no words of the user's leave the computer.
pub async fn online_status(provider: Provider, model: &str) -> Result<String, String> {
    match ask_online(provider, model, "please bring up firefox", &mut false).await? {
        Some(_) => Ok(format!("{model} answered. Online AI is ready.")),
        None => Ok(format!("{model} answered, but not as expected.")),
    }
}

/// Asks the local model what was meant. `Ok(None)` means it is not something Neo does.
pub async fn understand(url: &str, model: &str, text: &str) -> Result<Option<Understood>, String> {
    let body = json!({
        "model": model,
        "stream": false,
        "keep_alive": "10m",
        "options": { "temperature": 0 },
        "format": schema(),
        "messages": [
            { "role": "system", "content": INSTRUCTIONS },
            { "role": "user", "content": text }
        ]
    });
    let response = client(60)?
        .post(format!("{}/api/chat", url.trim_end_matches('/')))
        .header("Content-Type", "application/json")
        .body(body.to_string())
        .send()
        .await
        .map_err(unreachable)?;
    if response.status() == reqwest::StatusCode::NOT_FOUND {
        return Err(format!("The model is missing. Run: ollama pull {model}"));
    }
    if !response.status().is_success() {
        return Err(format!("Ollama reported an error ({}).", response.status()));
    }
    let reply = response.bytes().await.map_err(unreachable)?;
    Ok(read_reply(&reply, text))
}

fn read_reply(reply: &[u8], spoken: &str) -> Option<Understood> {
    let reply: Value = serde_json::from_slice(reply).ok()?;
    read_content(reply["message"]["content"].as_str()?, spoken)
}

fn read_content(content: &str, spoken: &str) -> Option<Understood> {
    let choice: Choice = serde_json::from_str(content).ok()?;
    decide(choice, spoken)
}

/// Whether every word of `part` was actually said. Stops a model inventing file names.
fn was_said(part: &str, spoken: &str) -> bool {
    let words = |s: &str| -> Vec<String> {
        s.to_lowercase()
            .replace(" dot ", ".")
            .split(|c: char| !c.is_alphanumeric())
            .filter(|w| !w.is_empty())
            .map(String::from)
            .collect()
    };
    let said = words(spoken);
    let part = words(part);
    !part.is_empty() && part.iter().all(|w| said.contains(w))
}

/// A small model will pick an action for almost any sound, such as "volume up" for "hey".
/// So an action that carries no name is accepted only if the words point to it.
fn has_cue(action: &str, spoken: &str) -> bool {
    const SOUND: &[&str] = &[
        "volume", "sound", "audio", "speaker", "loud", "quiet", "noise", "noisy", "hear", "soft",
        "low", "mute", "unmute", "silent", "silence", "shut",
    ];
    let cues: &[&str] = match action {
        "volume_up" | "volume_down" | "mute" | "unmute" => SOUND,
        "lock_screen" => &["lock"],
        "create_folder" => &["folder", "directory"],
        "screenshot" => &["screenshot", "screen", "capture", "snapshot", "picture"],
        "open_browser" => &["browser", "browse", "internet", "web", "online", "google"],
        "system_status" => &[
            "cpu",
            "processor",
            "ram",
            "memory",
            "disk",
            "storage",
            "space",
            "system",
            "computer",
            "laptop",
            "performance",
            "status",
            "slow",
        ],
        _ => return true,
    };
    spoken
        .to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        // Longer cues also cover endings, as in "louder" or "speakers".
        .any(|word| {
            cues.iter()
                .any(|cue| word == *cue || (cue.len() >= 4 && word.starts_with(cue)))
        })
}

fn decide(choice: Choice, spoken: &str) -> Option<Understood> {
    if !has_cue(&choice.action, spoken) {
        return None;
    }
    let name = choice.name.trim().to_string();
    let to = choice.to.trim().to_string();
    let named = || (!name.is_empty()).then(|| name.clone());
    // File names must come from the user's own words.
    let said = |part: &str| was_said(part, spoken).then(|| part.to_string());
    // Reuses the exact wording rules of the built-in commands.
    let basic = |command: String| intent::parse(&command).map(Understood::Do);
    let place = || (!to.is_empty()).then(|| to.to_lowercase());

    Some(match choice.action.as_str() {
        "open_app" => Understood::Do(Action::OpenApp(said(&named()?)?.to_lowercase())),
        "open_browser" => Understood::Do(Action::OpenUrl("https://www.google.com".into())),
        // The model may add ".com", so only the main part has to have been said.
        "open_website" => {
            let site = named()?;
            let address = site
                .trim_start_matches("https://")
                .trim_start_matches("www.");
            said(address.split('.').next()?)?;
            return basic(format!("open {site}"));
        }
        "web_search" => return basic(format!("search for {}", said(&named()?)?)),
        "youtube_search" => return basic(format!("search youtube for {}", said(&named()?)?)),
        "volume_up" => Understood::Do(Action::ChangeVolume { up: true }),
        "volume_down" => Understood::Do(Action::ChangeVolume { up: false }),
        "mute" => Understood::Do(Action::Mute(true)),
        "unmute" => Understood::Do(Action::Mute(false)),
        "lock_screen" => Understood::Do(Action::LockScreen),
        "screenshot" => Understood::Do(Action::TakeScreenshot),
        "system_status" => Understood::System(SystemPart::All),
        "create_folder" => Understood::File(FileRequest::CreateFolder {
            name: said(&name)?,
            place: place(),
        }),
        "find_file" => Understood::File(FileRequest::Find(said(&name)?)),
        "open_file" => Understood::File(FileRequest::Open {
            name: said(&name)?,
            folder: was_said("folder", spoken),
        }),
        "delete_file" => Understood::File(FileRequest::Delete {
            name: said(&name)?,
            folder: was_said("folder", spoken),
        }),
        "rename_file" => Understood::File(FileRequest::Rename {
            name: said(&name)?,
            to: said(&to)?,
        }),
        "move_file" => Understood::File(FileRequest::Move {
            name: said(&name)?,
            place: said(&to)?.to_lowercase(),
        }),
        _ => return None,
    })
}

/// A short report for the Settings screen.
pub async fn status(url: &str, model: &str) -> Result<String, String> {
    let response = client(5)?
        .get(format!("{}/api/tags", url.trim_end_matches('/')))
        .send()
        .await
        .map_err(unreachable)?;
    let reply = response.bytes().await.map_err(unreachable)?;
    let tags: Value = serde_json::from_slice(&reply)
        .map_err(|_| "That address did not answer like Ollama.".to_string())?;
    let installed = tags["models"].as_array().is_some_and(|models| {
        models.iter().any(|m| {
            m["name"]
                .as_str()
                .is_some_and(|n| n == model || n == format!("{model}:latest"))
        })
    });
    if installed {
        Ok(format!("Ollama is running and {model} is ready."))
    } else {
        Err(format!("Ollama is running. Now run: ollama pull {model}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn answer(action: &str, name: &str, to: &str, spoken: &str) -> Option<Understood> {
        let content = json!({ "action": action, "name": name, "to": to }).to_string();
        let reply = json!({ "message": { "content": content } }).to_string();
        read_reply(reply.as_bytes(), spoken)
    }

    #[test]
    fn turns_choices_into_typed_requests() {
        assert_eq!(
            answer("open_app", "Firefox", "", "bring up firefox"),
            Some(Understood::Do(Action::OpenApp("firefox".into())))
        );
        assert_eq!(
            answer("volume_down", "", "", "it is too loud"),
            Some(Understood::Do(Action::ChangeVolume { up: false }))
        );
        assert_eq!(
            answer("delete_file", "notes", "", "get rid of the file notes"),
            Some(Understood::File(FileRequest::Delete {
                name: "notes".into(),
                folder: false
            }))
        );
    }

    #[test]
    fn ignores_actions_the_words_do_not_point_to() {
        for spoken in ["hey", "something fishy", "okay then", "thank you"] {
            for action in [
                "volume_up",
                "volume_down",
                "mute",
                "lock_screen",
                "screenshot",
            ] {
                assert_eq!(
                    answer(action, "", "", spoken),
                    None,
                    "{action} for {spoken}"
                );
            }
            assert_eq!(answer("open_app", "Firefox", "", spoken), None);
            assert_eq!(answer("web_search", "cats", "", spoken), None);
        }
        assert!(answer("volume_up", "", "", "make it louder").is_some());
        assert!(answer("volume_up", "", "", "I can't hear anything").is_some());
        assert!(answer("open_browser", "", "", "bring up my browser").is_some());
    }

    #[test]
    fn refuses_anything_off_the_list_or_invented() {
        assert_eq!(answer("none", "", "", "how are you"), None);
        assert_eq!(answer("run_command", "rm -rf /", "", "clean up"), None);
        assert_eq!(answer("shutdown", "", "", "turn off"), None);
        assert_eq!(answer("open_app", " ", "", "open it"), None);
        assert_eq!(answer("delete_file", "taxes", "", "clean my files"), None);
        assert_eq!(
            answer("rename_file", "notes", "x", "rename notes please"),
            None
        );
        assert_eq!(read_reply(b"not json", "hello"), None);
    }
}
