//! Background lifecycle: showing, hiding, tray and activation shortcut.
use crate::{
    ai::{self, Understood},
    audio::{self, Event, Outcome, Recorder},
    automation::{self, files},
    commands::AppState,
    config::{AiMode, Settings},
    database::{Database, WAITING},
    monitor,
    platform::{self, ShortcutMethod, ShortcutStatus},
    security::permissions::{Action, Decision, Gate, Prompt},
    speech::{cloud, engine, model::ModelStore, tts::Speaker},
};
pub mod handsfree;
pub mod intent;

/// How many replies are being read aloud right now.
static SPEAKING: AtomicUsize = AtomicUsize::new(0);
use intent::NoteRequest;

use intent::CodeRequest;
use serde::Serialize;
use std::{
    path::PathBuf,
    sync::{
        atomic::{AtomicUsize, Ordering},
        Mutex,
    },
    time::{Duration, Instant},
};
use tauri::{
    menu::{Menu, MenuItem},
    tray::TrayIconBuilder,
    AppHandle, Emitter, Manager,
};
use tauri_plugin_global_shortcut::GlobalShortcutExt;

/// Whether closing the window keeps Neo running (true only if the tray exists).
pub struct Background(pub bool);

pub fn show(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        // Failures here are cosmetic (for example a compositor refusing focus).
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
        let _ = window.emit("vox://activated", ());
    }
}

/// The shortcut and `vox --activate`: the first press listens, the next one stops.
pub fn activate(app: &AppHandle) {
    if app.state::<handsfree::HandsFree>().is_on() {
        // The shortcut also switches hands-free off.
        handsfree::stop(app);
    } else if app.state::<Recorder>().is_listening() {
        app.state::<Recorder>().stop();
    } else {
        show(app);
        listen(app);
    }
}

fn settings_of(app: &AppHandle) -> Settings {
    app.state::<AppState>()
        .db
        .lock()
        .ok()
        .and_then(|db| db.load_settings().ok())
        .unwrap_or_default()
}

/// What the interface needs to add one exchange to the transcript.
#[derive(Clone, Serialize)]
struct Reply {
    heard: String,
    reply: String,
    millis: u64,
}

/// Works out and carries out one command, whether it was spoken or typed.
/// `started` is when the user finished giving it. `uploaded` means the recording was
/// sent away to be turned into text.
fn respond(
    app: &AppHandle,
    settings: &Settings,
    text: String,
    started: Instant,
    uploaded: bool,
) -> Outcome {
    // A failed emit only means the window is closing.
    let _ = app.emit("vox://thinking", true);
    let mut source = "Built-in";
    let (result, confirm) = match intent::parse_note(&text) {
        Some(request) => (notebook(app, request), None),
        None => {
            let mut ai_setup = ai_setup(settings);
            ai_setup.notes = saved_notes(app);
            command(
                &app.state::<Gate>(),
                &text,
                &settings.approved_folders,
                &ai_setup,
                settings.automation_enabled,
                &mut source,
                || hide_for_capture(app),
            )
        }
    };
    if uploaded {
        source = "Sent online";
    }
    conclude(app, settings, text, result, confirm, source, started)
}

/// Records, shows and speaks a finished exchange.
fn conclude(
    app: &AppHandle,
    settings: &Settings,
    text: String,
    result: String,
    confirm: Option<Prompt>,
    source: &str,
    started: Instant,
) -> Outcome {
    if settings.save_history {
        record(app, |db| db.add_history(&text, &result, source));
    }
    let _ = app.emit("vox://thinking", false);
    let _ = app.emit(
        "vox://reply",
        Reply {
            heard: text.clone(),
            reply: result.clone(),
            millis: u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX),
        },
    );
    match &confirm {
        Some(prompt) => speak(
            app,
            format!(
                "Please confirm. {}",
                prompt.summary.split("\n\n").next().unwrap_or_default()
            ),
        ),
        // Only the summary of a long answer is read aloud.
        None => speak(
            app,
            result.split("\n\n").next().unwrap_or_default().to_string(),
        ),
    }
    Outcome {
        message: result,
        transcript: Some(text),
        confirm,
    }
}

/// A question about a picture the user attached and sent.
pub fn ask_image(app: &AppHandle, question: &str, jpeg: &str) -> Result<(), String> {
    if app.state::<Recorder>().is_listening() {
        return Err("Stop listening before sending a picture.".into());
    }
    let question: String = question.trim().chars().take(500).collect();
    let question = if question.is_empty() {
        "What is in this picture?".to_string()
    } else {
        question
    };
    app.state::<Speaker>().stop();
    let started = Instant::now();
    let settings = settings_of(app);
    let _ = app.emit("vox://thinking", true);
    let mut sent_online = false;
    let result = tauri::async_runtime::block_on(ai::vision::describe(
        &ai_setup(&settings),
        &question,
        jpeg,
        &mut sent_online,
    ))
    .unwrap_or_else(|message| message);
    let source = if sent_online {
        "Sent online"
    } else {
        "Built-in"
    };
    let heard = format!("{question} [picture]");
    let outcome = conclude(app, &settings, heard, result, None, source, started);
    let status = app.state::<Recorder>().publish(outcome);
    let _ = app.emit("vox://listening", status);
    Ok(())
}

