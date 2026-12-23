//! Rebuilds readable text from the characters of a PDF page and their positions.
//!
//! pdfium's own text output breaks Arabic: letters that the font draws a little below the line
//! (ن, ق…) end up on lines of their own. So the page is rebuilt here:
//! 1. characters are grouped into lines by height on the page, with room for those offsets;
//! 2. each line is put in reading order: right to left when it is mostly Arabic, left to right
//!    otherwise, and a run in the other direction (a CIN number in Arabic text, an Arabic name in
//!    French text) is turned back so it reads correctly;
//! 3. lines that wrap inside a paragraph are joined, so a name split over two lines stays whole
//!    for the anonymization step.
//!
//! Positions are PDF points, with y growing upwards.

/// One character drawn on the page.
#[derive(Debug, Clone, PartialEq)]
pub struct Glyph {
    pub c: char,
    pub left: f32,
    pub right: f32,
    /// Height of the point the character is drawn from (its baseline).
    pub baseline: f32,
    /// Font size, in points.
    pub size: f32,
}

impl Glyph {
    fn center(&self) -> f32 {
        (self.left + self.right) / 2.0
    }
}

/// A character can sit this far below (or above) its line, as a share of the font size.
const SAME_LINE: f32 = 0.6;
/// A gap wider than this share of the font size, with no space character, still separates words.
/// Measured on LibreOffice Arabic exports: gaps inside words stay under 0.2, between words over 0.3.
const WORD_GAP: f32 = 0.25;
/// Next to a letter drawn below the line (ن, ق, ش… in Arabic fonts), whose reported width is too
/// narrow, gaps look wider than they are: measured inside words up to 0.28, between words from 0.35.
const LOWERED_WORD_GAP: f32 = 0.3;
/// A letter whose baseline is this share of the font size below its line counts as lowered.
const LOWERED: f32 = 0.2;
/// A space character narrower than this share of the font size is not a real space.
const MIN_SPACE_WIDTH: f32 = 0.1;
/// A line narrower than this share of the text block ends its paragraph.
const SHORT_LINE: f32 = 0.85;
/// A line gap this many times the usual one starts a new paragraph.
const PARAGRAPH_GAP: f32 = 1.35;

/// A line put in reading order, with its place on the page.
pub struct Line {
    pub text: String,
    pub left: f32,
    pub right: f32,
    pub baseline: f32,
    pub size: f32,
}

/// The text of a page: one line per paragraph, in reading order.
pub fn page_text(glyphs: Vec<Glyph>) -> String {
    // A line with as many Latin as Arabic letters (or none) takes the page's direction.
    let page_rtl = letters_lean_rtl(&glyphs).unwrap_or(false);
    let lines: Vec<Line> = group_lines(glyphs)
        .into_iter()
        .filter_map(|line| order_line(line, page_rtl))
        .collect();
    join_paragraphs(&lines, |a, b| (a - b).abs() <= 1.0)
}

/// Groups characters into lines, from the top of the page down.
fn group_lines(mut glyphs: Vec<Glyph>) -> Vec<Vec<Glyph>> {
    glyphs.sort_by(|a, b| b.baseline.total_cmp(&a.baseline));
    let mut lines: Vec<Vec<Glyph>> = Vec::new();
    let mut top = f32::MAX;
    let mut size = 0.0_f32;
    for glyph in glyphs {
        let tolerance = SAME_LINE * size.max(glyph.size);
        match lines.last_mut() {
            Some(line) if top - glyph.baseline <= tolerance => {
                size = size.max(glyph.size);
                line.push(glyph);
            }
            _ => {
                top = glyph.baseline;
                size = glyph.size;
                lines.push(vec![glyph]);
            }
        }
    }
    lines
}

/// Right-to-left letters: Arabic and Hebrew, without the Arabic-Indic digits (they read left to right).
pub fn is_rtl(c: char) -> bool {
    matches!(c,
        '\u{0590}'..='\u{05FF}'
        | '\u{0600}'..='\u{065F}'
        | '\u{066A}'..='\u{06EF}'
        | '\u{06FA}'..='\u{08FF}'
        | '\u{FB1D}'..='\u{FDFF}'
        | '\u{FE70}'..='\u{FEFF}')
}

