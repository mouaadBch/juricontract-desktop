//! Our own rules for what the model misses in Moroccan contracts: official numbers, phones, bank
//! accounts, companies, and names next to a name or a title. Addresses are in `addresses`.
//!
//! Most numbers are only recognised by the words before them ("ICE :", "البطاقة الوطنية رقم"), which
//! also catches those the OCR misread.

use crate::addresses;
use crate::visible_words::{is_common, is_contract_word, is_law_or_money};
use newmean_pii::Label;
use regex::{Match, Regex};
use std::sync::LazyLock;

/// A value to hide: `start..end` are bytes of the text.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Found {
    pub start: usize,
    pub end: usize,
    pub label: Label,
}

impl Found {
    pub fn overlaps(&self, other: &Found) -> bool {
        self.start < other.end && self.end > other.start
    }

    pub fn is_person(&self) -> bool {
        self.label.family() == Label::Person
    }

    /// Neither a name nor an address: a CIN, a phone, an amount…
    pub fn is_number(&self) -> bool {
        !matches!(
            self.label.family(),
            Label::Person | Label::Org | Label::Address
        )
    }
}

struct Rule {
    /// The value to hide is group 1.
    pattern: Regex,
    label: Label,
}

/// Digits of an official number, sometimes cut in groups.
const NUMBER: &str = r"\d(?:[ .]?\d){2,}";

static NUMBERS: LazyLock<Vec<Rule>> = LazyLock::new(|| {
    // `words`, then up to `gap` characters that are not digits ("n° ", "رقم: "), then the value.
    let after = |words: &str, gap: usize, value: &str, label| Rule {
        pattern: Regex::new(&format!(r"(?:{words})[^\d\n]{{0,{gap}}}?({value})")).unwrap(),
        label,
    };
    let alone = |value: &str, label| Rule {
        pattern: Regex::new(&format!("({value})")).unwrap(),
        label,
    };
    const DATE: &str = r"\d{1,2}\s?[/.\-]\s?\d{1,2}\s?[/.\-]\s?\d{2,4}|\d{4}[/\-]\d{1,2}[/\-]\d{1,2}|\d{1,2}(?:er)?\s+\p{L}+\s+\d{4}";
    vec![
        // CIN, the national identity card: AB123456.
        after(
            r"\bC\.?I\.?N\b|\bCNIE?\b|(?i:carte\s+(?:d.identité\s+)?nationale|identity\s+card)|البطاقة\s+الوطنية|بطاقة\s+التعريف|ب\.\s?ت\.\s?و",
            40,
            r"\b[A-Za-z]{0,3} ?\d{4,8}",
            Label::IdNumber,
        ),
        alone(r"\b[A-Z]{1,2}\d{5,7}\b", Label::IdNumber),
        after(
            r"(?i:passe?port)|جواز\s+(?:ال)?سفر",
            25,
            r"\b[A-Z]{0,2} ?\d{5,9}",
            Label::IdNumber,
        ),
        after(
            r"(?i:(?:carte|titre)\s+de\s+séjour)|بطاقة\s+الإقامة",
            25,
            r"\b[A-Z]? ?\d{4,8}[A-Z]?",
            Label::IdNumber,
        ),
        // ICE, the company number: 15 digits.
        after(
            r"\bI\.?C\.?E\b|(?i:identifiant\s+commun)|(?:التعريف|المعرف)\s+الموحد",
            40,
            r"\d(?:[ .]?\d){8,17}",
            Label::IdNumber,
        ),
        // Trade register, tax, social security, business tax.
        after(
            r"\bR\.?C\b|(?i:registre\s*d[ue]\s*commerce|trade\s+register|commercial\s+register)|(?:السجل|سجل)\s+(?:ال)?تجاري",
            50,
            NUMBER,
            Label::IdNumber,
        ),
        after(
            r"\bI\.?F\b|(?i:identifiant\s+fiscal)|التعريف\s+(?:الضريبي|الجبائي)",
            25,
            r"\d(?:[ .]?\d){4,9}",
            Label::IdNumber,
        ),
        after(
            r"\bC\.?N\.?S\.?S\b|(?i:sécurité\s+sociale)|الضمان\s+الاجتماعي",
            25,
            r"\d(?:[ .]?\d){5,9}",
            Label::IdNumber,
        ),
        after(
            r"\bT\.?P\b|(?i:patente|taxe\s+professionnelle)|الضريبة\s+المهنية|الرسم\s+المهني",
            25,
            r"\d(?:[ .]?\d){5,9}",
            Label::IdNumber,
        ),
        // The title of a property names its owner in the public land register.
        after(
            r"\bT\.?F\b|(?i:titre\s+foncier|réquisition)|(?:ال)?رسم\s+(?:ال)?عقاري|مطلب\s+(?:ال)?تحفيظ",
            25,
            r"\d[\d.]{2,}(?:\s?/\s?[\p{L}\d]{1,3})?",
            Label::IdNumber,
        ),
        // Bank account: RIB of 24 digits, or IBAN.
        alone(r"\bMA ?\d{2}(?: ?\d){24}\b", Label::Financial),
        alone(r"\b\d(?:[ .\-]?\d){23}\b", Label::Financial),
        after(
            r"\bRIB\b|\bIBAN\b|\bR\.I\.B|(?i:compte\s+(?:bancaire|n°))|الحساب\s+البنكي|رقم\s+الحساب|التعريف\s+البنكي",
            30,
            r"\d(?:[ .\-]?\d){9,27}",
            Label::Financial,
        ),
        // Phones: 06 12 34 56 78, +212 6 12 34 56 78, 00212…
        alone(
            r"(?:\+|\b00|\b) ?212[ .\-]?(?:\(0\) ?)?[5-8](?:[ .\-/]?\d){8}\b",
            Label::Phone,
        ),
        alone(r"\b0[5-8](?:[ .\-/]?\d){8}\b", Label::Phone),
        alone(r"[\w.+\-]+@[\w\-]+(?:\.[\w\-]+)+", Label::Email),
        after(
            r"(?i:\bnée?\s?(?:\(e\)\s?)?(?:le\b|à\b|en\b)|date\s+de\s+naissance|\bborn\b)|المزدادة?|المولودة?|تاريخ\s+(?:الازدياد|الميلاد)",
            40,
            DATE,
            Label::DateOfBirth,
        ),
        // An ICE without its name.
        alone(r"\b\d{15}\b", Label::IdNumber),
    ]
});

