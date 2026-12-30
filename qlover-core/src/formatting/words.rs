//! Words of text, and changes of their case.

#[cfg(test)]
mod test;

use alloc::{
    string::{String, ToString},
    vec::Vec,
};

/// Case change of one word.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum WordCase {
    /// Uppercases the first character.
    Capital,
    /// Lowercases the first character.
    Uncapital,
    /// Uppercases the first word.
    Shout,
}

impl WordCase {
    /// Looks up a [`WordCase`] by its name in dictionaries, such as `cap_first_word`, in any case.
    pub(super) fn from_name(name: &str) -> Option<Self> {
        [
            ("cap_first_word", Self::Capital),
            ("lower_first_char", Self::Uncapital),
            ("upper_first_word", Self::Shout),
        ]
        .into_iter()
        .find_map(|(n, case)| n.eq_ignore_ascii_case(name).then_some(case))
    }

    /// Changes the case of text.
    pub(super) fn apply(self, text: &str) -> String {
        let head = match self {
            Self::Shout => word_len(text).unwrap_or(0),
            Self::Capital | Self::Uncapital => text.chars().next().map_or(0, char::len_utf8),
        };
        let (head, rest) = text.split_at(head);
        match self {
            Self::Uncapital => head.to_lowercase() + rest,
            Self::Capital | Self::Shout => head.to_uppercase() + rest,
        }
    }
}

/// Returns whether a character belongs to a word.
fn is_word_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// Returns the byte length of the characters that start a string and pass a test.
fn span(s: &str, test: impl Fn(char) -> bool) -> usize {
    s.len() - s.trim_start_matches(test).len()
}

/// Returns the byte length of a number with separators that starts a string, such as `1,000.5`.
fn separated_number_len(s: &str) -> Option<usize> {
    let mut end = span(s, char::is_numeric);
    if end == 0 {
        return None;
    }
    let mut separated = false;
    while let Some(group) = s[end..].strip_prefix(['.', ',']) {
        let digits = span(group, char::is_numeric);
        if digits == 0 {
            break;
        }
        end += 1 + digits;
        separated = true;
    }
    separated.then_some(end)
}

/// Returns the byte length of the word that starts a string, with the whitespace after it, or
/// `None` if none starts there.
///
/// A word is a number with separators, letters with apostrophes and inner hyphens, or a run of
/// symbols.
fn word_len(s: &str) -> Option<usize> {
    let first = s.chars().next().filter(|c| !c.is_whitespace())?;
    let word = if let Some(number) = separated_number_len(s) {
        number
    } else if is_word_char(first) || first == '\'' {
        span(s, |c| is_word_char(c) || matches!(c, '\'' | '-'))
    } else {
        span(s, |c| !is_word_char(c) && !c.is_whitespace())
    };
    Some(word + span(&s[word..], char::is_whitespace))
}

/// Splits a string into words with the whitespace after them.
pub(super) fn words(s: &str) -> Vec<&str> {
    let mut rest = s.trim_start();
    core::iter::from_fn(|| {
        let (word, after) = rest.split_at(word_len(rest)?);
        rest = after;
        Some(word)
    })
    .collect()
}

/// Splits a string into runs of word characters and runs of symbols, with the whitespace after
/// them.
pub(super) fn runs(s: &str) -> Vec<&str> {
    let mut rest = s.trim_start();
    core::iter::from_fn(|| {
        let in_word = is_word_char(rest.chars().next()?);
        let run = span(rest, |c| !c.is_whitespace() && is_word_char(c) == in_word);
        let len = run + span(&rest[run..], char::is_whitespace);
        let (run, after) = rest.split_at(len);
        rest = after;
        Some(run)
    })
    .collect()
}

/// Returns the word that a string ends in the middle of, or an empty string.
pub(super) fn unfinished_word(s: &str) -> &str {
    words(s)
        .pop()
        .filter(|w| !w.ends_with(char::is_whitespace))
        .unwrap_or_default()
}

/// Returns whether a string is more than a part of one word.
pub(super) fn has_boundary(s: &str) -> bool {
    s.starts_with(char::is_whitespace) || s.ends_with(char::is_whitespace) || words(s).len() > 1
}

/// Capitalizes each word between spaces and lowercases the rest.
pub(super) fn title(s: &str) -> String {
    s.split(' ')
        .map(|w| {
            let mut chars = w.chars();
            chars.next().map_or_else(String::new, |c| {
                titlecase(c) + &chars.as_str().to_lowercase()
            })
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Converts a character to title case, which differs from upper case for digraphs such as `ǆ`
/// and Greek letters with a subscript iota.
fn titlecase(c: char) -> String {
    let title = match c {
        'Ǆ'..='ǆ' => 'ǅ',
        'Ǉ'..='ǉ' => 'ǈ',
        'Ǌ'..='ǌ' => 'ǋ',
        'Ǳ'..='ǳ' => 'ǲ',
        '\u{1F80}'..='\u{1F87}' | '\u{1F90}'..='\u{1F97}' | '\u{1FA0}'..='\u{1FA7}' => {
            char::from_u32(c as u32 + 8).unwrap_or(c)
        }
        '\u{1F88}'..='\u{1F8F}' | '\u{1F98}'..='\u{1F9F}' | '\u{1FA8}'..='\u{1FAF}' => c,
        '\u{1FB3}' | '\u{1FBC}' => '\u{1FBC}',
        '\u{1FC3}' | '\u{1FCC}' => '\u{1FCC}',
        '\u{1FF3}' | '\u{1FFC}' => '\u{1FFC}',
        _ => return c.to_uppercase().collect(),
    };
    title.to_string()
}

/// Returns the number of characters in a string.
pub(super) fn char_len(s: &str) -> usize {
    s.chars().count()
}

/// Returns the byte length that two strings share at their start.
pub(super) fn shared_len(a: &str, b: &str) -> usize {
    a.char_indices()
        .zip(b.chars())
        .find_map(|((i, x), y)| (x != y).then_some(i))
        .unwrap_or(a.len().min(b.len()))
}

/// Returns the last characters of a string, or the whole string if it is shorter.
pub(super) fn last_chars(s: &str, n: usize) -> &str {
    let start = s.char_indices().rev().take(n).last();
    &s[start.map_or(s.len(), |(i, _)| i)..]
}
