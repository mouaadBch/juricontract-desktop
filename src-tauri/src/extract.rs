//! Step 2 of the pipeline: the text of a contract, read directly from the file (no OCR).
//! DOCX: the words stored in the Word file. Digital PDF: the text layer, through pdfium.
//! Pages with no text layer (scans, photos) are marked `needs_ocr` for the OCR step.

use crate::file_info::{self, FileError, FileInfo, FileKind, SelectionError};
use crate::pdf;
use crate::pdf_layout;
use quick_xml::events::Event;
use serde::Serialize;
use std::fs::File;
use std::io::{BufReader, Read};
use std::path::{Path, PathBuf};
use unicode_normalization::UnicodeNormalization;

/// A page with fewer visible characters than this is treated as a scan (no usable text layer).
const MIN_PAGE_CHARS: usize = 20;
/// The Word text file (`word/document.xml`) is read up to this size, so a crafted file can't fill memory.
const MAX_DOCX_XML_BYTES: u64 = 100 * 1024 * 1024;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExtractedPage {
    pub text: String,
    /// True when the page has no usable text layer and must go through OCR.
    pub needs_ocr: bool,
}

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
pub fn extract(paths: &[PathBuf], pdf_dirs: &[PathBuf]) -> Result<Extraction, SelectionError> {
    let files = file_info::select(&[], paths)?;
    let mut pages = Vec::new();
    for file in &files {
        let path = Path::new(&file.path);
        match file.kind {
            FileKind::Docx => {
                let text = clean_text(&docx_text(path).map_err(named(file))?);
                let needs_ocr = visible_chars(&text) < MIN_PAGE_CHARS;
                pages.push(ExtractedPage { text, needs_ocr });
            }
            FileKind::Pdf => {
                let pdfium = pdf::engine(pdf_dirs).map_err(named(file))?;
                for raw in pdf::page_texts(pdfium, path).map_err(named(file))? {
                    let text = clean_text(&raw);
                    let needs_ocr = visible_chars(&text) < MIN_PAGE_CHARS;
                    pages.push(ExtractedPage { text, needs_ocr });
                }
            }
            FileKind::Png | FileKind::Jpg | FileKind::Webp => pages.push(ExtractedPage {
                text: String::new(),
                needs_ocr: true,
            }),
        }
    }

    let direction = main_direction(pages.iter().map(|p| p.text.as_str()));
    Ok(Extraction { pages, direction })
}

/// Called from React with `invoke("extract_text", { paths })`, the selection in reading order.
#[tauri::command]
pub async fn extract_text(
    app: tauri::AppHandle,
    paths: Vec<String>,
) -> Result<Extraction, SelectionError> {
    let paths: Vec<PathBuf> = paths.into_iter().map(PathBuf::from).collect();
    extract(&paths, &pdf::library_dirs(&app))
}

/// Turns a file error into a refusal that names the file.
fn named(file: &FileInfo) -> impl Fn(FileError) -> SelectionError + '_ {
    move |code| SelectionError {
        code,
        file_name: Some(file.name.clone()),
    }
}

/// Reads the words of a DOCX in reading order: one line per paragraph, tabs and line breaks kept.
/// Deleted text in tracked changes is stored as `w:delText`, so it is left out on its own.
fn docx_text(path: &Path) -> Result<String, FileError> {
    let file = File::open(path).map_err(|_| FileError::Unreadable)?;
    let mut archive = zip::ZipArchive::new(file).map_err(|_| FileError::InvalidType)?;
    let entry = archive
        .by_name("word/document.xml")
        .map_err(|_| FileError::InvalidType)?;
    if entry.size() > MAX_DOCX_XML_BYTES {
        return Err(FileError::TooLarge);
    }
    let mut xml = quick_xml::Reader::from_reader(BufReader::new(entry.take(MAX_DOCX_XML_BYTES)));

    let mut text = String::new();
    let mut buf = Vec::new();
    let mut in_run = false; // inside <w:r>, a run of text: tabs and breaks outside runs are layout settings
    let mut in_t = false; // inside <w:t>, the actual words
    let mut fallback_depth = 0; // inside <mc:Fallback>, a duplicate of text shown elsewhere

    loop {
        match xml
            .read_event_into(&mut buf)
            .map_err(|_| FileError::Unreadable)?
        {
            Event::Start(e) => match e.local_name().into_inner() {
                "r" => in_run = true,
                "t" => in_t = true,
                "Fallback" => fallback_depth += 1,
                name if in_run && fallback_depth == 0 => push_run_mark(&mut text, name),
                _ => {}
            },
            Event::Empty(e) if in_run && fallback_depth == 0 => {
                push_run_mark(&mut text, e.local_name().into_inner())
            }
            Event::End(e) => match e.local_name().into_inner() {
                "r" => in_run = false,
                "t" => in_t = false,
                "p" if fallback_depth == 0 => text.push('\n'),
                "Fallback" => fallback_depth -= 1,
                _ => {}
            },
            Event::Text(e) if in_t && fallback_depth == 0 => {
                text.push_str(&e);
            }
            Event::GeneralRef(r) if in_t && fallback_depth == 0 => {
                if let Some(c) = resolve_entity(&r) {
                    text.push(c);
                }
            }
            Event::Eof => break,
            _ => {}
        }
        buf.clear();
    }
    Ok(text)
}

/// Characters Word stores as tags inside a run of text.
fn push_run_mark(text: &mut String, name: &str) {
    match name {
        "tab" => text.push('\t'),
        "br" | "cr" => text.push('\n'),
        "noBreakHyphen" => text.push('-'),
        _ => {}
    }
}

