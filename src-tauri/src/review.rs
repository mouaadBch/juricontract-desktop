//! Step 4 of the pipeline: the user checks the masked contract and corrects it. A placeholder hidden
//! for nothing is shown again, and a value that was missed is hidden, each time on every page.

use crate::file_info::FileError;
use newmean_pii::{Label, Span, Vault, redact_with_vault, vault_tags};
use std::collections::HashSet;
use std::sync::{Arc, Mutex};

/// A contract with its personal data masked.
pub struct Masked {
    /// The text of each page as it was read.
    originals: Arc<[String]>,
    /// Where the hidden values are on each page, in the same order as the placeholders of `pages`.
    spans: Vec<Vec<Span>>,
    /// Which placeholder stands for which real value.
    pub vault: Vault,
    /// The text of each page with placeholders.
    pub pages: Vec<String>,
}

impl Masked {
    /// Hides what was `found` on each page, and everything `vault` already knows.
    pub fn new(originals: Arc<[String]>, found: Vec<Vec<Span>>, mut vault: Vault) -> Masked {
        let mut mask_all = || -> (Vec<String>, Vec<Vec<Span>>) {
            let pages = originals.iter().zip(&found);
            pages
                .map(|(text, spans)| redact_with_vault(text, spans.clone(), &mut vault))
                .unzip()
        };
        // The first round learns every value. The second also hides those missed on an earlier page
        // but found on a later one.
        mask_all();
        let (pages, spans) = mask_all();
        Masked {
            originals,
            spans,
            vault,
            pages,
        }
    }

    /// The same contract with the value behind `placeholder` readable everywhere.
    fn show(&self, placeholder: &str) -> Result<Masked, FileError> {
        let mut used = HashSet::new();
        let mut found = Vec::with_capacity(self.pages.len());
        for (page, spans) in self.pages.iter().zip(&self.spans) {
            let tags = vault_tags(page);
            if tags.len() != spans.len() {
                return Err(FileError::MaskingFailed);
            }
            let kept = spans.iter().zip(tags).filter(|(_, tag)| tag != placeholder);
            let (spans, tags): (Vec<Span>, Vec<String>) =
                kept.map(|(span, tag)| (span.clone(), tag)).unzip();
            found.push(spans);
            used.extend(tags);
        }
        // The vault also knows pieces of the value ("Fassi"): left in, they would hide it again. A
        // piece that is hidden on its own somewhere else stays hidden.
        let entries = self.vault.entries().iter();
        let entries = entries.filter(|entry| used.contains(&entry.tag)).cloned();
        let vault = Vault::from_entries(entries).map_err(|_| FileError::MaskingFailed)?;
        Ok(Masked::new(self.originals.clone(), found, vault))
    }

    /// The same contract with `text` hidden everywhere. `text` is whole words of the masked contract,
    /// and can contain placeholders: "[PERSON_1] Alaoui" becomes one longer name.
    fn hide(&self, text: &str, label: Label) -> Result<Masked, FileError> {
        let mut vault = self.vault.clone();
        let value = vault.restore(text);
        vault.tag(label.as_str(), value.trim());
        let masked = Masked::new(self.originals.clone(), self.spans.clone(), vault);
        // The user must never believe that something is hidden when it is not.
        if masked.pages == self.pages {
            return Err(FileError::NotHidden);
        }
        Ok(masked)
    }
}

/// The last contract masked, then the same after each correction: undoing one is going back a step.
/// It holds the real values, so it is as private as the contract: only kept in memory, never written
/// to disk or logged. The window only gets the value of a placeholder the user clicks on.
#[derive(Default)]
pub struct PlaceholderTable(Mutex<Vec<Masked>>);

impl PlaceholderTable {
    pub fn start(&self, masked: Masked) {
        if let Ok(mut steps) = self.0.lock() {
            *steps = vec![masked];
        }
    }

    pub fn clear(&self) {
        if let Ok(mut steps) = self.0.lock() {
            steps.clear();
        }
    }

