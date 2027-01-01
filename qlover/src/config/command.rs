//! Settings written in a `{PLOVER:set_config:…}` command.

#[cfg(test)]
mod test;

use std::iter::Peekable;

use serde::Deserialize;
use thiserror::Error;
use toml::{Table, Value};

use crate::{
    config::{Profile, Setting},
    input::Machine,
};

/// Error of [`Setting::from_command`].
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum CommandError {
    /// The text is not `'option':value` pairs, with what was expected.
    #[error("expected {0}")]
    Syntax(&'static str),
    /// An option is unknown or does not take the value, with the reason.
    #[error("{name}: {reason}")]
    Invalid {
        /// Option as written.
        name: String,
        /// Why it is not valid.
        reason: String,
    },
}

/// Characters of a command that are yet to be read.
type Chars<'a> = Peekable<std::str::Chars<'a>>;

impl Setting {
    /// Reads the settings of a `{PLOVER:set_config:…}` command, whose argument is the inside of a
    /// Python dictionary, such as `'start_attached':True,'undo_levels':10`.
    ///
    /// An option is Plover's, with its values, or a setting as the configuration file has it.
    ///
    /// # Errors
    ///
    /// Returns a [`CommandError`] if any of them is not valid.
    pub fn from_command(text: &str) -> Result<Vec<Self>, CommandError> {
        parse_pairs(text)?
            .into_iter()
            .map(|(name, value)| Self::from_option(&name, value))
            .collect()
    }

    /// Reads one option of a command.
    fn from_option(name: &str, value: Value) -> Result<Self, CommandError> {
        let (key, value) = from_plover(name, value);
        let invalid = |reason: String| CommandError::Invalid {
            name: name.to_owned(),
            reason,
        };
        let table = Table::from_iter([(key.to_owned(), value)]);
        let profile = Profile::deserialize(Value::Table(table))
            .map_err(|e| invalid(e.message().to_owned()))?;
        if key == "keyboard_layout" {
            return Ok(Self::KeyboardLayout(profile.keyboard_layout));
        }
        if key == "unicode_input" {
            return Ok(Self::UnicodeInput(profile.unicode_input));
        }
        let setting = profile.settings().into_iter().find(|s| s.key() == key);
        setting.ok_or_else(|| invalid("not a setting that a command changes".to_owned()))
    }
}

/// Returns an option of Plover as the configuration file has it, or any other one as it is.
fn from_plover(name: &str, value: Value) -> (&str, Value) {
    let value_of = |text: &str| -> Option<Value> {
        match (name, text) {
            ("space_placement", "Before Output") => Some("before".into()),
            ("space_placement", "After Output") => Some("after".into()),
            // Every other machine is read whether or not the keyboard is.
            ("machine_type", _) => {
                let mut machines = Machine::ALL.into_iter();
                let machine = machines.find(|m| m.label().eq_ignore_ascii_case(text))?;
                Some((machine == Machine::Keyboard).into())
            }
            _ => None,
        }
    };
    let value = value.as_str().and_then(value_of).unwrap_or(value);
    let key = match name {
        "time_between_key_presses" => "key_delay_ms",
        "enable_stroke_logging" => "log_strokes",
        "enable_translation_logging" => "log_translations",
        "machine_type" => "keyboard",
        "system_name" => "system",
        name => name,
    };
    (key, value)
}

/// Skips white space and returns whether a character follows, taking it if so.
fn take(chars: &mut Chars<'_>, c: char) -> bool {
    skip_space(chars);
    chars.next_if_eq(&c).is_some()
}

/// Skips white space.
fn skip_space(chars: &mut Chars<'_>) {
    while chars.next_if(|c| c.is_whitespace()).is_some() {}
}

/// Parses the pairs of a Python dictionary of strings to strings, integers and booleans.
fn parse_pairs(text: &str) -> Result<Vec<(String, Value)>, CommandError> {
    let mut chars = text.chars().peekable();
    let mut pairs = Vec::new();
    loop {
        skip_space(&mut chars);
        if chars.peek().is_none() {
            break;
        }
        let Value::String(name) = parse_value(&mut chars)? else {
            return Err(CommandError::Syntax("the name of an option in quotes"));
        };
        if !take(&mut chars, ':') {
            return Err(CommandError::Syntax("a colon after the name of an option"));
        }
        pairs.push((name, parse_value(&mut chars)?));
        if !take(&mut chars, ',') {
            skip_space(&mut chars);
            if chars.peek().is_some() {
                return Err(CommandError::Syntax("a comma between options"));
            }
        }
    }
    if pairs.is_empty() {
        return Err(CommandError::Syntax("an option, as in 'undo_levels':10"));
    }
    Ok(pairs)
}

/// Parses a Python string, integer or boolean.
fn parse_value(chars: &mut Chars<'_>) -> Result<Value, CommandError> {
    skip_space(chars);
    if let Some(quote) = chars.next_if(|c| matches!(c, '\'' | '"')) {
        return parse_string(chars, quote).map(Value::String);
    }
    let mut word = String::new();
    while let Some(c) = chars.next_if(|c| c.is_alphanumeric() || matches!(c, '-' | '+' | '_')) {
        word.push(c);
    }
    match word.as_str() {
        "True" => Ok(true.into()),
        "False" => Ok(false.into()),
        word => word
            .parse::<i64>()
            .map(Value::Integer)
            .map_err(|_| CommandError::Syntax("a quoted text, a whole number, True or False")),
    }
}

/// Parses the rest of a Python string up to its closing quote.
fn parse_string(chars: &mut Chars<'_>, quote: char) -> Result<String, CommandError> {
    let mut text = String::new();
    loop {
        match chars.next() {
            None => return Err(CommandError::Syntax("a closing quote")),
            Some(c) if c == quote => return Ok(text),
            Some('\\') => match chars.next() {
                Some(c @ ('\\' | '\'' | '"')) => text.push(c),
                Some('n') => text.push('\n'),
                Some('t') => text.push('\t'),
                Some(c) => text.extend(['\\', c]),
                None => {}
            },
            Some(c) => text.push(c),
        }
    }
}
