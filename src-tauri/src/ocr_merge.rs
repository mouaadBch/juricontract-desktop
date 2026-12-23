//! Chooses, word by word, between the Arabic and the French reading of the same line.
//!
//! Loaded together, Tesseract's two languages compete for every word and the wrong one sometimes
//! wins: مغربي came out as "420" and "Idrissi" as "١0655". Read separately, they give the same words
//! in the same places, and the wrong reading gives itself away: low confidence, not a word of the
//! language, or digits mixed with Arabic letters.
//!
//! The numbers below were chosen on 25 test pages (Arabic, French, photos, small images). The
//! result barely changes around these values.

use crate::ocr_layout::{Word, has_arabic, has_latin, is_number};

/// One word as Tesseract read it, with its place across the line's image, in pixels.
#[derive(Debug, Clone, PartialEq)]
pub struct Reading {
    pub text: String,
    pub left: f32,
    pub right: f32,
    /// Tesseract's own confidence, 0 to 100.
    pub confidence: f32,
    /// In the dictionary of the language it was read in.
    pub known: bool,
}

/// Added when the word is in the dictionary, taken off when it is not.
const KNOWN: f32 = 10.0;
/// Added to a word shaped like a Moroccan ID card number: AB123456.
const ID_NUMBER: f32 = 25.0;
/// Taken off for digits mixed with Arabic letters: what a Latin word looks like read as Arabic.
const MIXED_UP: f32 = 60.0;
/// Added to the French reading of a word next to a French one ("El" in "Anas El Idrissi")…
const NEXT_TO_FRENCH: f32 = 15.0;
/// …and more when the Arabic reading only found digits there.
const LETTERS_NOT_DIGITS: f32 = 40.0;
/// Taken off an unknown French word standing alone among Arabic ones: "Jolail" is الحامل.
const ALONE: f32 = 25.0;
/// A number must cover this much of its place, or it is only a part of what is written there.
const WHOLE_NUMBER: f32 = 0.8;
/// A reading scoring less than this is worth a second try.
pub const POOR: f32 = 60.0;
/// The second try reads with more mistakes, so it must do better by this much.
const SECOND_TRY: f32 = 10.0;
/// An Arabic word read with this confidence, and in the dictionary, needs no French reading.
/// ("El" read as Arabic is "اع", a known word, at 87.)
const SURE: f32 = 88.0;

/// The words found at one place on the line, by the first and the second reading.
type Place = (Vec<Reading>, Vec<Reading>);

/// Whether the line is surely all Arabic, so that reading it in French is a waste of time.
pub fn is_surely_arabic(words: &[Reading]) -> bool {
    !words.is_empty()
        && words
            .iter()
            .all(|w| w.known && w.confidence >= SURE && has_arabic(&w.text))
}

/// Completes a reading with a second one in the same language, where the second is clearly better.
pub fn improve(first: Vec<Reading>, second: Vec<Reading>) -> Vec<Reading> {
    places(first, second)
        .into_iter()
        .flat_map(|place| {
            let (first, second) = scores(&place);
            let keep = place.1.is_empty() || (!place.0.is_empty() && first + SECOND_TRY >= second);
            if keep { place.0 } else { place.1 }
        })
        .collect()
}

/// Whether the line needs a second try: some place on it is read poorly in both languages.
pub fn is_poor(arabic: &[Reading], french: &[Reading]) -> bool {
    arabic.is_empty()
        || french.is_empty()
        || places(arabic.to_vec(), french.to_vec())
            .iter()
            .map(scores)
            .any(|(arabic, french)| arabic.max(french) < POOR)
}

/// Whether the words, taken together, are read well.
pub fn is_good(words: &[Reading]) -> bool {
    average(words) >= POOR
}

