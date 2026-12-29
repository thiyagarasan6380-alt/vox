# VOX roadmap (Ubuntu first, Windows kept building)

| # | Step | Status |
|---|------|--------|
| 1 | Tools and builds for Windows and Ubuntu | Done on Ubuntu; Windows CI not yet run |
| 2 | Tauri + React app and Rust modules | Done |
| 3 | Rust-React communication | Done |
| 4 | Settings, SQLite, secure key storage | Done |
| 5 | Background mode and shortcut | Done; X11 tested, test on a real Wayland desktop |
| 6 | Microphone capture | Done; test with a real microphone |
| 7 | Whisper speech recognition | Done |
| 8 | Permission system and confirmations | Done |
| 9 | App, file and system tools | Done. Window controls are not possible on Wayland |
| 10 | Ollama and natural-language commands | Done on Ubuntu |
| 11 | Gemini and OpenAI, provider modes | Done on Ubuntu |
| 12 | Piper voice replies | Built on Ubuntu; test with the real voice. Windows not supported yet |
| 13 | Dashboard, history, privacy controls | Built on Ubuntu |
| 14 | Optimise, test, package | Login start and Ubuntu package done; Windows untested, speed not yet measured |

## Ultron features (after step 14)

| # | Feature | Status |
|---|---------|--------|
| J1 | Conversation and personality, renamed to Ultron | Built; test with real models |
| J2 | System monitor (CPU, RAM, storage) | Built on Ubuntu |
| J3 | Explain copied terminal errors | Built on Ubuntu; test with real models |
| J4 | Remember projects and learning progress | Built; test by voice |
| J5 | Search the web and summarise | |
| J6 | Write code and run it after confirmation | |

## Agreed decisions
- **Wayland:** a GNOME keyboard shortcut runs `vox --activate`. Windows and X11 use the built-in shortcut.
- **First release is steps 1-9:** push-to-talk, opening apps, volume control.
- **Common commands work without AI** (step 9 matches them directly).
- **Small models:** Whisper `tiny` or `base`; a 1-3B Ollama model. Measure before changing.
- **Piper licence:** the maintained version is GPL-3.0. Decide VOX's licence before step 12.
- **Continuous conversation is postponed** until after the first release.
- **Safety before automation:** step 8 must be finished before step 9.