/// How many right-to-left and left-to-right letters. Digits don't count.
pub fn count_letters(chars: impl Iterator<Item = char>) -> (usize, usize) {
    let (mut rtl, mut ltr) = (0, 0);
    for c in chars {
        if is_rtl(c) {
            rtl += 1;
        } else if c.is_alphabetic() {
            ltr += 1;
        }
    }
    (rtl, ltr)
}

/// Left-to-right letters and every kind of digit.
fn is_ltr(c: char) -> bool {
    c.is_alphanumeric() && !is_rtl(c)
}

/// Signs that stay with the number they touch, like the `+` of `+212`.
fn sticks_to_number(c: char) -> bool {
    matches!(c, '+' | '-' | '%' | '#' | '$' | '€')
}

/// Brackets and quotes swap shape when drawn right to left; this gives back the one written.
fn mirror(c: char) -> char {
    match c {
        '(' => ')',
        ')' => '(',
        '[' => ']',
        ']' => '[',
        '{' => '}',
        '}' => '{',
        '<' => '>',
        '>' => '<',
        '«' => '»',
        '»' => '«',
        c => c,
    }
}

/// Whether the letters are mostly Arabic; `None` when it is a tie. Digits don't count: a long number
/// in an Arabic sentence must not make it read left to right.
fn letters_lean_rtl(glyphs: &[Glyph]) -> Option<bool> {
    let (rtl, ltr) = count_letters(glyphs.iter().map(|g| g.c));
    (rtl != ltr).then_some(rtl > ltr)
}

/// Some PDFs draw a letter twice: a full glyph and a narrow copy inside it (seen in LibreOffice
/// Arabic exports). A glyph is dropped when the same character, on the same line, covers most of it.
fn drop_doubles(glyphs: &mut Vec<Glyph>) {
    let mut keep = vec![true; glyphs.len()];
    for i in 0..glyphs.len() {
        for j in 0..glyphs.len() {
            let (a, b) = (&glyphs[i], &glyphs[j]);
            if i == j || !keep[j] || a.c != b.c || a.c.is_whitespace() {
                continue;
            }
            let overlap = a.right.min(b.right) - a.left.max(b.left);
            let (a_width, b_width) = (a.right - a.left, b.right - b.left);
            // `a` is the smaller one (ties: the later one goes) and mostly covered by `b`.
            let smaller = a_width < b_width || (a_width == b_width && i > j);
            if smaller && overlap >= 0.8 * a_width.max(0.1) {
                keep[i] = false;
                break;
            }
        }
    }
    let mut flags = keep.into_iter();
    glyphs.retain(|_| flags.next().unwrap_or(true));
}

/// Puts one line's characters in reading order and adds the spaces the PDF left out.
fn order_line(mut glyphs: Vec<Glyph>, page_rtl: bool) -> Option<Line> {
    // Some PDFs put zero-width "spaces" inside words; a real space has a width.
    glyphs.retain(|g| !g.c.is_whitespace() || g.right - g.left >= MIN_SPACE_WIDTH * g.size);
    drop_doubles(&mut glyphs);
    let rtl = letters_lean_rtl(&glyphs).unwrap_or(page_rtl);

    if rtl {
        glyphs.sort_by(|a, b| b.center().total_cmp(&a.center()));
    } else {
        glyphs.sort_by(|a, b| a.center().total_cmp(&b.center()));
    }

    let line_base = glyphs.iter().map(|g| g.baseline).fold(f32::MIN, f32::max);
    let lowered = |g: &Glyph| line_base - g.baseline > LOWERED * g.size;

    let mut chars: Vec<char> = Vec::with_capacity(glyphs.len());
    let mut previous: Option<&Glyph> = None;
    for glyph in &glyphs {
        let space = glyph.c.is_whitespace();
        if let Some(prev) = previous {
            let gap = if rtl {
                prev.left - glyph.right
            } else {
                glyph.left - prev.right
            };
            let prev_space = chars.last().is_some_and(|c| c.is_whitespace());
            if space && prev_space {
                continue;
            }
            let word_gap = if lowered(prev) || lowered(glyph) {
                LOWERED_WORD_GAP
            } else {
                WORD_GAP
            };
            if !space && !prev_space && gap > word_gap * glyph.size.max(prev.size) {
                chars.push(' ');
            }
        } else if space {
            continue;
        }
        chars.push(if space { ' ' } else { glyph.c });
        previous = Some(glyph);
    }

    reverse_embedded_runs(&mut chars, rtl);
    let text: String = chars.into_iter().collect::<String>().trim().to_string();
    if text.is_empty() {
        return None;
    }
    Some(Line {
        text,
        left: glyphs.iter().map(|g| g.left).fold(f32::MAX, f32::min),
        right: glyphs.iter().map(|g| g.right).fold(f32::MIN, f32::max),
        baseline: glyphs.iter().map(|g| g.baseline).fold(f32::MIN, f32::max),
        size: glyphs.iter().map(|g| g.size).fold(0.0, f32::max),
    })
}

