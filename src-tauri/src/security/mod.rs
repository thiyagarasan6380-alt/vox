//! Permissions for actions, and API keys (kept in the OS credential store, never returned to the UI).
pub mod permissions;
use keyring::{Entry, Error};
use serde::Deserialize;

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Provider {
    Gemini,
    OpenAi,
    /// Web search, not a language model.
    Tavily,
}

impl Provider {
    pub const ALL: [Provider; 3] = [Provider::Gemini, Provider::OpenAi, Provider::Tavily];

    fn entry(self) -> Result<Entry, String> {
        let name = match self {
            Provider::Gemini => "gemini",
            Provider::OpenAi => "openai",
            Provider::Tavily => "tavily",
        };
        Entry::new("app.vox.desktop", name).map_err(readable)
    }
}

fn readable(error: Error) -> String {
    eprintln!("credential store: {error}");
    "The system credential store is unavailable or locked.".into()
}

pub fn set_key(provider: Provider, key: &str) -> Result<(), String> {
    let key = key.trim();
    if key.is_empty() {
        return Err("Enter a key first.".into());
    }
    provider.entry()?.set_password(key).map_err(readable)
}

/// For requests made by the core. The key is never sent to the UI.
pub(crate) fn get_key(provider: Provider) -> Result<Option<String>, String> {
    match provider.entry()?.get_password() {
        Ok(key) => Ok(Some(key)),
        Err(Error::NoEntry) => Ok(None),
        Err(e) => Err(readable(e)),
    }
}

pub fn has_key(provider: Provider) -> Result<bool, String> {
    match provider.entry()?.get_password() {
        Ok(_) => Ok(true),
        Err(Error::NoEntry) => Ok(false),
        Err(e) => Err(readable(e)),
    }
}

pub fn delete_key(provider: Provider) -> Result<(), String> {
    match provider.entry()?.delete_credential() {
        Ok(()) | Err(Error::NoEntry) => Ok(()),
        Err(e) => Err(readable(e)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Needs an unlocked credential store and overwrites the Gemini key.
    #[test]
    #[ignore]
    fn stores_and_removes_a_key() {
        set_key(Provider::Gemini, "test-value").unwrap();
        assert!(has_key(Provider::Gemini).unwrap());
        delete_key(Provider::Gemini).unwrap();
        assert!(!has_key(Provider::Gemini).unwrap());
    }
}
