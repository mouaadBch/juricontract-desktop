//! Step 4 of the pipeline: the user checks the masked contract and corrects it. A placeholder hidden
//! for nothing is shown again, a value that was missed is hidden, each time on every page, and the
//! text itself can be edited. What the user types is checked for personal data like the rest.

use crate::anonymize::{self, to_spans};
use crate::file_info::FileError;
use crate::moroccan_rules::Found;
use newmean_pii::{Label, Span, Vault, redact_with_vault, vault_tags};
use serde::Serialize;
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::{Arc, Mutex};

/// A contract with its personal data masked.
pub struct Masked {
    /// The text of each page with its real values: as it was read, then as the user edited it.
    originals: Arc<[String]>,
    /// Where the hidden values are on each page, in the same order as the placeholders of `pages`.
    spans: Vec<Vec<Span>>,
    /// Which placeholder stands for which real value.
    pub vault: Vault,
    /// The text of each page with placeholders.
    pub pages: Vec<String>,
    /// Values the user wants readable, in lower case: not to be hidden again when a page is edited.
    shown: HashSet<String>,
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
            shown: HashSet::new(),
        }
    }

    /// The placeholders of a page, one for each of its `spans`.
    fn placeholders(&self, page: usize) -> Result<Vec<String>, FileError> {
        let tags = vault_tags(&self.pages[page]);
        let is_whole = tags.len() == self.spans[page].len();
        is_whole.then_some(tags).ok_or(FileError::MaskingFailed)
    }

    /// The same contract with the value behind `placeholder` readable everywhere.
    fn show(&self, placeholder: &str) -> Result<Masked, FileError> {
        let mut used = HashSet::new();
        let mut found = Vec::with_capacity(self.pages.len());
        for (page, spans) in self.spans.iter().enumerate() {
            let tags = self.placeholders(page)?;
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
        let mut shown = self.shown.clone();
        shown.extend(self.vault.value(placeholder).map(str::to_lowercase));
        Ok(Masked {
            shown,
            ..Masked::new(self.originals.clone(), found, vault)
        })
    }

    /// The same contract with `text` hidden everywhere. `text` is whole words of the masked contract,
    /// and can contain placeholders: "[PERSON_1] Alaoui" becomes one longer name.
    fn hide(&self, text: &str, label: Label) -> Result<Masked, FileError> {
        let mut vault = self.vault.clone();
        let value = vault.restore(text);
        vault.tag(label.as_str(), value.trim());
        let mut shown = self.shown.clone();
        shown.remove(&value.trim().to_lowercase());
        let masked = Masked {
            shown,
            ..Masked::new(self.originals.clone(), self.spans.clone(), vault)
        };
        // The user must never believe that something is hidden when it is not.
        if masked.pages == self.pages {
            return Err(FileError::NotHidden);
        }
        Ok(masked)
    }

    /// The same contract with the text of its pages edited by the user. `find` finds personal data in
    /// a text: only what it finds on lines that changed is hidden, the rest was already checked.
    fn edit(
        &self,
        pages: &[String],
        find: impl Fn(&str) -> Result<Vec<Found>, FileError>,
    ) -> Result<Masked, FileError> {
        if pages.len() != self.pages.len() {
            return Err(FileError::MaskingFailed);
        }
        let mut originals = self.originals.to_vec();
        let mut spans = self.spans.clone();
        for (page, text) in pages.iter().enumerate() {
            if *text == self.pages[page] {
                continue;
            }
            let (original, mut hidden, changed) = self.with_real_values(page, text)?;
            if !changed.is_empty() {
                let mut found = find(&original)?;
                found.retain(|f| {
                    changed.iter().any(|line| line.overlaps(f))
                        && !self
                            .shown
                            .contains(&original[f.start..f.end].to_lowercase())
                });
                add_found(&mut hidden, found);
            }
            spans[page] = to_spans(&original, &hidden);
            originals[page] = original;
        }
        Ok(Masked {
            shown: self.shown.clone(),
            ..Masked::new(originals.into(), spans, self.vault.clone())
        })
    }

    /// An edited page with its real values back, where those are, and the lines that changed.
    fn with_real_values(
        &self,
        page: usize,
        text: &str,
    ) -> Result<(String, Vec<Found>, Vec<Found>), FileError> {
        // "KARIM" and "Karim" can have the same placeholder: each place keeps its own spelling.
        let mut spellings: HashMap<String, VecDeque<&str>> = HashMap::new();
        for (tag, span) in self.placeholders(page)?.into_iter().zip(&self.spans[page]) {
            let value = &self.originals[page][span.start..span.end];
            spellings.entry(tag).or_default().push_back(value);
        }
        let labels: HashMap<&str, Label> = (self.vault.entries().iter())
            .filter_map(|entry| Some((entry.tag.as_str(), entry.label.parse().ok()?)))
            .collect();
        let lines_before: HashSet<&str> = self.pages[page].split('\n').collect();

        let mut original = String::with_capacity(text.len());
        let (mut hidden, mut changed) = (Vec::new(), Vec::new());
        for (i, line) in text.split('\n').enumerate() {
            if i > 0 {
                original.push('\n');
            }
            let line_start = original.len();
            let mut rest = line;
            for tag in vault_tags(line) {
                let Some((before, after)) = rest.split_once(tag.as_str()) else {
                    continue;
                };
                original.push_str(before);
                rest = after;
                let spelling = spellings.get_mut(&tag).and_then(VecDeque::pop_front);
                let start = original.len();
                match (spelling.or(self.vault.value(&tag)), labels.get(&*tag)) {
                    (Some(value), Some(&label)) => {
                        original.push_str(value);
                        let end = original.len();
                        hidden.push(Found { start, end, label });
                    }
                    // Typed by the user, with a number that stands for nothing.
                    _ => original.push_str(&tag),
                }
            }
            original.push_str(rest);
            if !lines_before.contains(line) {
                changed.push(Found {
                    start: line_start,
                    end: original.len(),
                    label: Label::Secret, // Only its place matters.
                });
            }
        }
        Ok((original, hidden, changed))
    }
}