/// Adds something that happened after a click to the transcript.
pub(crate) fn announce(app: &AppHandle, heard: &str, reply: &str) {
    // A failed emit only means the window is closing.
    let _ = app.emit(
        "vox://reply",
        Reply {
            heard: heard.to_string(),
            reply: reply.to_string(),
            millis: 0,
        },
    );
}

/// A command typed into the window.
pub fn run_text(app: &AppHandle, text: &str) -> Result<(), String> {
    let text: String = text.trim().chars().take(500).collect();
    if text.is_empty() {
        return Ok(());
    }
    if app.state::<Recorder>().is_listening() {
        return Err("Turn off hands-free or stop listening before typing a command.".into());
    }
    app.state::<Speaker>().stop();
    let outcome = respond(app, &settings_of(app), text, Instant::now(), false);
    let status = app.state::<Recorder>().publish(outcome);
    let _ = app.emit("vox://listening", status);
    Ok(())
}

pub fn listen(app: &AppHandle) {
    app.state::<Speaker>().stop();
    let settings = settings_of(app);
    let microphone = settings.microphone.clone();
    let model = app.state::<ModelStore>().path(settings.whisper_model);
    let handle = app.clone();
    let language = settings.language.code();
    let finish = move |samples: Vec<f32>| {
        let cloud = settings.cloud_speech && settings.ai_mode != AiMode::Local;
        if !cloud && !model.is_file() {
            let recorded = audio::summary(&samples);
            return Outcome::message(format!(
                "{recorded} Download the speech model in Settings to get text."
            ));
        }
        let started = Instant::now();
        let _ = handle.emit("vox://thinking", true);
        // The local model stays as the fallback if Gemini cannot help.
        let online = cloud
            .then(|| {
                tauri::async_runtime::block_on(cloud::transcribe(
                    &settings.gemini_model,
                    language,
                    &samples,
                ))
                .map_err(|e| eprintln!("cloud speech: {e}"))
                .ok()
            })
            .flatten();
        let uploaded = online.is_some();
        let heard = match online {
            Some(text) => Ok(text),
            None if model.is_file() => engine::transcribe(&model, language, &samples),
            None => Err(
                "Gemini could not turn that into text, and no local model is \
                         downloaded."
                    .into(),
            ),
        };
        let outcome = match heard {
            Ok(text) if text.is_empty() => Outcome::message("No words were recognised. Try again."),
            Ok(text) => respond(&handle, &settings, text, started, uploaded),
            Err(message) => Outcome::message(message),
        };
        let _ = handle.emit("vox://thinking", false);
        outcome
    };
    let events = app.clone();
    app.state::<Recorder>()
        .start(microphone, finish, move |event| {
            // A failed emit only means the window is closing.
            let _ = match event {
                Event::Status(status) => events.emit("vox://listening", status),
                Event::Level(level) => events.emit("vox://level", level),
            };
        });
}

/// Says it aloud in the background, if the user turned spoken replies on.
pub fn speak(app: &AppHandle, text: String) {
    let enabled = app
        .state::<AppState>()
        .db
        .lock()
        .ok()
        .and_then(|db| db.load_settings().ok())
        .is_some_and(|s| s.voice_replies);
    if enabled {
        let app = app.clone();
        // Counted before the thread starts, so hands-free never records over it.
        SPEAKING.fetch_add(1, Ordering::SeqCst);
        std::thread::spawn(move || {
            // These only drive the animation.
            let _ = app.emit("vox://speaking", true);
            if let Err(e) = app.state::<Speaker>().say(&text) {
                eprintln!("speech: {e}");
            }
            let _ = app.emit("vox://speaking", false);
            SPEAKING.fetch_sub(1, Ordering::SeqCst);
        });
    }
}

/// Keeps Neo itself out of the screenshot. The shortcut brings it back.
fn hide_for_capture(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.hide();
        std::thread::sleep(Duration::from_millis(400));
    }
}

