//! Puts what OCR read on a photo in reading order: words inside a line, then lines on the page.
//! Positions are pixels, with y growing downwards.

use crate::pdf_layout::{self, Line, is_rtl};

/// The four corners of a text line on the photo: top left, top right, bottom right, bottom left.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LineBox(pub [[f32; 2]; 4]);

/// One word of a line, with its left edge on the line's image.
#[derive(Debug, Clone, PartialEq)]
pub struct Word {
    pub text: String,
    pub left: f32,
    /// How much the reading can be trusted, about 0 to 110 (see ocr_merge).
    pub score: f32,
}

/// Two boxes sit on the same line when their heights differ by less than this share of a line.
const SAME_ROW: f32 = 0.5;
/// Boxes one above the other are different lines, however close: they may share this much width.
const MAX_SHARED_WIDTH: f32 = 0.2;
/// A line that mixes both scripts follows the page's direction, unless its letters are this many
/// times more often in the other one (a French sentence with one Arabic word, on an Arabic page).
const MOSTLY: usize = 4;
/// Line heights measured on a photo vary with the letters; only a bigger ratio is a new font size.
const SAME_FONT: f32 = 1.45;

impl LineBox {
    pub fn width(&self) -> f32 {
        let [a, b, c, d] = self.0;
        distance(a, b).max(distance(d, c))
    }

    pub fn height(&self) -> f32 {
        let [a, b, c, d] = self.0;
        distance(a, d).max(distance(b, c))
    }

    /// How much the line leans, in radians.
    fn angle(&self) -> f32 {
        let [a, b, c, d] = self.0;
        ((b[1] + c[1]) - (a[1] + d[1])).atan2((b[0] + c[0]) - (a[0] + d[0]))
    }

    fn center(&self) -> [f32; 2] {
        let sum = |i: usize| self.0.iter().map(|p| p[i]).sum::<f32>() / 4.0;
        [sum(0), sum(1)]
    }
}

fn distance(a: [f32; 2], b: [f32; 2]) -> f32 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

pub fn has_arabic(text: &str) -> bool {
    text.chars().any(is_rtl)
}

pub fn has_latin(text: &str) -> bool {
    text.chars().any(|c| c.is_alphabetic() && !is_rtl(c))
}

pub fn is_number(text: &str) -> bool {
    text.chars().any(char::is_numeric) && !text.chars().any(char::is_alphabetic)
}

/// Removes the invisible direction marks Tesseract adds around words.
pub fn clean_word(text: &str) -> String {
    text.chars()
        .filter(|c| {
            !matches!(c, '\u{200E}' | '\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}')
        })
        .collect::<String>()
        .trim()
        .to_string()
}

/// A detected piece of a line, on the page once the photo's tilt is taken out.
struct Piece {
    /// Its place in the list of lines found.
    index: usize,
    left: f32,
    right: f32,
    y: f32,
    /// How much this piece still leans, as height per pixel of width (curved paper).
    slope: f32,
    height: f32,
    words: Vec<Word>,
}

/// Puts the lines found on a photo from the top of the page down, whatever its tilt.
pub fn sort_top_down(lines: &mut [LineBox]) {
    let tilt = page_tilt(lines.iter());
    let depth = |line: &LineBox| {
        let [x, y] = line.center();
        y * tilt.cos() - x * tilt.sin()
    };
    lines.sort_by(|a, b| depth(a).total_cmp(&depth(b)));
}

/// The text of one line on its own.
pub fn line_text(words: Vec<Word>) -> String {
    let (arabic, latin) = count_letters(words.iter());
    order_words(words, arabic > latin)
}

/// The text of the page (one line per paragraph, in reading order), and the lines found in that
/// order, by their place in `found`. Lines with no word are left out.
pub fn page_text(found: Vec<(LineBox, Vec<Word>)>) -> (String, Vec<usize>) {
    let tilt = page_tilt(found.iter().map(|(line, _)| line));
    let mut pieces: Vec<Piece> = found
        .into_iter()
        .enumerate()
        .filter(|(_, (_, words))| !words.is_empty())
        .map(|(index, (line, words))| {
            let [x, y] = line.center();
            let half = line.width() / 2.0;
            let x_flat = x * tilt.cos() + y * tilt.sin();
            Piece {
                index,
                left: x_flat - half,
                right: x_flat + half,
                y: y * tilt.cos() - x * tilt.sin(),
                // The lean of a short piece is mostly noise.
                slope: if line.width() > 4.0 * line.height() {
                    (line.angle() - tilt).tan()
                } else {
                    0.0
                },
                height: line.height(),
                words,
            }
        })
        .collect();
    pieces.sort_by(|a, b| a.y.total_cmp(&b.y));

    let (arabic, latin) = count_letters(pieces.iter().flat_map(|p| &p.words));
    let page_rtl = arabic > latin;
    let mut order = Vec::with_capacity(pieces.len());
    let lines: Vec<Line> = group_rows(pieces)
        .into_iter()
        .map(|row| join_row(row, page_rtl, &mut order))
        .collect();
    let text = pdf_layout::join_paragraphs(&lines, |a, b| a.max(b) < SAME_FONT * a.min(b));
    (text, order)
}

