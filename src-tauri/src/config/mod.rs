//! User settings and their validation. Secrets never belong here.
use crate::security::Provider;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

fn home() -> Option<PathBuf> {
    let name = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
    std::env::var_os(name).map(PathBuf::from)
}

fn default_folders() -> Vec<PathBuf> {
    home().map_or_else(Vec::new, |h| vec![h.join("Documents"), h.join("Downloads")])
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AiMode {
    Local,
    Online,
    Hybrid,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum WhisperModel {
    Tiny,
    Base,
    Small,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum OnlineProvider {
    Gemini,
    OpenAi,
}

/// The language being spoken. `Auto` lets Whisper detect it.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    Auto,
    En,
    Ta,
    Hi,
    Te,
    Ml,
    Kn,
}

impl Language {
    /// The code whisper.cpp understands.
    pub fn code(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::En => "en",
            Self::Ta => "ta",
            Self::Hi => "hi",
            Self::Te => "te",
            Self::Ml => "ml",
            Self::Kn => "kn",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub shortcut: String,
    pub ai_mode: AiMode,
    pub ollama_url: String,
    pub ollama_model: String,
    pub online_provider: OnlineProvider,
    pub gemini_model: String,
    pub openai_model: String,
    pub whisper_model: WhisperModel,
    /// Say results aloud through Piper.
    pub voice_replies: bool,
    /// Keep a list of commands on this computer.
    pub save_history: bool,
    pub start_at_login: bool,
    /// Include remembered notes in online conversation.
    pub share_notes_online: bool,
    /// Turn speech into text with Gemini. Never used in Local mode.
    pub cloud_speech: bool,
    /// "Pilot mode": whether commands may act on the computer.
    pub automation_enabled: bool,
    pub language: Language,
    /// The only places where Neo may create, open, move or delete files.
    pub approved_folders: Vec<PathBuf>,
    /// `None` means the system default.
    pub microphone: Option<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            shortcut: "Ctrl+Alt+G".into(),
            ai_mode: AiMode::Local,
            ollama_url: "http://127.0.0.1:11434".into(),
            ollama_model: "qwen2.5:1.5b".into(),
            online_provider: OnlineProvider::Gemini,
            gemini_model: "gemini-3.5-flash-lite".into(),
            openai_model: "gpt-6-luna".into(),
            whisper_model: WhisperModel::Base,
            voice_replies: false,
            save_history: true,
            start_at_login: false,
            share_notes_online: false,
            cloud_speech: false,
            automation_enabled: true,
            language: Language::En,
            approved_folders: default_folders(),
            microphone: None,
        }
    }
}

impl Settings {
    /// The chosen online provider and its model.
    pub fn online(&self) -> (Provider, &str) {
        match self.online_provider {
            OnlineProvider::Gemini => (Provider::Gemini, &self.gemini_model),
            OnlineProvider::OpenAi => (Provider::OpenAi, &self.openai_model),
        }
    }

    pub fn validate(&self) -> Result<(), String> {
        let parts: Vec<&str> = self.shortcut.split('+').map(str::trim).collect();
        if parts.len() < 2 || parts.iter().any(|p| p.is_empty()) {
            return Err("The shortcut needs a modifier and a key, such as Ctrl+Alt+G.".into());
        }
        // "Local" must really be local: text is never sent to another machine by mistake.
        let local = ["http://127.0.0.1:", "http://localhost:"].iter().any(|p| {
            self.ollama_url
                .strip_prefix(p)
                .is_some_and(|port| port.trim_end_matches('/').parse::<u16>().is_ok())
        });
        if !local {
            return Err("The Ollama address must be on this computer (localhost).".into());
        }
        // The whole disk or home folder would include keys and system settings.
        let home = home();
        let too_wide = |f: &Path| {
            !f.is_absolute()
                || f.components().any(|c| c == std::path::Component::ParentDir)
                || f.parent().is_none()
                || home.as_deref().is_some_and(|h| h.starts_with(f))
        };
        if self.approved_folders.iter().any(|f| too_wide(f)) {
            return Err("Approved folders must be full paths to folders inside your home or elsewhere, not your whole home or disk.".into());
        }
        if self.ollama_model.trim().is_empty() {
            return Err("Enter a local model name.".into());
        }
        // The name becomes part of a web address.
        let plain = |m: &str| {
            !m.is_empty()
                && m.chars()
                    .all(|c| c.is_ascii_alphanumeric() || "-._".contains(c))
        };
        if !plain(&self.gemini_model) || !plain(&self.openai_model) {
            return Err("Online model names use only letters, numbers, - . and _.".into());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_valid() {
        assert!(Settings::default().validate().is_ok());
    }

    #[test]
    fn rejects_bad_values() {
        let bad = |f: fn(&mut Settings)| {
            let mut s = Settings::default();
            f(&mut s);
            s.validate().is_err()
        };
        assert!(bad(|s| s.shortcut = "G".into()));
        assert!(bad(|s| s.ollama_url = "http://example.com:11434".into()));
        assert!(bad(
            |s| s.ollama_url = "http://localhost:1@example.com".into()
        ));
        assert!(bad(|s| s.ollama_model = " ".into()));
        assert!(bad(|s| s.gemini_model = "../files?x=".into()));
        assert!(bad(|s| s.openai_model = String::new()));
        assert!(bad(|s| s.approved_folders = vec!["Documents".into()]));
        assert!(bad(|s| {
            let root = if cfg!(windows) { r"C:\" } else { "/" };
            s.approved_folders = vec![root.into()];
        }));
        assert!(bad(|s| s.approved_folders = vec![home().unwrap()]));
    }
}
