//! The only functions the React UI can call. All are async, so they stay off the UI thread.
use crate::database::{Entry, Note};
use crate::monitor::{self, Stats};
use crate::{
    assistant,
    audio::{self, Microphone, Outcome, Recorder, Status},
    automation,
    config::{Settings, WhisperModel},
    database::Database,
    platform::{self, ShortcutStatus},
    security::{
        self,
        permissions::{Action, Decision, Gate, Prompt},
        Provider,
    },
    speech::model::{ModelStatus, ModelStore},
};
use serde::Serialize;
use std::sync::{Mutex, MutexGuard};
use tauri::{AppHandle, Emitter, Manager, State};

pub struct AppState {
    pub db: Mutex<Database>,
    pub shortcut: Mutex<ShortcutStatus>,
}

#[derive(Serialize)]
pub struct AppInfo {
    version: &'static str,
    os: &'static str,
    session: &'static str,
}

fn lock<T>(mutex: &Mutex<T>) -> Result<MutexGuard<'_, T>, String> {
    mutex
        .lock()
        .map_err(|_| "Neo hit an internal error. Please restart it.".to_string())
}

fn storage<E: std::fmt::Display>(error: E) -> String {
    eprintln!("database: {error}");
    "Could not access the Neo database.".into()
}

#[tauri::command]
pub async fn app_info() -> AppInfo {
    AppInfo {
        version: env!("CARGO_PKG_VERSION"),
        os: std::env::consts::OS,
        session: platform::session(),
    }
}

#[tauri::command]
pub async fn list_microphones() -> Result<Vec<Microphone>, String> {
    audio::microphones()
}

#[tauri::command]
pub async fn listening_status(recorder: State<'_, Recorder>) -> Result<Status, String> {
    Ok(recorder.status())
}

#[tauri::command]
pub async fn start_listening(app: AppHandle) -> Result<(), String> {
    assistant::listen(&app);
    Ok(())
}

#[tauri::command]
pub async fn stop_listening(recorder: State<'_, Recorder>) -> Result<(), String> {
    recorder.stop();
    Ok(())
}

#[tauri::command]
pub async fn speech_model_status(
    models: State<'_, ModelStore>,
    model: WhisperModel,
) -> Result<ModelStatus, String> {
    Ok(models.status(model))
}

#[tauri::command]
pub async fn download_speech_model(
    app: AppHandle,
    models: State<'_, ModelStore>,
    model: WhisperModel,
) -> Result<(), String> {
    models
        .download(model, |percent| {
            // A failed emit only means the window is closing.
            let _ = app.emit("vox://download", percent);
        })
        .await
}

#[tauri::command]
pub async fn delete_speech_model(
    models: State<'_, ModelStore>,
    model: WhisperModel,
) -> Result<(), String> {
    models.delete(model)
}

#[tauri::command]
pub async fn get_settings(state: State<'_, AppState>) -> Result<Settings, String> {
    lock(&state.db)?.load_settings().map_err(storage)
}

#[tauri::command]
pub async fn save_settings(
    app: AppHandle,
    state: State<'_, AppState>,
    settings: Settings,
) -> Result<ShortcutStatus, String> {
    settings.validate()?;
    let previous = lock(&state.db)?.load_settings().map_err(storage)?;
    let status = assistant::apply_shortcut(&app, &settings.shortcut);
    if status.method == "error" {
        // Keep the old, working shortcut and save nothing.
        assistant::apply_shortcut(&app, &previous.shortcut);
        return Err(status.message);
    }
    if settings.start_at_login != previous.start_at_login {
        platform::autostart::set(settings.start_at_login)?;
    }
    lock(&state.db)?.save_settings(&settings).map_err(storage)?;
    // Earlier talk must not follow a change of provider or mode.
    crate::ai::chat::forget();
    *lock(&state.shortcut)? = status.clone();
    Ok(status)
}

#[tauri::command]
pub async fn shortcut_status(state: State<'_, AppState>) -> Result<ShortcutStatus, String> {
    Ok(lock(&state.shortcut)?.clone())
}

