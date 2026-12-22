//! PDF work through pdfium (the PDF engine of Chrome), loaded from the library file the app ships
//! in `pdfium/` (see scripts/fetch-pdfium.mjs). Today: page count and page images for the preview.
//! Next: the text layer (extraction) and page images for OCR.

use crate::file_info::FileError;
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
