//! Step 1 of the pipeline: check a file the user picked and describe it.
//! Nothing here reads the document's text; that is the extraction step.

use serde::Serialize;
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};

/// Files are processed on the laptop, so the limit is about memory and time, not upload size.
const MAX_FILE_BYTES: u64 = 50 * 1024 * 1024;
const MIN_FILE_BYTES: u64 = 100;
/// Photos of one contract, one photo per page.
const MAX_IMAGES: usize = 20;

/// The kinds of file the app accepts, found from the file's first bytes, not from its name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum FileKind {
    Pdf,
    Docx,
    Png,
    Jpg,
    Webp,
}

/// What React receives (field names in camelCase, as JavaScript expects).
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileInfo {
    pub path: String,
    pub name: String,
    pub kind: FileKind,
    pub size_bytes: u64,
}

impl FileKind {
    const NAMES: [(FileKind, &str); 5] = [
        (FileKind::Pdf, "pdf"),
        (FileKind::Docx, "docx"),
        (FileKind::Png, "png"),
        (FileKind::Jpg, "jpg"),
        (FileKind::Webp, "webp"),
    ];

    /// How a saved file's kind is written in the database.
    pub fn name(self) -> &'static str {
        let known = Self::NAMES.iter().find(|(kind, _)| *kind == self);
        known.expect("every kind has a name").1
    }

    pub fn from_name(name: &str) -> Option<FileKind> {
        let known = Self::NAMES.iter().find(|(_, known)| *known == name);
        known.map(|(kind, _)| *kind)
    }

    pub fn is_image(self) -> bool {
        matches!(self, FileKind::Png | FileKind::Jpg | FileKind::Webp)
    }
}

/// Why a file, or a set of files, was refused. React shows a message for each code.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum FileError {
    NotFound,
    NotAFile,
    Unreadable,
    TooSmall,
    TooLarge,
    InvalidType,
    /// Several files that are not all images (a PDF or DOCX is always alone).
    MixedTypes,
    TooManyImages,
    /// A PDF locked with a password.
    PasswordProtected,
    /// A page number past the end of the document.
    PageNotFound,
    /// The pdfium library is not installed next to the app (see `npm run fetch:pdfium`).
    PdfEngineMissing,
    /// The OCR models are not installed next to the app (see `npm run fetch:ocr`).
    OcrEngineMissing,
    /// The personal data model is not installed (see `npm run fetch:pii`), or it failed on the text.
    MaskingFailed,
    /// The words the user selected are nowhere in the contract as whole words.
    NotHidden,
}

/// What React receives on refusal: `{ code: "tooLarge", fileName: "scan.png" }`.
/// `fileName` is set when one file is the cause, and null when it is the set as a whole.
#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SelectionError {
    pub code: FileError,
    pub file_name: Option<String>,
}

impl From<FileError> for SelectionError {
    fn from(code: FileError) -> Self {
        SelectionError {
            code,
            file_name: None,
        }
    }
}

/// Builds the new selection from what is already chosen and what the user just picked or dropped.
/// Images added to images become extra pages, in order; anything else replaces the selection.
/// The same path picked twice is kept once.
pub fn select(current: &[PathBuf], picked: &[PathBuf]) -> Result<Vec<FileInfo>, SelectionError> {
    let picked = inspect_all(picked)?;
    let mut files = Vec::new();
    if all_images(&picked) {
        let current = inspect_all(current)?;
        if all_images(&current) {
            files = current;
        }
    }
    for info in picked {
        if !files.iter().any(|f| f.path == info.path) {
            files.push(info);
        }
    }

    if files.len() > 1 && !all_images(&files) {
        return Err(FileError::MixedTypes.into());
    }
    if files.len() > MAX_IMAGES {
        return Err(FileError::TooManyImages.into());
    }
    Ok(files)
}

fn inspect_all(paths: &[PathBuf]) -> Result<Vec<FileInfo>, SelectionError> {
    paths
        .iter()
        .map(|path| {
            inspect(path).map_err(|code| SelectionError {
                code,
                file_name: file_name(path),
            })
        })
        .collect()
}

fn file_name(path: &Path) -> Option<String> {
    path.file_name().map(|n| n.to_string_lossy().into_owned())
}

fn all_images(files: &[FileInfo]) -> bool {
    files.iter().all(|f| f.kind.is_image())
}

/// Reads the file's size and first bytes, and says what it is or why it is refused.
pub fn inspect(path: &Path) -> Result<FileInfo, FileError> {
    let meta = std::fs::metadata(path).map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound => FileError::NotFound,
        _ => FileError::Unreadable,
    })?;
    if !meta.is_file() {
        return Err(FileError::NotAFile);
    }
    let size_bytes = meta.len();
    if size_bytes < MIN_FILE_BYTES {
        return Err(FileError::TooSmall);
    }
    if size_bytes > MAX_FILE_BYTES {
        return Err(FileError::TooLarge);
    }

    let mut head = [0u8; 16];
    let read = File::open(path)
        .and_then(|mut f| f.read(&mut head))
        .map_err(|_| FileError::Unreadable)?;
    let extension = path
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_lowercase)
        .unwrap_or_default();
    let kind = detect_kind(&head[..read], &extension).ok_or(FileError::InvalidType)?;

    Ok(FileInfo {
        path: path.to_string_lossy().into_owned(),
        name: file_name(path).unwrap_or_default(),
        kind,
        size_bytes,
    })
}