/// Changes a system setting, so it runs only when the user presses the button.
#[tauri::command]
pub async fn setup_gnome_shortcut(state: State<'_, AppState>) -> Result<ShortcutStatus, String> {
    let accelerator = lock(&state.db)?.load_settings().map_err(storage)?.shortcut;
    platform::install_gnome_shortcut(&accelerator)?;
    let status = platform::gnome_status(&accelerator);
    *lock(&state.shortcut)? = status.clone();
    Ok(status)
}

#[tauri::command]
pub async fn has_api_key(provider: Provider) -> Result<bool, String> {
    security::has_key(provider)
}

#[tauri::command]
pub async fn set_api_key(provider: Provider, key: String) -> Result<(), String> {
    security::set_key(provider, &key)
}

#[tauri::command]
pub async fn delete_api_key(provider: Provider) -> Result<(), String> {
    security::delete_key(provider)
}

#[tauri::command]
pub async fn request_clear_data(gate: State<'_, Gate>) -> Result<Prompt, String> {
    match gate.request(Action::ClearData, &[])? {
        Decision::Ask { id, summary } => Ok(Prompt { id, summary }),
        // Refuse rather than run without a question, should the rules ever change.
        Decision::Run(_) => Err("Neo will not clear data without asking.".into()),
    }
}

/// Called only by the Confirm button. Speech and AI have no way to reach it.
#[tauri::command]
pub async fn confirm_action(
    app: AppHandle,
    state: State<'_, AppState>,
    gate: State<'_, Gate>,
    id: u64,
) -> Result<String, String> {
    let approved = gate.confirm(id);
    // A program takes a while, so it runs off the interface's thread.
    if matches!(&approved, Ok(a) if matches!(a.action(), Action::RunCode(_))) {
        close_question(&app, id, "Running the program…");
        let approved = approved?;
        let result = tauri::async_runtime::spawn_blocking(move || automation::run(approved))
            .await
            .map_err(|e| e.to_string())
            .and_then(|r| r);
        let message = result.clone().unwrap_or_else(|e| e);
        let status = app.state::<Recorder>().publish(Outcome {
            message: message.clone(),
            transcript: None,
            confirm: None,
        });
        let _ = app.emit("vox://listening", status);
        crate::assistant::record(&app, |db| db.answer_history(&message));
        crate::assistant::announce(&app, "Run the program (confirmed)", &message);
        let summary = message.split("\n\n").next().unwrap_or_default();
        crate::assistant::speak(&app, summary.to_string());
        return result;
    }
    let result = approved.and_then(|approved| match approved.action() {
        Action::ClearData => clear_data(&app, &state).map(|_| "All data cleared.".to_string()),
        Action::ClearHistory => lock(&state.db)
            .inspect(|_| crate::ai::chat::forget())
            .and_then(|db| db.clear_history().map_err(storage))
            .map(|()| "History deleted.".to_string()),
        _ => automation::run(approved),
    });
    let message = result.clone().unwrap_or_else(|e| e);
    close_question(&app, id, &message);
    crate::assistant::record(&app, |db| db.answer_history(&message));
    crate::assistant::speak(&app, message);
    result
}

#[tauri::command]
pub async fn cancel_action(app: AppHandle, gate: State<'_, Gate>, id: u64) -> Result<(), String> {
    gate.cancel(id);
    crate::assistant::record(&app, |db| {
        db.answer_history("Cancelled. Nothing was changed.")
    });
    close_question(&app, id, "Cancelled. Nothing was changed.");
    Ok(())
}

fn close_question(app: &AppHandle, id: u64, message: &str) {
    if let Some(status) = app.state::<Recorder>().answered(id, message) {
        // A failed emit only means the window is closing.
        let _ = app.emit("vox://listening", status);
    }
}