/// The lean of the whole photo: the middle value among its long lines.
fn page_tilt<'a>(lines: impl Iterator<Item = &'a LineBox>) -> f32 {
    let mut angles: Vec<f32> = lines
        .filter(|line| line.width() > 4.0 * line.height())
        .map(LineBox::angle)
        .collect();
    angles.sort_by(f32::total_cmp);
    angles.get(angles.len() / 2).copied().unwrap_or(0.0)
}

/// Groups pieces that sit side by side on the same line (a label and its value, a table row).
/// Expects the pieces from the top of the page down, and returns the rows in that order.
fn group_rows(pieces: Vec<Piece>) -> Vec<Vec<Piece>> {
    let mut rows: Vec<Vec<Piece>> = Vec::new();
    for piece in pieces {
        let row = rows
            .iter_mut()
            .filter_map(|row| row_offset(row, &piece).map(|offset| (offset, row)))
            .min_by(|a, b| a.0.total_cmp(&b.0));
        match row {
            Some((_, row)) => row.push(piece),
            None => rows.push(vec![piece]),
        }
    }
    let height = |row: &[Piece]| row.iter().map(|p| p.y).sum::<f32>() / row.len() as f32;
    rows.sort_by(|a, b| height(a).total_cmp(&height(b)));
    rows
}

/// How far a piece is from a row, up or down; `None` when it is not on that row.
fn row_offset(row: &[Piece], piece: &Piece) -> Option<f32> {
    let above = row.iter().any(|p| {
        let shared = p.right.min(piece.right) - p.left.max(piece.left);
        shared > MAX_SHARED_WIDTH * (p.right - p.left).min(piece.right - piece.left)
    });
    if above {
        return None;
    }
    // Compared with the closest neighbour, at the point halfway between them: on curved paper the
    // far ends of one line can be at quite different heights.
    let gap = |p: &Piece| (piece.left - p.right).max(p.left - piece.right);
    let near = row.iter().min_by(|a, b| gap(a).total_cmp(&gap(b)))?;
    let middle = if piece.left > near.left {
        (near.right + piece.left) / 2.0
    } else {
        (piece.right + near.left) / 2.0
    };
    let y_at = |p: &Piece| p.y + (middle - (p.left + p.right) / 2.0) * p.slope;
    let offset = (y_at(near) - y_at(piece)).abs();
    (offset < SAME_ROW * near.height.min(piece.height)).then_some(offset)
}

/// Joins the pieces of a row into one line, and adds them to `order` as they are read.
fn join_row(mut row: Vec<Piece>, page_rtl: bool, order: &mut Vec<usize>) -> Line {
    let (arabic, latin) = count_letters(row.iter().flat_map(|p| &p.words));
    let rtl = if page_rtl {
        arabic * MOSTLY >= latin
    } else {
        arabic > latin * MOSTLY
    };
    row.sort_by(|a, b| a.left.total_cmp(&b.left));
    if rtl {
        row.reverse();
    }
    order.extend(row.iter().map(|p| p.index));
    Line {
        left: row.iter().map(|p| p.left).fold(f32::MAX, f32::min),
        right: row.iter().map(|p| p.right).fold(f32::MIN, f32::max),
        // pdf_layout counts heights upwards.
        baseline: -row.iter().map(|p| p.y).sum::<f32>() / row.len() as f32,
        size: row.iter().map(|p| p.height).fold(0.0, f32::max),
        text: row
            .into_iter()
            .map(|p| order_words(p.words, rtl))
            .collect::<Vec<_>>()
            .join(" "),
    }
}

/// How many Arabic and Latin letters.
fn count_letters<'a>(words: impl Iterator<Item = &'a Word>) -> (usize, usize) {
    pdf_layout::count_letters(words.flat_map(|w| w.text.chars()))
}

/// Puts the words of a line in reading order from their places on it. Several words in the other
/// direction (a French name in an Arabic line) are read their own way.
fn order_words(mut words: Vec<Word>, rtl: bool) -> String {
    words.sort_by(|a, b| a.left.total_cmp(&b.left));
    if rtl {
        words.reverse();
    }
    let arabic = |w: &Word| has_arabic(&w.text);
    let latin = |w: &Word| has_latin(&w.text) && !has_arabic(&w.text);
    let foreign = |w: &Word| if rtl { latin(w) } else { arabic(w) };
    let native = |w: &Word| if rtl { arabic(w) } else { latin(w) };

    let mut i = 0;
    while i < words.len() {
        if !foreign(&words[i]) {
            i += 1;
            continue;
        }
        // From a foreign word to the last one before a native word.
        let mut start = i;
        let mut end = i;
        let mut j = i + 1;
        while j < words.len() && !native(&words[j]) {
            if foreign(&words[j]) {
                end = j;
            }
            j += 1;
        }
        // The number after a Latin word ("ICE 0015…") is laid out to its right, so in an Arabic
        // line it is met first.
        while rtl && start > 0 && is_number(&words[start - 1].text) {
            start -= 1;
        }
        words[start..=end].reverse();
        i = end + 1;
    }
    if rtl {
        turn_number_groups(&mut words);
    }
    words
        .into_iter()
        .map(|w| w.text)
        .collect::<Vec<_>>()
        .join(" ")
}

