//! The words of a Word document (DOCX): a ZIP archive whose text is in `word/document.xml`.

use crate::file_info::FileError;
use quick_xml::events::Event;
use std::fs::File;
use std::io::{BufReader, Read};
use std::path::Path;

/// `word/document.xml` is read up to this size, so a crafted file can't fill memory.
const MAX_DOCX_XML_BYTES: u64 = 100 * 1024 * 1024;

/// Reads the words of a DOCX in reading order: one line per paragraph, tabs and line breaks kept.
/// Deleted text in tracked changes is stored as `w:delText`, so it is left out on its own.
pub fn text(path: &Path) -> Result<String, FileError> {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entities_resolve() {
        assert_eq!(resolve_entity("amp"), Some('&'));
        assert_eq!(resolve_entity("#1603"), Some('ك'));
        assert_eq!(resolve_entity("#x643"), Some('ك'));
        assert_eq!(resolve_entity("nbsp"), None);
    }
}
