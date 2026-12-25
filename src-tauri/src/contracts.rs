//! Contracts the user saved under a client: the original files, what was read in them, and the masked
//! text with the table of its real values. Saved only when the user asks for it.

use crate::clients::clean;
use crate::db::{Database, StoreError};
use crate::extract::ReadPhotos;
use crate::file_info::{self, FileInfo, FileKind};
use crate::review::{Masked, PlaceholderTable};
use crate::search::matches;
use rusqlite::{Connection, OptionalExtension, Row, named_params, params};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tauri::State;
use tauri_plugin_dialog::DialogExt;

/// What a list shows of a contract.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Contract {
    id: i64,
    client_id: i64,
    client_name: String,
    title: String,
    /// The user read the masked text again and found it right.
    reviewed: bool,
    /// UTC, as "2026-12-25T10:30:00Z", like the one below.
    created_at: String,
    updated_at: String,
}

/// What the user chooses when saving.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Details {
    client_id: i64,
    title: String,
    reviewed: bool,
    /// The doubtful words the user found right.
    checked: Vec<String>,
}

/// A contract as it was just saved.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Saved {
    contract: Contract,
    /// The original files. Their `path` leads into the database (see `saved_path`).
    files: Vec<FileInfo>,
    /// The masked pages that were saved.
    pages: Vec<String>,
    checked: Vec<String>,
}

/// A saved contract opened again. Its real values go to the `PlaceholderTable`, not to the window.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Opened {
    #[serde(flatten)]
    saved: Saved,
    /// The `Extraction` as React gave it, in JSON.
    extraction: String,
}

type Picture = Option<Arc<Vec<u8>>>;

/// A new contract, with everything about it that never changes afterwards.
struct New {
    /// Name, kind and content, in reading order.
    files: Vec<(String, FileKind, Vec<u8>)>,
    extraction: String,
    pictures: Vec<Picture>,
}

const COLUMNS: &str = "contracts.id, client_id, clients.name AS client_name, title, reviewed,
    contracts.created_at, contracts.updated_at";

fn read(row: &Row) -> rusqlite::Result<Contract> {
    Ok(Contract {
        id: row.get("id")?,
        client_id: row.get("client_id")?,
        client_name: row.get("client_name")?,
        title: row.get("title")?,
        reviewed: row.get("reviewed")?,
        created_at: row.get("created_at")?,
        updated_at: row.get("updated_at")?,
    })
}

/// The contracts whose title or file names match `query`, of one client or of all, the latest first.
fn list(
    file: &Connection,
    query: &str,
    client_id: Option<i64>,
) -> Result<Vec<Contract>, StoreError> {
    let mut found = file.prepare(&format!(
        "SELECT {COLUMNS},
            (SELECT group_concat(name, ' ') FROM contract_files WHERE contract_id = contracts.id) AS files
         FROM contracts JOIN clients ON clients.id = client_id
         WHERE ?1 IS NULL OR client_id = ?1
         ORDER BY contracts.updated_at DESC, contracts.id DESC"
    ))?;
    let rows = found.query_map([client_id], |row| {
        Ok((read(row)?, row.get::<_, Option<String>>("files")?))
    })?;
    let mut contracts = rows.collect::<rusqlite::Result<Vec<_>>>()?;
    contracts.retain(|(contract, files)| {
        matches(
            query,
            &[&contract.title, files.as_deref().unwrap_or_default()],
            &[],
        )
    });
    Ok(contracts
        .into_iter()
        .map(|(contract, _)| contract)
        .collect())
}

fn get(file: &Connection, id: i64) -> Result<Contract, StoreError> {
    let sql = format!(
        "SELECT {COLUMNS} FROM contracts JOIN clients ON clients.id = client_id
         WHERE contracts.id = ?1"
    );
    Ok(file.query_row(&sql, [id], read)?)
}

fn title(details: &Details) -> Result<String, StoreError> {
    clean(Some(details.title.clone()), 255)?.ok_or(StoreError::TitleMissing)
}

