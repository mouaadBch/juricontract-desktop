//! Step 3 of the pipeline: personal data out of the text.
//! `newmean-pii`, a small model that runs inside the app, finds names, addresses, ID numbers and so
//! on. Each value becomes a numbered placeholder such as `[PERSON_1]`.

use crate::addresses;
use crate::file_info::FileError;
use crate::moroccan_rules::{self, Found};
use crate::visible_words;
use newmean_pii::{Label, Redactor, Size, Source, Span, Vault, redact_with_vault};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::thread;

/// Which placeholder stands for which real value, for the last contract masked. It is as private as
/// the contract itself: only kept in memory, never written to disk, logged or sent to the window.
#[derive(Default)]
pub struct PlaceholderTable(Mutex<Vault>);

impl PlaceholderTable {
    fn set(&self, vault: Vault) {
        if let Ok(mut kept) = self.0.lock() {
            *kept = vault;
        }
    }

    pub fn clear(&self) {
        self.set(Vault::new());
    }
}

/// If loading failed (model missing), it stays failed until the app restarts, as for the OCR.
static MODEL: OnceLock<Option<Redactor>> = OnceLock::new();

fn model(candidate_dirs: &[PathBuf]) -> Result<&'static Redactor, FileError> {
    MODEL
        .get_or_init(|| candidate_dirs.iter().find_map(|dir| load(dir)))
        .as_ref()
        .ok_or(FileError::MaskingFailed)
}

/// "Large" on purpose: "medium" takes law numbers (67-12) for addresses.
fn load(dir: &Path) -> Option<Redactor> {
    let builder = Redactor::builder().size(Size::Large).model_dir(dir);
    builder.build().ok()
}

/// Masks the pages of one contract, together: a person has the same placeholder on every page.
fn mask(pages: &[String], model_dirs: &[PathBuf]) -> Result<(Vec<String>, Vault), FileError> {
    let model = model(model_dirs)?;
    let found = find(model, pages)?;
    let mut vault = Vault::new();
    let mut mask_all = || -> Vec<String> {
        let pages = pages.iter().zip(&found);
        pages
            .map(|(text, spans)| redact_with_vault(text, spans.clone(), &mut vault).0)
            .collect()
    };
    // The first round learns every value. The second also hides those the model missed on an earlier
    // page but found on a later one.
    mask_all();
    let masked = mask_all();
    Ok((masked, vault))
}

/// The personal data of one page: what the model and our own rules find, without what must stay visible.
fn find_in(model: &Redactor, text: &str) -> Result<Vec<Span>, newmean_pii::Error> {
    let mut by_model = Vec::new();
    for span in model.detect(text)? {
        let mut found = Found {
            start: span.start,
            end: span.end,
            label: span.label,
        };
        if visible_words::must_stay(text, &found) {
            continue;
        }
        if found.is_person() {
            found = moroccan_rules::without_title(text, found);
            match moroccan_rules::first_name(text, &found) {
                // One name, unless a bracket is between them: "يوسف (Youssef Alaoui)".
                Some(first) if text[first.end..found.start].trim().is_empty() => {
                    found.start = first.start;
                }
                Some(first) => by_model.push(first),
                None => {}
            }
        }
        by_model.push(found);
    }
    let mut found = combine(text, by_model, moroccan_rules::find(text));
    found.extend(moroccan_rules::names_in_a_list(text, &found));
    found.sort_by_key(|f| f.start);
    Ok(to_spans(text, &join_addresses(text, found)))
}