/// Adds what was found to what is already hidden, in reading order and without overlaps.
fn add_found(hidden: &mut Vec<Found>, found: Vec<Found>) {
    for mut new in found {
        if hidden
            .iter()
            .any(|h| h.start <= new.start && h.end >= new.end)
        {
            continue;
        }
        // "[PERSON_1] Alaoui": the name got longer.
        let over: Vec<Found> = hidden.extract_if(.., |h| h.overlaps(&new)).collect();
        for h in over {
            new.start = new.start.min(h.start);
            new.end = new.end.max(h.end);
        }
        hidden.push(new);
    }
    hidden.sort_by_key(|h| h.start);
}

/// How many changes can be undone. Each one keeps a copy of the text in memory.
const MAX_STEPS: usize = 100;

/// The contract after each change of the user, from the first masking on. It holds the real values,
/// so it is as private as the contract: only kept in memory, never written to disk or logged. The
/// window only gets the value of a placeholder the user clicks on.
#[derive(Default)]
pub struct PlaceholderTable(Mutex<Steps>);

#[derive(Default)]
struct Steps {
    all: Vec<Arc<Masked>>,
    /// The place in `all` of the step shown. Those after it were undone.
    current: usize,
}

/// What the window shows after a change.
#[derive(Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Review {
    pages: Vec<String>,
    can_undo: bool,
    can_redo: bool,
}

impl Steps {
    fn review(&self) -> Result<Review, FileError> {
        let step = self.all.get(self.current).ok_or(FileError::MaskingFailed)?;
        Ok(Review {
            pages: step.pages.clone(),
            can_undo: self.current > 0,
            can_redo: self.current + 1 < self.all.len(),
        })
    }
}

impl PlaceholderTable {
    pub fn start(&self, masked: Masked) {
        self.set(vec![Arc::new(masked)]);
    }

