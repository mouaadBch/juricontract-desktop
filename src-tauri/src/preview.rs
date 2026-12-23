//! Lets the user look at a chosen file. Everything stays on the laptop:
//! images and PDF pages are sent to the app window, DOCX opens in the computer's default app.
//!
//! All commands are `async` so Tauri runs them off the main thread:
//! reading or drawing a large file there would freeze the window.

use crate::file_info::{self, FileError, FileKind};
use crate::pdf;
use pdfium_render::prelude::Pdfium;
use std::path::Path;
use tauri::ipc::Response;
use tauri_plugin_opener::OpenerExt;

/// Returns an image's bytes for the in-app preview. `Response` sends them as raw bytes
/// (an `ArrayBuffer` in JavaScript) instead of a slow JSON list of numbers.
/// Only files that pass the same checks as the selection, and are images, are read.
#[tauri::command]
pub async fn read_image(path: String) -> Result<Response, FileError> {
    require(&path, FileKind::is_image)?;
    let bytes = std::fs::read(&path).map_err(|_| FileError::Unreadable)?;
    Ok(Response::new(bytes))
}

/// Number of pages of a PDF.
#[tauri::command]
pub async fn pdf_page_count(app: tauri::AppHandle, path: String) -> Result<u16, FileError> {
    require(&path, |kind| kind == FileKind::Pdf)?;
    pdf::page_count(pdf_engine(&app)?, Path::new(&path))
}

/// One PDF page (0-based) as a PNG image, sent as raw bytes.
#[tauri::command]
pub async fn render_pdf_page(
    app: tauri::AppHandle,
    path: String,
    page: u16,
) -> Result<Response, FileError> {
    require(&path, |kind| kind == FileKind::Pdf)?;
    let png = pdf::render_page_png(pdf_engine(&app)?, Path::new(&path), page)?;
    Ok(Response::new(png))
}

/// Opens a file in the default app (PDF reader, Word, LibreOffice).
/// Done from Rust so the window needs no broad "open any path" permission.
#[tauri::command]
pub async fn open_in_default_app(app: tauri::AppHandle, path: String) -> Result<(), FileError> {
    require(&path, |_| true)?;
    app.opener()
        .open_path(path, None::<&str>)
        .map_err(|_| FileError::Unreadable)
}

/// Checks the file as the selection does, and that it is of an accepted kind.
fn require(path: &str, accepted: impl Fn(FileKind) -> bool) -> Result<(), FileError> {
    let info = file_info::inspect(Path::new(path))?;
    accepted(info.kind)
        .then_some(())
        .ok_or(FileError::InvalidType)
}

fn pdf_engine(app: &tauri::AppHandle) -> Result<&'static Pdfium, FileError> {
    pdf::engine(&crate::resource_dirs(app, "pdfium"))
}
