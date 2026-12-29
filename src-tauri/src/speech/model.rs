//! Downloads Whisper models. Only runs when the user presses the button, and a file is kept
//! only if it matches the checksum published by the whisper.cpp project.
use crate::config::WhisperModel;
use serde::Serialize;
use sha1::{Digest, Sha1};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};

const BASE_URL: &str = "https://huggingface.co/ggerganov/whisper.cpp/resolve/main";

impl WhisperModel {
    fn file_name(self) -> &'static str {
        match self {
            Self::Tiny => "ggml-tiny.bin",
            Self::Base => "ggml-base.bin",
            Self::Small => "ggml-small.bin",
        }
    }

    /// From `models/README.md` in github.com/ggml-org/whisper.cpp.
    fn sha1(self) -> &'static str {
        match self {
            Self::Tiny => "bd577a113a864445d4c299885e0cb97d4ba92b5f",
            Self::Base => "465707469ff3a37a2b9b8d8f89f2f99de7299dac",
            Self::Small => "55356645c2b361a969dfd0ef2c5a50d530afd8d5",
        }
    }
}

#[derive(Serialize)]
pub struct ModelStatus {
    pub installed: bool,
    pub downloading: bool,
}

pub struct ModelStore {
    dir: PathBuf,
    busy: AtomicBool,
}

/// Clears the busy flag however the download ends.
struct Busy<'a>(&'a AtomicBool);

impl Drop for Busy<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

impl ModelStore {
    pub fn new(dir: PathBuf) -> Self {
        Self {
            dir,
            busy: AtomicBool::new(false),
        }
    }

    pub fn path(&self, model: WhisperModel) -> PathBuf {
        self.dir.join(model.file_name())
    }

    pub fn status(&self, model: WhisperModel) -> ModelStatus {
        ModelStatus {
            installed: self.path(model).is_file(),
            downloading: self.busy.load(Ordering::SeqCst),
        }
    }

    pub async fn download(&self, model: WhisperModel, progress: impl Fn(u8)) -> Result<(), String> {
        if self.busy.swap(true, Ordering::SeqCst) {
            return Err("A download is already running.".into());
        }
        let _busy = Busy(&self.busy);
        let url = format!("{BASE_URL}/{}", model.file_name());
        fetch(&url, model.sha1(), &self.path(model), progress).await
    }

    pub fn delete(&self, model: WhisperModel) -> Result<(), String> {
        remove(&self.path(model))
    }

    pub fn delete_all(&self) -> Result<(), String> {
        self.delete(WhisperModel::Tiny)?;
        self.delete(WhisperModel::Base)?;
        self.delete(WhisperModel::Small)
    }
}

fn remove(path: &Path) -> Result<(), String> {
    match fs::remove_file(path) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(disk(e)),
        _ => Ok(()),
    }
}

fn network(error: reqwest::Error) -> String {
    eprintln!("model download: {error}");
    "The download failed. Check your internet connection and try again.".into()
}

fn disk(error: std::io::Error) -> String {
    eprintln!("model file: {error}");
    "Could not write the model file. Check your free disk space.".into()
}

/// Streams to a `.part` file and renames it only after the checksum matches.
async fn fetch(url: &str, sha1: &str, target: &Path, progress: impl Fn(u8)) -> Result<(), String> {
    let part = target.with_extension("part");
    let result = stream(url, sha1, &part, progress).await;
    match result {
        Ok(()) => fs::rename(&part, target).map_err(disk),
        Err(message) => {
            remove(&part)?;
            Err(message)
        }
    }
}

async fn stream(url: &str, sha1: &str, part: &Path, progress: impl Fn(u8)) -> Result<(), String> {
    if let Some(dir) = part.parent() {
        fs::create_dir_all(dir).map_err(disk)?;
    }
    let client = reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(20))
        .read_timeout(Duration::from_secs(60))
        .build()
        .map_err(network)?;
    let mut response = client
        .get(url)
        .send()
        .await
        .and_then(reqwest::Response::error_for_status)
        .map_err(network)?;
    let total = response.content_length().unwrap_or(0);
    let mut file = fs::File::create(part).map_err(disk)?;
    let mut hasher = Sha1::new();
    let (mut done, mut shown) = (0u64, 0u8);
    while let Some(chunk) = response.chunk().await.map_err(network)? {
        file.write_all(&chunk).map_err(disk)?;
        hasher.update(&chunk);
        done += chunk.len() as u64;
        let percent = (done * 100).checked_div(total).unwrap_or(0).min(100) as u8;
        if percent != shown {
            shown = percent;
            progress(percent);
        }
    }
    file.sync_all().map_err(disk)?;
    let actual: String = hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    if actual != sha1 {
        return Err("The downloaded file is damaged or has changed, so it was deleted.".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{io::Read, net::TcpListener, thread};

    /// Serves one fixed HTTP response on localhost.
    fn serve(status: &'static str) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/m.bin", listener.local_addr().unwrap());
        thread::spawn(move || {
            let (mut socket, _) = listener.accept().unwrap();
            let _ = socket.read(&mut [0; 2048]);
            let reply = format!("HTTP/1.1 {status}\r\nContent-Length: 3\r\n\r\nabc");
            socket.write_all(reply.as_bytes()).unwrap();
        });
        url
    }

    const ABC: &str = "a9993e364706816aba3e25717850c26c9cd0d89d";

    #[tokio::test]
    async fn keeps_only_a_file_with_the_right_checksum() {
        let dir = std::env::temp_dir().join(format!("vox-model-{}", std::process::id()));
        let target = dir.join("m.bin");
        for (status, sha1, ok) in [
            ("200 OK", "0000", false),
            ("404 Not Found", ABC, false),
            ("200 OK", ABC, true),
        ] {
            let result = fetch(&serve(status), sha1, &target, |_| {}).await;
            assert_eq!(result.is_ok(), ok, "{status} {sha1}: {result:?}");
            assert_eq!(target.is_file(), ok);
            assert!(!target.with_extension("part").exists());
        }
        fs::remove_dir_all(dir).unwrap();
    }
}
