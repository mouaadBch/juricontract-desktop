//! PDF work through pdfium (the PDF engine of Chrome), loaded from the library file the app ships
//! in `pdfium/` (see scripts/fetch-pdfium.mjs): page images for the preview and for OCR, and the
//! text layer for extraction.

use crate::file_info::FileError;
use crate::pdf_layout::{self, Glyph};
use image::{DynamicImage, ImageFormat};
use pdfium_render::prelude::*;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// Width of a rendered page, in pixels: sharp on a large screen, still fast to draw.
const PREVIEW_WIDTH: i32 = 1400;

/// A page with fewer visible characters than this has no usable text layer.
const MIN_PAGE_CHARS: usize = 20;
/// The same for a page covered by a picture: scanning apps add a line of their own to the scan
/// ("Scanned with CamScanner", a page number).
const MIN_CHARS_OVER_PICTURE: usize = 60;
/// A picture filling this share of the page is a scan of it, not a logo or a stamp.
const COVERS_PAGE: f32 = 0.5;
/// Pixels per PDF point (1/72 inch) for a page with no scan on it, such as text saved as drawings:
/// 300 dots per inch.
const DRAWN_SCALE: f32 = 300.0 / 72.0;
/// Longest side of a page drawn for OCR, in pixels: a very large scan would fill the memory.
const MAX_OCR_SIDE: f32 = 4000.0;

/// pdfium can be loaded only once per process, so one instance is shared by every command.
/// If loading failed (library missing), it stays failed until the app restarts.
static PDFIUM: OnceLock<Option<Pdfium>> = OnceLock::new();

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

pub fn page_count(document: &PdfDocument) -> u16 {
    // pdfium counts pages as i32; a real document never has more than u16::MAX pages.
    u16::try_from(document.pages().len()).unwrap_or(0)
}

/// Draws one page (0-based index) as a PNG image.
pub fn render_page_png(document: &PdfDocument, index: u16) -> Result<Vec<u8>, FileError> {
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

/// The text layer of a page, in reading order (see pdf_layout). Empty if pdfium can't read it.
pub fn page_text(page: &PdfPage) -> String {
    pdf_layout::page_text(page_glyphs(page))
}

/// Whether a page must go through OCR: its text layer is empty, or only a line added to a scan.
pub fn is_scan(page: &PdfPage, text: &str) -> bool {
    let visible = text.chars().filter(|c| !c.is_whitespace()).count();
    visible < MIN_PAGE_CHARS || (visible < MIN_CHARS_OVER_PICTURE && scan_scale(page).is_some())
}

/// Draws a page for OCR. A scan is drawn at its own size: enlarging it would add nothing, and would
/// hide that its letters are too small to be read well.
pub fn page_image(page: &PdfPage) -> Result<DynamicImage, FileError> {
    let longest = page.width().value.max(page.height().value).max(1.0);
    let scale = scan_scale(page)
        .unwrap_or(DRAWN_SCALE)
        .min(MAX_OCR_SIDE / longest);
    page.render_with_config(&PdfRenderConfig::new().scale_page_by_factor(scale))
        .and_then(|bitmap| bitmap.as_image())
        .map_err(|_| FileError::Unreadable)
}

/// Pixels per point of the picture that covers the page, if there is one.
fn scan_scale(page: &PdfPage) -> Option<f32> {
    let page_area = page.width().value * page.height().value;
    page.objects().iter().find_map(|object| {
        let bounds = object.bounds().ok()?;
        let area = bounds.width().value * bounds.height().value;
        if area < COVERS_PAGE * page_area {
            return None;
        }
        let picture = object.as_image_object()?;
        let pixels = picture.width().ok()? as f32 * picture.height().ok()? as f32;
        // Compared by area, so a picture placed sideways gives the same answer.
        Some((pixels / area).sqrt())
    })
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

pub fn open<'a>(pdfium: &'a Pdfium, path: &Path) -> Result<PdfDocument<'a>, FileError> {
    pdfium.load_pdf_from_file(path, None).map_err(refusal)
}

/// The same for a PDF kept in the database.
pub fn open_content(pdfium: &Pdfium, content: Vec<u8>) -> Result<PdfDocument<'_>, FileError> {
    pdfium
        .load_pdf_from_byte_vec(content, None)
        .map_err(refusal)
}

fn refusal(error: PdfiumError) -> FileError {
    match error {
        PdfiumError::PdfiumLibraryInternalError(PdfiumInternalError::PasswordError) => {
            FileError::PasswordProtected
        }
        _ => FileError::Unreadable,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Tests use the library fetched into src-tauri/pdfium/ by `npm run fetch:pdfium`.
    fn test_engine() -> &'static Pdfium {
        engine(&[crate::test_resource_dir("pdfium")]).expect("pdfium can't be loaded")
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

        let document = open(pdfium, &path).unwrap();
        assert_eq!(page_count(&document), 2);

        let png = render_page_png(&document, 1).unwrap();
        // The same page of the same file, kept in the database.
        let saved = open_content(pdfium, std::fs::read(&path).unwrap()).unwrap();
        assert_eq!(render_page_png(&saved, 1).unwrap(), png);
        assert!(png.starts_with(&[0x89, b'P', b'N', b'G']));
        let size = image::load_from_memory(&png).unwrap();
        assert_eq!(size.width(), PREVIEW_WIDTH as u32);

        assert_eq!(
            render_page_png(&document, 2).unwrap_err(),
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
            open(pdfium, &path).map(|_| ()).unwrap_err(),
            FileError::Unreadable
        );
    }
}