/// The best reading of the line, from left to right.
pub fn choose(arabic: Vec<Reading>, french: Vec<Reading>) -> Vec<Word> {
    let all_french = french.clone();
    let places = places(arabic, french);
    // How much better the French reading is, at each place.
    let lead: Vec<f32> = places
        .iter()
        .map(|place| {
            let (arabic, french) = scores(place);
            match (place.0.is_empty(), place.1.is_empty()) {
                (_, true) => f32::MIN,
                (true, false) => 0.0,
                (false, false) => french - arabic,
            }
        })
        .collect();
    let is_french = |i: usize| lead[i] > 0.0 && places[i].1.iter().any(|w| has_latin(&w.text));
    let is_arabic = |i: usize| {
        let clear = |w: &Reading| has_arabic(&w.text) && score(w) >= POOR;
        lead[i] <= 0.0 && places[i].0.iter().any(clear)
    };
    let beside = |i: usize, test: &dyn Fn(usize) -> bool| {
        (i > 0 && test(i - 1)) || (i + 1 < places.len() && test(i + 1))
    };

    let picks: Vec<bool> = places
        .iter()
        .enumerate()
        .map(|(i, (arabic, french))| {
            if is_part_of_number(arabic, french) {
                return true;
            }
            if is_part_of_number(french, arabic) {
                return false;
            }
            let only_letters = french
                .iter()
                .all(|w| has_latin(&w.text) && !w.text.chars().any(char::is_numeric));
            let bonus = if beside(i, &is_french) {
                if only_letters && arabic.iter().all(|w| is_number(&w.text)) {
                    LETTERS_NOT_DIGITS
                } else {
                    NEXT_TO_FRENCH
                }
            } else if beside(i, &is_arabic)
                && only_letters
                && french.iter().all(|w| !w.known)
                && arabic.iter().any(|w| has_arabic(&w.text))
            {
                -ALONE
            } else {
                0.0
            };
            lead[i] + bonus > 0.0
        })
        .collect();

    // No Arabic word at all: a French line. Its French reading is taken whole, numbers included.
    let any_arabic = places
        .iter()
        .zip(&picks)
        .any(|((arabic, _), french)| !french && arabic.iter().any(|w| has_arabic(&w.text)));
    let chosen: Vec<Reading> = if !any_arabic && all_french.iter().any(|w| has_latin(&w.text)) {
        all_french
    } else {
        places
            .into_iter()
            .zip(picks)
            .flat_map(|((arabic, french), is_french)| if is_french { french } else { arabic })
            .collect()
    };
    chosen
        .into_iter()
        .map(|w| Word {
            score: score(&w),
            text: capital_i(&w.text),
            left: w.left,
        })
        .collect()
}

/// Whether the first reading is only a piece of the number the second one read well: a lone "0" for
/// "4500,00". Tesseract can be just as sure of both. A single extra digit proves nothing: it is often
/// a sign read as a 1 ("%50" as "150").
fn is_part_of_number(part: &[Reading], whole: &[Reading]) -> bool {
    let numbers = |words: &[Reading]| !words.is_empty() && words.iter().all(|w| is_number(&w.text));
    let digits = |words: &[Reading]| -> Vec<char> {
        let all = words.iter().flat_map(|w| w.text.chars());
        all.filter(|c| c.is_numeric()).collect()
    };
    if !numbers(part) || !numbers(whole) || !is_good(whole) {
        return false;
    }
    let (part, whole) = (digits(part), digits(whole));
    let mut rest = whole.iter();
    part.len() + 2 <= whole.len() && part.iter().all(|digit| rest.any(|c| c == digit))
}

/// Tidies the places of the words on the line, and sorts them from left to right. In "raw line"
/// mode Tesseract sometimes stretches a word's right edge over its neighbours; the left one is good.
pub fn tidy(mut words: Vec<Reading>) -> Vec<Reading> {
    words.sort_by(|a, b| a.left.total_cmp(&b.left));
    for i in 1..words.len() {
        let next = words[i].left;
        let word = &mut words[i - 1];
        word.right = word.right.min(next).max(word.left + 1.0);
    }
    words
}

/// How much a reading can be trusted.
fn score(word: &Reading) -> f32 {
    let arabic = has_arabic(&word.text);
    let latin = has_latin(&word.text);
    let digits = word.text.chars().any(char::is_numeric);
    let arabic_digits = word
        .text
        .chars()
        .any(|c| matches!(c, '\u{0660}'..='\u{0669}'));
    let latin_digits = word.text.chars().any(|c| c.is_ascii_digit());

    word.confidence
        + if (arabic && digits) || (arabic_digits && latin_digits) {
            -MIXED_UP
        } else if latin && digits {
            if is_id_number(&word.text) {
                ID_NUMBER
            } else {
                -KNOWN
            }
        } else if !arabic && !latin {
            0.0
        } else if word.known {
            KNOWN
        } else {
            -KNOWN
        }
}

