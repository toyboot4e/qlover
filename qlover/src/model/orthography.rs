//! Spelling of words with suffixes, as in `artistic` with `ly` making `artistically`, by the
//! orthography rules of a system, following Plover.
//!
//! Each rule is a pattern over `<word> ^ <suffix>` with a replacement. With a word list, Plover
//! keeps the candidates of the rules that are words, preferring the most common one. Without
//! one, the first rule that matches wins.

#[cfg(test)]
mod test;

use regex::{Regex, RegexBuilder};
use rustc_hash::FxHashMap;
use thiserror::Error;

/// Error of building an [`Orthography`].
#[derive(Debug, Error)]
pub enum OrthographyError {
    /// A rule pattern is not a valid regular expression.
    #[error("invalid orthography rule {pattern:?}")]
    Rule {
        /// Pattern of the rule.
        pattern: String,
        /// Error of the regular expression.
        #[source]
        source: regex::Error,
    },
    /// A word list line is not a word and a number.
    #[error("invalid word list entry {0:?}")]
    WordList(String),
}

/// Orthography rules of a system, with an optional word list.
#[derive(Debug, Clone, Default)]
pub struct Orthography {
    /// Patterns, matched from the start in any case, and their replacements, in order.
    rules: Vec<(Regex, String)>,
    /// Suffixes also tried as another suffix, as `able` as `ible`.
    aliases: FxHashMap<String, String>,
    /// Rank of each word of the word list, lower for more common words.
    words: FxHashMap<String, u32>,
}

impl Orthography {
    /// Compiles rules, written with `${1}` for the groups of the pattern, and aliases.
    ///
    /// # Errors
    ///
    /// Returns [`OrthographyError::Rule`] if a pattern does not compile.
    pub fn new(
        rules: &[(String, String)],
        aliases: FxHashMap<String, String>,
    ) -> Result<Self, OrthographyError> {
        let rules = rules
            .iter()
            .map(|(pattern, replacement)| {
                // Python's `re.match` anchors at the start only.
                let regex = RegexBuilder::new(&format!("^(?:{pattern})"))
                    .case_insensitive(true)
                    .build()
                    .map_err(|source| OrthographyError::Rule {
                        pattern: pattern.clone(),
                        source,
                    })?;
                Ok((regex, replacement.clone()))
            })
            .collect::<Result<_, _>>()?;
        Ok(Self {
            rules,
            aliases,
            words: FxHashMap::default(),
        })
    }

    /// Reads a word list of whitespace-separated words and ranks, as Plover's
    /// `american_english_words.txt`.
    ///
    /// # Errors
    ///
    /// Returns [`OrthographyError::WordList`] if a word has no rank or appears twice.
    pub fn with_words(mut self, text: &str) -> Result<Self, OrthographyError> {
        let mut fields = text.split_whitespace();
        let mut words = FxHashMap::default();
        while let Some(word) = fields.next() {
            let rank = fields
                .next()
                .and_then(|r| r.parse().ok())
                .ok_or_else(|| OrthographyError::WordList(word.to_owned()))?;
            if words.insert(word.to_owned(), rank).is_some() {
                return Err(OrthographyError::WordList(word.to_owned()));
            }
        }
        self.words = words;
        Ok(self)
    }

    /// Returns whether a word list is loaded.
    pub fn has_words(&self) -> bool {
        !self.words.is_empty()
    }

    /// Adds a suffix to a word, as Plover does.
    ///
    /// Only the suffix up to its first space joins the word, and the rest follows.
    pub fn add_suffix(&self, word: &str, suffix: &str) -> String {
        match suffix.split_once(' ') {
            Some((suffix, rest)) => format!("{} {rest}", self.join(word, suffix)),
            None => self.join(word, suffix),
        }
    }

    /// Joins a word and a suffix without spaces.
    fn join(&self, word: &str, suffix: &str) -> String {
        let simple = format!("{word}{suffix}");
        let mut candidates = Vec::new();
        if let Some(alias) = self.aliases.get(suffix) {
            candidates.extend(
                self.candidates(word, alias)
                    .filter(|c| self.words.contains_key(c)),
            );
        }
        if self.words.contains_key(&simple) {
            candidates.push(simple.clone());
        }
        candidates.extend(
            self.candidates(word, suffix)
                .filter(|c| self.words.contains_key(c)),
        );
        // Stable, so that equal ranks keep the order of the rules.
        if let Some(best) = candidates.into_iter().min_by_key(|c| self.words[c]) {
            return best;
        }
        self.candidates(word, suffix).next().unwrap_or(simple)
    }

    /// Returns the replacements of the rules that match a word and a suffix, in order.
    fn candidates(&self, word: &str, suffix: &str) -> impl Iterator<Item = String> + '_ {
        let subject = format!("{word} ^ {suffix}");
        self.rules
            .iter()
            .filter_map(move |(regex, replacement)| {
                let caps = regex.captures(&subject)?;
                let mut expanded = String::new();
                caps.expand(replacement, &mut expanded);
                Some(expanded)
            })
            .collect::<Vec<_>>()
            .into_iter()
    }
}
