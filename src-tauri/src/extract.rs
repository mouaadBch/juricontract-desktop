//! Step 2 of the pipeline: the text of a contract.
//! DOCX: the words stored in the Word file (see docx). Digital PDF: the text layer (see pdf).
//! Photos and scanned PDF pages: read by OCR (see ocr).

use crate::file_info::{self, FileError, FileInfo, FileKind, SelectionError};
use crate::ocr::{self, PhotoView, Step};
use crate::{docx, pdf, pdf_layout};
use image::DynamicImage;
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use tauri::ipc::{Channel, Response};
use unicode_normalization::UnicodeNormalization;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExtractedPage {
    pub text: String,
    /// True when the picture is too small to be read reliably: a sharper one is worth asking for.
    pub too_small: bool,
    /// For a photo or a scanned page: how it was read, to show it to the user. Its text can contain
    /// reading mistakes.
    pub photo: Option<PhotoView>,
}

impl ExtractedPage {
    /// A page whose text is stored in the file, as opposed to read on a picture.
    fn stored(raw: &str) -> Self {
        ExtractedPage {
            text: clean_text(raw),
            too_small: false,
            photo: None,
        }
    }
}

/// Sent to the window while photos or scanned pages are being read.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    /// The page being read, from 0.
    pub page: usize,
    pub pages: usize,
    #[serde(flatten)]
    pub step: Step,
}

/// The pictures of the contract being read, or of the last one read, one per page. They show a private
/// contract, so they are only kept in memory, and dropped as soon as the selection changes. They are
/// saved with the contract when the user saves it, nowhere else.
#[derive(Default)]
pub struct ReadPhotos(Mutex<Vec<Option<Arc<Vec<u8>>>>>);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Direction {
    Rtl,
    Ltr,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Extraction {
    /// One entry per PDF page or photo; a DOCX has no pages, so it is one entry.
    pub pages: Vec<ExtractedPage>,
    /// The writing direction of most of the text: RTL when Arabic letters outnumber Latin ones.
    pub direction: Direction,
}

/// Reads the text of a selection (one PDF or DOCX, or photos). The set is checked again first.
fn extract(
    paths: &[PathBuf],
    pdf_dirs: &[PathBuf],
    ocr_dirs: &[PathBuf],
    on_progress: &(dyn Fn(Progress) + Sync),
) -> Result<Extraction, SelectionError> {
    let files = file_info::select(&[], paths)?;
    // Reads a picture of a page, and tells the window how it goes.
    let read = |open: &dyn Fn() -> Result<DynamicImage, FileError>, page, pages| {
        let on_step = |step| on_progress(Progress { page, pages, step });
        let photo = ocr::read_photo(open, ocr_dirs, &on_step)?;
        Ok(ExtractedPage {
            text: clean_text(&photo.text),
            too_small: photo.too_small,
            photo: Some(photo.view),
        })
    };

    let mut pages = Vec::new();
    for (index, file) in files.iter().enumerate() {
        let path = Path::new(&file.path);
        match file.kind {
            FileKind::Docx => {
                let text = docx::text(path).map_err(named(file))?;
                pages.push(ExtractedPage::stored(&text));
            }
            FileKind::Pdf => {
                let document = pdf::engine(pdf_dirs)
                    .and_then(|pdfium| pdf::open(pdfium, path))
                    .map_err(named(file))?;
                let count = document.pages().len() as usize;
                for (index, page) in document.pages().iter().enumerate() {
                    let text = pdf::page_text(&page);
                    let stored = ExtractedPage::stored(&text);
                    pages.push(if pdf::is_scan(&page, &text) {
                        let scan =
                            read(&|| pdf::page_image(&page), index, count).map_err(named(file))?;
                        // Nothing found on the picture: the few characters stored are better.
                        if scan.text.is_empty() { stored } else { scan }
                    } else {
                        stored
                    });
                }
            }
            FileKind::Png | FileKind::Jpg | FileKind::Webp => {
                let photo = read(&|| ocr::open_photo(path), index, files.len());
                pages.push(photo.map_err(named(file))?);
            }
        }
    }

    let letters = pages.iter().flat_map(|p| p.text.chars());
    let (arabic, latin) = pdf_layout::count_letters(letters);
    let direction = if arabic > latin {
        Direction::Rtl
    } else {
        Direction::Ltr
    };
    Ok(Extraction { pages, direction })
}

/// Called from React with `invoke("extract_text", { paths, onProgress })`, the selection in reading
/// order. `onProgress` is a Tauri channel: messages from Rust to the window while the command runs.
#[tauri::command]
pub async fn extract_text(
    app: tauri::AppHandle,
    photos: tauri::State<'_, ReadPhotos>,
    paths: Vec<String>,
    on_progress: Channel<Progress>,
) -> Result<Extraction, SelectionError> {
    photos.clear();
    let paths: Vec<PathBuf> = paths.into_iter().map(PathBuf::from).collect();
    let pdf_dirs = crate::resource_dirs(&app, "pdfium");
    let ocr_dirs = crate::resource_dirs(&app, "ocr");
    // The reading goes on even if the window no longer listens.
    let report = |progress: Progress| {
        // Kept first: the window asks for the picture as soon as it gets the message.
        if let Step::Find { picture, .. } = &progress.step {
            photos.set(progress.page, picture.clone());
        }
        let _ = on_progress.send(progress);
    };
    let mut extraction = extract(&paths, &pdf_dirs, &ocr_dirs, &report)?;
    let pictures = extraction.pages.iter_mut().map(|page| {
        let photo = page.photo.as_mut()?;
        Some(std::mem::take(&mut photo.picture))
    });
    photos.replace(pictures.collect());
    Ok(extraction)
}

/// The picture the OCR read for a page (from 0), as a JPEG file in raw bytes.
#[tauri::command]
pub fn photo_as_read(
    photos: tauri::State<'_, ReadPhotos>,
    page: usize,
) -> Result<Response, FileError> {
    let photos = photos.0.lock().map_err(|_| FileError::Unreadable)?;
    match photos.get(page) {
        Some(Some(picture)) => Ok(Response::new(picture.to_vec())),
        _ => Err(FileError::PageNotFound),
    }
}

impl ReadPhotos {
    pub fn clear(&self) {
        self.replace(Vec::new());
    }