/// One or two capital letters, then four to seven digits.
fn is_id_number(text: &str) -> bool {
    let core = text.trim_matches(|c: char| !c.is_alphanumeric());
    let digits = core.trim_start_matches(|c: char| c.is_ascii_uppercase());
    (1..=2).contains(&(core.len() - digits.len()))
        && (4..=7).contains(&digits.len())
        && digits.chars().all(|c| c.is_ascii_digit())
}

/// The average score of the words, counting long words more. Nothing read scores 0.
fn average(words: &[Reading]) -> f32 {
    let length = |w: &Reading| w.text.chars().count() as f32;
    let total: f32 = words.iter().map(length).sum();
    words.iter().map(|w| score(w) * length(w)).sum::<f32>() / total.max(1.0)
}

/// How much the two readings of a place can be trusted.
fn scores(place: &Place) -> (f32, f32) {
    let all = || place.0.iter().chain(&place.1);
    let left = all().map(|w| w.left).fold(f32::MAX, f32::min);
    let right = all().map(|w| w.right).fold(f32::MIN, f32::max);
    let one = |words: &[Reading]| {
        let average = average(words);
        let covered: f32 = words.iter().map(|w| w.right - w.left).sum();
        let part = covered / (right - left).max(1.0);
        let numbers = words
            .iter()
            .all(|w| !has_arabic(&w.text) && !has_latin(&w.text));
        if numbers && average > 0.0 && part < WHOLE_NUMBER {
            average * part
        } else {
            average
        }
    };
    (one(&place.0), one(&place.1))
}

/// Puts face to face the words two readings found at the same place, from left to right. A word one
/// reading cut in two faces the whole word of the other.
fn places(first: Vec<Reading>, second: Vec<Reading>) -> Vec<Place> {
    let mut words: Vec<(bool, Reading)> = first
        .into_iter()
        .map(|w| (true, w))
        .chain(second.into_iter().map(|w| (false, w)))
        .collect();
    words.sort_by(|a, b| a.1.left.total_cmp(&b.1.left));

    let mut group: Vec<usize> = (0..words.len()).collect();
    for i in 0..words.len() {
        for j in i + 1..words.len() {
            let (a, b) = (&words[i], &words[j]);
            let shared = a.1.right.min(b.1.right) - a.1.left.max(b.1.left);
            let narrower = (a.1.right - a.1.left).min(b.1.right - b.1.left).max(1.0);
            if a.0 != b.0 && shared > 0.5 * narrower {
                let (from, to) = (group[j].max(group[i]), group[j].min(group[i]));
                group
                    .iter_mut()
                    .filter(|g| **g == from)
                    .for_each(|g| *g = to);
            }
        }
    }

    // A group is named after its leftmost word, so going through the names keeps them in order.
    let mut out: Vec<Place> = vec![Place::default(); words.len()];
    for ((is_first, word), group) in words.into_iter().zip(group) {
        let place = &mut out[group];
        if is_first {
            place.0.push(word);
        } else {
            place.1.push(word);
        }
    }
    out.retain(|(first, second)| !first.is_empty() || !second.is_empty());
    out
}

