//! SQLite persistence for settings and command history. Audio is never stored.
use crate::config::Settings;
use rusqlite::{Connection, OptionalExtension};
use std::{error::Error, path::Path};

/// Older entries are dropped beyond this.
const KEEP: i64 = 200;
/// The user's notes are never dropped silently; saving fails when full.
const MAX_NOTES: i64 = 200;

#[derive(Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Note {
    pub id: i64,
    pub text: String,
    /// UTC, as `YYYY-MM-DD HH:MM:SS`.
    pub created_at: String,
}

pub const WAITING: &str = "Waiting for your confirmation.";

#[derive(Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    pub id: i64,
    pub heard: String,
    pub result: String,
    /// Who worked out the command, so the user can see what went online.
    pub source: String,
    /// UTC, as `YYYY-MM-DD HH:MM:SS`.
    pub created_at: String,
}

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
             DROP TABLE IF EXISTS conversations;
             CREATE TABLE IF NOT EXISTS history (
                 id INTEGER PRIMARY KEY,
                 heard TEXT NOT NULL,
                 result TEXT NOT NULL,
                 source TEXT NOT NULL,
                 created_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
             );
             CREATE TABLE IF NOT EXISTS notes (
                 id INTEGER PRIMARY KEY,
                 text TEXT NOT NULL,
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

    pub fn add_history(&self, heard: &str, result: &str, source: &str) -> rusqlite::Result<()> {
        self.0.execute(
            "INSERT INTO history (heard, result, source) VALUES (?1, ?2, ?3)",
            [heard, result, source],
        )?;
        self.0.execute(
            "DELETE FROM history WHERE id NOT IN
                 (SELECT id FROM history ORDER BY id DESC LIMIT ?1)",
            [KEEP],
        )?;
        Ok(())
    }

    /// Records how a confirmation question ended.
    pub fn answer_history(&self, result: &str) -> rusqlite::Result<()> {
        self.0.execute(
            "UPDATE history SET result = ?1 WHERE id =
                 (SELECT max(id) FROM history WHERE result = ?2)",
            [result, WAITING],
        )?;
        Ok(())
    }

    /// Newest first.
    pub fn history(&self) -> rusqlite::Result<Vec<Entry>> {
        let mut query = self.0.prepare(
            "SELECT id, heard, result, source, created_at FROM history ORDER BY id DESC",
        )?;
        let rows = query.query_map([], |r| {
            Ok(Entry {
                id: r.get(0)?,
                heard: r.get(1)?,
                result: r.get(2)?,
                source: r.get(3)?,
                created_at: r.get(4)?,
            })
        })?;
        rows.collect()
    }

    pub fn clear_history(&self) -> rusqlite::Result<()> {
        self.0.execute_batch("DELETE FROM history;")
    }

    /// `Ok(false)` means the notebook is full.
    pub fn add_note(&self, text: &str) -> rusqlite::Result<bool> {
        let added = self.0.execute(
            "INSERT INTO notes (text) SELECT ?1 WHERE (SELECT count(*) FROM notes) < ?2",
            rusqlite::params![text, MAX_NOTES],
        )?;
        Ok(added == 1)
    }

    /// Newest first.
    pub fn notes(&self) -> rusqlite::Result<Vec<Note>> {
        let mut query = self
            .0
            .prepare("SELECT id, text, created_at FROM notes ORDER BY id DESC")?;
        let rows = query.query_map([], |r| {
            Ok(Note {
                id: r.get(0)?,
                text: r.get(1)?,
                created_at: r.get(2)?,
            })
        })?;
        rows.collect()
    }

    pub fn delete_note(&self, id: i64) -> rusqlite::Result<()> {
        self.0.execute("DELETE FROM notes WHERE id = ?1", [id])?;
        Ok(())
    }

    pub fn clear(&self) -> rusqlite::Result<()> {
        self.0
            .execute_batch("DELETE FROM settings; DELETE FROM history; DELETE FROM notes;")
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

    #[test]
    fn keeps_a_limited_history_that_can_be_cleared() {
        let db = Database::init(Connection::open_in_memory().unwrap()).unwrap();
        for n in 0..KEEP + 5 {
            db.add_history(&format!("command {n}"), "Done.", "Built-in")
                .unwrap();
        }
        db.add_history("delete file notes", WAITING, "Built-in")
            .unwrap();
        db.answer_history("Cancelled.").unwrap();
        let all = db.history().unwrap();
        assert_eq!(all.len(), KEEP as usize);
        assert_eq!(all[0].result, "Cancelled.");
        db.clear_history().unwrap();
        assert!(db.history().unwrap().is_empty());
    }

    #[test]
    fn keeps_notes_until_they_are_deleted() {
        let db = Database::init(Connection::open_in_memory().unwrap()).unwrap();
        assert!(db.add_note("first").unwrap());
        assert!(db.add_note("second").unwrap());
        let newest = db.notes().unwrap()[0].id;
        db.delete_note(newest).unwrap();
        assert_eq!(db.notes().unwrap()[0].text, "first");
        for _ in 1..MAX_NOTES {
            db.add_note("more").unwrap();
        }
        assert!(!db.add_note("too many").unwrap());
        db.clear().unwrap();
        assert!(db.notes().unwrap().is_empty());
    }
}