/// In a right-to-left line, Latin words and numbers were laid out left to right: once the line is
/// read from the right they come out backwards (`654321BA`), so each such run is turned back.
/// The same for Arabic words inside a left-to-right line. In a right-to-left line, the brackets
/// outside those runs are mirrored back.
fn reverse_embedded_runs(chars: &mut [char], rtl: bool) {
    let foreign = |c: char| if rtl { is_ltr(c) } else { is_rtl(c) };
    let native = |c: char| if rtl { is_rtl(c) } else { is_ltr(c) };

    let mut in_run = vec![false; chars.len()];
    let mut i = 0;
    while i < chars.len() {
        if !foreign(chars[i]) {
            i += 1;
            continue;
        }
        // A run goes from a foreign character to the last foreign character before a native one.
        let mut start = i;
        let mut end = i;
        let mut j = i + 1;
        while j < chars.len() && !native(chars[j]) {
            if foreign(chars[j]) {
                end = j;
            }
            j += 1;
        }
        if rtl {
            while start > 0 && sticks_to_number(chars[start - 1]) {
                start -= 1;
            }
            while end + 1 < chars.len() && sticks_to_number(chars[end + 1]) {
                end += 1;
            }
        }
        chars[start..=end].reverse();
        in_run[start..=end].iter_mut().for_each(|r| *r = true);
        i = end + 1;
    }

    if rtl {
        for (c, run) in chars.iter_mut().zip(in_run) {
            if !run {
                *c = mirror(*c);
            }
        }
    }
}

