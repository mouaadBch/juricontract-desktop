//! Lets the user look at a chosen file. Everything stays on the laptop:
//! images and PDF pages are sent to the app window, DOCX opens in the computer's default app.
//!
//! All commands are `async` so Tauri runs them off the main thread:
//! reading or drawing a large file there would freeze the window.

use crate::file_info::{self, FileError, FileInfo, FileKind};
use crate::pdf;
use pdfium_render::prelude::Pdfium;
use std::path::{Path, PathBuf};
use tauri::Manager;
use tauri::ipc::Response;
use tauri_plugin_opener::OpenerExt;

/// Returns an image's bytes for the in-app preview. `Response` sends them as raw bytes
/// (an `ArrayBuffer` in JavaScript) instead of a slow JSON list of numbers.
/// Only files that pass the same checks as the selection, and are images, are read.
#[tauri::command]
pub async fn read_image(path: String) -> Result<Response, FileError> {
    let path = PathBuf::from(path);
    let info = file_info::inspect(&path)?;
    if !info.kind.is_image() {
        return Err(FileError::InvalidType);
    }
    let bytes = std::fs::read(&path).map_err(|_| FileError::Unreadable)?;
    Ok(Response::new(bytes))
}

/// Number of pages of a PDF.
#[tauri::command]
pub async fn pdf_page_count(app: tauri::AppHandle, path: String) -> Result<u16, FileError> {
    let path = PathBuf::from(path);
    require_pdf(&path)?;
    pdf::page_count(pdf_engine(&app)?, &path)
}

/// One PDF page (0-based) as a PNG image, sent as raw bytes.
#[tauri::command]
pub async fn render_pdf_page(
    app: tauri::AppHandle,
    path: String,
    page: u16,
) -> Result<Response, FileError> {
    let path = PathBuf::from(path);
    require_pdf(&path)?;
    let png = pdf::render_page_png(pdf_engine(&app)?, &path, page)?;
    Ok(Response::new(png))
}

/// Opens a file in the default app (PDF reader, Word, LibreOffice).
/// Done from Rust so the window needs no broad "open any path" permission.
#[tauri::command]
pub async fn open_in_default_app(app: tauri::AppHandle, path: String) -> Result<(), FileError> {
    file_info::inspect(&PathBuf::from(&path))?;
    app.opener()
        .open_path(path, None::<&str>)
        .map_err(|_| FileError::Unreadable)
}

fn require_pdf(path: &Path) -> Result<FileInfo, FileError> {
    let info = file_info::inspect(path)?;
    match info.kind {
        FileKind::Pdf => Ok(info),
        _ => Err(FileError::InvalidType),
    }
}

/// pdfium is looked for in the app's bundled resources and, in development builds only,
/// in src-tauri/pdfium/ where `npm run fetch:pdfium` puts it.
fn pdf_engine(app: &tauri::AppHandle) -> Result<&'static Pdfium, FileError> {
    let mut dirs = Vec::new();
    if let Ok(resources) = app.path().resource_dir() {
        dirs.push(resources.join("pdfium"));
    }
    if cfg!(debug_assertions) {
        dirs.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("pdfium"));
    }
    pdf::engine(&dirs)
}