    fn set(&self, page: usize, picture: Arc<Vec<u8>>) {
        if let Ok(mut kept) = self.0.lock() {
            if kept.len() <= page {
                kept.resize(page + 1, None);
            }
            kept[page] = Some(picture);
        }
    }

    pub fn all(&self) -> Vec<Option<Arc<Vec<u8>>>> {
        self.0.lock().map(|kept| kept.clone()).unwrap_or_default()
    }

    pub fn replace(&self, pictures: Vec<Option<Arc<Vec<u8>>>>) {
        if let Ok(mut kept) = self.0.lock() {
            *kept = pictures;
        }
    }
}

/// Turns a file error into a refusal that names the file.
fn named(file: &FileInfo) -> impl Fn(FileError) -> SelectionError + '_ {
    move |code| SelectionError {
        code,
        file_name: Some(file.name.clone()),
    }
}

/// Makes extracted text consistent for display and for the anonymization step:
/// 1. Line ends become `\n`; control characters and pdfium's non-characters are removed.
/// 2. Arabic "presentation forms" (the shaped letters some PDFs store, U+FB50–U+FDFF, U+FE70–U+FEFF)
///    and Latin ligatures like "ﬁ" become normal letters. Other characters are left as they are,
///    so "m²" stays "m²".
/// 3. Spaces at the end of lines and runs of more than one empty line are removed.
fn clean_text(raw: &str) -> String {
    let mut normal = String::with_capacity(raw.len());
    for c in raw.replace("\r\n", "\n").replace('\r', "\n").chars() {
        match c {
            '\n' | '\t' => normal.push(c),
            c if c.is_control() || c == '\u{FFFE}' || c == '\u{FFFF}' => {}
            '\u{FB00}'..='\u{FDFF}' | '\u{FE70}'..='\u{FEFF}' => {
                normal.extend(c.to_string().nfkc().filter(|c| *c != '\u{FEFF}'))
            }
            c => normal.push(c),
        }
    }

    let mut out = String::with_capacity(normal.len());
    let mut empty_lines = 0;
    for line in normal.lines() {
        let line = line.trim_end();
        if line.is_empty() {
            empty_lines += 1;
            if empty_lines > 1 || out.is_empty() {
                continue;
            }
        } else {
            empty_lines = 0;
        }
        out.push_str(line);
        out.push('\n');
    }
    out.trim_end().to_string()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::ocr::Cleaning;

    fn fixture(name: &str) -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures")
            .join(name)
    }

    /// Reads one file with the library and models fetched into src-tauri/ by `npm run fetch:*`.
    fn read(
        path: PathBuf,
        on_progress: &(dyn Fn(Progress) + Sync),
    ) -> Result<Extraction, SelectionError> {
        let dirs = |folder: &str| [crate::test_resource_dir(folder)];
        extract(&[path], &dirs("pdfium"), &dirs("ocr"), on_progress)
    }

    pub(crate) fn read_fixture(name: &str) -> Extraction {
        read(fixture(name), &|_| {}).unwrap()
    }

    fn all_text(extraction: &Extraction) -> String {
        extraction
            .pages
            .iter()
            .map(|p| p.text.as_str())
            .collect::<Vec<_>>()
            .join("\n")
    }

    #[test]
    fn reads_a_french_docx() {
        let result = read_fixture("contract-fr.docx");
        let text = all_text(&result);
        assert_eq!(result.pages.len(), 1);
        assert!(result.pages[0].photo.is_none());
        assert_eq!(result.direction, Direction::Ltr);
        assert!(text.starts_with("Contrat de bail à usage d'habitation\n"));
        assert!(text.contains("M. Karim El Fassi, titulaire de la CIN n° AB123456"));
        assert!(text.contains("Article 2 – Loyer"));
    }

    #[test]
    fn reads_an_arabic_docx() {
        let result = read_fixture("contract-ar.docx");
        let text = all_text(&result);
        assert_eq!(result.direction, Direction::Rtl);
        assert!(text.starts_with("عقد كراء محل معد للسكنى\n"));
        assert!(text.contains("السيد كريم الفاسي، الحامل للبطاقة الوطنية رقم AB123456"));
        assert!(text.contains("المادة 2 – الوجيبة الكرائية"));
    }

    /// The PDFs were exported from the DOCX files, so both must give the same text. Word keeps
    /// invisible direction marks (U+200E) that the PDF doesn't; they are ignored in the comparison.
    fn same_as_docx(name: &str) -> Extraction {
        let from_pdf = read_fixture(&format!("{name}.pdf"));
        let from_docx = read_fixture(&format!("{name}.docx"));
        assert_eq!(
            all_text(&from_pdf),
            all_text(&from_docx).replace('\u{200E}', "")
        );
        assert!(from_pdf.pages.iter().all(|p| p.photo.is_none()));
        from_pdf
    }

    #[test]
    fn reads_a_french_pdf_like_its_docx() {
        let result = same_as_docx("contract-fr");
        assert_eq!(result.direction, Direction::Ltr);
        assert!(all_text(&result).contains("ci-après dénommé « le Bailleur »"));
    }

    #[test]
    fn reads_an_arabic_pdf_like_its_docx() {
        let result = same_as_docx("contract-ar");
        assert_eq!(result.direction, Direction::Rtl);
        let text = all_text(&result);
        assert!(text.contains("السيد كريم الفاسي، الحامل للبطاقة الوطنية رقم AB123456"));
        assert!(text.contains("الهاتف +212 6 00 11 22 33"));
        assert!(text.contains("«المكري»"));
    }

    /// Prints what the app reads in every fixture, or in the files named in JURI_PRINT:
    /// `JURI_PRINT="a.pdf:b.docx" cargo test print_files -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn print_files() {
        let paths: Vec<PathBuf> = match std::env::var("JURI_PRINT") {
            Ok(list) => list.split(':').map(PathBuf::from).collect(),
            Err(_) => std::fs::read_dir(fixture(""))
                .unwrap()
                .map(|entry| entry.unwrap().path())
                .collect(),
        };
        for path in paths {
            println!("===== {}", path.display());
            match read(path, &|_| {}) {
                Ok(result) => println!("{}\n", all_text(&result)),
                Err(error) => println!("ERROR {error:?}\n"),
            }
        }
    }

    /// The photo fixtures are tilted, shaded and noisy pictures of the contracts of the same name.
    #[test]
    fn reads_an_arabic_photo() {
        let result = read_fixture("contract-ar-photo.jpg");
        assert_eq!(result.direction, Direction::Rtl);
        assert!(result.pages[0].photo.is_some());
        assert_keeps(
            &result.pages[0].text,
            &[
                "كريم الفاسي",
                "سلمى بنعلي",
                "AB123456",
                "6 00 11 22 33",
                "67.12",
                "15 يناير 2026",
                "CD654321",
            ],
        );
        assert!(!result.pages[0].too_small);
    }

    /// The size of a screenshot: most of it reads well, but the user is told to expect mistakes.
    #[test]
    fn reads_a_small_image_and_says_so() {
        let result = read_fixture("contract-ar-small.png");
        assert!(result.pages[0].too_small);
        // A screenshot is read as it is: flattening would harm it.
        let photo = result.pages[0].photo.as_ref().unwrap();
        assert_eq!(photo.cleaning, Cleaning::None);
        assert_keeps(
            &result.pages[0].text,
            &["كريم الفاسي", "AB123456", "6 00 11 22 33", "15 يناير 2026"],
        );
    }

    /// Folded and curved paper, half in the shade: only readable once flattened and cleaned.
    /// The second CIN and the law's number sit right in the fold and are still misread.
    #[test]
    fn reads_a_curved_photo_once_cleaned() {
        let steps = Mutex::new(Vec::new());
        let result = read(fixture("contract-ar-curved.jpg"), &|progress| {
            steps.lock().unwrap().push(progress.step)
        })
        .unwrap();
        assert_keeps(
            &result.pages[0].text,
            &[
                "كريم الفاسي",
                "سلمى بنعلي",
                "AB123456",
                "4500,00",
                "15 يناير 2026",
            ],
        );
        let photo = result.pages[0].photo.as_ref().unwrap();
        assert_eq!(photo.cleaning, Cleaning::FlatAndLight);
        assert!(photo.picture.starts_with(&[0xFF, 0xD8]) && photo.lines.len() >= 10);

        // The user sees the work in this order: the clean picture, its lines, then their text.
        let steps = steps.into_inner().unwrap();
        let [
            Step::Prepare,
            Step::Find {
                cleaning,
                width,
                height,
                picture,
            },
            Step::Read { lines, total },
            read @ ..,
        ] = &steps[..]
        else {
            panic!("{steps:?}");
        };
        assert_eq!(*cleaning, Cleaning::FlatAndLight);
        assert_eq!((*width, *height), (photo.width, photo.height));
        assert_eq!(picture, &photo.picture);
        assert_eq!(read.len(), *total);
        // Each line shown is read once, with the text it has at the end.
        let mut read_live = vec![None; lines.len()];
        for step in read {
            if let Step::Line {
                index: Some(index),
                text,
                ..
            } = step
            {
                assert!(read_live[*index].replace(text.as_str()).is_none());
            }
        }
        assert_eq!(photo.lines.len(), lines.len());
        for line in &photo.lines {
            let index = lines.iter().position(|corners| *corners == line.corners);
            assert_eq!(read_live[index.unwrap()], Some(line.text.as_str()));
        }
    }

    /// Page 1 is digital. Page 2 is a scan with a line of text added by the scanning app, which must
    /// not pass for the page's text.
    #[test]
    fn reads_the_scanned_pages_of_a_pdf() {
        let progress = Mutex::new(Vec::new());
        let result = read(fixture("contract-mixed.pdf"), &|p| {
            progress.lock().unwrap().push((p.page, p.pages))
        })
        .unwrap();
        let [digital, scan] = &result.pages[..] else {
            panic!("{} pages", result.pages.len());
        };
        assert_eq!(digital.text, read_fixture("contract-fr.pdf").pages[0].text);
        assert!(digital.photo.is_none());

        assert_keeps(
            &scan.text,
            &[
                "كريم الفاسي",
                "سلمى بنعلي",
                "AB123456",
                "CD654321",
                "4500,00",
                "15 يناير 2026",
            ],
        );
        // Read at the scan's own size, and as it is: it has no shadow.
        let photo = scan.photo.as_ref().unwrap();
        assert_eq!(photo.cleaning, Cleaning::None);
        assert!(photo.height == 2000 && !scan.too_small);
        // Only the scanned page takes long enough to be followed.
        assert!(progress.into_inner().unwrap().iter().all(|p| *p == (1, 2)));
    }

    /// This one is stored sideways, with the note phones add to say how to turn it.
    #[test]
    fn reads_a_french_photo_taken_sideways() {
        let result = read_fixture("contract-fr-photo.jpg");
        assert_eq!(result.direction, Direction::Ltr);
        assert_keeps(
            &result.pages[0].text,
            &[
                "Karim El Fassi",
                "Salma Benali",
                "AB123456",
                "CD654321",
                "+212 6 00 11 22 33",
                "011 780 0000123456789012 34",
            ],
        );
    }

    fn assert_keeps(text: &str, items: &[&str]) {
        for item in items {
            assert!(text.contains(item), "missing {item} in:\n{text}");
        }
    }

    #[test]
    fn refuses_a_damaged_photo() {
        let dir = std::env::temp_dir().join(format!("juricontrat-ext-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let photo = dir.join("page.png");
        let mut png = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
        png.resize(200, 0);
        std::fs::write(&photo, png).unwrap();

        let refused = read(photo, &|_| {}).unwrap_err();
        assert_eq!(refused.code, FileError::Unreadable);
        assert_eq!(refused.file_name.as_deref(), Some("page.png"));
    }

    #[test]
    fn cleans_presentation_forms_line_ends_and_blank_lines() {
        // "ﻛﺮﻳﻢ" written with shaped letters, a Latin "ﬁ" ligature, Windows line ends, extra blank lines.
        let raw = "\u{FEDB}\u{FEAE}\u{FEF3}\u{FEE2}  \r\n\r\n\r\n\u{FB01}n du contrat\u{2}\r\nm²";
        assert_eq!(clean_text(raw), "كريم\n\nfin du contrat\nm²");
    }
}