/// Joins wrapped lines into paragraphs. A paragraph ends at a short line, a larger gap than usual,
/// or a change of font size (a heading), as judged by `same_size`.
pub fn join_paragraphs(lines: &[Line], same_size: impl Fn(f32, f32) -> bool) -> String {
    let Some(first) = lines.first() else {
        return String::new();
    };
    let block_left = lines.iter().map(|l| l.left).fold(f32::MAX, f32::min);
    let block_right = lines.iter().map(|l| l.right).fold(f32::MIN, f32::max);
    let block_width = (block_right - block_left).max(1.0);

    let mut gaps: Vec<f32> = lines
        .windows(2)
        .map(|w| w[0].baseline - w[1].baseline)
        .filter(|g| *g > 0.0)
        .collect();
    gaps.sort_by(f32::total_cmp);
    let usual_gap = gaps.get(gaps.len() / 2).copied().unwrap_or(f32::MAX);

    let mut out = first.text.clone();
    for pair in lines.windows(2) {
        let (prev, line) = (&pair[0], &pair[1]);
        let short = prev.right - prev.left < SHORT_LINE * block_width;
        let far = prev.baseline - line.baseline > PARAGRAPH_GAP * usual_gap;
        let new_size = !same_size(prev.size, line.size);
        if short || far || new_size {
            out.push('\n');
        } else if !out.ends_with('-') {
            // A line ending in "-" (ci-/après) is a word cut in two: joined without a space.
            out.push(' ');
        }
        out.push_str(&line.text);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Lays out a line of text as glyphs 6 points wide, written in the given direction.
    fn line(text: &str, baseline: f32, rtl: bool, start: f32) -> Vec<Glyph> {
        let chars: Vec<char> = text.chars().collect();
        let width = 6.0;
        chars
            .iter()
            .enumerate()
            .map(|(i, &c)| {
                let x = if rtl {
                    start - (i as f32 + 1.0) * width
                } else {
                    start + i as f32 * width
                };
                Glyph {
                    c,
                    left: x,
                    right: x + width,
                    baseline,
                    size: 12.0,
                }
            })
            .collect()
    }

    #[test]
    fn keeps_dropped_letters_on_their_line() {
        // "للسكنى" with the ن drawn 6 points (half the font size) below the line, as in real PDFs.
        let mut glyphs = line("للسكنى", 700.0, true, 500.0);
        glyphs[4].baseline -= 6.0;
        assert_eq!(page_text(glyphs), "للسكنى");
    }

    #[test]
    fn reads_arabic_right_to_left_with_numbers_and_latin_inside() {
        // Visual order, left to right, as drawn: the Latin run and the number keep their own order.
        let visual = "0123456 :فتاهلا ،AB123456 مقر";
        let glyphs = line(visual, 700.0, false, 100.0);
        assert_eq!(page_text(glyphs), "رقم AB123456، الهاتف: 0123456");
    }

    #[test]
    fn keeps_the_plus_with_the_phone_number() {
        let glyphs = line("+212 22 33 فتاهلا", 700.0, false, 100.0);
        assert_eq!(page_text(glyphs), "الهاتف +212 22 33");
    }

    #[test]
    fn mirrors_guillemets_in_arabic_text() {
        // Drawn right to left, the opening « is the shape of », at the right end.
        let glyphs = line("«يركملا»", 700.0, false, 100.0);
        assert_eq!(page_text(glyphs), "«المكري»");
    }

    #[test]
    fn reads_an_arabic_name_inside_french_text() {
        let glyphs = line("Le nom est يساف ميرك ici", 700.0, false, 100.0);
        assert_eq!(page_text(glyphs), "Le nom est كريم فاسي ici");
    }

    #[test]
    fn drops_a_letter_drawn_twice() {
        // "فاسي" (drawn right to left) with a narrow, lower copy of the ف inside the real one.
        let mut glyphs = line("فاسي", 700.0, true, 500.0);
        glyphs.push(Glyph {
            c: 'ف',
            left: 495.0,
            right: 497.0,
            baseline: 696.0,
            size: 12.0,
        });
        assert_eq!(page_text(glyphs), "فاسي");
    }

    #[test]
    fn ignores_zero_width_spaces_inside_words() {
        // "المشار" with a zero-width "space" between ش and ا, as some PDFs store it.
        let mut glyphs = line("المشار", 700.0, true, 500.0);
        glyphs.push(Glyph {
            c: ' ',
            left: 476.0,
            right: 476.0,
            baseline: 700.0,
            size: 12.0,
        });
        assert_eq!(page_text(glyphs), "المشار");
    }

    #[test]
    fn allows_wider_gaps_next_to_lowered_letters() {
        // "شقة": the ق is drawn 4 points low and its gap to ش looks like 3.4 points (> 0.25 × 12).
        let mut glyphs = line("شقة", 700.0, true, 500.0);
        glyphs[1].baseline -= 4.0;
        glyphs[1].left -= 3.4;
        glyphs[1].right -= 3.4;
        glyphs[2].left -= 3.4;
        glyphs[2].right -= 3.4;
        assert_eq!(page_text(glyphs), "شقة");
    }

    #[test]
    fn adds_spaces_the_pdf_left_out() {
        let mut glyphs = line("ab", 700.0, false, 100.0);
        glyphs.extend(line("cd", 700.0, false, 116.0)); // 4 points of empty space
        assert_eq!(page_text(glyphs), "ab cd");
    }

    #[test]
    fn joins_wrapped_lines_and_splits_paragraphs() {
        let mut glyphs = Vec::new();
        glyphs.extend(line("Le Bailleur donne en", 700.0, false, 100.0));
        glyphs.extend(line("location un bien ci-", 686.0, false, 100.0));
        glyphs.extend(line("après.", 672.0, false, 100.0)); // short line: paragraph ends
        glyphs.extend(line("Article 2 et suite", 658.0, false, 100.0));
        assert_eq!(
            page_text(glyphs),
            "Le Bailleur donne en location un bien ci-après.\nArticle 2 et suite"
        );
    }
}