    pub fn clear(&self) {
        self.set(Vec::new());
    }

    fn set(&self, all: Vec<Arc<Masked>>) {
        if let Ok(mut steps) = self.0.lock() {
            *steps = Steps { all, current: 0 };
        }
    }

    fn current(&self) -> Result<Arc<Masked>, FileError> {
        let steps = self.0.lock().map_err(|_| FileError::MaskingFailed)?;
        let step = steps.all.get(steps.current);
        step.cloned().ok_or(FileError::MaskingFailed)
    }

    /// Adds a change. When it is refused, the contract stays as it was.
    fn change(
        &self,
        change: impl FnOnce(&Masked) -> Result<Masked, FileError>,
    ) -> Result<Review, FileError> {
        // The table is not locked meanwhile: finding personal data takes a moment.
        let before = self.current()?;
        let next = change(&before)?;
        let mut steps = self.0.lock().map_err(|_| FileError::MaskingFailed)?;
        let still_there = steps.all.get(steps.current);
        if !still_there.is_some_and(|step| Arc::ptr_eq(step, &before)) {
            return Err(FileError::MaskingFailed); // Another contract was opened.
        }
        let kept = steps.current + 1;
        steps.all.truncate(kept);
        steps.all.push(Arc::new(next));
        if steps.all.len() > MAX_STEPS {
            steps.all.remove(0);
        }
        steps.current = steps.all.len() - 1;
        steps.review()
    }

    fn undo(&self) -> Result<Review, FileError> {
        let mut steps = self.0.lock().map_err(|_| FileError::MaskingFailed)?;
        steps.current = steps.current.saturating_sub(1);
        steps.review()
    }

    fn redo(&self) -> Result<Review, FileError> {
        let mut steps = self.0.lock().map_err(|_| FileError::MaskingFailed)?;
        if steps.current + 1 < steps.all.len() {
            steps.current += 1;
        }
        steps.review()
    }
}

/// The real value behind a placeholder, for the user to decide whether it must stay hidden.
#[tauri::command]
pub async fn hidden_value(
    table: tauri::State<'_, PlaceholderTable>,
    placeholder: String,
) -> Result<String, FileError> {
    let contract = table.current()?;
    let value = contract.vault.value(&placeholder).map(str::to_string);
    value.ok_or(FileError::MaskingFailed)
}

/// Makes the value behind a placeholder readable.
#[tauri::command]
pub async fn show_value(
    table: tauri::State<'_, PlaceholderTable>,
    placeholder: String,
) -> Result<Review, FileError> {
    table.change(|contract| contract.show(&placeholder))
}

/// Hides words the user selected. `family` is the start of their placeholder, such as "PERSON".
#[tauri::command]
pub async fn hide_text(
    table: tauri::State<'_, PlaceholderTable>,
    text: String,
    family: String,
) -> Result<Review, FileError> {
    let label = family.parse().map_err(|_| FileError::MaskingFailed)?;
    table.change(|contract| contract.hide(&text, label))
}

/// Takes the masked pages as the user edited them, and hides the personal data that was typed.
#[tauri::command]
pub async fn edit_text(
    app: tauri::AppHandle,
    table: tauri::State<'_, PlaceholderTable>,
    pages: Vec<String>,
) -> Result<Review, FileError> {
    let model = anonymize::model(&crate::resource_dirs(&app, "pii"))?;
    table.change(|contract| contract.edit(&pages, |text| anonymize::find_in(model, text)))
}

#[tauri::command]
pub async fn undo_change(table: tauri::State<'_, PlaceholderTable>) -> Result<Review, FileError> {
    table.undo()
}