/// A capital I is often read as a small L: "ldrissi", "lbrahim". No French word starts with an l
/// followed by one of these consonants, so there it is an I.
fn capital_i(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    let mut inside_word = false;
    while let Some(c) = chars.next() {
        let consonant = |c: &char| "bcdfghjkmnpqrstvxz".contains(*c);
        if c == 'l' && !inside_word && chars.peek().is_some_and(consonant) {
            out.push('I');
        } else {
            out.push(c);
        }
        inside_word = c.is_alphanumeric();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Words on a line, from left to right, 100 pixels apart.
    fn line(words: &[(&str, f32, bool)]) -> Vec<Reading> {
        words
            .iter()
            .enumerate()
            .map(|(i, (text, confidence, known))| Reading {
                text: text.to_string(),
                left: i as f32 * 100.0,
                right: i as f32 * 100.0 + 90.0,
                confidence: *confidence,
                known: *known,
            })
            .collect()
    }

    fn texts(words: Vec<Word>) -> Vec<String> {
        words.into_iter().map(|w| w.text).collect()
    }

    // The readings and confidences below are Tesseract's, on a real screenshot of a contract.

    #[test]
    fn a_french_name_wins_over_its_arabic_reading() {
        let arabic = line(&[
            ("كمم", 0.0, false),
            ("اع", 87.0, true),
            ("١0655", 65.0, false),
            ("الكامل:", 92.0, true),
            ("الاسم", 96.0, true),
        ]);
        let french = line(&[
            ("Anas", 93.0, false),
            ("El", 90.0, true),
            ("ldrissi", 54.0, false),
            ("Jol4Jl", 1.0, false),
            ("pwill", 0.0, false),
        ]);
        assert_eq!(
            texts(choose(arabic, french)),
            ["Anas", "El", "Idrissi", "الكامل:", "الاسم"]
        );
    }

    #[test]
    fn an_arabic_word_wins_over_its_french_reading() {
        let arabic = line(&[("مقدم", 88.0, true), ("بعد", 93.0, true)]);
        let french = line(&[("paño", 89.0, false), ("20;", 82.0, false)]);
        assert_eq!(texts(choose(arabic, french)), ["مقدم", "بعد"]);
    }

    #[test]
    fn an_id_number_keeps_its_letters() {
        let arabic = line(&[("00654321", 80.0, false), ("رقم", 93.0, true)]);
        let french = line(&[("CD654321", 75.0, false), ("pô,", 20.0, false)]);
        assert_eq!(texts(choose(arabic, french)), ["CD654321", "رقم"]);
        assert!(is_id_number("(K501533)") && !is_id_number("2026") && !is_id_number("ABC1234"));
    }

    #[test]
    fn an_arabic_word_wins_over_an_unknown_french_one_standing_alone() {
        let arabic = line(&[("لبطاقة", 92.0, true), ("الحامهل", 60.0, false)]);
        let french = line(&[("ââllaul", 37.0, false), ("Jolail", 68.0, false)]);
        assert_eq!(texts(choose(arabic, french)), ["لبطاقة", "الحامهل"]);
    }

    #[test]
    fn a_whole_number_wins_over_one_of_its_digits() {
        let mut arabic = line(&[("7", 95.0, false)]);
        arabic[0].left = 70.0;
        let french = line(&[("127077", 33.0, false)]);
        assert_eq!(texts(choose(arabic, french)), ["127077"]);
    }

    #[test]
    fn a_whole_number_wins_over_a_piece_of_it_read_just_as_surely() {
        let whole = || line(&[("4500,00", 92.0, false)]);
        let piece = || line(&[("0", 92.0, false)]);
        assert_eq!(texts(choose(piece(), whole())), ["4500,00"]);
        assert_eq!(texts(choose(whole(), piece())), ["4500,00"]);
        // Neither another number, nor one with a sign read as a digit.
        let (percent, misread) = (line(&[("%50", 80.0, false)]), line(&[("150", 75.0, false)]));
        assert_eq!(texts(choose(percent, misread)), ["%50"]);
        let other = line(&[("4700", 93.0, false)]);
        assert_eq!(texts(choose(other, whole())), ["4700"]);
    }

    #[test]
    fn a_word_cut_in_two_faces_the_whole_word() {
        let mut arabic = line(&[("(01", 0.0, false), ("06610008", 0.0, false)]);
        arabic[0].right = 40.0;
        arabic[1].left = 45.0;
        let mut french = line(&[("Development)", 97.0, true)]);
        french[0].right = 190.0;
        assert_eq!(texts(choose(arabic, french)), ["Development)"]);
    }

    #[test]
    fn the_second_try_only_replaces_what_it_reads_better() {
        let first = line(&[("العقد", 91.0, true), ("يلتزم", 0.0, true)]);
        let second = line(&[("العفد", 93.0, false), ("يلتزم", 77.0, true)]);
        let best = improve(first, second);
        assert_eq!(best[0].text, "العقد");
        assert_eq!(best[1].confidence, 77.0);
    }

    #[test]
    fn a_stretched_word_is_cut_back_to_its_neighbour() {
        let mut words = line(&[("الخدمة", 58.0, true), ("مقدم", 90.0, true)]);
        words[0].right = 400.0;
        assert_eq!(tidy(words)[0].right, 100.0);
    }

    #[test]
    fn a_small_l_starting_a_name_becomes_a_capital_i() {
        assert_eq!(capital_i("ldrissi"), "Idrissi");
        assert_eq!(capital_i("(lbrahim)"), "(Ibrahim)");
        assert_eq!(
            capital_i("l'article le Alami soldes"),
            "l'article le Alami soldes"
        );
    }
}
