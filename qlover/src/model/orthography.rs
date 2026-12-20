//! Spelling of words with suffixes, as in `artistic` with `ly` making `artistically`.
//!
//! Plover's English orthography rules are not ported yet, so a suffix is joined as is.

/// Adds a suffix to a word.
///
/// Only the suffix up to its first space joins the word, and the rest follows, as in Plover.
pub fn add_suffix(word: &str, suffix: &str) -> String {
    let (suffix, rest) = match suffix.split_once(' ') {
        Some((suffix, rest)) => (suffix, Some(rest)),
        None => (suffix, None),
    };
    let joined = format!("{word}{suffix}");
    match rest {
        Some(rest) => format!("{joined} {rest}"),
        None => joined,
    }
}