#[tauri::command]
pub async fn redo_change(table: tauri::State<'_, PlaceholderTable>) -> Result<Review, FileError> {
    table.redo()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The first place of each value in a text, instead of the model.
    fn places(text: &str, values: &[(&str, Label)]) -> Vec<Found> {
        let found = values.iter().filter_map(|&(value, label)| {
            let start = text.find(value)?;
            let end = start + value.len();
            Some(Found { start, end, label })
        });
        let mut found: Vec<Found> = found.collect();
        found.sort_by_key(|f| f.start);
        found
    }

    /// A contract where only the values given were found.
    fn contract(pages: &[&str], values: &[(&str, Label)]) -> PlaceholderTable {
        let found = pages
            .iter()
            .map(|text| to_spans(text, &places(text, values)));
        let found = found.collect();
        let originals = pages.iter().map(|page| page.to_string()).collect();
        let table = PlaceholderTable::default();
        table.start(Masked::new(originals, found, Vault::new()));
        table
    }

    fn show(table: &PlaceholderTable, placeholder: &str) -> Vec<String> {
        table.change(|c| c.show(placeholder)).unwrap().pages
    }

    fn hide(table: &PlaceholderTable, text: &str) -> Vec<String> {
        let hidden = table.change(|c| c.hide(text, Label::Person));
        hidden.unwrap().pages
    }

    /// Edits the contract; `values` is what the model would find in the new text.
    fn edit(table: &PlaceholderTable, pages: &[&str], values: &[(&str, Label)]) -> Vec<String> {
        let pages: Vec<String> = pages.iter().map(|page| page.to_string()).collect();
        let edited = table.change(|c| c.edit(&pages, |text| Ok(places(text, values))));
        edited.unwrap().pages
    }

    fn pages(table: &PlaceholderTable) -> Vec<String> {
        table.current().unwrap().pages.clone()
    }

    /// The table must always give the original contract back.
    fn assert_restores(table: &PlaceholderTable) {
        let steps = table.0.lock().unwrap();
        for step in steps.all.iter() {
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
        assert_eq!(
            table.current().unwrap().vault.value("[ORG_1]"),
            Some("Le Mandataire")
        );
        let shown = show(&table, "[ORG_1]");
        assert_eq!(
            shown[0],
            "M. [PERSON_1] vend à Mme [PERSON_2]. Le Mandataire signe."
        );
        assert_eq!(
            shown[1],
            "[PERSON_1] et Nour Alaoui, السيد يوسف العلوي. Le Mandataire."
        );
        // Showing the first name does not change the number of the second.
        let shown = show(&table, "[PERSON_1]");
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
        hide(&table, "Nour Alaoui");
        let hidden = hide(&table, "يوسف العلوي");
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
        let hidden = hide(&table, "[PERSON_1] Idrissi");
        assert_eq!(hidden, ["M. [PERSON_2], né à Fès."]);
        assert_eq!(
            table.current().unwrap().vault.value("[PERSON_2]"),
            Some("Karim El Fassi Idrissi")
        );
        // The shorter name it was made of does not come back.
        let shown = show(&table, "[PERSON_2]");
        assert_eq!(shown, ["M. Karim El Fassi Idrissi, né à Fès."]);
        assert_restores(&table);
    }

    #[test]
    fn undoes_and_redoes_changes_one_by_one() {
        let table = contract(&PAGES, &FOUND);
        let first = pages(&table);
        let second = show(&table, "[ORG_1]");
        let third = hide(&table, "Nour Alaoui");
        let undone = table.undo().unwrap();
        assert_eq!(undone.pages, second);
        assert!(undone.can_undo && undone.can_redo);
        assert_eq!(table.redo().unwrap().pages, third);
        assert!(!table.redo().unwrap().can_redo);
        table.undo().unwrap();
        assert_eq!(table.undo().unwrap().pages, first);
        assert!(!table.undo().unwrap().can_undo);
        // A new change takes the place of those undone.
        hide(&table, "Nour Alaoui");
        assert!(!table.redo().unwrap().can_redo);
        assert_restores(&table);
    }

    #[test]
    fn hides_what_the_user_types() {
        let table = contract(&["M. Karim El Fassi signe.\nFait à Fès."], &FOUND);
        // A new name, one already known, and one that got longer.
        let typed =
            "M. [PERSON_1] Alaoui signe.\nTémoins : Omar Tazi et Karim El Fassi.\nFait à Fès.";
        let values = [
            ("Karim El Fassi Alaoui", Label::Person),
            ("Omar Tazi", Label::Person),
        ];
        let edited = edit(&table, &[typed], &values);
        assert_eq!(
            edited,
            ["M. [PERSON_2] signe.\nTémoins : [PERSON_3] et [PERSON_1].\nFait à Fès."]
        );
        let contract = table.current().unwrap();
        assert_eq!(
            contract.originals[0],
            "M. Karim El Fassi Alaoui signe.\nTémoins : Omar Tazi et Karim El Fassi.\nFait à Fès."
        );
        assert_restores(&table);
    }

    #[test]
    fn editing_leaves_the_rest_of_the_contract_alone() {
        let text = "KARIM EL FASSI vend.\nLe Mandataire signe.\nLe payement est du.";
        let table = contract(&[text, "Karim El Fassi"], &FOUND);
        show(&table, "[ORG_1]");
        // The model would hide "Le Mandataire" and "vend" again: the first was shown by the user, and
        // the line of the second did not change.
        let typed = "[PERSON_1] vend.\nLe Mandataire signe ici.\nLe paiement est dû.";
        let values = [("Le Mandataire", Label::Org), ("vend", Label::Org)];
        let edited = edit(&table, &[typed, "[PERSON_1]"], &values);
        assert_eq!(edited, [typed, "[PERSON_1]"]);
        // Each place keeps its own spelling.
        let contract = table.current().unwrap();
        assert!(contract.originals[0].starts_with("KARIM EL FASSI vend."));
        assert_eq!(contract.originals[1], "Karim El Fassi");
    }

    #[test]
    fn labels_can_be_deleted_moved_and_typed() {
        let table = contract(&PAGES, &FOUND);
        let typed = "Mme [PERSON_2] et M. [PERSON_1], [PERSON_2]. [PERSON_77] signe.";
        let edited = edit(&table, &[typed, ""], &[]);
        // [PERSON_77] stands for nothing: it is written so that it can't be taken for a placeholder.
        assert_eq!(edited, [&typed.replace("[PERSON_77]", "［PERSON_77]"), ""]);
        assert_eq!(
            table.undo().unwrap().pages[1],
            "[PERSON_1] et Nour Alaoui, السيد يوسف العلوي. [ORG_1]."
        );
    }

    #[test]
    fn an_edit_that_can_not_be_checked_is_refused() {
        let table = contract(&PAGES, &FOUND);
        let before = pages(&table);
        let typed = ["Omar Tazi".to_string(), String::new()];
        let failed = table.change(|c| c.edit(&typed, |_| Err(FileError::MaskingFailed)));
        assert_eq!(failed, Err(FileError::MaskingFailed));
        let failed = table.change(|c| c.edit(&typed[..1], |_| Ok(Vec::new())));
        assert_eq!(failed, Err(FileError::MaskingFailed));
        assert_eq!(pages(&table), before);
    }

    #[test]
    fn a_change_of_a_closed_contract_is_dropped() {
        let table = contract(&PAGES, &FOUND);
        let late = table.change(|c| {
            table.clear();
            c.show("[ORG_1]")
        });
        assert_eq!(late, Err(FileError::MaskingFailed));
        assert!(table.current().is_err());
    }

    #[test]
    fn a_refused_correction_changes_nothing() {
        let table = contract(&PAGES, &FOUND);
        let before = pages(&table);
        for text in ["", "vendeu", "absent"] {
            let refused = table.change(|c| c.hide(text, Label::Person));
            assert_eq!(refused, Err(FileError::NotHidden), "{text}");
        }
        assert_eq!(pages(&table), before);
        table.clear();
        assert!(table.current().is_err());
        assert_eq!(table.undo(), Err(FileError::MaskingFailed));
    }
}