/// "شركة الأطلس (سارل)", "société Atlas Conseil SARL", "Atlas Conseil SARL".
static COMPANIES: LazyLock<Vec<Rule>> = LazyLock::new(|| {
    const LATIN_FORM: &str = r"(?:S\.?A\.?R\.?L|S\.A\.S?|SAS?|SNC)\b";
    [
        format!(r#"شركة[ ]+["«]?\s?((?:[^\s()،؛:"«».]+[ ]+){{0,5}}?[^\s()،؛:"«».]+)\s*["»]?\s*[(،,]?\s*(?:سارل|ش\.\s?م|ذات\s+المسؤولية|شركة\s+مساهمة|{LATIN_FORM})"#),
        format!(r#"(?i:\bsociété|\bsté\.?|\bste\.?)[ ]+["«“]?\s?((?:[\p{{L}}\d&'’\-]+[ ]+){{0,5}}?[\p{{L}}\d&'’\-]+)\s*["»”]?\s*[(,]?\s*{LATIN_FORM}"#),
        format!(r"\b((?:\p{{Lu}}[\p{{L}}\d&'’\-]*[ ]+){{1,5}}){LATIN_FORM}"),
    ]
    .map(|pattern| Rule {
        pattern: Regex::new(&pattern).unwrap(),
        label: Label::Org,
    })
    .into()
});

/// A title and the two to four words after it, when they look like a name.
static TITLED_NAMES: LazyLock<Vec<Rule>> = LazyLock::new(|| {
    [
        r"\b(?:M\.|Mr\.?|Mme|Mlle|Me|Monsieur|Madame|Mademoiselle|Maître)\s+(\p{Lu}[\p{L}'’\-]+(?:[ ]+\p{Lu}[\p{L}'’\-]+){1,3})",
        r"(?:السيدة?|الآنسة|الأستاذة?)\s*:?\s+(\p{Arabic}+(?:\s+\p{Arabic}+){1,3}?)\s*(?:[،,؛(]|\s(?:الحامل|حامل|الساكن|القاطن|المزداد|المولود|المغربي|بصفت))",
    ]
    .map(|pattern| Rule {
        pattern: Regex::new(pattern).unwrap(),
        label: Label::Person,
    })
    .into()
});

/// Everything the rules find in a text. Values may overlap.
pub fn find(text: &str) -> Vec<Found> {
    let mut found = Vec::new();
    for rule in NUMBERS.iter() {
        for value in rule.pattern.captures_iter(text).filter_map(|c| c.get(1)) {
            let (before, after) = (&text[..value.start()], &text[value.end()..]);
            // "DH150000" has the shape of a CIN. A number cut in the middle is not the one looked for.
            let is_amount = value.as_str().starts_with("DH") || is_law_or_money(before, after);
            let is_cut = after.starts_with(|c: char| c.is_ascii_digit())
                || before.ends_with(|c: char| c.is_ascii_digit());
            if !is_amount && !is_cut {
                found.push(Found {
                    start: value.start(),
                    end: value.end(),
                    label: rule.label,
                });
            }
        }
    }
    for rule in COMPANIES.iter().chain(TITLED_NAMES.iter()) {
        let values = rule.pattern.captures_iter(text).filter_map(|c| c.get(1));
        found.extend(values.filter_map(|value| own_name(value, rule.label)));
    }
    found.extend(addresses::find(text));
    found
}

/// A name without the ordinary words before it ("société à Atlas SARL"), or None when nothing is left.
fn own_name(value: Match, label: Label) -> Option<Found> {
    let value_start = value.start();
    let value = value.as_str().trim_end();
    let mut name = value.trim_start();
    while let Some(word) = name.split_whitespace().next()
        && is_common(word)
    {
        name = name[word.len()..].trim_start();
    }
    // After a title, one such word is enough: "السيد رئيس المحكمة", "Monsieur Le Directeur".
    let is_role = label == Label::Person && name.split_whitespace().any(is_contract_word);
    let end = value_start + value.len();
    (!name.is_empty() && !is_role).then_some(Found {
        start: end - name.len(),
        end,
        label,
    })
}

static CAPITALS_NEXT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"^\s*(?:,|;|/|\bet\b)\s*(?:et\s+)?((?:\p{Lu}[\p{Lu}'’\-]+\s+){1,3}\p{Lu}[\p{Lu}'’\-]+)",
    )
    .unwrap()
});

