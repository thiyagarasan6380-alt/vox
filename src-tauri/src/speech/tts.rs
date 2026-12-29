//! Spoken replies through Piper, a separate program the user installs.
//!
//! Ultron runs it as its own process and passes the words on standard input, never as arguments.
//! Nothing leaves the computer.
use std::{
    io::Write,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{
        atomic::{AtomicU64, Ordering},
        Mutex,
    },
    thread,
    time::{Duration, Instant},
};

/// The first of these that is installed is used.
const VOICES: [&str; 2] = ["en_US-ryan-medium", "en_US-lessac-medium"];
const MAX_CHARS: usize = 600;
const LIMIT: Duration = Duration::from_secs(90);

pub struct Speaker {
    program: PathBuf,
    voices: PathBuf,
    scratch: PathBuf,
    players: &'static [&'static str],
    /// Raised to abandon what is being said.
    turn: AtomicU64,
    running: Mutex<Option<Child>>,
}

impl Speaker {
    /// `home` is where Piper was installed; `scratch` holds the sound file while it plays.
    pub fn new(home: &Path, scratch: PathBuf) -> Self {
        Self {
            program: home.join("bin/piper"),
            voices: home.join("voices"),
            scratch,
            players: &["paplay", "pw-play", "aplay"],
            turn: AtomicU64::new(0),
            running: Mutex::new(None),
        }
    }

    /// Chosen each time, so a newly downloaded voice needs no restart.
    fn voice(&self) -> Option<PathBuf> {
        VOICES
            .iter()
            .map(|v| self.voices.join(format!("{v}.onnx")))
            .find(|v| v.is_file() && v.with_extension("onnx.json").is_file())
    }

    pub fn check(&self) -> Result<(), String> {
        if cfg!(windows) {
            return Err("Spoken replies work on Ubuntu only for now.".into());
        }
        if !self.program.is_file() {
            return Err("Piper is not installed yet. See the voice steps in the README.".into());
        }
        if self.voice().is_none() {
            return Err("No voice is downloaded yet.".into());
        }
        Ok(())
    }

    /// Stops speaking, so Ultron never records its own voice.
    pub fn stop(&self) {
        self.turn.fetch_add(1, Ordering::SeqCst);
        if let Some(child) = self.running.lock().ok().and_then(|mut c| c.take()) {
            finish(child);
        }
    }

    /// Says the words and returns when done. A newer `say` or `stop` ends it early.
    pub fn say(&self, text: &str) -> Result<(), String> {
        self.check()?;
        self.stop();
        let turn = self.turn.load(Ordering::SeqCst);
        let text: String = text.replace('\n', " ").chars().take(MAX_CHARS).collect();
        std::fs::create_dir_all(&self.scratch).map_err(|e| e.to_string())?;
        let sound = self.scratch.join(format!("reply-{turn}.wav"));
        let result = self.synthesize(turn, &text, &sound).and_then(|made| {
            if made {
                self.play(turn, &sound)
            } else {
                Ok(())
            }
        });
        let _ = std::fs::remove_file(&sound);
        result
    }

    fn synthesize(&self, turn: u64, text: &str, sound: &Path) -> Result<bool, String> {
        let voice = self.voice().ok_or("No voice is downloaded yet.")?;
        let mut command = Command::new(&self.program);
        command
            .arg("-m")
            .arg(voice)
            .arg("-f")
            .arg(sound)
            .stdin(Stdio::piped());
        self.run(turn, command, Some(text))
            .map_err(|e| format!("Piper could not speak ({e})."))
    }

    fn play(&self, turn: u64, sound: &Path) -> Result<(), String> {
        for player in self.players {
            let mut command = Command::new(player);
            command.arg(sound);
            if self.run(turn, command, None).is_ok() {
                return Ok(());
            }
        }
        Err("No sound player worked (paplay, pw-play or aplay).".into())
    }

    /// Runs one helper so that `stop` can end it. `Ok(false)` means it was interrupted.
    fn run(&self, turn: u64, mut command: Command, input: Option<&str>) -> Result<bool, String> {
        command.stdout(Stdio::null()).stderr(Stdio::null());
        let mut child = command.spawn().map_err(|e| e.to_string())?;
        if let (Some(text), Some(mut stdin)) = (input, child.stdin.take()) {
            if let Err(e) = stdin.write_all(text.as_bytes()) {
                finish(child);
                return Err(e.to_string());
            }
        }
        {
            let mut running = self.running.lock().map_err(|e| e.to_string())?;
            // `stop` may have been called while the helper was starting.
            if self.turn.load(Ordering::SeqCst) != turn {
                finish(child);
                return Ok(false);
            }
            *running = Some(child);
        }
        let started = Instant::now();
        loop {
            thread::sleep(Duration::from_millis(30));
            let mut running = self.running.lock().map_err(|e| e.to_string())?;
            if self.turn.load(Ordering::SeqCst) != turn {
                return Ok(false);
            }
            let Some(child) = running.as_mut() else {
                return Ok(false);
            };
            match child.try_wait().map_err(|e| e.to_string())? {
                Some(status) => {
                    running.take();
                    return if status.success() {
                        Ok(true)
                    } else {
                        Err(status.to_string())
                    };
                }
                None if started.elapsed() > LIMIT => {
                    if let Some(child) = running.take() {
                        finish(child);
                    }
                    return Err("it took too long".into());
                }
                None => {}
            }
        }
    }
}

fn finish(mut child: Child) {
    // It may already have ended; waiting only avoids leaving a zombie behind.
    let _ = child.kill();
    let _ = child.wait();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn says_what_is_missing() {
        let home = std::env::temp_dir().join("vox-no-piper");
        let speaker = Speaker::new(&home, home.join("scratch"));
        assert!(speaker.say("hello").is_err());
        speaker.stop();
    }

    /// Set VOX_PIPER_HOME to an installed Piper to hear it for real.
    #[test]
    #[ignore = "needs Piper, a voice and a sound server"]
    fn speaks_for_real() {
        let home = PathBuf::from(std::env::var("VOX_PIPER_HOME").unwrap());
        let scratch = std::env::temp_dir().join("vox-speak-test");
        let speaker = Speaker::new(&home, scratch.clone());
        speaker.say("Opening Firefox.\nDone.").unwrap();
        assert_eq!(std::fs::read_dir(&scratch).unwrap().count(), 0);
        thread::scope(|scope| {
            let long = scope.spawn(|| speaker.say(&"a long sentence ".repeat(15)));
            thread::sleep(Duration::from_millis(200));
            let asked = Instant::now();
            speaker.stop();
            long.join().unwrap().unwrap();
            assert!(asked.elapsed() < Duration::from_secs(1));
        });
    }
}
