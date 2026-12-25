//! Finding a saved name whatever the way it is typed, in French and in Arabic.

use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;

/// Lower case, no accents, one form for the Arabic letters people mix up, and 0-9 digits.
/// Also the key for alphabetical order, where "Élan" belongs next to "Elan".
pub fn fold(text: &str) -> String {
    text.nfkd()
        .filter(|c| !is_combining_mark(*c) && *c != 'ـ')
        .flat_map(char::to_lowercase)
        .map(|c| match c {
            'ة' => 'ه',
            'ى' | 'ی' => 'ي',
            'ک' => 'ك',
            '٠'..='٩' => digit(c, '٠'),
            '۰'..='۹' => digit(c, '۰'),
            _ => c,
        })
        .collect()
}

fn digit(c: char, zero: char) -> char {
    char::from(b'0' + (c as u32 - zero as u32) as u8)
}

/// Letters and digits only: "06 12-34" and "0612 34" are the same phone number.
fn compact(text: &str) -> String {
    fold(text).chars().filter(|c| c.is_alphanumeric()).collect()
}

/// True when every word of `query` is in `words`, or when `query` is part of one of the `numbers`.
pub fn matches(query: &str, words: &[&str], numbers: &[&str]) -> bool {
    let words = fold(&words.join(" "));
    if fold(query).split_whitespace().all(|w| words.contains(w)) {
        return true;
    }
    let wanted = compact(query);
    !wanted.is_empty() && numbers.iter().any(|n| compact(n).contains(&wanted))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_names_typed_another_way() {
        let found = |query, name| matches(query, &[name], &[]);
        assert!(found("societe", "Société Élan"));
        assert!(found("ELAN soc", "Société Élan"));
        assert!(found("احمد", "أحمد العلوي"));
        assert!(found("شركه", "شركة الأمل"));
        assert!(found("مصطفي", "مُصطفى"));
        assert!(found("  ", "Tout le monde"));
        assert!(!found("elan sarl", "Société Élan"));
    }

    #[test]
    fn finds_numbers_whatever_their_spaces() {
        let found = |query| matches(query, &["Karim"], &["06 12-34 56 78", "AB123456"]);
        assert!(found("0612 34"));
        assert!(found("٠٦١٢"));
        assert!(found("ab 123"));
        assert!(!found("0699"));
        assert!(!found("+"));
    }
}