/// `&amp;`, `&#1575;` and the like, which the XML reader hands over separately from the text.
fn resolve_entity(r: &str) -> Option<char> {
    match r {
        "amp" => Some('&'),
        "lt" => Some('<'),
        "gt" => Some('>'),
        "quot" => Some('"'),
        "apos" => Some('\''),
        _ => {
            let name = r.strip_prefix('#')?;
            let code = match name.strip_prefix('x') {
                Some(hex) => u32::from_str_radix(hex, 16).ok()?,
                None => name.parse().ok()?,
            };
            char::from_u32(code)
        }
    }
}

/// Makes extracted text consistent for display and for the anonymization step:
/// 1. Line ends become `\n`; control characters and pdfium's non-characters are removed.
/// 2. Arabic "presentation forms" (the shaped letters some PDFs store, U+FB50–U+FDFF, U+FE70–U+FEFF)
///    and Latin ligatures like "ﬁ" become normal letters. Other characters are left as they are,
///    so "m²" stays "m²".
/// 3. Spaces at the end of lines and runs of more than one empty line are removed.
pub fn clean_text(raw: &str) -> String {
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

fn visible_chars(text: &str) -> usize {
    text.chars().filter(|c| !c.is_whitespace()).count()
}

fn main_direction<'a>(texts: impl Iterator<Item = &'a str>) -> Direction {
    let (mut arabic, mut latin) = (0usize, 0usize);
    for c in texts.flat_map(str::chars) {
        if pdf_layout::is_rtl(c) {
            arabic += 1;
        } else if c.is_alphabetic() {
            latin += 1;
        }
    }
    if arabic > latin {
        Direction::Rtl
    } else {
        Direction::Ltr
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(name: &str) -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures")
            .join(name)
    }

    fn pdf_dirs() -> Vec<PathBuf> {
        vec![PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("pdfium")]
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
        let result = extract(&[fixture("contract-fr.docx")], &pdf_dirs()).unwrap();
        let text = all_text(&result);
        assert_eq!(result.pages.len(), 1);
        assert!(!result.pages[0].needs_ocr);
        assert_eq!(result.direction, Direction::Ltr);
        assert!(text.starts_with("Contrat de bail à usage d'habitation\n"));
        assert!(text.contains("M. Karim El Fassi, titulaire de la CIN n° AB123456"));
        assert!(text.contains("Article 2 – Loyer"));
    }

    #[test]
    fn reads_an_arabic_docx() {
        let result = extract(&[fixture("contract-ar.docx")], &pdf_dirs()).unwrap();
        let text = all_text(&result);
        assert_eq!(result.direction, Direction::Rtl);
        assert!(text.starts_with("عقد كراء محل معد للسكنى\n"));
        assert!(text.contains("السيد كريم الفاسي، الحامل للبطاقة الوطنية رقم AB123456"));
        assert!(text.contains("المادة 2 – الوجيبة الكرائية"));
    }

    /// The PDFs were exported from the DOCX files, so both must give the same text. Word keeps
    /// invisible direction marks (U+200E) that the PDF doesn't; they are ignored in the comparison.
    fn same_as_docx(name: &str) -> Extraction {
        let from_pdf = extract(&[fixture(&format!("{name}.pdf"))], &pdf_dirs()).unwrap();
        let from_docx = extract(&[fixture(&format!("{name}.docx"))], &pdf_dirs()).unwrap();
        assert_eq!(
            all_text(&from_pdf),
            all_text(&from_docx).replace('\u{200E}', "")
        );
        assert!(from_pdf.pages.iter().all(|p| !p.needs_ocr));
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

    /// Prints what the app shows for each fixture: `cargo test print_fixtures -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn print_fixtures() {
        for name in [
            "contract-fr.pdf",
            "contract-ar.pdf",
            "contract-fr.docx",
            "contract-ar.docx",
        ] {
            let result = extract(&[fixture(name)], &pdf_dirs()).unwrap();
            println!(
                "===== {name} ({:?})\n{}\n",
                result.direction,
                all_text(&result)
            );
        }
    }

    #[test]
    fn photos_wait_for_ocr() {
        let dir = std::env::temp_dir().join(format!("juricontrat-ext-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let photo = dir.join("page.png");
        let mut png = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
        png.resize(200, 0);
        std::fs::write(&photo, png).unwrap();

        let result = extract(&[photo], &pdf_dirs()).unwrap();
        assert_eq!(result.pages.len(), 1);
        assert!(result.pages[0].needs_ocr);
        assert_eq!(result.pages[0].text, "");
    }

    #[test]
    fn cleans_presentation_forms_line_ends_and_blank_lines() {
        // "ﻛﺮﻳﻢ" written with shaped letters, a Latin "ﬁ" ligature, Windows line ends, extra blank lines.
        let raw = "\u{FEDB}\u{FEAE}\u{FEF3}\u{FEE2}  \r\n\r\n\r\n\u{FB01}n du contrat\u{2}\r\nm²";
        assert_eq!(clean_text(raw), "كريم\n\nfin du contrat\nm²");
    }

    #[test]
    fn docx_entities_resolve() {
        assert_eq!(resolve_entity("amp"), Some('&'));
        assert_eq!(resolve_entity("#1603"), Some('ك'));
        assert_eq!(resolve_entity("#x643"), Some('ك'));
        assert_eq!(resolve_entity("nbsp"), None);
    }
}
