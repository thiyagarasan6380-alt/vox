//! SQLite persistence for settings and conversation history.
use crate::config::Settings;
use rusqlite::{Connection, OptionalExtension};
use std::{error::Error, path::Path};

pub struct Database(Connection);

impl Database {
    pub fn open(path: &Path) -> Result<Self, Box<dyn Error>> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        Ok(Self::init(Connection::open(path)?)?)
    }

    fn init(conn: Connection) -> rusqlite::Result<Self> {
        conn.execute_batch(
            "PRAGMA secure_delete = ON;
             CREATE TABLE IF NOT EXISTS settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);
             CREATE TABLE IF NOT EXISTS conversations (
                 id INTEGER PRIMARY KEY,
                 role TEXT NOT NULL,
                 content TEXT NOT NULL,
                 created_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
             );",
        )?;
        Ok(Self(conn))
    }

    /// Returns defaults when nothing is stored or the stored value is unreadable.
    pub fn load_settings(&self) -> rusqlite::Result<Settings> {
        let json: Option<String> = self
            .0
            .query_row("SELECT value FROM settings WHERE key = 'app'", [], |r| {
                r.get(0)
            })
            .optional()?;
        Ok(json
            .and_then(|j| serde_json::from_str(&j).ok())
            .unwrap_or_default())
    }

    pub fn save_settings(&self, settings: &Settings) -> Result<(), Box<dyn Error>> {
        self.0.execute(
            "INSERT INTO settings (key, value) VALUES ('app', ?1)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            [serde_json::to_string(settings)?],
        )?;
        Ok(())
    }

    pub fn clear(&self) -> rusqlite::Result<()> {
        self.0
            .execute_batch("DELETE FROM settings; DELETE FROM conversations;")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saves_and_clears_settings() {
        let db = Database::init(Connection::open_in_memory().unwrap()).unwrap();
        let settings = Settings {
            shortcut: "Ctrl+Shift+V".into(),
            ..Settings::default()
        };
        db.save_settings(&settings).unwrap();
        assert_eq!(db.load_settings().unwrap(), settings);
        db.clear().unwrap();
        assert_eq!(db.load_settings().unwrap(), Settings::default());
    }
}
