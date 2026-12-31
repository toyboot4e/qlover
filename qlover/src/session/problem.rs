//! What a frontend tells of dictionaries and a system that could not be read in full.

use std::io;

use super::Session;
use crate::config::{ConfigError, DictionarySource};

/// What is wrong with a dictionary, for its row in a list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DictionaryProblem {
    /// What the row tells.
    pub text: String,
    /// What it tells where there is little room.
    pub short: String,
    /// Reason.
    pub why: String,
    /// Whether nothing of the dictionary is in use.
    pub is_whole: bool,
}

/// Returns in short how something could not be read.
fn status(e: &ConfigError) -> &'static str {
    match e {
        ConfigError::Read { source, .. } if source.kind() == io::ErrorKind::NotFound => "not found",
        ConfigError::UnknownDictionary(_) | ConfigError::UnknownSystem { .. } => "not found",
        _ => "not loaded",
    }
}

impl Session {
    /// Returns what the row of a dictionary tells if not all of it could be read.
    pub fn dictionary_problem(&self, source: &DictionarySource) -> Option<DictionaryProblem> {
        if let Some(e) = self.dictionary_error(source) {
            let status = status(e);
            return Some(DictionaryProblem {
                text: status.to_owned(),
                short: status.to_owned(),
                why: e.describe(),
                is_whole: true,
            });
        }
        let skipped = self.skipped_entries(source)?;
        let (count, total, example) = (skipped.count, skipped.total, &skipped.example);
        let system = self.system_name();
        let is_whole = count == total;
        Some(DictionaryProblem {
            text: if is_whole {
                format!("all {total} skipped")
            } else {
                format!("{count} of {total} skipped")
            },
            short: format!("{count} skipped"),
            why: if is_whole {
                format!(
                    "No entry fits the keys of {system}, such as {example}. The dictionary may be for another system."
                )
            } else {
                format!(
                    "Entries that do not fit the keys of {system} are left out, such as {example}"
                )
            },
            is_whole,
        })
    }

    /// Returns what the name of the system in use tells if it could not be read, and why.
    pub fn system_problem(&self) -> Option<(&'static str, String)> {
        self.system_error().map(|e| (status(e), e.describe()))
    }
}