    fn value(&self, placeholder: &str) -> Option<String> {
        let steps = self.0.lock().ok()?;
        steps.last()?.vault.value(placeholder).map(str::to_string)
    }

    /// Adds a correction. When it is refused, the contract stays as it was.
    fn correct(
        &self,
        correction: impl FnOnce(&Masked) -> Result<Masked, FileError>,
    ) -> Result<Vec<String>, FileError> {
        let mut steps = self.0.lock().map_err(|_| FileError::MaskingFailed)?;
        let next = correction(steps.last().ok_or(FileError::MaskingFailed)?)?;
        let pages = next.pages.clone();
        steps.push(next);
        Ok(pages)
    }

    fn undo(&self) -> Result<Vec<String>, FileError> {
        let mut steps = self.0.lock().map_err(|_| FileError::MaskingFailed)?;
        if steps.len() > 1 {
            steps.pop();
        }
        let last = steps.last().ok_or(FileError::MaskingFailed)?;
        Ok(last.pages.clone())
    }
}

/// The real value behind a placeholder, for the user to decide whether it must stay hidden.
#[tauri::command]
pub async fn hidden_value(
    table: tauri::State<'_, PlaceholderTable>,
    placeholder: String,
) -> Result<String, FileError> {
    table.value(&placeholder).ok_or(FileError::MaskingFailed)
}

/// Makes the value behind a placeholder readable. Like the two next ones, returns the masked pages.
#[tauri::command]
pub async fn show_value(
    table: tauri::State<'_, PlaceholderTable>,
    placeholder: String,
) -> Result<Vec<String>, FileError> {
    table.correct(|contract| contract.show(&placeholder))
}

/// Hides words the user selected. `family` is the start of their placeholder, such as "PERSON".
#[tauri::command]
pub async fn hide_text(
    table: tauri::State<'_, PlaceholderTable>,
    text: String,
    family: String,
) -> Result<Vec<String>, FileError> {
    let label = family.parse().map_err(|_| FileError::MaskingFailed)?;
    table.correct(|contract| contract.hide(&text, label))
}

#[tauri::command]
pub async fn undo_correction(
    table: tauri::State<'_, PlaceholderTable>,
) -> Result<Vec<String>, FileError> {
    table.undo()
}

#[cfg(test)]
mod tests {
    use super::*;
    use newmean_pii::Source;

    /// A contract where only the values given were found, each at its first place in the text.
    fn contract(pages: &[&str], values: &[(&str, Label)]) -> PlaceholderTable {
        let found = pages.iter().map(|text| {
            let spans = values.iter().filter_map(|(value, label)| {
                let start = text.find(value)?;
                let end = start + value.len();
                let chars = |to: usize| text[..to].chars().count();
                let utf16 = |to: usize| text[..to].encode_utf16().count();
                Some(Span {
                    start,
                    end,
                    char_start: chars(start),
                    char_end: chars(end),
                    utf16_start: utf16(start),
                    utf16_end: utf16(end),
                    label: *label,
                    source: Source::Model,
                })
            });
            spans.collect()
        });
        let found = found.collect();
        let originals = pages.iter().map(|page| page.to_string()).collect();
        let table = PlaceholderTable::default();
        table.start(Masked::new(originals, found, Vault::new()));
        table
    }

    fn pages(table: &PlaceholderTable) -> Vec<String> {
        table.0.lock().unwrap().last().unwrap().pages.clone()
    }

    /// The table must always give the original contract back.
    fn assert_restores(table: &PlaceholderTable) {
        let steps = table.0.lock().unwrap();
        for step in steps.iter() {
            let restored: Vec<_> = step.pages.iter().map(|p| step.vault.restore(p)).collect();
            assert_eq!(restored[..], step.originals[..]);
        }
    }