/// Puts together what the model and the rules found, so that no two values overlap.
fn combine(text: &str, by_model: Vec<Found>, mut by_rules: Vec<Found>) -> Vec<Found> {
    // Two rules on the same words: the longest value wins.
    by_rules.sort_by_key(|f| std::cmp::Reverse(f.end - f.start));
    let mut all: Vec<Found> = Vec::new();
    for rule in by_rules {
        if !all.iter().any(|f| f.overlaps(&rule)) {
            all.push(rule);
        }
    }
    let has_digits = |start: usize, end: usize| text[start..end].contains(char::is_numeric);
    for mut found in by_model {
        let (over, apart): (Vec<Found>, Vec<Found>) = all.iter().partition(|f| f.overlaps(&found));
        // "RIB 011 780 …": the number alone is the value, or it would get another placeholder elsewhere.
        if let [rule] = over[..]
            && found.is_number()
            && !has_digits(found.start, rule.start.max(found.start))
            && !has_digits(rule.end.min(found.end), found.end)
        {
            continue;
        }
        // "CIN BSC" taken for a name, before 123456: the number keeps its letters, the name what is left.
        if let [rule] = over[..]
            && found.is_person()
            && rule.is_number()
            && rule.start > found.start
        {
            found.end = rule.start;
            if !visible_words::must_stay(text, &found) {
                all.push(found);
            }
            continue;
        }
        // Otherwise everything either of them found is hidden, as one value.
        for rule in &over {
            if rule.start <= found.start && rule.end >= found.end || rule.label == Label::Address {
                found.label = rule.label;
            }
            found.start = found.start.min(rule.start);
            found.end = found.end.max(rule.end);
        }
        all = apart;
        all.push(found);
    }
    all.sort_by_key(|f| f.start);
    all
}

/// The model often cuts an address in pieces: "شارع ابن | خلدون". `found` is in reading order.
fn join_addresses(text: &str, found: Vec<Found>) -> Vec<Found> {
    let mut joined: Vec<Found> = Vec::with_capacity(found.len());
    for next in found {
        if let Some(last) = joined.last_mut()
            && last.label == Label::Address
            && next.label == Label::Address
            && addresses::are_joined_by(&text[last.end..next.start])
        {
            last.end = next.end;
        } else {
            joined.push(next);
        }
    }
    joined
}

/// Values in the form the vault takes. `found` is in reading order, without overlaps.
fn to_spans(text: &str, found: &[Found]) -> Vec<Span> {
    let (mut byte, mut chars, mut utf16) = (0, 0, 0);
    let mut count_to = |end: usize| {
        chars += text[byte..end].chars().count();
        utf16 += text[byte..end].encode_utf16().count();
        byte = end;
        (chars, utf16)
    };
    let to_span = |f: &Found| {
        let (char_start, utf16_start) = count_to(f.start);
        let (char_end, utf16_end) = count_to(f.end);
        Span {
            start: f.start,
            end: f.end,
            char_start,
            char_end,
            utf16_start,
            utf16_end,
            label: f.label,
            source: Source::Model,
        }
    };
    found.iter().map(to_span).collect()
}

/// Where the personal data is on each page. Pages are shared between processor cores, because the
/// model reads each text on a single one.
fn find(model: &Redactor, pages: &[String]) -> Result<Vec<Vec<Span>>, FileError> {
    let cores = thread::available_parallelism().map_or(1, |n| n.get());
    let share = pages.len().div_ceil(cores).max(1);
    thread::scope(|scope| {
        let workers: Vec<_> = pages
            .chunks(share)
            .map(|pages| {
                scope.spawn(move || pages.iter().map(|text| find_in(model, text)).collect())
            })
            .collect();
        let mut found = Vec::with_capacity(pages.len());
        for worker in workers {
            let spans: Result<Vec<_>, _> = worker.join().map_err(|_| FileError::MaskingFailed)?;
            // One page that fails refuses them all: text that was not checked must never pass for masked.
            found.extend(spans.map_err(|_: newmean_pii::Error| FileError::MaskingFailed)?);
        }
        Ok(found)
    })
}

