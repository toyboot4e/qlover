//! Commands of dictionary text, such as `{^ing}`.

#[cfg(test)]
mod test;

use alloc::string::String;

use crate::formatting::{conditional, paper::TextCase, words::WordCase};

/// Change of the modes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ModeChange<'a> {
    /// Sets the case of all text.
    Case(Option<TextCase>),
    /// Sets the text written for a space.
    Space(&'a str),
    /// Joins capitalized words, as in `camelCase`.
    Camel,
    /// Ends all modes.
    Reset,
    /// Changes nothing, for a mode that is not known.
    Unknown,
}

/// Piece of dictionary text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Command<'a> {
    /// Writes a word.
    Write(&'a str),
    /// Writes text attached to its neighbors, respelling the word that it is a suffix of.
    Affix {
        /// Text to write.
        text: &'a str,
        /// Whether it attaches to the text before it.
        before: bool,
        /// Whether the text after it attaches to it.
        after: bool,
    },
    /// Writes text such as a quotation mark, which leaves capitalization to the next word.
    Opening {
        /// Text to write.
        text: &'a str,
        /// Whether it attaches to the text before it.
        before: bool,
        /// Whether the text after it attaches to it.
        after: bool,
    },
    /// Writes a punctuation mark.
    Punctuate {
        /// Mark to write.
        mark: &'a str,
        /// Whether the next word starts a sentence.
        ends_sentence: bool,
    },
    /// Writes text attached to glued neighbors.
    Glue(&'a str),
    /// Writes text attached to glued neighbors, with a delimiter between.
    Stitch {
        /// Text to write.
        text: &'a str,
        /// Text between it and glued text before it.
        delimiter: &'a str,
    },
    /// Puts a delimiter between the letters of the last words.
    StitchLast {
        /// Number of words.
        count: usize,
        /// Text between the letters.
        delimiter: &'a str,
    },
    /// Erases characters, and attaches the next text to those before them.
    Erase(usize),
    /// Changes the case of the next word.
    NextCase(WordCase),
    /// Changes the case of the last word.
    LastCase(WordCase),
    /// Writes the last word as an amount, for each `c` of a format.
    Currency(&'a str),
    /// Changes the modes.
    Mode(ModeChange<'a>),
    /// Finishes the last word.
    EndWord,
    /// Presses a key combination.
    Press(&'a str),
    /// Does a named action, as `{@name}`.
    Act(&'a str),
    /// Runs a command of the engine.
    Run(&'a str),
    /// Writes one of two texts by whether the text after them matches a pattern.
    Choose([String; 3]),
    /// Starts a new word without writing, for a command that is not known.
    Unknown,
}

impl<'a> Command<'a> {
    /// Parses the inside of `{…}`.
    pub(super) fn parse(inside: &'a str) -> Self {
        if let Some((name, arg)) = named(inside) {
            return Self::from_name(name, arg);
        }
        if let Some(command) = strip_label(inside, "plover:") {
            return Self::Run(command);
        }
        if let Some(mode) = strip_label(inside, "mode:") {
            return Self::from_name("mode", mode);
        }
        let (case, make): (_, fn(WordCase) -> Self) = match inside.strip_prefix('*') {
            Some(case) => (case, Self::LastCase),
            None => (inside, Self::NextCase),
        };
        match case {
            "-|" => return make(WordCase::Capital),
            ">" => return make(WordCase::Uncapital),
            "<" => return make(WordCase::Shout),
            _ => {}
        }
        if let Some(format) = inside.strip_prefix("*(").and_then(|f| f.strip_suffix(')')) {
            return Self::Currency(format);
        }
        let mut chars = inside.chars();
        let first = chars.next();
        let rest = chars.as_str();
        match (first, rest) {
            (Some('.' | '!' | '?'), "") => Self::from_name("stop", inside),
            (Some(',' | ':' | ';'), "") => Self::from_name("comma", inside),
            (Some('$'), "") => Self::EndWord,
            (Some('#'), _) => Self::Press(rest),
            (Some('@'), _) => Self::Act(rest.trim()),
            (Some('='), _) => Self::choose(rest),
            (Some('&'), _) => Self::Glue(rest),
            _ if inside.starts_with("~|") || inside.starts_with("^~|") => Self::opening(inside),
            _ if inside.starts_with('^') || inside.ends_with('^') => Self::affix(inside),
            _ => Self::Unknown,
        }
    }

    /// Returns the texts that it may write, or empty ones, whatever the modes and the text before
    /// it.
    pub(super) fn texts(&self) -> [&str; 2] {
        match self {
            Self::Write(text)
            | Self::Affix { text, .. }
            | Self::Opening { text, .. }
            | Self::Punctuate { mark: text, .. }
            | Self::Glue(text)
            | Self::StitchLast {
                delimiter: text, ..
            }
            | Self::Currency(text)
            | Self::Mode(ModeChange::Space(text)) => [text, ""],
            Self::Stitch { text, delimiter } => [text, delimiter],
            Self::Choose([_, matching, otherwise]) => [matching, otherwise],
            Self::Erase(_)
            | Self::NextCase(_)
            | Self::LastCase(_)
            | Self::Mode(_)
            | Self::EndWord
            | Self::Press(_)
            | Self::Act(_)
            | Self::Run(_)
            | Self::Unknown => ["", ""],
        }
    }

    /// Parses the argument of a command by its name, as in `{:name:argument}`.
    fn from_name(name: &str, arg: &'a str) -> Self {
        let case = |make: fn(WordCase) -> Self| WordCase::from_name(arg).map(make);
        let (first, delimiter) = {
            let mut args = arg.split(':');
            let first = args.next().unwrap_or_default();
            (first, args.next().unwrap_or("-"))
        };
        let command = match name {
            "attach" => Some(Self::affix(arg)),
            "carry_capitalize" => Some(Self::opening(arg)),
            "case" => case(Self::NextCase),
            "retro_case" => case(Self::LastCase),
            "comma" | "stop" => Some(Self::Punctuate {
                mark: arg,
                ends_sentence: name == "stop",
            }),
            "command" => Some(Self::Run(arg)),
            "erase" => arg.parse().ok().map(Self::Erase),
            "glue" => Some(Self::Glue(arg)),
            "key_combo" => Some(Self::Press(arg)),
            "mode" => Some(Self::Mode(ModeChange::parse(arg))),
            "retro_currency" => Some(Self::Currency(arg)),
            "stitch" => Some(Self::Stitch {
                text: first,
                delimiter,
            }),
            "stitch_last_word" => Some(Self::StitchLast {
                count: first.parse().unwrap_or(1),
                delimiter,
            }),
            "word_end" => Some(Self::EndWord),
            _ => None,
        };
        command.unwrap_or_else(|| {
            log::warn!("unknown command {{:{name}:{arg}}}");
            Self::Unknown
        })
    }

    /// Parses text with a `^` at each end that attaches.
    ///
    /// Text without any attaches at both.
    fn affix(arg: &'a str) -> Self {
        let (before, after) = (arg.starts_with('^'), arg.ends_with('^'));
        let text = arg.strip_prefix('^').unwrap_or(arg);
        Self::Affix {
            text: text.strip_suffix('^').unwrap_or(text),
            before: before || !after,
            after: after || !before,
        }
    }

    /// Parses text after `~|`, with a `^` at each end that attaches.
    fn opening(arg: &'a str) -> Self {
        let inner = arg.strip_prefix('^').unwrap_or(arg);
        let inner = inner.strip_prefix("~|").unwrap_or(inner);
        let text = inner.strip_suffix('^');
        Self::Opening {
            text: text.unwrap_or(inner),
            before: arg.starts_with('^'),
            after: text.is_some(),
        }
    }

    /// Parses a pattern and two texts.
    fn choose(arg: &str) -> Self {
        conditional::split(arg).map_or_else(
            || {
                log::warn!("invalid conditional {{={arg}}}");
                Self::Unknown
            },
            Self::Choose,
        )
    }
}

impl<'a> ModeChange<'a> {
    /// Parses the argument of `{MODE:…}`.
    fn parse(arg: &'a str) -> Self {
        if let Some(space) = strip_label(arg, "set_space:") {
            return Self::Space(space);
        }
        match arg.to_lowercase().as_str() {
            "caps" => Self::Case(Some(TextCase::Upper)),
            "lower" => Self::Case(Some(TextCase::Lower)),
            "title" => Self::Case(Some(TextCase::Title)),
            "reset_case" => Self::Case(None),
            "snake" => Self::Space("_"),
            "set_space" => Self::Space(""),
            "reset_space" => Self::Space(" "),
            "camel" => Self::Camel,
            "reset" => Self::Reset,
            _ => {
                log::warn!("unknown mode {arg:?}");
                Self::Unknown
            }
        }
    }
}

/// Splits `:name:argument` or `:name`, or returns `None` without a name.
fn named(inside: &str) -> Option<(&str, &str)> {
    let rest = inside.strip_prefix(':')?;
    let (name, arg) = rest.split_once(':').unwrap_or((rest, ""));
    (!name.is_empty()).then_some((name, arg))
}

/// Strips a label of ASCII characters in any case from the start.
fn strip_label<'a>(s: &'a str, label: &str) -> Option<&'a str> {
    let (head, rest) = s.split_at_checked(label.len())?;
    head.eq_ignore_ascii_case(label).then_some(rest)
}