    const PAGES: [&str; 2] = [
        "M. Karim El Fassi vend à Mme Salma Benali. Le Mandataire signe.",
        "Karim El Fassi et Nour Alaoui, السيد يوسف العلوي. Le Mandataire.",
    ];
    const FOUND: [(&str, Label); 3] = [
        ("Karim El Fassi", Label::Person),
        ("Salma Benali", Label::Person),
        ("Le Mandataire", Label::Org),
    ];

    #[test]
    fn shows_a_value_on_every_page_and_keeps_the_others() {
        let table = contract(&PAGES, &FOUND);
        assert_eq!(table.value("[ORG_1]").as_deref(), Some("Le Mandataire"));
        let shown = table.correct(|c| c.show("[ORG_1]")).unwrap();
        assert_eq!(
            shown[0],
            "M. [PERSON_1] vend à Mme [PERSON_2]. Le Mandataire signe."
        );
        assert_eq!(
            shown[1],
            "[PERSON_1] et Nour Alaoui, السيد يوسف العلوي. Le Mandataire."
        );
        // Showing the first name does not change the number of the second.
        let shown = table.correct(|c| c.show("[PERSON_1]")).unwrap();
        assert!(shown[0].starts_with("M. Karim El Fassi vend à Mme [PERSON_2]."));
        assert_restores(&table);
    }

    #[test]
    fn hides_a_missed_value_on_every_page() {
        let pages = [
            PAGES[1],
            "NOUR ALAOUI et Nour Alaoui. لفائدة يوسف العلوي، والسلام",
        ];
        let table = contract(&pages, &FOUND);
        table
            .correct(|c| c.hide("Nour Alaoui", Label::Person))
            .unwrap();
        let hidden = table
            .correct(|c| c.hide("يوسف العلوي", Label::Person))
            .unwrap();
        assert_eq!(
            hidden[0],
            "[PERSON_1] et [PERSON_2], السيد [PERSON_3]. [ORG_1]."
        );
        assert_eq!(
            hidden[1],
            "[PERSON_2] et [PERSON_2]. لفائدة [PERSON_3]، والسلام"
        );
    }

    #[test]
    fn a_selection_can_make_a_hidden_value_longer() {
        let table = contract(
            &["M. Karim El Fassi Idrissi, né à Fès."],
            &[("Karim El Fassi", Label::Person)],
        );
        let hidden = table.correct(|c| c.hide("[PERSON_1] Idrissi", Label::Person));
        assert_eq!(hidden.unwrap(), ["M. [PERSON_2], né à Fès."]);
        assert_eq!(
            table.value("[PERSON_2]").as_deref(),
            Some("Karim El Fassi Idrissi")
        );
        // The shorter name it was made of does not come back.
        let shown = table.correct(|c| c.show("[PERSON_2]")).unwrap();
        assert_eq!(shown, ["M. Karim El Fassi Idrissi, né à Fès."]);
        assert_restores(&table);
    }

    #[test]
    fn undoes_corrections_one_by_one() {
        let table = contract(&PAGES, &FOUND);
        let first = pages(&table);
        let second = table.correct(|c| c.show("[ORG_1]")).unwrap();
        table
            .correct(|c| c.hide("Nour Alaoui", Label::Person))
            .unwrap();
        assert_eq!(table.undo().unwrap(), second);
        assert_eq!(table.undo().unwrap(), first);
        assert_eq!(table.undo().unwrap(), first);
        assert_restores(&table);
    }

    #[test]
    fn a_refused_correction_changes_nothing() {
        let table = contract(&PAGES, &FOUND);
        let before = pages(&table);
        for text in ["", "vendeu", "absent"] {
            let refused = table.correct(|c| c.hide(text, Label::Person));
            assert_eq!(refused, Err(FileError::NotHidden), "{text}");
        }
        assert_eq!(pages(&table), before);
        table.clear();
        assert_eq!(table.value("[PERSON_1]"), None);
        assert_eq!(table.undo(), Err(FileError::MaskingFailed));
    }
}