fn checked(details: &Details) -> Result<String, StoreError> {
    serde_json::to_string(&details.checked).map_err(|_| StoreError::Unavailable)
}

fn saved(file: &Connection, id: i64, masked: &Masked) -> Result<Saved, StoreError> {
    let sql = "SELECT checked FROM contracts WHERE id = ?1";
    let checked: String = file.query_row(sql, [id], |row| row.get(0))?;
    Ok(Saved {
        checked: serde_json::from_str(&checked).map_err(|_| StoreError::Unavailable)?,
        contract: get(file, id)?,
        files: files(file, id)?,
        pages: masked.pages.clone(),
    })
}

/// All or nothing: a contract is never saved without one of its files.
fn add(
    file: &Connection,
    details: &Details,
    masked: &Masked,
    new: &New,
) -> Result<Saved, StoreError> {
    let title = title(details)?;
    let change = file.unchecked_transaction()?;
    change.execute(
        "INSERT INTO contracts (client_id, title, reviewed, checked, extraction, masking)
         VALUES (:client_id, :title, :reviewed, :checked, :extraction, :masking)",
        named_params! {
            ":client_id": details.client_id,
            ":title": title,
            ":reviewed": details.reviewed,
            ":checked": checked(details)?,
            ":extraction": new.extraction,
            ":masking": masked.to_json()?,
        },
    )?;
    let id = change.last_insert_rowid();
    for (position, (name, kind, content)) in (0i64..).zip(&new.files) {
        change.execute(
            "INSERT INTO contract_files (contract_id, position, name, kind, content)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![id, position, name, kind.name(), content],
        )?;
    }
    for (page, picture) in (0i64..).zip(&new.pictures) {
        if let Some(picture) = picture {
            change.execute(
                "INSERT INTO contract_pictures (contract_id, page, content) VALUES (?1, ?2, ?3)",
                params![id, page, picture.as_slice()],
            )?;
        }
    }
    let saved = saved(&change, id, masked)?;
    change.commit()?;
    Ok(saved)
}

/// Saves the corrections made since. The files and what was read in them stay as they are.
fn update(
    file: &Connection,
    id: i64,
    details: &Details,
    masked: &Masked,
) -> Result<Saved, StoreError> {
    let changed = file.execute(
        "UPDATE contracts SET client_id = :client_id, title = :title, reviewed = :reviewed,
            checked = :checked, masking = :masking, updated_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now')
         WHERE id = :id",
        named_params! {
            ":id": id,
            ":client_id": details.client_id,
            ":title": title(details)?,
            ":reviewed": details.reviewed,
            ":checked": checked(details)?,
            ":masking": masked.to_json()?,
        },
    )?;
    if changed == 0 {
        return Err(StoreError::NotFound);
    }
    saved(file, id, masked)
}

fn open(file: &Connection, id: i64) -> Result<(Opened, Masked, Vec<Picture>), StoreError> {
    let (extraction, masking): (String, String) = file.query_row(
        "SELECT extraction, masking FROM contracts WHERE id = ?1",
        [id],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )?;
    let masked = Masked::from_json(&masking)?;
    let mut pictures: Vec<Picture> = vec![None; masked.pages.len()];
    let mut kept =
        file.prepare("SELECT page, content FROM contract_pictures WHERE contract_id = ?1")?;
    for row in kept.query_map([id], |row| Ok((row.get::<_, u32>(0)?, row.get(1)?)))? {
        let (page, content) = row?;
        if let Some(place) = pictures.get_mut(page as usize) {
            *place = Some(Arc::new(content));
        }
    }
    let saved = saved(file, id, &masked)?;
    Ok((Opened { saved, extraction }, masked, pictures))
}

/// Its files, pictures and real values go with it (`ON DELETE CASCADE`).
fn delete(file: &Connection, id: i64) -> Result<(), StoreError> {
    match file.execute("DELETE FROM contracts WHERE id = ?1", [id])? {
        0 => Err(StoreError::NotFound),
        _ => Ok(()),
    }
}

