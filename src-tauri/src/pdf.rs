//! PDF work through pdfium (the PDF engine of Chrome), loaded from the library file the app ships
//! in `pdfium/` (see scripts/fetch-pdfium.mjs): page images for the preview, the text layer for
//! extraction. Next: page images for OCR.

use crate::file_info::FileError;
use crate::pdf_layout::{self, Glyph};
use image::ImageFormat;
use pdfium_render::prelude::*;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// Width of a rendered page, in pixels: sharp on a large screen, still fast to draw.
pub const PREVIEW_WIDTH: i32 = 1400;

/// pdfium can be loaded only once per process, so one instance is shared by every command.
/// If loading failed (library missing), it stays failed until the app restarts.
static PDFIUM: OnceLock<Option<Pdfium>> = OnceLock::new();

/// Where pdfium is looked for: the app's bundled resources and, in development builds only,
/// src-tauri/pdfium/ where `npm run fetch:pdfium` puts it.
pub fn library_dirs(app: &tauri::AppHandle) -> Vec<PathBuf> {
    use tauri::Manager;
    let mut dirs = Vec::new();
    if let Ok(resources) = app.path().resource_dir() {
        dirs.push(resources.join("pdfium"));
    }
    if cfg!(debug_assertions) {
        dirs.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("pdfium"));
    }
    dirs
}

/// The shared pdfium instance, loaded on first use from the first folder that has the library.
pub fn engine(candidate_dirs: &[PathBuf]) -> Result<&'static Pdfium, FileError> {
    PDFIUM
        .get_or_init(|| {
            candidate_dirs.iter().find_map(|dir| {
                Pdfium::bind_to_library(Pdfium::pdfium_platform_library_name_at_path(dir))
                    .ok()
                    .map(Pdfium::new)
            })
        })
        .as_ref()
        .ok_or(FileError::PdfEngineMissing)
}

pub fn page_count(pdfium: &Pdfium, path: &Path) -> Result<u16, FileError> {
    let document = open(pdfium, path)?;
    // pdfium counts pages as i32; a real document never has more than u16::MAX pages.
    Ok(u16::try_from(document.pages().len()).unwrap_or(0))
}

/// Draws one page (0-based index) as a PNG image.
pub fn render_page_png(pdfium: &Pdfium, path: &Path, index: u16) -> Result<Vec<u8>, FileError> {
    let document = open(pdfium, path)?;
    let page = document
        .pages()
        .get(index.into())
        .map_err(|_| FileError::PageNotFound)?;
    let image = page
        .render_with_config(&PdfRenderConfig::new().set_target_width(PREVIEW_WIDTH))
        .and_then(|bitmap| bitmap.as_image())
        .map_err(|_| FileError::Unreadable)?;

    let mut png = Vec::new();
    image
        .write_to(&mut Cursor::new(&mut png), ImageFormat::Png)
        .map_err(|_| FileError::Unreadable)?;
    Ok(png)
}

/// The text layer of every page, in reading order (see pdf_layout). A page pdfium can't read gives
/// an empty text.
pub fn page_texts(pdfium: &Pdfium, path: &Path) -> Result<Vec<String>, FileError> {
    let document = open(pdfium, path)?;
    Ok(document
        .pages()
        .iter()
        .map(|page| pdf_layout::page_text(page_glyphs(&page)))
        .collect())
}

/// The characters drawn on a page with their positions. The line breaks and spaces pdfium invents
/// ("generated" characters) are left out: pdf_layout works them out from the positions.
fn page_glyphs(page: &PdfPage) -> Vec<Glyph> {
    let Ok(text) = page.text() else {
        return Vec::new();
    };
    text.chars()
        .iter()
        .filter_map(|ch| {
            if ch.is_generated().unwrap_or(true) {
                return None;
            }
            let mut c = ch.unicode_char()?;
            // pdfium reports a hyphen at the end of a line as U+0002 marked as a hyphen ("ci-|après").
            if c == '\u{2}' && ch.is_hyphen().unwrap_or(false) {
                c = '-';
            }
            if c.is_control() {
                return None;
            }
            let (_, baseline) = ch.origin().ok()?;
            let bounds = ch.loose_bounds().ok()?;
            Some(Glyph {
                c,
                left: bounds.left().value,
                right: bounds.right().value,
                baseline: baseline.value,
                size: ch.scaled_font_size().value.max(1.0),
            })
        })
        .collect()
}

fn open<'a>(pdfium: &'a Pdfium, path: &Path) -> Result<PdfDocument<'a>, FileError> {
    pdfium.load_pdf_from_file(path, None).map_err(|e| match e {
        PdfiumError::PdfiumLibraryInternalError(PdfiumInternalError::PasswordError) => {
            FileError::PasswordProtected
        }
        _ => FileError::Unreadable,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Tests use the library fetched into src-tauri/pdfium/ by `npm run fetch:pdfium`.
    fn test_engine() -> &'static Pdfium {
        engine(&[PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("pdfium")])
            .expect("pdfium missing: run `npm run fetch:pdfium`")
    }

    fn two_page_pdf() -> PathBuf {
        let pdfium = test_engine();
        let mut document = pdfium.create_new_pdf().unwrap();
        for _ in 0..2 {
            document
                .pages_mut()
                .create_page_at_end(PdfPagePaperSize::a4())
                .unwrap();
        }
        let dir = std::env::temp_dir().join(format!("juricontrat-pdf-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("two-pages.pdf");
        document.save_to_file(&path).unwrap();
        path
    }

    #[test]
    fn counts_and_renders_pages() {
        let pdfium = test_engine();
        let path = two_page_pdf();

        assert_eq!(page_count(pdfium, &path).unwrap(), 2);

        let png = render_page_png(pdfium, &path, 1).unwrap();
        assert!(png.starts_with(&[0x89, b'P', b'N', b'G']));
        let size = image::load_from_memory(&png).unwrap();
        assert_eq!(size.width(), PREVIEW_WIDTH as u32);

        assert_eq!(
            render_page_png(pdfium, &path, 2).unwrap_err(),
            FileError::PageNotFound
        );
    }

    #[test]
    fn refuses_a_damaged_pdf() {
        let pdfium = test_engine();
        let dir = std::env::temp_dir().join(format!("juricontrat-pdf-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("broken.pdf");
        std::fs::write(&path, b"%PDF-1.7\nnot really a pdf").unwrap();
        assert_eq!(
            page_count(pdfium, &path).unwrap_err(),
            FileError::Unreadable
        );
    }
}
