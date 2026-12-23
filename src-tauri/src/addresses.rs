//! Addresses, in Arabic and in French: where one begins ("الساكن بـ", "rue …"), then piece by piece
//! until something that can't belong to it.

use crate::moroccan_rules::Found;
use crate::visible_words::{is_city, is_common};
use newmean_pii::Label;
use regex::Regex;
use std::sync::LazyLock;

/// Words that announce an address: "الساكن بـ", "عنوانه:", "demeurant au", "siège social :".
static ANNOUNCES: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?x)
        (?:الساكن|القاطن|المقيم|[اك]لكائن|كائن)(?:ة|ين|ان|ات)?(?:\s+(?:مقر|عنوان)\p{Arabic}*)?(?:\s+الاجتماعي)?\s+(?:بـ?|في\s)\s*
        | (?:عن[وو]ان|عنوات|مقر)(?:ه|ها|هم|هما|كم)?(?:\s+الاجتماعي)?\s*(?:هو\s*)?(?::|\sبـ?)\s*
        | (?i:demeurant|domiciliée?s?|résidant|sise?)\s*(?:(?i:à\s+l.adresse|au|à|a|:))?\s*
        | (?i:siège\s*social|adresse)\s*(?:(?i:est|sis|situé))?\s*(?:(?i:au|à|:))\s*
        ",
    )
    .unwrap()
});

/// Words that begin an address by themselves.
static STREETS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?x)
        (?:رقم\s*)?(?:\d+\s*[،,]?\s*)?\b[وبل]?(?:زنقة|شارع|درب|زقاق|تجزئة|دوار|ساحة|إقامة|اقامة)\s
        | (?:(?i:n°)\s*)?(?:\d+\s*(?i:bis|ter)?\s*,?\s*)?
          \b(?:[Pp]lace|(?i:rue|avenue|av\.|av|boulevard|bd|blvd|résidence|lotissement|immeuble|impasse|quartier|hay|douar|derb|villa|angle))\s*(?:(?i:n°)\s*\d|\p{Lu}|\d|d[eu]s?\s|d.\p{Lu}|(?i:el|al)\s)
        ",
    )
    .unwrap()
});

/// The pieces of an address: a number, a word, or a sign.
static PIECES: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"[nN][°º]|\d[\d/\-]*(?:er|ère|ème|e\b)?|[\p{L}\p{M}][\p{L}\p{M}'’\-]*|[^\s]|\n")
        .unwrap()
});

/// Parts of an address, each followed by its name or number. In Arabic without "ال", "ب" or "و".
const PARTS: &str = "
    rue avenue av boulevard bd blvd place résidence res rés rds lotissement lot lots immeuble imm impasse
    quartier hay douar derb villa angle appartement appt app apt bureau étage etage etg entresol bloc
    porte secteur km bp route zone module commune province rdc n n° nº
    زنقة شارع درب زقاق تجزئة دوار ساحة إقامة اقامة عمارة شقة طابق بلوك حي رقم غرفة مكتب مدخل طريق كلم
    جماعة إقليم مجموعة قطاع";

/// An abbreviation can be followed by a full stop.
const SHORT: &str = "av bd blvd rés res imm appt app apt n etg bp st";

/// Small words inside a street's name.
const PARTICLES: &str =
    "de des du d la le les l el al ben bin ibn bni sidi moulay bis ter er ème et";

/// "شارع الحسن الثاني", "الطابق الثالث".
const ORDINALS: &str =
    "الأول الثاني الثالث الرابع الخامس السادس السابع الثامن التاسع العاشر الأولى الثانية";

/// Letters written as one word with the next: "and", "in", "to".
const PREPOSITIONS: [char; 3] = ['و', 'ب', 'ل'];

fn listed(list: &str, word: &str) -> bool {
    let word = word.to_lowercase();
    list.split_whitespace().any(|w| w == word)
}

fn is_part(word: &str) -> bool {
    let bare = word.trim_start_matches(PREPOSITIONS);
    let bare = bare.strip_prefix("ال").unwrap_or(bare);
    listed(PARTS, word) || listed(PARTS, bare) || word.starts_with("لشق")
}

/// "AvenueIbnKhaldoun": some PDFs lose the spaces.
fn is_glued_street(word: &str) -> bool {
    let word = word.to_lowercase();
    let mut streets = ["avenue", "boulevard", "résidence", "lotissement"].into_iter();
    streets.any(|street| word.len() > street.len() + 2 && word.starts_with(street))
}

fn is_city_piece(word: &str) -> bool {
    is_city(word) || word.strip_prefix('ب').is_some_and(is_city)
}

/// Every address in a text. They may overlap.
pub fn find(text: &str) -> Vec<Found> {
    let announced = ANNOUNCES.find_iter(text).map(|m| (m.end(), 3));
    let streets = STREETS.find_iter(text).map(|m| {
        // The preposition ("بشارع") is not part of the address.
        let address = m.as_str().trim_start_matches(PREPOSITIONS);
        (m.end() - address.len(), 0)
    });
    announced
        .chain(streets)
        .filter_map(|(start, free)| {
            Some(Found {
                start,
                end: address_end(text, start, free)?,
                label: Label::Address,
            })
        })
        .collect()
}

