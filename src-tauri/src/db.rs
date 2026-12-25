//! What the user saves (clients and their contracts), in one SQLite file in the app's data folder.
//! NOT ENCRYPTED YET: invented data only, and no release, until SQLCipher is in.
//! This is the only place that opens the file, so that the encryption is added here alone.

use rusqlite::Connection;
use serde::Serialize;
use std::path::Path;
use std::sync::Mutex;

const FILE_NAME: &str = "juricontrat.db";

/// Each entry brings the file one version further. Never change one that users have: add another.
const MIGRATIONS: &[&str] = &[
    "
    CREATE TABLE clients (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        kind TEXT NOT NULL CHECK (kind IN ('person', 'company')),
        name TEXT NOT NULL,
        email TEXT,
        phone TEXT,
        address TEXT,
        notes TEXT,
        cin TEXT,
        ice TEXT,
        rc TEXT,
        if_number TEXT,
        created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now')),
        updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now'))
    ) STRICT;
",
    // `extraction`: what was read, as React shows it. `masking`: the masked text and its real values
    // (`Masked::to_json`). Both are JSON, and later versions of the app must still read them.
    "
    CREATE TABLE contracts (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        client_id INTEGER NOT NULL REFERENCES clients (id) ON DELETE CASCADE,
        title TEXT NOT NULL,
        reviewed INTEGER NOT NULL,
        created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now')),
        updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%SZ', 'now')),
        extraction TEXT NOT NULL,
        masking TEXT NOT NULL
    ) STRICT;
    CREATE INDEX contracts_by_client ON contracts (client_id);
    -- The original files, in reading order.
    CREATE TABLE contract_files (
        contract_id INTEGER NOT NULL REFERENCES contracts (id) ON DELETE CASCADE,
        position INTEGER NOT NULL,
        name TEXT NOT NULL,
        kind TEXT NOT NULL,
        content BLOB NOT NULL,
        UNIQUE (contract_id, position)
    ) STRICT;
    -- For a photo or a scanned page: the picture the OCR read.
    CREATE TABLE contract_pictures (
        contract_id INTEGER NOT NULL REFERENCES contracts (id) ON DELETE CASCADE,
        page INTEGER NOT NULL,
        content BLOB NOT NULL,
        UNIQUE (contract_id, page)
    ) STRICT;
",
    // The doubtful words the user found right, as a JSON list (`doubtsOf` in src/lib/extraction.ts).
    "ALTER TABLE contracts ADD COLUMN checked TEXT NOT NULL DEFAULT '[]';",
];

/// Why something was not saved or not found. React shows a message for each code.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum StoreError {
    /// The file can't be opened, read or written.
    Unavailable,
    NotFound,
    NameMissing,
    TitleMissing,
    EmailInvalid,
    IceInvalid,
    TooLong,
    /// The contract on screen has no masked text to save.
    NotMasked,
    /// An original file was moved or deleted before the contract was saved.
    FileMissing,
    /// A copy of a saved file could not be written.
    NotCopied,
}

impl From<rusqlite::Error> for StoreError {
    fn from(error: rusqlite::Error) -> Self {
        let code = error.sqlite_error().map(|e| e.extended_code.get());
        // The second: a contract saved under a client that was deleted.
        if error == rusqlite::Error::QueryReturnedNoRows
            || code == Some(rusqlite::ffi::SQLITE_CONSTRAINT_FOREIGNKEY)
        {
            return StoreError::NotFound;
        }
        // Stays on this computer; SQLite names tables and columns, never the values.
        eprintln!("database: {error}");
        StoreError::Unavailable
    }
}

/// The open file, or None when it could not be opened: contracts can still be masked without it.
pub struct Database(Mutex<Option<Connection>>);

impl Database {
    pub fn open(folder: &Path) -> Database {
        let opened = std::fs::create_dir_all(folder)
            .map_err(|error| eprintln!("database folder: {error}"))
            .ok()
            .and_then(|()| Connection::open(folder.join(FILE_NAME)).ok())
            .and_then(|file| prepare(file).ok());
        Database(Mutex::new(opened))
    }

    #[cfg(test)]
    pub fn of(file: Connection) -> Database {
        Database(Mutex::new(Some(file)))
    }

    /// Runs `work` on the open file, one caller at a time.
    pub fn with<T>(
        &self,
        work: impl FnOnce(&Connection) -> Result<T, StoreError>,
    ) -> Result<T, StoreError> {
        let file = self.0.lock().map_err(|_| StoreError::Unavailable)?;
        work(file.as_ref().ok_or(StoreError::Unavailable)?)
    }
}

/// Sets the file up and brings it to the latest version.
fn prepare(mut file: Connection) -> Result<Connection, StoreError> {
    file.pragma_update(None, "foreign_keys", true)?;
    // Deleted text is overwritten with zeros, not just forgotten.
    file.pragma_update(None, "secure_delete", true)?;

    let version: u32 = file.query_row("PRAGMA user_version", [], |row| row.get(0))?;
    if version as usize > MIGRATIONS.len() {
        eprintln!("database: made by a newer version of the app");
        return Err(StoreError::Unavailable);
    }
    for (next, step) in (1u32..).zip(MIGRATIONS).skip(version as usize) {
        // All or nothing: a power cut leaves the version before.
        let change = file.transaction()?;
        change.execute_batch(step)?;
        change.pragma_update(None, "user_version", next)?;
        change.commit()?;
    }
    Ok(file)
}

#[cfg(test)]
pub fn test_database() -> Connection {
    prepare(Connection::open_in_memory().unwrap()).unwrap()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn count(db: &Database) -> Result<i64, StoreError> {
        db.with(|file| Ok(file.query_row("SELECT count(*) FROM clients", [], |r| r.get(0))?))
    }

    #[test]
    fn keeps_what_was_saved_when_the_app_is_opened_again() {
        // Accents and spaces: a Windows user name can have both.
        let folder = std::env::temp_dir().join(format!("juri données {}", std::process::id()));
        let db = Database::open(&folder);
        db.with(|file| {
            file.execute(
                "INSERT INTO clients (kind, name) VALUES ('person', 'سعيد')",
                [],
            )?;
            Ok(())
        })
        .unwrap();
        drop(db);
        assert_eq!(count(&Database::open(&folder)), Ok(1));

        // A file from a newer version of the app is left alone.
        let file = Connection::open(folder.join(FILE_NAME)).unwrap();
        file.pragma_update(None, "user_version", 999).unwrap();
        drop(file);
        assert_eq!(
            count(&Database::open(&folder)),
            Err(StoreError::Unavailable)
        );
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