/// A phone number or RIB written in groups ("06 61 23 45 67") is laid out from right to left by
/// some programs and from left to right by others. The group starting with 0 or + comes first.
fn turn_number_groups(words: &mut [Word]) {
    let starts_number = |w: &Word| w.text.contains('+') || w.text.starts_with('0');
    let mut start = 0;
    while start < words.len() {
        let len = words[start..]
            .iter()
            .take_while(|w| is_number(&w.text))
            .count();
        if len >= 3 {
            let run = &mut words[start..start + len];
            if starts_number(&run[len - 1]) && !starts_number(&run[0]) {
                run.reverse();
            }
        }
        start += len.max(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flat(left: f32, right: f32, top: f32) -> LineBox {
        LineBox([
            [left, top],
            [right, top],
            [right, top + 40.0],
            [left, top + 40.0],
        ])
    }

    /// Words as they are drawn, from left to right.
    fn drawn(words: &[&str]) -> Vec<Word> {
        words
            .iter()
            .enumerate()
            .map(|(i, text)| Word {
                text: text.to_string(),
                left: i as f32 * 100.0,
                score: 90.0,
            })
            .collect()
    }

    fn one(text: &str) -> Vec<Word> {
        drawn(&[text])
    }

    #[test]
    fn a_french_name_in_an_arabic_line_stays_after_its_label() {
        let words = drawn(&["Anas", "El", "Idrissi", "الكامل:", "الاسم"]);
        assert_eq!(order_words(words, true), "الاسم الكامل: Anas El Idrissi");
    }

    #[test]
    fn a_number_follows_the_latin_word_it_belongs_to() {
        let words = drawn(&["يمثلها", "ICE", "001525698000045", "للمقاولة"]);
        assert_eq!(
            order_words(words, true),
            "للمقاولة ICE 001525698000045 يمثلها"
        );
    }

    #[test]
    fn an_arabic_name_in_a_french_line_is_read_its_own_way() {
        let words = drawn(&["Monsieur", "بناني", "محمد", "gérant"]);
        assert_eq!(order_words(words, false), "Monsieur محمد بناني gérant");
    }

    #[test]
    fn number_groups_read_the_same_whichever_way_they_are_drawn() {
        let expected = "الهاتف 06 61 23 45 67";
        let right_to_left = drawn(&["67", "45", "23", "61", "06", "الهاتف"]);
        assert_eq!(order_words(right_to_left, true), expected);
        let left_to_right = drawn(&["06", "61", "23", "45", "67", "الهاتف"]);
        assert_eq!(order_words(left_to_right, true), expected);
    }

    #[test]
    fn label_and_value_are_one_line_and_close_lines_stay_apart() {
        let page = vec![
            (flat(0.0, 200.0, 0.0), one("Nom")),
            (flat(600.0, 900.0, 8.0), one("BENALI")),
            // Lines so close that their boxes overlap in height.
            (flat(0.0, 890.0, 30.0), one("Adresse")),
            (flat(0.0, 500.0, 100.0), one("Tanger")),
        ];
        let (text, _) = page_text(page);
        assert!(text.starts_with("Nom BENALI"), "{text}");
        assert!(!text.contains("Nom Adresse"), "{text}");
    }

    #[test]
    fn a_tilted_photo_keeps_its_lines() {
        // Two lines leaning down to the right by 100 pixels: the end of the first is lower than
        // the start of the second.
        let leaning = |left: f32, right: f32, top: f32| {
            let y = |x: f32| top + x * 0.1;
            LineBox([
                [left, y(left)],
                [right, y(right)],
                [right, y(right) + 40.0],
                [left, y(left) + 40.0],
            ])
        };
        let page = vec![
            (leaning(0.0, 450.0, 0.0), one("un")),
            (leaning(0.0, 450.0, 60.0), one("trois")),
            (leaning(550.0, 1000.0, 0.0), one("deux")),
            (leaning(550.0, 1000.0, 60.0), one("quatre")),
        ];
        // "deux" was found third, but it is read second.
        assert_eq!(
            page_text(page),
            ("un deux trois quatre".to_string(), vec![0, 2, 1, 3])
        );
    }

    #[test]
    fn hidden_direction_marks_are_removed() {
        assert_eq!(clean_word("\u{200E}(CEO)\u{200F} "), "(CEO)");
    }
}