/// Runs what was said, if it can be understood. Returns a report, and a question if the
/// action needs the user's click first.
fn command(
    gate: &Gate,
    text: &str,
    folders: &[PathBuf],
    ai_setup: &ai::Setup,
    pilot: bool,
    source: &mut &'static str,
    before_capture: impl Fn(),
) -> (String, Option<Prompt>) {
    let mut note = None;
    let understood = understand(text, ai_setup, source).and_then(|understood| {
        let acts = matches!(understood, Understood::Do(_) | Understood::File(_));
        if acts && !pilot {
            Err("Pilot mode is off, Sir, so I will not act on the computer.".into())
        } else {
            Ok(understood)
        }
    });
    let planned = understood.and_then(|understood| match understood {
        Understood::File(request) => files::plan(request, folders),
        Understood::Say(words) => Ok(files::Plan::Reply(words)),
        Understood::System(part) => monitor::read(home_folder().as_deref())
            .map(|stats| files::Plan::Reply(monitor::report(part, &stats))),
        Understood::Do(action) => {
            if action == Action::TakeScreenshot {
                before_capture();
            }
            let action = automation::resolve(action);
            let searched = action.clone();
            let action = intent::follow_up(action, text, recently_on_youtube());
            if action != searched {
                note = Some("Searching YouTube, because you just opened it.");
            }
            Ok(files::Plan::Act(action))
        }
    });
    let result = planned.and_then(|plan| match plan {
        files::Plan::Reply(reply) => Ok((reply, None)),
        files::Plan::Act(action) => match gate.request(remember(action), folders)? {
            Decision::Run(approved) => {
                let done = automation::run(approved)?;
                Ok((note.map_or(done, String::from), None))
            }
            Decision::Ask { id, summary } => Ok((WAITING.into(), Some(Prompt { id, summary }))),
        },
    });
    result.unwrap_or_else(|message| (message, None))
}

pub fn home_folder() -> Option<PathBuf> {
    let name = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
    std::env::var_os(name).map(PathBuf::from)
}

/// When Neo last opened YouTube. Kept in memory only: Neo cannot see the browser's tabs.
static YOUTUBE_SINCE: Mutex<Option<Instant>> = Mutex::new(None);
const FOLLOW_UP: Duration = Duration::from_secs(10 * 60);

fn recently_on_youtube() -> bool {
    YOUTUBE_SINCE
        .lock()
        .is_ok_and(|since| since.is_some_and(|at| at.elapsed() < FOLLOW_UP))
}

/// Opening another website or app means the user has moved on from YouTube.
fn remember(action: Action) -> Action {
    if let Ok(mut since) = YOUTUBE_SINCE.lock() {
        match &action {
            Action::OpenUrl(url) => {
                *since = url
                    .starts_with("https://www.youtube.com")
                    .then(Instant::now);
            }
            Action::OpenApp(_) => *since = None,
            _ => {}
        }
    }
    action
}

/// Exact commands are matched first, instantly. Only other wording goes to a model.
fn understand(
    text: &str,
    ai_setup: &ai::Setup,
    source: &mut &'static str,
) -> Result<Understood, String> {
    if intent::is_greeting(text) {
        return Ok(Understood::Say("At your service, Sir.".into()));
    }
    if let Some(request) = intent::parse_file(text) {
        return Ok(Understood::File(request));
    }
    match intent::parse_code(text) {
        Some(CodeRequest::Run) => {
            let code = ai::code::last()
                .ok_or("I have not written a program yet. Ask me to write one first.")?;
            return Ok(Understood::Do(Action::RunCode(code)));
        }
        Some(CodeRequest::Write(request)) => {
            let mut sent_online = false;
            let written = tauri::async_runtime::block_on(ai::code::write(
                ai_setup,
                &request,
                &mut sent_online,
            ));
            *source = if sent_online {
                "Sent online"
            } else {
                "Local AI"
            };
            return written.map(Understood::Say);
        }
        None => {}
    }
    if let Some(query) = intent::parse_lookup(text) {
        *source = "Sent online";
        let mut sent_online = false;
        return tauri::async_runtime::block_on(ai::search::look_up(
            ai_setup,
            &query,
            &mut sent_online,
        ))
        .map(Understood::Say);
    }
    if intent::asks_to_explain(text) {
        return explain(ai_setup, source).map(Understood::Say);
    }
    if let Some(part) = intent::parse_system(text) {
        return Ok(Understood::System(part));
    }
    if let Some(action) = intent::parse(text) {
        return Ok(Understood::Do(action));
    }
    if let Some(reason) = intent::unsupported(text) {
        return Err(reason.into());
    }
    let unknown = "Not a command I know yet. Try \"open Firefox\" or \"volume up\".";
    if ai_setup.local.is_none() && ai_setup.online.is_none() {
        return Err(unknown.into());
    }
    let mut sent_online = false;
    let understood = tauri::async_runtime::block_on(async {
        match ai::interpret(ai_setup, text, &mut sent_online).await? {
            Some(command) => Ok(command),
            // Not something to do, so answer it.
            None => ai::chat::reply(ai_setup, text, &mut sent_online)
                .await
                .map(Understood::Say),
        }
    });
    if sent_online {
        *source = "Sent online";
    } else if ai_setup.local.is_some() {
        *source = "Local AI";
    }
    understood
}

