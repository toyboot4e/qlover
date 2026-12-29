//! Spelling of words with suffixes, as in `artistic` with `ly` making `artistically`, by the
//! orthography rules of a system.
//!
//! Each rule is a pattern over `<word> ^ <suffix>` with a replacement. With a word list, the most
//! common word that the rules spell wins. Without one, or if they spell none, the first rule that
//! matches wins.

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

/// How good a spelling is, best first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Merit {
    /// In the word list, with its rank.
    Listed(u32),
    /// Spelled by a rule.
    Rule,
    /// The word and the suffix as they are.
    Joined,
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

    /// Adds a suffix to a word.
    ///
    /// Only the suffix up to its first space joins the word, and the rest follows.
    pub fn add_suffix(&self, word: &str, suffix: &str) -> String {
        let end = suffix.find(' ').unwrap_or(suffix.len());
        let (suffix, rest) = suffix.split_at(end);

        let listed = |spelling: &str| self.words.get(spelling).copied().map(Merit::Listed);
        let joined = format!("{word}{suffix}");
        let aliased = self
            .aliases
            .get(suffix)
            .into_iter()
            .flat_map(|alias| self.spellings(word, alias))
            .filter_map(|s| Some((listed(&s)?, s)));
        let ruled = self
            .spellings(word, suffix)
            .map(|s| (listed(&s).unwrap_or(Merit::Rule), s));

        // The first of equal merit wins. There is always one, as `joined` is among them.
        let best = aliased
            .chain([(listed(&joined).unwrap_or(Merit::Joined), joined)])
            .chain(ruled)
            .min_by_key(|&(merit, _)| merit)
            .map(|(_, spelling)| spelling);
        best.unwrap_or_default() + rest
    }

    /// Returns how each rule that matches spells a word with a suffix, in the order of the rules.
    fn spellings(&self, word: &str, suffix: &str) -> impl Iterator<Item = String> {
        let joined = format!("{word} ^ {suffix}");
        self.rules.iter().filter_map(move |(pattern, replacement)| {
            let mut spelling = String::new();
            pattern
                .captures(&joined)?
                .expand(replacement, &mut spelling);
            Some(spelling)
        })
    }
}
