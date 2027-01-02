//! Hands-free mode: listens again and again until switched off. It is off at every start and
//! acts only on sentences that begin with the assistant's name. Finding the name always
//! happens on this computer; nothing overheard is sent anywhere.
use super::{respond, settings_of, speak, SPEAKING};
use crate::{
    audio::{Event, Outcome, Recorder},
    config::AiMode,
    speech::{cloud, engine, model::ModelStore},
};
use std::{
    sync::{
        atomic::{AtomicU64, Ordering},
        Mutex, PoisonError,
    },
    thread,
    time::{Duration, Instant},
};
use tauri::{AppHandle, Emitter, Manager};

/// Switches itself off after this long without being addressed.
const FORGOTTEN: Duration = Duration::from_secs(300);
/// A confirmation can no longer be used after this long.
const QUESTION: Duration = Duration::from_secs(60);
const HINT: &str = "Hands-free is on. Start with \"Neo\", or say \"Neo, stop listening\".";

/// Odd while hands-free is on. Each switch moves on, so an old loop knows to leave.
#[derive(Default)]
pub struct HandsFree {
    turn: AtomicU64,
    last_addressed: Mutex<Option<Instant>>,
}

impl HandsFree {
    pub fn is_on(&self) -> bool {
        self.turn.load(Ordering::SeqCst) % 2 == 1
    }

    fn addressed_now(&self) {
        *self
            .last_addressed
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = Some(Instant::now());
    }

    fn forgotten(&self) -> bool {
        self.last_addressed
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .is_none_or(|t| t.elapsed() > FORGOTTEN)
    }
}

pub fn start(app: &AppHandle) -> Result<(), String> {
    let state = app.state::<HandsFree>();
    if state.is_on() {
        return Ok(());
    }
    let settings = settings_of(app);
    let model = app.state::<ModelStore>().path(settings.whisper_model);
    if !model.is_file() {
        return Err("Download a speech model in Settings first.".into());
    }
    app.state::<Recorder>().stop();
    let turn = state.turn.fetch_add(1, Ordering::SeqCst) + 1;
    state.addressed_now();
    // A failed emit only means the window is closing.
    let _ = app.emit("vox://handsfree", true);
    let app = app.clone();
    thread::spawn(move || run(&app, turn));
    Ok(())
}

pub fn stop(app: &AppHandle) {
    let state = app.state::<HandsFree>();
    let turn = state.turn.load(Ordering::SeqCst);
    if turn % 2 == 1
        && state
            .turn
            .compare_exchange(turn, turn + 1, Ordering::SeqCst, Ordering::SeqCst)
            .is_ok()
    {
        app.state::<Recorder>().stop();
        let _ = app.emit("vox://handsfree", false);
    }
}

fn run(app: &AppHandle, turn: u64) {
    let current = || app.state::<HandsFree>().turn.load(Ordering::SeqCst) == turn;
    let pause = || thread::sleep(Duration::from_millis(100));
    let mut failures = 0;
    let mut asked: Option<Instant> = None;
    while current() {
        if app.state::<HandsFree>().forgotten() {
            stop(app);
            break;
        }
        // Wait out an unanswered question, Neo's own voice and any other recording.
        let waiting = app.state::<Recorder>().status().confirm.is_some()
            && asked.get_or_insert_with(Instant::now).elapsed() < QUESTION;
        if waiting || SPEAKING.load(Ordering::SeqCst) > 0 || app.state::<Recorder>().is_listening()
        {
            pause();
            continue;
        }
        asked = None;
        // A moment for the speakers to fall quiet.
        thread::sleep(Duration::from_millis(300));
        if !current() {
            break;
        }
        let began = Instant::now();
        listen_once(app, turn);
        while app.state::<Recorder>().is_listening() {
            pause();
        }
        // A quiet round lasts seconds. Ending at once, repeatedly, means a broken microphone.
        failures = if began.elapsed() < Duration::from_secs(1) {
            failures + 1
        } else {
            0
        };
        if failures >= 3 && current() {
            stop(app);
        }
    }
}