static CAPITALS_BEFORE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"((?:\b\p{Lu}[\p{Lu}'’\-]+\s+){1,3}\p{Lu}[\p{Lu}'’\-]+)\s*(?:,|;|/|\bet)\s*(?:et\s+)?$",
    )
    .unwrap()
});

/// In "Madame KHALIL HIBA, EL AMRI NADIA, EL AMRI SAID", the model finds some of the names: the
/// others are in capitals next to them.
pub fn names_in_a_list(text: &str, known: &[Found]) -> Vec<Found> {
    let mut names: Vec<Found> = Vec::new();
    let mut check: Vec<Found> = known.iter().filter(|f| f.is_person()).copied().collect();
    while let Some(name) = check.pop() {
        // A list of names is short: looking further back would be slow on a long contract.
        let line = line_start(text, name.start);
        let beside = |pattern: &Regex, from: usize, to: usize| {
            let near = pattern.captures(&text[from..to])?.get(1)?;
            Some(Found {
                start: from + near.start(),
                end: from + near.end(),
                label: Label::Person,
            })
        };
        let next = beside(&CAPITALS_NEXT, name.end, text.len());
        let previous = beside(&CAPITALS_BEFORE, line, name.start);
        for near in [next, previous].into_iter().flatten() {
            let is_new = !known.iter().chain(&names).any(|f| f.overlaps(&near));
            let mut words = text[near.start..near.end].split_whitespace();
            if is_new && !words.any(is_contract_word) {
                names.push(near);
                check.push(near);
            }
        }
    }
    names
}

fn line_start(text: &str, position: usize) -> usize {
    text[..position].rfind('\n').map_or(0, |i| i + 1)
}

static TITLE_BEFORE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?:السيدة?|الآنسة|الأستاذة?|\bMonsieur|\bMadame|\bMme|\bMr\.?|\bM\.)\s*:?\s+([\p{L}'’\-]+(?:\s+[\p{L}'’\-]+)?)\s*[()]?\s*$").unwrap()
});

/// The words between a title and a name the model found: in "السيد: يوسف العلوي" it can find only the
/// last one.
pub fn first_name(text: &str, name: &Found) -> Option<Found> {
    let line = line_start(text, name.start);
    let first = TITLE_BEFORE.captures(&text[line..name.start])?.get(1)?;
    let mut words = first.as_str().split_whitespace();
    let is_name = !is_common(first.as_str()) && !words.any(is_contract_word);
    is_name.then_some(Found {
        start: line + first.start(),
        end: line + first.end(),
        label: Label::Person,
    })
}

/// Words before a name that are not part of it, in lower case.
const TITLES: &str = "
    m. m mr mr. mme mme. mlle me monsieur madame maître
    السيد السيدة والسيد والسيدة الآنسة الأستاذ الأستاذة";

