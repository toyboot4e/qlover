//! Spelling of words with suffixes, as in `artistic` with `ly` making `artistically`.
//!
//! Each rule is a pattern over `<word> ^ <suffix>` with a replacement. With a word list, the most
//! common word that the rules spell wins. Without one, or if they spell none, the first rule that
//! matches wins.

use alloc::{format, string::String, vec::Vec};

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

/// Patterns of a system: its orthography rules, and those that dictionary texts have.
pub trait Spelling {
    /// Returns the rank of a word in the word list, lower for more common words.
    fn rank(&self, word: &str) -> Option<u32>;

    /// Returns the suffix that a suffix is also tried as, as `able` as `ible`.
    fn alias(&self, suffix: &str) -> Option<&str>;

    /// Returns how each rule that matches spells a word with a suffix, in the order of the rules.
    fn spellings(&self, word: &str, suffix: &str) -> Vec<String>;

    /// Returns whether the start of a text matches the pattern of a conditional, which an invalid
    /// pattern does not.
    fn matches(&self, pattern: &str, text: &str) -> bool;

    /// Adds a suffix to a word.
    ///
    /// Only the suffix up to its first space joins the word, and the rest follows.
    fn add_suffix(&self, word: &str, suffix: &str) -> String {
        let end = suffix.find(' ').unwrap_or(suffix.len());
        let (suffix, rest) = suffix.split_at(end);

        let listed = |spelling: &str| self.rank(spelling).map(Merit::Listed);
        let joined = format!("{word}{suffix}");
        let aliased = self
            .alias(suffix)
            .into_iter()
            .flat_map(|alias| self.spellings(word, alias))
            .filter_map(|s| Some((listed(&s)?, s)));
        let ruled = self
            .spellings(word, suffix)
            .into_iter()
            .map(|s| (listed(&s).unwrap_or(Merit::Rule), s));

        // The first of equal merit wins. There is always one, as `joined` is among them.
        let best = aliased
            .chain([(listed(&joined).unwrap_or(Merit::Joined), joined)])
            .chain(ruled)
            .min_by_key(|&(merit, _)| merit)
            .map(|(_, spelling)| spelling);
        best.unwrap_or_default() + rest
    }
}