/// Called from React with `invoke("mask_text", { pages })`, the text of each page. Returns the same
/// pages with placeholders; the real values stay here, in the `PlaceholderTable`.
#[tauri::command]
pub async fn mask_text(
    app: tauri::AppHandle,
    table: tauri::State<'_, PlaceholderTable>,
    pages: Vec<String>,
) -> Result<Vec<String>, FileError> {
    let (masked, vault) = mask(&pages, &crate::resource_dirs(&app, "pii"))?;
    table.set(vault);
    Ok(masked)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::extract::tests::read_fixture;

    /// Masks with the model fetched into src-tauri/pii/ by `npm run fetch:pii`, and checks that
    /// nothing is lost: the table gives the original text back.
    fn mask_pages(pages: &[String]) -> Vec<String> {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("pii");
        let (masked, vault) = mask(pages, &[dir]).unwrap();
        let restored: Vec<String> = masked.iter().map(|page| vault.restore(page)).collect();
        assert_eq!(restored, pages);
        masked
    }

    fn mask_fixture(name: &str) -> String {
        let pages = read_fixture(name).pages;
        let pages: Vec<String> = pages.into_iter().map(|page| page.text).collect();
        mask_pages(&pages).join("\n")
    }

    fn assert_hides(masked: &str, secrets: &[&str]) {
        for secret in secrets {
            assert!(
                !masked.contains(secret),
                "{secret} is visible in:\n{masked}"
            );
        }
    }

    fn assert_keeps(masked: &str, useful: &[&str]) {
        for words in useful {
            assert!(masked.contains(words), "{words} is missing from:\n{masked}");
        }
    }

    const FRENCH_SECRETS: [&str; 7] = [
        "Fassi",
        "Benali",
        "AB123456",
        "CD654321",
        "Orangers",
        "11 22 33",
        "0000123456789012",
    ];
    const ARABIC_SECRETS: [&str; 6] = [
        "الفاسي",
        "البرتقال",
        "بنعلي",
        "AB123456",
        "CD654321",
        "11 22 33",
    ];

    #[test]
    fn masks_a_french_contract() {
        let masked = mask_fixture("contract-fr.docx");
        assert_hides(&masked, &FRENCH_SECRETS);
        assert_keeps(
            &masked,
            &[
                "M. [PERSON_1], titulaire de la CIN n° [ID_NUMBER_1], demeurant au [ADDRESS_1]",
                "Mme [PERSON_2], titulaire de la CIN n° [ID_NUMBER_2], téléphone [PHONE_1]",
                "compte RIB [FINANCIAL_1].",
                "« le Bailleur »",
                "loi n° 67-12",
                "4 500,00 dirhams",
                "15 janvier 2026",
            ],
        );
    }

    #[test]
    fn masks_an_arabic_contract() {
        let masked = mask_fixture("contract-ar.docx");
        assert_hides(&masked, &ARABIC_SECRETS);
        assert_keeps(
            &masked,
            &[
                "السيد [PERSON_1]، الحامل للبطاقة الوطنية رقم [ID_NUMBER_1]، الساكن بـ [ADDRESS_1]، المشار",
                "والسيدة [PERSON_2]، الحاملة للبطاقة الوطنية رقم [ID_NUMBER_2]",
                "[PHONE_1]",
                "«المكري»",
                "67.12",
                "4500,00 درهم",
            ],
        );
    }

    /// Text read on a picture has small mistakes and other punctuation.
    #[test]
    fn masks_text_read_on_photos() {
        assert_hides(&mask_fixture("contract-fr-photo.jpg"), &FRENCH_SECRETS);
        assert_hides(&mask_fixture("contract-ar-photo.jpg"), &ARABIC_SECRETS);
    }

    /// Pages are read one by one, but masked with one table.
    #[test]
    fn a_value_has_one_placeholder_on_every_page() {
        let mut contract = read_fixture("contract-fr.docx").pages.remove(0).text;
        contract += "\nCNSS : 7766554";
        // Alone, the first page says nothing about what this number is: it is missed there.
        let first = "Plan 7766554 échelle 1".to_string();
        assert_eq!(mask_pages(std::slice::from_ref(&first)), [first.as_str()]);

        let last = "Signatures : Mme Salma Benali et M. Karim El Fassi".to_string();
        let masked = mask_pages(&[first, contract, last]);
        assert_eq!(masked[0], "Plan [ID_NUMBER_3] échelle 1");
        assert!(masked[1].contains("M. [PERSON_1], titulaire de la CIN n° [ID_NUMBER_1]"));
        assert_eq!(masked[2], "Signatures : Mme [PERSON_2] et M. [PERSON_1]");
    }

    #[test]
    fn a_contract_without_text_stays_empty() {
        assert!(mask_pages(&[]).is_empty());
        assert_eq!(mask_pages(&[String::new()]), [""]);
    }
}
