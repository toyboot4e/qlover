//! Key combinations in Plover's notation, as in `{#control(c)}`.
//!
//! A combination lists keys separated by spaces. A key followed by `(…)` is held while the keys
//! inside are pressed, as in `control(shift(a) b)`. Names are X11 keysym names in any case, and
//! `ime_on` and `ime_off` for the keys that switch the input method.

#[cfg(test)]
mod test;

use alloc::{string::String, vec::Vec};

use thiserror::Error;

use crate::key::{Key, Modifiers};

/// Error of [`parse`].
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum KeyComboError {
    /// A key name is not known.
    #[error("unknown key {0:?}")]
    UnknownKey(String),
    /// A key other than a modifier holds other keys, which the output backends cannot press.
    #[error("only modifiers can hold other keys, not {0:?}")]
    HeldKey(String),
    /// Parentheses do not pair up.
    #[error("unbalanced parentheses")]
    Unbalanced,
    /// A character is neither part of a key name, a space nor a parenthesis.
    #[error("invalid character {0:?}")]
    InvalidChar(char),
}

/// Names of the characters of Latin-1 in X11, each list from a code point on.
///
/// They are those of the X11 protocol, appendix A, where a Latin-1 keysym is its code point. A
/// name in any case is that of the lowercase letter.
const LATIN1_NAMES: &[(u8, &str)] = &[
    (
        0x20,
        "space exclam quotedbl numbersign dollar percent ampersand apostrophe parenleft parenright \
         asterisk plus comma minus period slash",
    ),
    (0x3a, "colon semicolon less equal greater question at"),
    (
        0x5b,
        "bracketleft backslash bracketright asciicircum underscore grave",
    ),
    (0x7b, "braceleft bar braceright asciitilde"),
    (
        0xa0,
        "nobreakspace exclamdown cent sterling currency yen brokenbar section diaeresis copyright \
         ordfeminine guillemotleft notsign hyphen registered macron degree plusminus twosuperior \
         threesuperior acute mu paragraph periodcentered cedilla onesuperior masculine \
         guillemotright onequarter onehalf threequarters questiondown",
    ),
    (0xd7, "multiply"),
    (
        0xdf,
        "ssharp agrave aacute acircumflex atilde adiaeresis aring ae ccedilla egrave eacute \
         ecircumflex ediaeresis igrave iacute icircumflex idiaeresis eth ntilde ograve oacute \
         ocircumflex otilde odiaeresis division oslash ugrave uacute ucircumflex udiaeresis yacute \
         thorn ydiaeresis",
    ),
    // Other names of the same characters.
    (0x27, "quoteright"),
    (0x60, "quoteleft"),
    (0xab, "guillemetleft"),
    (0xba, "ordmasculine"),
    (0xbb, "guillemetright"),
    (0xd8, "ooblique"),
    // The keysym of the Clear key stands for this control character.
    (0x0b, "clear"),
];

/// Looks up a character by its lowercase X11 name.
fn named_char(name: &str) -> Option<char> {
    LATIN1_NAMES.iter().find_map(|&(first, names)| {
        let code = (first..=u8::MAX)
            .zip(names.split(' '))
            .find(|&(_, n)| n == name);
        code.map(|(code, _)| char::from(code))
    })
}

/// Looks up the modifier of a name, including Plover's aliases such as `command` and `option`.
fn modifier(name: &str) -> Option<Modifiers> {
    Some(match name {
        "control" | "control_l" | "control_r" => Modifiers::CTRL,
        "shift" | "shift_l" | "shift_r" => Modifiers::SHIFT,
        "alt" | "alt_l" | "alt_r" | "option" => Modifiers::ALT,
        "super" | "super_l" | "super_r" | "command" | "windows" => Modifiers::SUPER,
        _ => return None,
    })
}

/// Looks up the [`Key`] of a lowercase name.
fn key(name: &str) -> Option<Key> {
    Some(match name {
        "backspace" => Key::Backspace,
        "return" => Key::Return,
        "tab" => Key::Tab,
        "escape" => Key::Escape,
        "delete" => Key::Delete,
        "insert" => Key::Insert,
        "home" => Key::Home,
        "end" => Key::End,
        "prior" | "page_up" => Key::PageUp,
        "next" | "page_down" => Key::PageDown,
        "left" => Key::Left,
        "right" => Key::Right,
        "up" => Key::Up,
        "down" => Key::Down,
        "ime_on" => Key::ImeOn,
        "ime_off" => Key::ImeOff,
        _ if let Some(n) = name
            .strip_prefix('f')
            .and_then(|n| n.parse::<u8>().ok())
            .filter(|n| (1..=12).contains(n)) =>
        {
            Key::F(n)
        }
        _ => {
            let mut chars = name.chars();
            match (chars.next(), chars.next()) {
                (Some(c), None) => Key::Char(c),
                _ => Key::Char(named_char(name)?),
            }
        }
    })
}

/// Parses a key combination into the keys to tap with their modifiers.
///
/// # Errors
///
/// Returns a [`KeyComboError`] if a key is unknown, a key other than a modifier holds keys, or
/// the parentheses do not pair up.
pub fn parse(combo: &str) -> Result<Vec<(Key, Modifiers)>, KeyComboError> {
    let mut taps = Vec::new();
    let mut held = Vec::<Modifiers>::new();
    let mut chars = combo.char_indices().peekable();
    while let Some(&(start, c)) = chars.peek() {
        if c.is_whitespace() {
            chars.next();
        } else if c == ')' {
            chars.next();
            held.pop().ok_or(KeyComboError::Unbalanced)?;
        } else if c.is_alphanumeric() || c == '_' {
            let mut end = start;
            while let Some(&(i, c)) = chars.peek() {
                if !(c.is_alphanumeric() || c == '_') {
                    break;
                }
                end = i + c.len_utf8();
                chars.next();
            }
            let name = combo[start..end].to_lowercase();
            while chars.peek().is_some_and(|&(_, c)| c.is_whitespace()) {
                chars.next();
            }
            let holds = chars.peek().is_some_and(|&(_, c)| c == '(');
            let mods = held.iter().fold(Modifiers::empty(), |acc, &m| acc | m);
            if holds {
                chars.next();
                let m = modifier(&name).ok_or_else(|| match key(&name) {
                    Some(_) => KeyComboError::HeldKey(name.clone()),
                    None => KeyComboError::UnknownKey(name.clone()),
                })?;
                held.push(m);
            } else if let Some(k) = key(&name) {
                taps.push((k, mods));
            } else if modifier(&name).is_none() {
                return Err(KeyComboError::UnknownKey(name));
            }
        } else {
            return Err(KeyComboError::InvalidChar(c));
        }
    }
    if held.is_empty() {
        Ok(taps)
    } else {
        Err(KeyComboError::Unbalanced)
    }
}
