//! Words, text fragments and case changes, following the regular expressions of Plover's
//! formatter.

#[cfg(test)]
mod test;

/// Returns whether a character is a word character, as `\w` of Python.
fn is_word_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// Returns the byte length of the word that starts a string, with its trailing whitespace, or
/// `None` if the string starts with whitespace or is empty.
///
/// A word is a number with separators such as `45.8` or `1,000`, a run of word characters and
/// apostrophes with hyphens after its first character, or a run of other non-space characters, as
/// `WORD_RX` of Plover's formatter.
fn word_len(s: &str) -> Option<usize> {
    let chars = s.char_indices().collect::<Vec<_>>();
    let end_of = |i: usize| chars.get(i).map_or(s.len(), |&(b, _)| b);
    let skip = |mut i: usize, f: &dyn Fn(char) -> bool| {
        while chars.get(i).is_some_and(|&(_, c)| f(c)) {
            i += 1;
        }
        i
    };
    let first = chars.first()?.1;

    let digits = skip(0, &|c| c.is_numeric());
    let mut word_end = None;
    if digits > 0 {
        // `\d+(?:[.,]\d+)+`
        let mut i = digits;
        let mut groups = 0;
        while chars.get(i).is_some_and(|&(_, c)| c == '.' || c == ',') {
            let after = skip(i + 1, &|c| c.is_numeric());
            if after == i + 1 {
                break;
            }
            i = after;
            groups += 1;
        }
        if groups > 0 {
            word_end = Some(i);
        }
    }
    let word_end = match word_end {
        Some(i) => i,
        // `[\'\w]+[-\w\']*`
        None if is_word_char(first) || first == '\'' => {
            skip(0, &|c| is_word_char(c) || c == '\'' || c == '-')
        }
        // `[^\w\s]+`
        None if !first.is_whitespace() => skip(0, &|c| !is_word_char(c) && !c.is_whitespace()),
        None => return None,
    };
    Some(end_of(skip(word_end, &|c| c.is_whitespace())))
}

/// Splits a string into words with their trailing whitespace, skipping other whitespace.
pub fn words(s: &str) -> Vec<&str> {
    let mut words = Vec::new();
    let mut rest = s;
    while let Some(c) = rest.chars().next() {
        match word_len(rest) {
            Some(n) => {
                words.push(&rest[..n]);
                rest = &rest[n..];
            }
            None => rest = &rest[c.len_utf8()..],
        }
    }
    words
}

/// Splits a string into fragments: runs of non-space characters with their trailing whitespace,
/// the first with its leading whitespace too.
///
/// A string of whitespace only is one fragment, even when empty.
pub fn fragments(s: &str) -> Vec<&str> {
    if s.chars().all(char::is_whitespace) {
        return vec![s];
    }
    let mut fragments = Vec::new();
    let mut start = 0;
    let mut in_space = true;
    let mut seen_text = false;
    for (i, c) in s.char_indices() {
        if c.is_whitespace() {
            in_space = true;
        } else {
            if in_space && seen_text {
                fragments.push(&s[start..i]);
                start = i;
            }
            in_space = false;
            seen_text = true;
        }
    }
    fragments.push(&s[start..]);
    fragments
}

/// Returns the last word of a string, or an empty string if whitespace follows it.
pub fn rightmost_word(s: &str) -> String {
    match words(s).last() {
        Some(w) if !w.ends_with(char::is_whitespace) => (*w).to_string(),
        _ => String::new(),
    }
}

/// Returns whether a string has more than one word or whitespace at either end.
pub fn has_word_boundary(s: &str) -> bool {
    let (Some(first), Some(last)) = (s.chars().next(), s.chars().next_back()) else {
        return false;
    };
    first.is_whitespace() || last.is_whitespace() || words(s).len() > 1
}

/// Uppercases the first character, as in `foo bar` to `Foo bar`.
pub fn capitalize_first_word(s: &str) -> String {
    let mut chars = s.chars();
    chars
        .next()
        .map_or_else(String::new, |c| c.to_uppercase().chain(chars).collect())
}

/// Lowercases the first character.
pub fn lower_first_character(s: &str) -> String {
    let mut chars = s.chars();
    chars
        .next()
        .map_or_else(String::new, |c| c.to_lowercase().chain(chars).collect())
}

/// Uppercases the first word.
pub fn upper_first_word(s: &str) -> String {
    match word_len(s) {
        Some(n) => s[..n].to_uppercase() + &s[n..],
        None => s.to_string(),
    }
}

/// Capitalizes each word between spaces and lowercases the rest, as `string.capwords` of
/// Python.
pub fn capitalize_all_words(s: &str) -> String {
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
pub fn char_len(s: &str) -> usize {
    s.chars().count()
}

/// Returns the string without its last characters, or an empty string if it is shorter.
pub fn drop_last_chars(s: &str, n: usize) -> &str {
    let len = char_len(s);
    take_chars(s, len.saturating_sub(n))
}

/// Returns the first characters of a string, or the whole string if it is shorter.
pub fn take_chars(s: &str, n: usize) -> &str {
    s.char_indices().nth(n).map_or(s, |(i, _)| &s[..i])
}

/// Returns the last characters of a string, or the whole string if it is shorter.
pub fn last_chars(s: &str, n: usize) -> &str {
    let len = char_len(s);
    s.char_indices()
        .nth(len.saturating_sub(n))
        .map_or("", |(i, _)| &s[i..])
}

/// Returns the number of characters that two strings share at their start.
pub fn common_prefix_len(a: &str, b: &str) -> usize {
    a.chars().zip(b.chars()).take_while(|(x, y)| x == y).count()
}