fn listen_once(app: &AppHandle, turn: u64) {
    let settings = settings_of(app);
    let microphone = settings.microphone.clone();
    let model = app.state::<ModelStore>().path(settings.whisper_model);
    let language = settings.language.code();
    let handle = app.clone();
    let finish = move |samples: Vec<f32>| {
        let ignored = || Outcome::message(HINT);
        // Switched off while recording: what was heard is dropped.
        if handle.state::<HandsFree>().turn.load(Ordering::SeqCst) != turn {
            return Outcome::message("Hands-free is off.");
        }
        let Ok(local) = engine::transcribe(&model, language, &samples) else {
            return ignored();
        };
        let Some(mut command) = addressed(&local) else {
            return ignored();
        };
        handle.state::<HandsFree>().addressed_now();
        let started = Instant::now();
        // Only speech meant for Neo may be sent to Gemini, if that was chosen.
        let mut uploaded = false;
        if settings.cloud_speech && settings.ai_mode != AiMode::Local {
            if let Ok(text) = tauri::async_runtime::block_on(cloud::transcribe(
                &settings.gemini_model,
                language,
                &samples,
            )) {
                uploaded = true;
                command = addressed(&text).unwrap_or(text);
            }
        }
        if asks_to_stop(&command) {
            stop(&handle);
            speak(&handle, "Hands-free off, Sir.".into());
            return Outcome::message("Hands-free off, Sir.");
        }
        let outcome = respond(&handle, &settings, command, started, uploaded);
        let _ = handle.emit("vox://thinking", false);
        outcome
    };
    let events = app.clone();
    app.state::<Recorder>()
        .start_until_quiet(microphone, finish, move |event| {
            let _ = match event {
                Event::Status(mut status) => {
                    if status.listening {
                        status.message = HINT.into();
                    }
                    events.emit("vox://listening", status)
                }
                Event::Level(level) => events.emit("vox://level", level),
            };
        });
}

/// The command after the name, if the sentence begins by addressing Neo.
fn addressed(text: &str) -> Option<String> {
    // Speech recognition writes the name in several ways.
    const NAMES: [&str; 5] = ["neo", "neil", "nio", "neyo", "neon"];
    let words: Vec<&str> = text.split_whitespace().collect();
    let bare = |w: &str| {
        w.trim_matches(|c: char| !c.is_alphanumeric())
            .to_lowercase()
    };
    let at = match words.first().map(|w| bare(w))?.as_str() {
        "hey" | "hi" | "hello" | "ok" | "okay" => 1,
        _ => 0,
    };
    if !NAMES.contains(&bare(words.get(at)?).as_str()) {
        return None;
    }
    let rest = words[at + 1..].join(" ");
    Some(if rest.is_empty() {
        "hello".into()
    } else {
        rest
    })
}

fn asks_to_stop(command: &str) -> bool {
    let words: String = command
        .to_lowercase()
        .chars()
        .filter(|c| c.is_alphanumeric() || *c == ' ')
        .collect();
    [
        "stop listening",
        "stop hands free",
        "hands free off",
        "handsfree off",
        "go to sleep",
    ]
    .contains(&words.trim())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn answers_only_to_its_name() {
        assert_eq!(
            addressed("Neo, open Firefox."),
            Some("open Firefox.".into())
        );
        assert_eq!(addressed("Hey Neil volume up"), Some("volume up".into()));
        assert_eq!(addressed("Neo."), Some("hello".into()));
        for other in ["open Firefox", "I saw Neo yesterday", "hey there", ""] {
            assert_eq!(addressed(other), None, "{other}");
        }
        assert!(asks_to_stop("Stop listening."));
        assert!(!asks_to_stop("stop listening to music"));
    }
}
