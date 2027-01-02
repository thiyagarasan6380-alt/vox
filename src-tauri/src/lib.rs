//! Neo core. Modules marked "not implemented" are reserved for later roadmap steps.
mod ai;
mod assistant;
mod audio;
mod automation;
mod commands;
mod config;
mod database;
mod monitor;
mod platform;
mod security;
mod speech;

use std::sync::Mutex;
use tauri::{Manager, WindowEvent};
use tauri_plugin_global_shortcut::ShortcutState;

pub fn run() {
    tauri::Builder::default()
        // Must be the first plugin. A second launch (`vox --activate`) is forwarded here.
        .plugin(tauri_plugin_single_instance::init(|app, args, _cwd| {
            if args.iter().any(|a| a == "--activate") {
                assistant::activate(app)
            } else {
                assistant::show(app)
            }
        }))
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, _shortcut, event| {
                    if event.state() == ShortcutState::Pressed {
                        assistant::activate(app);
                    }
                })
                .build(),
        )
        .setup(|app| {
            let dir = app.path().app_data_dir()?;
            let db = database::Database::open(&dir.join("vox.db"))?;
            let settings = db.load_settings()?;
            let shortcut = assistant::apply_shortcut(app.handle(), &settings.shortcut);
            app.manage(commands::AppState {
                db: Mutex::new(db),
                shortcut: Mutex::new(shortcut),
            });
            // Without a tray there is no way back to a hidden window, so closing then quits.
            let has_tray = assistant::create_tray(app.handle())
                .map_err(|e| eprintln!("tray unavailable: {e}"))
                .is_ok();
            app.manage(assistant::Background(has_tray));
            app.manage(audio::Recorder::default());
            app.manage(assistant::handsfree::HandsFree::default());
            app.manage(security::permissions::Gate::default());
            app.manage(speech::model::ModelStore::new(dir.join("models")));
            let home = app.path().home_dir()?;
            app.manage(speech::tts::Speaker::new(
                &home.join(".local/share/vox-piper"),
                app.path().app_cache_dir()?.join("speech"),
            ));
            // Started at login: stay in the tray. Without a tray the window must stay visible.
            if has_tray && std::env::args().any(|a| a == platform::autostart::BACKGROUND) {
                if let Some(window) = app.get_webview_window("main") {
                    // If hiding fails the window simply stays open.
                    let _ = window.hide();
                }
            }
            if std::env::args().any(|a| a == "--activate") {
                assistant::listen(app.handle());
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                // Never keep recording behind a closed window.
                assistant::handsfree::stop(window.app_handle());
                window.state::<audio::Recorder>().stop();
                if window.state::<assistant::Background>().0 && window.hide().is_ok() {
                    api.prevent_close();
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::app_info,
            commands::list_microphones,
            commands::listening_status,
            commands::start_listening,
            commands::stop_listening,
            commands::speech_model_status,
            commands::download_speech_model,
            commands::delete_speech_model,
            commands::get_settings,
            commands::save_settings,
            commands::shortcut_status,
            commands::setup_gnome_shortcut,
            commands::has_api_key,
            commands::set_api_key,
            commands::delete_api_key,
            commands::request_clear_data,
            commands::confirm_action,
            commands::cancel_action,
            commands::local_ai_status,
            commands::online_ai_status,
            commands::test_voice,
            commands::list_history,
            commands::request_clear_history,
            commands::system_stats,
            commands::list_notes,
            commands::delete_note,
            commands::run_text,
            commands::ask_image,
            commands::set_hands_free,
        ])
        .run(tauri::generate_context!())
        .expect("Neo could not start");
}
