//! Orthography rules of a system, compiled from its file.

#[cfg(test)]
mod test;

use qlover_core::spelling::Spelling;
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
    pub(crate) rules: Vec<(Regex, String)>,
    /// Suffixes also tried as another suffix, as `able` as `ible`.
    pub(crate) aliases: FxHashMap<String, String>,
    /// Rank of each word of the word list, lower for more common words.
    pub(crate) words: FxHashMap<String, u32>,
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
                // Rules match from the start, but need not reach the end.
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
}

impl Spelling for Orthography {
    fn rank(&self, word: &str) -> Option<u32> {
        self.words.get(word).copied()
    }

    fn alias(&self, suffix: &str) -> Option<&str> {
        self.aliases.get(suffix).map(String::as_str)
    }

    fn spellings(&self, word: &str, suffix: &str) -> Vec<String> {
        let joined = format!("{word} ^ {suffix}");
        let spelled = self.rules.iter().filter_map(|(pattern, replacement)| {
            let mut spelling = String::new();
            pattern
                .captures(&joined)?
                .expand(replacement, &mut spelling);
            Some(spelling)
        });
        spelled.collect()
    }

    fn matches(&self, pattern: &str, text: &str) -> bool {
        Regex::new(&format!("^(?:{pattern})"))
            .inspect_err(|e| log::warn!("invalid pattern of a conditional: {e}"))
            .is_ok_and(|pattern| pattern.is_match(text))
    }
}