const SAVED: &str = "saved:";

/// Stands for the path of a file kept in the database. No file on disk has a path like it: those the
/// window gives are whole ("/home/…", "C:\…").
fn saved_path(contract_id: i64, position: i64) -> String {
    format!("{SAVED}{contract_id}/{position}")
}

fn files(file: &Connection, contract_id: i64) -> Result<Vec<FileInfo>, StoreError> {
    let mut kept = file.prepare(
        "SELECT position, name, kind, length(content) FROM contract_files
         WHERE contract_id = ?1 ORDER BY position",
    )?;
    let rows = kept.query_map([contract_id], |row| {
        Ok((
            saved_path(contract_id, row.get(0)?),
            row.get(1)?,
            row.get::<_, String>(2)?,
            row.get::<_, i64>(3)?.unsigned_abs(),
        ))
    })?;
    rows.map(|row| {
        let (path, name, kind, size_bytes) = row?;
        let kind = FileKind::from_name(&kind).ok_or(StoreError::Unavailable)?;
        Ok(FileInfo {
            path,
            name,
            kind,
            size_bytes,
        })
    })
    .collect()
}

/// A file kept in the database. Never written to disk to be looked at: a copy would stay behind.
pub struct SavedFile {
    pub name: String,
    pub kind: FileKind,
    pub content: Vec<u8>,
}

/// The saved file `path` stands for, or None when it is the path of a file on disk.
pub fn saved_file(db: &Database, path: &str) -> Result<Option<SavedFile>, StoreError> {
    let Some(place) = path.strip_prefix(SAVED) else {
        return Ok(None);
    };
    let (contract_id, position) = place.split_once('/').ok_or(StoreError::NotFound)?;
    db.with(|file| {
        let found = file
            .query_row(
                "SELECT name, kind, content FROM contract_files
                 WHERE contract_id = CAST(?1 AS INTEGER) AND position = CAST(?2 AS INTEGER)",
                [contract_id, position],
                |row| Ok((row.get(0)?, row.get::<_, String>(1)?, row.get(2)?)),
            )
            .optional()?;
        let (name, kind, content) = found.ok_or(StoreError::NotFound)?;
        let kind = FileKind::from_name(&kind).ok_or(StoreError::Unavailable)?;
        Ok(Some(SavedFile {
            name,
            kind,
            content,
        }))
    })
}

#[tauri::command]
pub async fn list_contracts(
    db: State<'_, Database>,
    query: String,
    client_id: Option<i64>,
) -> Result<Vec<Contract>, StoreError> {
    db.with(|file| list(file, &query, client_id))
}

/// Saves the contract on screen for the first time. `paths` and `extraction` are the files read and
/// what `extract_text` gave for them; the masked text and its real values are already here.
#[tauri::command]
pub async fn add_contract(
    db: State<'_, Database>,
    table: State<'_, PlaceholderTable>,
    photos: State<'_, ReadPhotos>,
    details: Details,
    paths: Vec<String>,
    extraction: String,
) -> Result<Saved, StoreError> {
    let masked = table.current().map_err(|_| StoreError::NotMasked)?;
    let paths: Vec<PathBuf> = paths.into_iter().map(PathBuf::from).collect();
    // Read before the database is locked: it can take a moment.
    let new = New {
        files: read_files(&paths)?,
        extraction,
        pictures: photos.all(),
    };
    let saved = db.with(|file| add(file, &details, &masked, &new))?;
    table.saved(&masked, saved.contract.id);
    Ok(saved)
}

/// The files the user chose, moved or deleted since they were read or not.
fn read_files(paths: &[PathBuf]) -> Result<Vec<(String, FileKind, Vec<u8>)>, StoreError> {
    let read = |path: &PathBuf| {
        let info = file_info::inspect(path).ok()?;
        Some((info.name, info.kind, std::fs::read(path).ok()?))
    };
    let files = paths.iter().map(read).collect::<Option<Vec<_>>>();
    files
        .filter(|files| !files.is_empty())
        .ok_or(StoreError::FileMissing)
}

