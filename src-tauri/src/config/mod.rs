//! User settings and their validation. Secrets never belong here.
use serde::{Deserialize, Serialize};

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
    pub whisper_model: WhisperModel,
    pub language: Language,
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
            whisper_model: WhisperModel::Base,
            language: Language::En,
            microphone: None,
        }
    }
}

impl Settings {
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
        if self.ollama_model.trim().is_empty() {
            return Err("Enter a local model name.".into());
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
    }
}