/// The model sometimes takes the title with the name. Left in, "M. Karim El Fassi" and "Karim El
/// Fassi" would be two different people.
pub fn without_title(text: &str, mut name: Found) -> Found {
    let value = &text[name.start..name.end];
    if let Some((title, rest)) = value.split_once(char::is_whitespace)
        && TITLES.split_whitespace().any(|t| t == title.to_lowercase())
        && !rest.trim().is_empty()
    {
        name.start = name.end - rest.trim_start().len();
    }
    name
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// The text with each value found put between brackets, the longest one when several overlap.
    fn marked(text: &str) -> String {
        let mut found = find(text);
        found.sort_by_key(|f| (f.start, std::cmp::Reverse(f.end)));
        let mut out = String::new();
        let mut last = 0;
        for f in found {
            if f.start >= last {
                out += &format!("{}<{}>", &text[last..f.start], &text[f.start..f.end]);
                last = f.end;
            }
        }
        out + &text[last..]
    }

    /// Each line is a text with what must be found between < and >.
    pub(crate) fn check(lines: &[&str]) {
        let wrong: Vec<String> = lines
            .iter()
            .map(|line| (line, marked(&line.replace(['<', '>'], ""))))
            .filter(|(line, got)| *line != got)
            .map(|(line, got)| format!("wanted {line}\n   got {got}"))
            .collect();
        assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
    }

    #[test]
    fn finds_official_numbers() {
        check(&[
            "titulaire de la CIN n° <BE 712345>, délivrée à Rabat",
            "titulaire de la carte nationale d'identité n° <K401122> valable",
            "الحامل للبطاقة الوطنية رقم <JB654321> الساكن",
            "الحاملة لبطاقة التعريف الوطنية عدد: <00654321>",
            "Passeport n° <AB1234567>",
            "RC : <45871> - IF : <3344556> - ICE : <001234567000089> - CNSS : <7766554> - TP <25147896>",
            "immatriculée au registre du commerce de Casablanca sous le numéro <125.478>",
            "المسجلة بالسجل التجاري بالرباط تحت رقم <98765> والتعريف الضريبي رقم <4455667>",
            "التعريف الموحد للمقاولة: <001 234 567 000 089>",
            "objet du titre foncier n° <12345/C>, sis",
            "موضوع الرسم العقاري عدد <45678/ط>",
            "né le <12/03/1985> à Fès",
            "المزداد بتاريخ <5 مارس 1990> بفاس",
        ]);
    }

    #[test]
    fn finds_accounts_phones_and_emails() {
        check(&[
            "RIB <007 780 0001234567890123 45>",
            "compte bancaire n° <0123456789012345>",
            "IBAN <MA64 0117 8000 0012 3456 7890 1234>",
            "Tél : <06 61 22 33 44> / <0537-12-34-56>",
            "الهاتف: <+212 661-223344>",
            "au <00212 5 22 33 44 55> ou <contact.legal@atlas-conseil.co.ma>",
        ]);
    }

    #[test]
    fn finds_companies_and_titled_names() {
        check(&[
            "شركة <الأطلس للاستشارات> (ش.م.م)، في شخص",
            "la société <Atlas Conseil> SARL, société de droit marocain",
            "<Nour Immobilier> S.A.R.L au capital",
            "Et Monsieur <Youssef Alaoui>, né",
            "السيد <يوسف العلوي>، الحامل",
        ]);
    }

    #[test]
    fn leaves_the_contract_alone() {
        check(&[
            "conformément à la loi n° 67-12 régissant les rapports",
            "طبقا للقانون رقم 67.12 المتعلق بتنظيم العلاقات",
            "الفصل 230 من ظهير الالتزامات والعقود",
            "Dahir n° 1-11-178 du 22 novembre 2011",
            "au capital de 100.000 DH, soit 123.456.789 dirhams",
            "un loyer de DH 15000 payable avant le 5",
            "la garantie RC est limitée à 50 000 DH",
            "Fait à Casablanca, le 15 janvier 2026",
            "حرر بالدار البيضاء في 15 يناير 2026",
            "شقة كائنة بالرباط، طبقا للقانون",
            "un appartement situé à Rabat, conformément",
            "يحق للمكري إقامة دعوى أمام المحكمة خلال 15 يوما",
            "la mise en place du chantier et la rue",
            "la société à responsabilité limitée",
            "La Société SARL et le Client",
            "السيد رئيس المحكمة الابتدائية، المحترم",
            "Monsieur Le Directeur Général, nous",
            "domicile à leurs adresses respectives sus indiquées",
            "toute modification d'adresse doit être notifiée sous 8 jours",
            "ينتهي العقد في 31/12/2026 بعد 12 شهرا",
            "Page 12 sur 45 - 2026",
            "3. LIEU DE TRAVAIL PLACE OF WORK",
            "إقامة دعوى خلال 15 يوما من تاريخ التوصل",
        ]);
    }

    #[test]
    fn finds_capital_names_next_to_a_name() {
        let text = "Madame KHALIL HIBA, EL AMRI NADIA, EL AMRI SAID et EL AMRI OMAR, héritiers";
        let known = Found {
            start: 7,
            end: 18,
            label: Label::Person,
        };
        let mut names = names_in_a_list(text, &[known]);
        names.sort_by_key(|f| f.start);
        let names: Vec<_> = names.iter().map(|f| &text[f.start..f.end]).collect();
        assert_eq!(names, ["EL AMRI NADIA", "EL AMRI SAID", "EL AMRI OMAR"]);
    }
}
