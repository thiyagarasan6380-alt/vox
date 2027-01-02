# VOX

Desktop voice assistant (Tauri 2, Rust, React). It records from the microphone; turns speech into text on your computer; commands and AI are not built yet.
See `ROADMAP.md`.

## Ubuntu 24.04 setup

```bash
sudo apt update
sudo apt install libwebkit2gtk-4.1-dev libxdo-dev libssl-dev libayatana-appindicator3-dev \
  librsvg2-dev libdbus-1-dev libasound2-dev cmake libclang-dev build-essential pkg-config curl
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
```

Also install Node.js 22 or newer.

## Windows setup

Install Microsoft C++ Build Tools ("Desktop development with C++"), WebView2 (already on most
Windows 10/11 PCs), Rust from rustup.rs and Node.js 22 or newer.

## Commands

```bash
npm ci                 # install dependencies
npm run tauri dev      # run with live reload
(cd src-tauri && cargo test)
npm run tauri build    # installers in src-tauri/target/release/bundle/
```

## Shortcut on Ubuntu (Wayland)

Open VOX, go to Settings and press **Set up Ubuntu shortcut**. It adds one GNOME custom shortcut
that runs `vox --activate`. Set it up from the installed app, not a temporary dev build, or set it
up again after moving the app. **Clear all data** removes it.

## Local AI (optional)

Exact commands work without it. For freer wording, install [Ollama](https://ollama.com/download),
run `ollama pull qwen2.5:1.5b`, then press **Test local AI** in Settings. The model only chooses
from VOX's fixed list of actions, and it runs on this computer.

## Online AI (optional)

Choose **Online** or **Hybrid** under AI mode, save a Gemini or OpenAI key, save the settings and
press **Test online AI**. Online mode sends the text of commands VOX does not know to the
provider. Hybrid asks Ollama first and goes online only if that finds nothing. Audio and files
are never sent. The provider may charge for requests.

## Spoken replies (optional)

VOX speaks through [Piper](https://github.com/OHF-Voice/piper1-gpl) (GPL-3.0), installed
separately and run on this computer:

```bash
sudo apt install -y python3-venv
python3 -m venv ~/.local/share/vox-piper
~/.local/share/vox-piper/bin/pip install piper-tts
~/.local/share/vox-piper/bin/python -m piper.download_voices en_US-lessac-medium --data-dir ~/.local/share/vox-piper/voices
```

Then press **Test voice** in Settings, tick **Speak replies** and save. Ubuntu only for now.

## Privacy and history

VOX keeps the last 200 commands (your words and the result) on this computer, never the audio.
The Dashboard marks each one as **Built-in**, **Local AI** or **Sent online**. Delete the list
there, or turn off **Keep command history** in Settings.

## Start at login and installers

Tick **Start VOX when I log in** to start it hidden in the tray (Ubuntu only). Every push to
GitHub builds the installers; download them from the run's **Artifacts** section under Actions.

## Conversation

With an AI mode set up, anything that is not a command gets a spoken-style answer from Neo
(named VOX in the package and program). A reply never runs anything. The last few turns stay in
memory only. In Hybrid and Online modes conversation is sent to the provider.

For a male voice, download `en_US-ryan-medium` with the Piper command above; it is used when
present.

## Explain an error

Copy the error (Ctrl+Shift+C in a terminal) and say **"explain this error"**. Neo reads the
clipboard only then. It removes lines that look like passwords or keys, but cannot catch every
secret. In Hybrid and Online modes the text is sent to the provider. Nothing is run for you.

## Notes

Say **"remember that ..."**, **"what am I working on"** or **"forget that"**. Notes stay in a
local database and are listed on the Dashboard. The local model can use them in conversation;
they go to an online provider only if you tick that box in Settings. Neo saves nothing you
did not ask it to remember.

## Uninstall

Press **Clear all data** first, then `sudo apt remove vox` (or delete the AppImage).

## Architecture choices

- One Rust core; OS differences stay in `src-tauri/src/platform/`.
- The UI can call only the commands in `commands/`. There is no shell access from the UI.
- API keys go to the OS credential store, never SQLite, and are never sent back to the UI.
- The Ollama address is restricted to this computer.

## Interface

Neo's main screen shows the transcript, the animated neural core, live system readings and the
assistant status. Type in the command bar or use the microphone. **Pilot** off means Neo will not
act on the computer. The camera is not built yet.

## Web look-up

Say "look up …" or "search the web for …" for a spoken summary with sources. It uses
[Tavily](https://tavily.com) if you add its key in Settings, otherwise Wikipedia. The search
words leave your computer, in any AI mode. "search for …" still just opens your browser.

## Hearing through Gemini

Off by default. In Hybrid or Online mode you can let Gemini turn your speech into text. The
recording of each command is then sent to Google; on the free plan Google may use it and people
may review it. If Gemini cannot be reached, the local model is used.

## Vision

Press **Vision**, choose a picture, type a question and press Send. It needs Hybrid or Online
mode. The picture is shrunk on your computer, sent to the chosen provider and not kept.

## Writing and running code

Say "write a Python program that …", read it, then say "run it". A Confirm box shows the whole
program first. It runs in a bubblewrap sandbox with no network, none of your files, 512 MB of
memory and a 10 second limit. Linux only, Python only. A sandbox lowers risk but is not a
guarantee, so read code before you run it.

## Hands-free

Press **Hands-free**, then start each sentence with "Neo". It stops listening while it answers,
and switches off when you press the button again, say "Neo, stop listening", close the window,
or after five minutes without being addressed. It is always off when the app starts. Names are
picked out on your computer; with Gemini hearing on, only sentences meant for Neo are sent.
Risky actions still need your click.