/// Recognises a file from its "magic bytes" (the fixed signature each format starts with).
/// A DOCX is a ZIP archive, so it also needs the `.docx` name; the extraction step checks its content.
fn detect_kind(head: &[u8], extension: &str) -> Option<FileKind> {
    if head.starts_with(b"%PDF-") {
        Some(FileKind::Pdf)
    } else if head.starts_with(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]) {
        Some(FileKind::Png)
    } else if head.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some(FileKind::Jpg)
    } else if head.len() >= 12 && &head[0..4] == b"RIFF" && &head[8..12] == b"WEBP" {
        Some(FileKind::Webp)
    } else if head.starts_with(b"PK\x03\x04") && extension == "docx" {
        Some(FileKind::Docx)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn padded(start: &[u8]) -> Vec<u8> {
        let mut bytes = start.to_vec();
        bytes.resize(200, 0);
        bytes
    }

    fn temp_file(name: &str, bytes: &[u8]) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("juricontrat-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(name);
        File::create(&path).unwrap().write_all(bytes).unwrap();
        path
    }

    #[test]
    fn detects_each_accepted_format() {
        assert_eq!(detect_kind(b"%PDF-1.7\n", "pdf"), Some(FileKind::Pdf));
        assert_eq!(
            detect_kind(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A], "png"),
            Some(FileKind::Png)
        );
        assert_eq!(
            detect_kind(&[0xFF, 0xD8, 0xFF, 0xE0], "jpg"),
            Some(FileKind::Jpg)
        );
        assert_eq!(
            detect_kind(b"RIFF\0\0\0\0WEBPVP8 ", "webp"),
            Some(FileKind::Webp)
        );
        assert_eq!(detect_kind(b"PK\x03\x04", "docx"), Some(FileKind::Docx));
    }

    #[test]
    fn trusts_content_over_name() {
        // A PDF renamed to .png is still a PDF; a random ZIP is not a DOCX.
        assert_eq!(detect_kind(b"%PDF-1.4", "png"), Some(FileKind::Pdf));
        assert_eq!(detect_kind(b"PK\x03\x04", "zip"), None);
        assert_eq!(detect_kind(b"MZ\x90\0", "pdf"), None);
    }

    #[test]
    fn inspect_accepts_a_pdf_and_refuses_bad_files() {
        let pdf = temp_file("contrat.pdf", &padded(b"%PDF-1.7"));
        let info = inspect(&pdf).unwrap();
        assert_eq!(info.kind, FileKind::Pdf);
        assert_eq!(info.name, "contrat.pdf");
        assert_eq!(info.size_bytes, 200);

        let tiny = temp_file("tiny.pdf", b"%PDF-1.7");
        assert_eq!(inspect(&tiny).unwrap_err(), FileError::TooSmall);

        let exe = temp_file("virus.pdf", &padded(b"MZ\x90\0"));
        assert_eq!(inspect(&exe).unwrap_err(), FileError::InvalidType);

        let missing = pdf.with_file_name("missing.pdf");
        assert_eq!(inspect(&missing).unwrap_err(), FileError::NotFound);
    }

    const PNG: &[u8] = &[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];

    fn names(files: &[FileInfo]) -> Vec<&str> {
        files.iter().map(|f| f.name.as_str()).collect()
    }

    #[test]
    fn images_added_to_images_become_extra_pages() {
        let p1 = temp_file("sel-page1.png", &padded(PNG));
        let p2 = temp_file("sel-page2.jpg", &padded(&[0xFF, 0xD8, 0xFF]));
        let p3 = temp_file("sel-page3.png", &padded(PNG));

        let first = select(&[], &[p1.clone(), p2.clone()]).unwrap();
        assert_eq!(names(&first), ["sel-page1.png", "sel-page2.jpg"]);

        // Adding page 3, and page 1 again: page 1 is kept once, in its place.
        let more = select(&[p1.clone(), p2.clone()], &[p3, p1]).unwrap();
        assert_eq!(
            names(&more),
            ["sel-page1.png", "sel-page2.jpg", "sel-page3.png"]
        );
    }

    #[test]
    fn a_document_replaces_the_selection_and_stays_alone() {
        let img = temp_file("sel-photo.png", &padded(PNG));
        let pdf = temp_file("sel-contrat.pdf", &padded(b"%PDF-1.7"));

        let replaced = select(std::slice::from_ref(&img), std::slice::from_ref(&pdf)).unwrap();
        assert_eq!(names(&replaced), ["sel-contrat.pdf"]);

        // A PDF chosen before is replaced by the new photos.
        let photos = select(std::slice::from_ref(&pdf), std::slice::from_ref(&img)).unwrap();
        assert_eq!(names(&photos), ["sel-photo.png"]);

        // A PDF and a photo picked together are refused.
        let mixed = select(&[], &[pdf, img]).unwrap_err();
        assert_eq!(mixed.code, FileError::MixedTypes);
        assert_eq!(mixed.file_name, None);
    }

    #[test]
    fn refuses_too_many_images_and_names_the_bad_file() {
        let pages: Vec<PathBuf> = (0..=MAX_IMAGES)
            .map(|i| temp_file(&format!("sel-many-{i}.png"), &padded(PNG)))
            .collect();
        assert_eq!(
            select(&[], &pages).unwrap_err().code,
            FileError::TooManyImages
        );

        let bad = temp_file("sel-bad.png", &padded(b"not an image"));
        let err = select(&[], &[pages[0].clone(), bad]).unwrap_err();
        assert_eq!(err.code, FileError::InvalidType);
        assert_eq!(err.file_name.as_deref(), Some("sel-bad.png"));
    }
}
