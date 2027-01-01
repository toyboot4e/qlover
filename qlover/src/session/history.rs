//! Undo and redo of what the user changes about the dictionaries: their list, their names and their
//! entries, in one order.

use thiserror::Error;

use super::{Change, EntryError, Session, Update};
use crate::config::{ConfigError, DictionaryConfig, DictionarySource};

/// Change that can be undone and done again.
#[derive(Debug, Clone)]
struct Edit {
    /// What the frontend called it.
    message: String,
    /// What it changed.
    of: Edited,
}

/// What an [`Edit`] changed.
#[derive(Debug, Clone)]
enum Edited {
    /// List of the dictionaries.
    List {
        /// Dictionaries before it.
        before: Vec<DictionaryConfig>,
        /// Dictionaries after it.
        after: Vec<DictionaryConfig>,
    },
    /// Name of a dictionary file.
    Name {
        /// Dictionary before it.
        before: DictionarySource,
        /// Dictionary after it.
        after: DictionarySource,
    },
    /// Entry in a dictionary file, whose change the [`Session`] keeps in the same order.
    Entry,
}

/// What undoing or redoing did, for the frontend to follow.
#[derive(Debug)]
pub enum Step {
    /// The list of the dictionaries changed.
    List(Change),
    /// A dictionary has another name, which the engine does not know.
    Name {
        /// Dictionary by the name that it had.
        from: DictionarySource,
        /// Dictionary by the name that it has.
        to: DictionarySource,
    },
    /// An entry changed.
    Entry(Update),
}

/// Why a change is not undone or redone.
#[derive(Debug, Error)]
pub enum HistoryError {
    /// The dictionaries cannot be read, renamed or written.
    #[error(transparent)]
    Config(#[from] Box<ConfigError>),
    /// The entry cannot be written.
    #[error(transparent)]
    Entry(#[from] EntryError),
}

/// Changes of the dictionaries to undo and to do again.
#[derive(Debug, Clone, Default)]
pub struct History {
    /// Changes to undo, the last one last.
    undo: Vec<Edit>,
    /// Undone changes to do again, the last undone one last.
    redo: Vec<Edit>,
}

impl History {
    /// Remembers a change, which leaves nothing to do again.
    fn push(&mut self, message: String, of: Edited) {
        self.redo.clear();
        self.undo.push(Edit { message, of });
    }

    /// Remembers a change of the list of the dictionaries, given what the frontend calls it and the
    /// dictionaries before it.
    ///
    /// One that changed nothing is not remembered.
    pub fn list_changed(
        &mut self,
        session: &Session,
        message: String,
        before: Vec<DictionaryConfig>,
    ) {
        let after = session.dictionaries().to_vec();
        if before != after {
            self.push(message, Edited::List { before, after });
        }
    }

    /// Remembers that a dictionary has another name.
    pub fn renamed(&mut self, message: String, before: DictionarySource, after: DictionarySource) {
        self.push(message, Edited::Name { before, after });
    }

    /// Remembers a change of an entry by the [`Session`].
    pub fn entry_changed(&mut self, message: String) {
        self.push(message, Edited::Entry);
    }

    /// Forgets what cannot be undone or redone after an [`Update`] that was read from files.
    pub fn follow(&mut self, session: &Session, update: &Update) {
        if matches!(update, Update::System(_)) {
            *self = Self::default();
        }
        // A session that was read again no longer has them.
        if !session.can_undo_entry() && !session.can_redo_entry() {
            let is_kept = |edit: &Edit| !matches!(edit.of, Edited::Entry);
            self.undo.retain(is_kept);
            self.redo.retain(is_kept);
        }
    }

    /// Returns what the frontend called the change that is undone next, or done again next, if any
    /// can be.
    ///
    /// A change of the list of the dictionaries cannot once something else changed them, such as
    /// another profile.
    pub fn next(&self, session: &Session, redo: bool) -> Option<&str> {
        let edits = if redo { &self.redo } else { &self.undo };
        let edit = edits.last()?;
        let can = match &edit.of {
            Edited::List { before, after } => {
                let expected = if redo { before } else { after };
                expected == session.dictionaries()
            }
            Edited::Name { before, after } => {
                let expected = if redo { before } else { after };
                let mut dictionaries = session.dictionaries().iter();
                dictionaries.any(|d| d.source == *expected)
            }
            Edited::Entry if redo => session.can_redo_entry(),
            Edited::Entry => session.can_undo_entry(),
        };
        can.then_some(&edit.message)
    }

    /// Undoes the last change, or does the last undone one again, if it [can](Self::next).
    ///
    /// Returns a message for the user with what it did, or with why it failed. A change that failed
    /// can be tried again.
    pub fn step(
        &mut self,
        session: &mut Session,
        redo: bool,
    ) -> Option<(String, Result<Step, HistoryError>)> {
        self.next(session, redo)?;
        let (from, what) = if redo {
            (&mut self.redo, "redone")
        } else {
            (&mut self.undo, "undone")
        };
        let edit = from.pop()?;
        let result = edit.of.step(session, redo);
        let is_done = result.is_ok();
        let message = if is_done {
            format!("{what}: {}", edit.message)
        } else {
            format!("not {what}: {}", edit.message)
        };
        let to = if redo == is_done {
            &mut self.undo
        } else {
            &mut self.redo
        };
        to.push(edit);
        Some((message, result))
    }
}

impl Edited {
    /// Takes back the change, or does it again.
    fn step(&self, session: &mut Session, redo: bool) -> Result<Step, HistoryError> {
        Ok(match self {
            Self::List { before, after } => {
                let target = if redo { after } else { before };
                Step::List(session.set_dictionaries(target.clone()).map_err(Box::new)?)
            }
            Self::Name { before, after } => {
                let (from, to) = if redo {
                    (before, after)
                } else {
                    (after, before)
                };
                let name = match to {
                    DictionarySource::File(path) => path.file_name().unwrap_or_default(),
                    _ => "".as_ref(),
                };
                let to = session
                    .rename_dictionary(from, &name.to_string_lossy())
                    .map_err(Box::new)?;
                Step::Name {
                    from: from.clone(),
                    to,
                }
            }
            Self::Entry if redo => Step::Entry(session.redo_entry()?.1),
            Self::Entry => Step::Entry(session.undo_entry()?.1),
        })
    }
}