/// Where the address that begins at `start` ends, or None when it is not one: a city alone is not
/// enough. `free` is how many words can come before the first part ("Val Fleuri lot 22").
fn address_end(text: &str, start: usize, free: usize) -> Option<usize> {
    let pieces: Vec<_> = PIECES.find_iter(&text[start..]).take(60).collect();
    let words = |from: usize, count: usize| -> Option<String> {
        let words: Vec<_> = pieces
            .get(from..from + count)?
            .iter()
            .map(|p| p.as_str())
            .collect();
        Some(words.join(" "))
    };
    let mut end = 0;
    // Words still accepted as the name of the last part.
    let mut left = free;
    let mut parts = 0;
    let mut numbers = 0;
    let mut after_comma = false;
    let mut i = 0;
    while let Some(piece) = pieces.get(i) {
        let word = piece.as_str();
        // "الدار البيضاء", "ksar el kébir": a city has up to three words.
        let is_city = |count: &usize| words(i, *count).is_some_and(|name| is_city_piece(&name));
        let city = (1..=3).rev().find(is_city);
        i += city.unwrap_or(1);
        if city.is_some() {
            end = pieces[i - 1].end();
            left = 0;
        } else if is_glued_street(word) {
            parts += 1;
            end = piece.end();
        } else if is_part(word) {
            parts += 1;
            left = if listed("رقم n n° nº", word) {
                1
            } else if listed("إقامة اقامة", word) {
                3 // Also "to bring" a case: "إقامة دعوى".
            } else {
                4
            };
        } else if word.starts_with(|c: char| c.is_numeric()) {
            numbers += 1;
            end = piece.end();
        } else if matches!(word, "," | "،" | "-" | "–" | ":" | "/" | "°") {
            after_comma = matches!(word, "," | "،");
            continue;
        } else if word == "." {
            let is_short = i >= 2 && listed(SHORT, pieces[i - 2].as_str());
            if !is_short {
                break;
            }
        } else if !word.starts_with(char::is_alphabetic) {
            break;
        } else if listed(PARTICLES, word) && left > 0 && !after_comma {
            // Kept only if a name follows.
        } else {
            let is_latin = word.starts_with(|c: char| c.is_ascii() || ('À'..='ÿ').contains(&c));
            let before_comma = || matches!(pieces.get(i).map(|p| p.as_str()), Some("," | "،"));
            let is_name = !is_latin || word.starts_with(char::is_uppercase) || before_comma();
            let ends_it = after_comma && parts + numbers > 0;
            if left == 0
                || !is_name
                || ends_it
                || is_common(word) && left < 4 && !listed(ORDINALS, word)
            {
                break;
            }
            left -= 1;
            end = piece.end();
        }
        after_comma = false;
    }
    let enough = end > 0 && (parts > 0 || numbers > 0);
    enough.then_some(start + end)
}

/// What can be between two pieces of one address: signs, and words such as "رقم" or "bloc".
pub fn are_joined_by(between: &str) -> bool {
    let mut pieces = PIECES.find_iter(between).map(|piece| piece.as_str());
    between.len() <= 20
        && pieces.all(|p| p != "\n" && (!p.contains(char::is_alphabetic) || is_part(p)))
}

#[cfg(test)]
mod tests {
    use crate::moroccan_rules::tests::check;

    #[test]
    fn finds_arabic_addresses() {
        check(&[
            "الساكن بـ <12 زنقة البرتقال، الدار البيضاء>، المشار إليه بعده",
            "الساكن ب <12 زنقة البرتقال, الدار البيضاء>, المشار إليه بعده",
            "والساكنة ب<حي السلام، عمارة 5، شقة 12، سلا>، الحاملة للبطاقة",
            "عنوانه: <شارع الحسن الثاني رقم 45، الرباط>.",
            "الكائن مقرها الاجتماعي ب<شارع الزرقطوني، الطابق الثالث، الدار البيضاء>، الممثلة",
            "القاطن ب<تجزئة النخيل رقم 88 مراكش>",
            "كراء المحل الكائن ب<زنقة القدس رقم 7 طنجة> لمدة سنة",
        ]);
    }

    #[test]
    fn finds_french_addresses() {
        check(&[
            "demeurant au <25, rue Ibn Sina, appt 4, Rabat>, ci-après",
            "demeurant à <Hay Riad, secteur 9, Rabat>",
            "siège social : <Angle Bd Zerktouni et Rue de Tanger, 3ème étage, Casablanca>",
            "ayant son siège social au <45 avenue des FAR, Casablanca>, représentée",
            "à <place Moulay Hassan, Rabat>",
            "la villa sise <lotissement Al Manar n° 14, Marrakech>.",
        ]);
    }
}