fn clear_data(app: &AppHandle, state: &AppState) -> Result<ShortcutStatus, String> {
    assistant::handsfree::stop(app);
    app.state::<Recorder>().stop();
    app.state::<Recorder>().forget();
    crate::ai::chat::forget();
    lock(&state.db)?.clear().map_err(storage)?;
    // Attempt every cleanup, then report the first failure.
    let mut failures: Vec<String> = Provider::ALL
        .iter()
        .filter_map(|p| security::delete_key(*p).err())
        .collect();
    failures.extend(app.state::<ModelStore>().delete_all().err());
    failures.extend(platform::autostart::set(false).err());
    if platform::session() == "Wayland" {
        failures.extend(platform::remove_gnome_shortcut().err());
    }
    let status = assistant::apply_shortcut(app, &Settings::default().shortcut);
    *lock(&state.shortcut)? = status.clone();
    match failures.first() {
        Some(e) => Err(format!("Settings and history were cleared, but: {e}")),
        None => Ok(status),
    }
}

/// Whether the saved local model can be used.
#[tauri::command]
pub async fn local_ai_status(state: tauri::State<'_, AppState>) -> Result<String, String> {
    let settings = state
        .db
        .lock()
        .map_err(|e| e.to_string())?
        .load_settings()
        .map_err(|e| e.to_string())?;
    crate::ai::status(&settings.ollama_url, &settings.ollama_model).await
}

/// Whether the saved online provider, model and key work.
#[tauri::command]
pub async fn online_ai_status(state: tauri::State<'_, AppState>) -> Result<String, String> {
    let settings = lock(&state.db)?.load_settings().map_err(storage)?;
    let (provider, model) = settings.online();
    crate::ai::online_status(provider, model).await
}

/// Speaks a sample sentence, or says what is still missing.
#[tauri::command]
pub async fn test_voice(app: AppHandle) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        app.state::<crate::speech::tts::Speaker>()
            .say("Neo online. All systems are at your disposal.")
    })
    .await
    .map_err(|e| e.to_string())??;
    Ok("Did you hear it? Tick \"Speak replies\" and save.".into())
}

#[tauri::command]
pub async fn list_history(state: State<'_, AppState>) -> Result<Vec<Entry>, String> {
    lock(&state.db)?.history().map_err(storage)
}

#[tauri::command]
pub async fn request_clear_history(gate: State<'_, Gate>) -> Result<Prompt, String> {
    match gate.request(Action::ClearHistory, &[])? {
        Decision::Ask { id, summary } => Ok(Prompt { id, summary }),
        Decision::Run(_) => Err("Neo will not delete history without asking.".into()),
    }
}

/// For the Dashboard.
#[tauri::command]
pub async fn system_stats() -> Result<Stats, String> {
    tauri::async_runtime::spawn_blocking(|| monitor::read(assistant::home_folder().as_deref()))
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn list_notes(state: State<'_, AppState>) -> Result<Vec<Note>, String> {
    lock(&state.db)?.notes().map_err(storage)
}

/// From the Delete button beside one note.
#[tauri::command]
pub async fn delete_note(state: State<'_, AppState>, id: i64) -> Result<(), String> {
    lock(&state.db)?.delete_note(id).map_err(storage)?;
    crate::ai::chat::forget();
    Ok(())
}

/// The command box. Runs exactly what speaking the same words would.
#[tauri::command]
pub async fn run_text(app: AppHandle, text: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || assistant::run_text(&app, &text))
        .await
        .map_err(|e| e.to_string())?
}

/// A picture chosen in the window. `jpeg` is base64.
#[tauri::command]
pub async fn ask_image(app: AppHandle, question: String, jpeg: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || assistant::ask_image(&app, &question, &jpeg))
        .await
        .map_err(|e| e.to_string())?
}

/// Continuous listening. Only the user's click in the window switches it on.
#[tauri::command]
pub async fn set_hands_free(app: AppHandle, on: bool) -> Result<(), String> {
    if on {
        assistant::handsfree::start(&app)
    } else {
        assistant::handsfree::stop(&app);
        Ok(())
    }
}