/// Saves the contract on screen again, over the saved contract `id`.
#[tauri::command]
pub async fn update_contract(
    db: State<'_, Database>,
    table: State<'_, PlaceholderTable>,
    id: i64,
    details: Details,
) -> Result<Saved, StoreError> {
    let masked = table.current_of(id).ok_or(StoreError::NotMasked)?;
    db.with(|file| update(file, id, &details, &masked))
}

/// Opens a saved contract in place of the one in memory.
#[tauri::command]
pub async fn open_contract(
    db: State<'_, Database>,
    table: State<'_, PlaceholderTable>,
    photos: State<'_, ReadPhotos>,
    id: i64,
) -> Result<Opened, StoreError> {
    let (opened, masked, pictures) = db.with(|file| open(file, id))?;
    photos.replace(pictures);
    table.start(masked, Some(id));
    Ok(opened)
}

#[tauri::command]
pub async fn delete_contract(db: State<'_, Database>, id: i64) -> Result<(), StoreError> {
    db.with(|file| delete(file, id))
}

/// Asks the user where to put a copy of a saved file. The window neither gives nor learns the place.
#[tauri::command]
pub async fn copy_saved_file(
    window: tauri::WebviewWindow,
    db: State<'_, Database>,
    path: String,
) -> Result<(), StoreError> {
    let saved = saved_file(&db, &path)?.ok_or(StoreError::NotFound)?;
    let ask = window.dialog().file().set_parent(&window);
    let name = Path::new(&saved.name).file_name().unwrap_or_default();
    let Some(place) = ask
        .set_file_name(name.to_string_lossy())
        .blocking_save_file()
    else {
        return Ok(()); // The user changed their mind.
    };
    let place = place.into_path().map_err(|_| StoreError::NotCopied)?;
    std::fs::write(place, saved.content).map_err(|_| StoreError::NotCopied)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::test_database;
    use crate::review::tests::masked;

    fn client(file: &Connection, name: &str) -> i64 {
        let sql = "INSERT INTO clients (kind, name) VALUES ('person', ?1)";
        file.execute(sql, [name]).unwrap();
        file.last_insert_rowid()
    }

    fn details(client_id: i64, title: &str) -> Details {
        Details {
            client_id,
            title: title.into(),
            reviewed: false,
            checked: vec![],
        }
    }

    fn new(files: &[&str]) -> New {
        let content = |name: &&str| (name.to_string(), FileKind::Png, name.as_bytes().to_vec());
        New {
            files: files.iter().map(content).collect(),
            extraction: r#"{"pages":[]}"#.into(),
            pictures: vec![None, Some(Arc::new(vec![1, 2, 3]))],
        }
    }

    fn count(file: &Connection, table: &str) -> i64 {
        file.query_row(&format!("SELECT count(*) FROM {table}"), [], |r| r.get(0))
            .unwrap()
    }

    #[test]
    fn opens_a_contract_as_it_was_saved() {
        let file = test_database();
        let karim = client(&file, "Karim");
        let contract = masked();
        let added = add(
            &file,
            &details(karim, " Bail "),
            &contract,
            &new(&["1.png", "2.png"]),
        )
        .unwrap();
        assert_eq!(added.contract.title, "Bail");
        assert_eq!(added.contract.client_name, "Karim");
        assert_eq!(added.pages, contract.pages);

        let (opened, again, pictures) = open(&file, added.contract.id).unwrap();
        assert_eq!(opened.saved.contract, added.contract);
        assert_eq!(opened.extraction, r#"{"pages":[]}"#);
        assert_eq!(again.pages, contract.pages);
        assert_eq!(again.vault.entries(), contract.vault.entries());
        assert_eq!(pictures[0], None);
        assert_eq!(pictures[1].as_deref(), Some(&vec![1, 2, 3]));
        let names: Vec<_> = opened.saved.files.iter().map(|f| f.name.as_str()).collect();
        assert_eq!(names, ["1.png", "2.png"]);

        // The files are found again by the path given to the window.
        let path = opened.saved.files[1].path.clone();
        let db = Database::of(file);
        let kept = saved_file(&db, &path).unwrap().unwrap();
        assert_eq!(kept.content, b"2.png");
        assert!(saved_file(&db, "/home/karim/2.png").unwrap().is_none());
        for wrong in ["saved:1/9", "saved:99/0", "saved:", "saved:x/y"] {
            assert_eq!(saved_file(&db, wrong).err(), Some(StoreError::NotFound));
        }
    }

    #[test]
    fn saves_corrections_over_the_first_version() {
        let file = test_database();
        let (karim, leila) = (client(&file, "Karim"), client(&file, "Leila"));
        let first = add(&file, &details(karim, "Bail"), &masked(), &new(&["1.png"])).unwrap();
        let id = first.contract.id;

        let moved = Details {
            reviewed: true,
            checked: vec!["0/3/0".into()],
            ..details(leila, "Bail 2026")
        };
        let after = update(&file, id, &moved, &masked()).unwrap();
        assert_eq!(after.contract.client_name, "Leila");
        assert_eq!(after.contract.title, "Bail 2026");
        assert!(after.contract.reviewed);
        assert_eq!(after.checked, ["0/3/0"]);
        assert_eq!(after.files.len(), 1);
        assert!(list(&file, "", Some(karim)).unwrap().is_empty());

        let refused = |details| update(&file, id, &details, &masked()).unwrap_err();
        assert_eq!(refused(details(leila, " ")), StoreError::TitleMissing);
        assert_eq!(refused(details(99, "Bail")), StoreError::NotFound);
        let gone = update(&file, 99, &moved, &masked()).unwrap_err();
        assert_eq!(gone, StoreError::NotFound);
    }

    #[test]
    fn finds_a_contract_by_its_title_or_its_file() {
        let file = test_database();
        let karim = client(&file, "Karim");
        for (title, name) in [
            ("Bail Société Élan", "scan.png"),
            ("عقد كراء", "maarif.png"),
        ] {
            add(&file, &details(karim, title), &masked(), &new(&[name])).unwrap();
        }
        let titles = |query| {
            let found = list(&file, query, None).unwrap();
            found.into_iter().map(|c| c.title).collect::<Vec<_>>()
        };
        assert_eq!(titles("societe"), ["Bail Société Élan"]);
        assert_eq!(titles("MAARIF"), ["عقد كراء"]);
        // The latest first.
        assert_eq!(titles(""), ["عقد كراء", "Bail Société Élan"]);
        assert!(titles("karim").is_empty());
    }

    #[test]
    fn leaves_nothing_behind() {
        let file = test_database();
        let karim = client(&file, "Karim");
        let save = || add(&file, &details(karim, "Bail"), &masked(), &new(&["1.png"]));
        let first = save().unwrap().contract.id;
        save().unwrap();
        delete(&file, first).unwrap();
        assert_eq!(delete(&file, first), Err(StoreError::NotFound));
        assert_eq!(count(&file, "contract_files"), 1);

        // A client goes with their contracts.
        file.execute("DELETE FROM clients", []).unwrap();
        for table in ["contracts", "contract_files", "contract_pictures"] {
            assert_eq!(count(&file, table), 0, "{table}");
        }

        // Refused halfway (no such client): nothing is kept.
        let refused = add(&file, &details(99, "Bail"), &masked(), &new(&["1.png"]));
        assert_eq!(refused.unwrap_err(), StoreError::NotFound);
        assert_eq!(count(&file, "contracts"), 0);
    }

    #[test]
    fn refuses_a_file_that_is_no_longer_there() {
        let gone = [PathBuf::from("/nowhere/contrat.pdf")];
        assert_eq!(read_files(&gone).unwrap_err(), StoreError::FileMissing);
        assert_eq!(read_files(&[]).unwrap_err(), StoreError::FileMissing);
    }
}