fn explain(ai_setup: &ai::Setup, source: &mut &'static str) -> Result<String, String> {
    let copied = platform::read_clipboard()?;
    let mut sent_online = false;
    let answer =
        tauri::async_runtime::block_on(ai::explain::explain(ai_setup, &copied, &mut sent_online));
    if sent_online {
        *source = "Sent online";
    } else if ai_setup.local.is_some() {
        *source = "Local AI";
    }
    answer
}

fn saved_notes(app: &AppHandle) -> Vec<String> {
    app.state::<AppState>()
        .db
        .lock()
        .ok()
        .and_then(|db| db.notes().ok())
        .map(|notes| notes.into_iter().map(|n| n.text).collect())
        .unwrap_or_default()
}

/// Carries out "remember", "what do you remember" and "forget that".
fn notebook(app: &AppHandle, request: NoteRequest) -> String {
    let state = app.state::<AppState>();
    let Ok(db) = state.db.lock() else {
        return "I could not open my notes.".into();
    };
    let done = match request {
        NoteRequest::Save(text) => {
            let text: String = ai::explain::redact(&text).chars().take(300).collect();
            db.add_note(&text).map(|saved| {
                if saved {
                    format!("Noted: {text}")
                } else {
                    "My notes are full. Delete some on the Dashboard.".into()
                }
            })
        }
        NoteRequest::Recall => db.notes().map(|notes| {
            if notes.is_empty() {
                return "Nothing yet. Say \"remember that\" followed by what to keep.".into();
            }
            let recent: Vec<&str> = notes.iter().take(5).map(|n| n.text.as_str()).collect();
            format!(
                "I hold {} notes. The latest: {}.",
                notes.len(),
                recent.join(". ")
            )
        }),
        NoteRequest::ForgetLast => db.notes().and_then(|notes| match notes.first() {
            None => Ok("There is nothing to forget.".into()),
            Some(note) => db.delete_note(note.id).map(|()| {
                // Earlier answers may still mention it.
                ai::chat::forget();
                format!("Forgotten: {}", note.text)
            }),
        }),
    };
    done.unwrap_or_else(|e| {
        eprintln!("notes: {e}");
        "I could not update my notes.".into()
    })
}

/// History is a convenience: a failure to write it never fails the command.
pub fn record(app: &AppHandle, write: impl FnOnce(&Database) -> rusqlite::Result<()>) {
    if let Ok(db) = app.state::<AppState>().db.lock() {
        if let Err(e) = write(&db) {
            eprintln!("history: {e}");
        }
    }
}

/// Local mode never goes online, and online mode never needs Ollama.
fn ai_setup(settings: &Settings) -> ai::Setup {
    let (provider, model) = settings.online();
    ai::Setup {
        local: (settings.ai_mode != AiMode::Online)
            .then(|| (settings.ollama_url.clone(), settings.ollama_model.clone())),
        online: (settings.ai_mode != AiMode::Local).then(|| (provider, model.to_string())),
        notes: Vec::new(),
        share_notes: settings.share_notes_online,
    }
}

/// Registers the shortcut with the method that works on this desktop.
pub fn apply_shortcut(app: &AppHandle, accelerator: &str) -> ShortcutStatus {
    let manager = app.global_shortcut();
    let _ = manager.unregister_all();
    match platform::shortcut_method() {
        ShortcutMethod::Builtin => match manager.register(accelerator) {
            Ok(()) => ShortcutStatus::new("builtin", "Shortcut active."),
            Err(e) => {
                eprintln!("shortcut registration failed: {e}");
                ShortcutStatus::new(
                    "error",
                    "Could not register it. Another app may be using it.",
                )
            }
        },
        ShortcutMethod::Gnome => platform::gnome_status(accelerator),
        ShortcutMethod::Manual => ShortcutStatus::new(
            "manual",
            "On Wayland, add the command below to your desktop's keyboard shortcuts.",
        ),
    }
}

pub fn create_tray(app: &AppHandle) -> tauri::Result<()> {
    let open = MenuItem::with_id(app, "open", "Open Neo", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&open, &quit])?;
    let mut tray = TrayIconBuilder::new()
        .menu(&menu)
        .tooltip("Neo")
        .on_menu_event(|app, event| match event.id.as_ref() {
            "open" => show(app),
            "quit" => app.exit(0),
            _ => {}
        });
    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }
    tray.build(app)?;
    Ok(())
}
