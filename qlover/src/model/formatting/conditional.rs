//! `{=pattern/then/else}`: text chosen by whether the text that follows matches a pattern, as
//! `{=[AEIOUaeiou]/an/a}` writing `an` before `apple` and `a` before `pear`.
//!
//! The choice is made again whenever the text after it changes, until other text settles it.

#[cfg(test)]
mod test;

use std::hash::{Hash, Hasher};

use regex::Regex;

use crate::model::formatting::Action;

/// Choice between two [`Action`]s by the text that follows, which Plover calls a look-ahead
/// action.
///
/// The [`Action`] that holds it carries the fields of the chosen one.
#[derive(Debug, Clone)]
pub struct LookAhead {
    /// Pattern as written, which equality and hashing go by.
    pattern: String,
    /// Pattern anchored at the start as Python's `re.match` is, or `None` if it does not compile.
    regex: Option<Regex>,
    /// Actions when the following text matches and when it does not.
    pub(super) choices: [Action; 2],
    /// Whether the first choice was made.
    pub(super) matched: bool,
}

impl PartialEq for LookAhead {
    fn eq(&self, other: &Self) -> bool {
        self.pattern == other.pattern
            && self.choices == other.choices
            && self.matched == other.matched
    }
}

impl Eq for LookAhead {}

impl Hash for LookAhead {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.pattern.hash(state);
        self.choices.hash(state);
        self.matched.hash(state);
    }
}

impl LookAhead {
    /// Creates a [`LookAhead`] between the actions of a match and of no match.
    ///
    /// A pattern that does not compile never matches. Plover raises an error for it instead, and
    /// lookarounds and backreferences, which the `regex` crate lacks, are such patterns here.
    pub(super) fn new(pattern: String, choices: [Action; 2]) -> Self {
        let regex = Regex::new(&format!("^(?:{pattern})"))
            .inspect_err(|e| log::warn!("invalid pattern of a conditional: {e}"))
            .ok();
        Self {
            pattern,
            regex,
            choices,
            matched: false,
        }
    }

    /// Returns whether the text that follows picks the first choice.
    fn matches(&self, text: &str) -> bool {
        self.regex.as_ref().is_some_and(|r| r.is_match(text))
    }
}

impl Action {
    /// Makes the choice of the [`LookAhead`] of the action for the text that follows, taking the
    /// fields of the chosen action.
    pub(super) fn look_ahead(&mut self, text: &str) {
        let Some(mut look_ahead) = self.look_ahead.take() else {
            return;
        };
        look_ahead.matched = look_ahead.matches(text);
        *self = look_ahead.choices[usize::from(!look_ahead.matched)].clone();
        self.look_ahead = Some(look_ahead);
    }

    /// Returns the action without its [`LookAhead`], as written.
    pub(super) fn chosen(&self) -> Self {
        Self {
            look_ahead: None,
            ..self.clone()
        }
    }
}

/// Splits the argument of `{=…}` into a pattern and two texts, unescaping `\/` and `\\`.
///
/// It follows Plover's `re.split` over `((?:[^\\/]|\\\\|\\/)*)/?` with at most two splits, with the
/// empty parts dropped, so that an empty text or a missing part is invalid: `None`.
pub(super) fn split(meta: &str) -> Option<[String; 3]> {
    let mut parts = Vec::new();
    let (mut last, mut pos, mut must_advance) = (0, 0, false);
    while parts.len() < 4 {
        let Some((start, group_end, end)) = find(meta, pos, must_advance) else {
            break;
        };
        parts.push(&meta[last..start]);
        parts.push(&meta[start..group_end]);
        must_advance = start == end;
        last = end;
        pos = end;
    }
    parts.push(&meta[last..]);
    let parts = parts
        .into_iter()
        .filter(|p| !p.is_empty())
        .map(unescape)
        .collect::<Vec<_>>();
    parts.try_into().ok()
}

/// Replaces `\\` and `\/` with what they escape.
fn unescape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        match (c, chars.clone().next()) {
            ('\\', Some(next @ ('\\' | '/'))) => {
                out.push(next);
                chars.next();
            }
            _ => out.push(c),
        }
    }
    out
}

/// Finds the leftmost match of `((?:[^\\/]|\\\\|\\/)*)/?` from a position, not empty at the
/// position if it must advance, as Python's `re` does after an empty match.
///
/// Returns the start of the match, the end of its group and its end.
fn find(s: &str, pos: usize, must_advance: bool) -> Option<(usize, usize, usize)> {
    let mut start = pos;
    loop {
        if start > s.len() {
            return None;
        }
        let bytes = s.as_bytes();
        let mut i = start;
        while i < bytes.len() {
            match bytes[i] {
                b'\\' if matches!(bytes.get(i + 1), Some(b'\\' | b'/')) => i += 2,
                b'\\' | b'/' => break,
                _ => i += s[i..].chars().next().map_or(1, char::len_utf8),
            }
        }
        let group_end = i;
        if bytes.get(i) == Some(&b'/') {
            i += 1;
        }
        if i > start || !must_advance || start > pos {
            return Some((start, group_end, i));
        }
        start += s[start..].chars().next().map_or(1, char::len_utf8);
    }
}
