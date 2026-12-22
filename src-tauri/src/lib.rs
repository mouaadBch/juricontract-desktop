mod extract;
mod file_info;
mod pdf;
mod pdf_layout;
mod preview;

use file_info::{FileInfo, SelectionError};
use std::path::PathBuf;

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

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        // Opens links in the user's browser (kept for later: "open on the website", help links).
        .plugin(tauri_plugin_opener::init())
        // The OS "open file" window.
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(tauri::generate_handler![
            select_files,
            extract::extract_text,
            preview::read_image,
            preview::pdf_page_count,
            preview::render_pdf_page,
            preview::open_in_default_app
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
