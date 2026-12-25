mod addresses;
mod anonymize;
mod clients;
mod contracts;
mod db;
mod docx;
mod extract;
mod file_info;
mod moroccan_rules;
mod ocr;
mod ocr_layout;
mod ocr_merge;
mod pdf;
mod pdf_layout;
mod photo_prep;
mod preview;
mod review;
mod search;
mod visible_words;

use file_info::{FileInfo, SelectionError};
use std::path::PathBuf;

/// Where the files shipped with the app are looked for: its bundled resources and, in development
/// builds only, src-tauri/<folder>/ where the `npm run fetch:*` scripts put them.
fn resource_dirs(app: &tauri::AppHandle, folder: &str) -> Vec<PathBuf> {
    use tauri::Manager;
    let mut dirs = Vec::new();
    if let Ok(resources) = app.path().resource_dir() {
        dirs.push(resources.join(folder));
    }
    if cfg!(debug_assertions) {
        dirs.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(folder));
    }
    dirs
}

/// A folder of src-tauri/, written the way the installed app finds its own: on Windows that is the
/// long form (\\?\C:\…), which some libraries can't open. The tests must meet it too.
#[cfg(test)]
fn test_resource_dir(folder: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(folder);
    dir.canonicalize()
        .expect("missing folder: run the `npm run fetch:*` scripts")
}

/// Called from React with `invoke("select_files", { current, picked })`:
/// `current` is the paths already chosen, `picked` the ones just picked or dropped.
/// Returns the new selection, or `{ code, fileName }` when it is refused.
#[tauri::command]
fn select_files(
    current: Vec<String>,
    picked: Vec<String>,
) -> Result<Vec<FileInfo>, SelectionError> {
    let to_paths = |list: Vec<String>| list.into_iter().map(PathBuf::from).collect::<Vec<_>>();
    file_info::select(&to_paths(current), &to_paths(picked))
}

/// Drops from memory what is left of the last contract: its pictures and its real values.
#[tauri::command]
fn forget_contract(
    photos: tauri::State<'_, extract::ReadPhotos>,
    table: tauri::State<'_, review::PlaceholderTable>,
) {
    photos.clear();
    table.clear();
}

pub fn run() {
    tauri::Builder::default()
        // Opens a file in the computer's default app (used from Rust only, see preview).
        .plugin(tauri_plugin_opener::init())
        // The OS "open file" window.
        .plugin(tauri_plugin_dialog::init())
        .manage(extract::ReadPhotos::default())
        .manage(review::PlaceholderTable::default())
        .setup(|app| {
            use tauri::Manager;
            app.manage(db::Database::open(&app.path().app_data_dir()?));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            select_files,
            forget_contract,
            extract::extract_text,
            extract::photo_as_read,
            anonymize::mask_text,
            review::hidden_values,
            review::show_value,
            review::hide_text,
            review::edit_text,
            review::undo_change,
            review::redo_change,
            preview::read_image,
            preview::pdf_page_count,
            preview::render_pdf_page,
            preview::open_in_default_app,
            clients::list_clients,
            clients::save_client,
            clients::delete_client,
            contracts::list_contracts,
            contracts::add_contract,
            contracts::update_contract,
            contracts::open_contract,
            contracts::delete_contract,
            contracts::copy_saved_file
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
