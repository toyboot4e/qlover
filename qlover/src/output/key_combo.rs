//! Key combinations in Plover's notation, as in `{#control(c)}`.
//!
//! A combination lists keys separated by spaces. A key followed by `(…)` is held while the keys
//! inside are pressed, as in `control(shift(a) b)`. Names are X11 keysym names in any case.

#[cfg(test)]
mod test;

use thiserror::Error;

use crate::output::{Key, Modifiers};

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

/// Characters of the X11 keysym names that Plover knows, from `KEYNAME_TO_CHAR` of Plover.
const KEYSYM_CHARS: &[(&str, char)] = &[
    ("aacute", '\u{e1}'),
    ("acircumflex", '\u{e2}'),
    ("acute", '\u{b4}'),
    ("adiaeresis", '\u{e4}'),
    ("ae", '\u{e6}'),
    ("agrave", '\u{e0}'),
    ("ampersand", '&'),
    ("apostrophe", '\u{27}'),
    ("aring", '\u{e5}'),
    ("asciicircum", '^'),
    ("asciitilde", '~'),
    ("asterisk", '*'),
    ("at", '@'),
    ("atilde", '\u{e3}'),
    ("backslash", '\u{5c}'),
    ("bar", '|'),
    ("braceleft", '{'),
    ("braceright", '}'),
    ("bracketleft", '['),
    ("bracketright", ']'),
    ("brokenbar", '\u{a6}'),
    ("ccedilla", '\u{e7}'),
    ("cedilla", '\u{b8}'),
    ("cent", '\u{a2}'),
    ("clear", '\u{b}'),
    ("colon", ':'),
    ("comma", ','),
    ("copyright", '\u{a9}'),
    ("currency", '\u{a4}'),
    ("degree", '\u{b0}'),
    ("diaeresis", '\u{a8}'),
    ("division", '\u{f7}'),
    ("dollar", '$'),
    ("eacute", '\u{e9}'),
    ("ecircumflex", '\u{ea}'),
    ("ediaeresis", '\u{eb}'),
    ("egrave", '\u{e8}'),
    ("equal", '='),
    ("eth", '\u{f0}'),
    ("exclam", '!'),
    ("exclamdown", '\u{a1}'),
    ("grave", '`'),
    ("greater", '>'),
    ("guillemotleft", '\u{ab}'),
    ("guillemotright", '\u{bb}'),
    ("hyphen", '\u{ad}'),
    ("iacute", '\u{ed}'),
    ("icircumflex", '\u{ee}'),
    ("idiaeresis", '\u{ef}'),
    ("igrave", '\u{ec}'),
    ("less", '<'),
    ("macron", '\u{af}'),
    ("masculine", '\u{ba}'),
    ("minus", '-'),
    ("mu", '\u{b5}'),
    ("multiply", '\u{d7}'),
    ("nobreakspace", '\u{a0}'),
    ("notsign", '\u{ac}'),
    ("ntilde", '\u{f1}'),
    ("numbersign", '#'),
    ("oacute", '\u{f3}'),
    ("ocircumflex", '\u{f4}'),
    ("odiaeresis", '\u{f6}'),
    ("ograve", '\u{f2}'),
    ("onehalf", '\u{bd}'),
    ("onequarter", '\u{bc}'),
    ("onesuperior", '\u{b9}'),
    ("ooblique", '\u{d8}'),
    ("ordfeminine", '\u{aa}'),
    ("oslash", '\u{f8}'),
    ("otilde", '\u{f5}'),
    ("paragraph", '\u{b6}'),
    ("parenleft", '('),
    ("parenright", ')'),
    ("percent", '%'),
    ("period", '.'),
    ("periodcentered", '\u{b7}'),
    ("plus", '+'),
    ("plusminus", '\u{b1}'),
    ("question", '?'),
    ("questiondown", '\u{bf}'),
    ("quotedbl", '"'),
    ("quoteleft", '`'),
    ("quoteright", '\u{27}'),
    ("registered", '\u{ae}'),
    ("return", '\u{d}'),
    ("section", '\u{a7}'),
    ("semicolon", ';'),
    ("slash", '/'),
    ("space", ' '),
    ("ssharp", '\u{df}'),
    ("sterling", '\u{a3}'),
    ("tab", '\u{9}'),
    ("thorn", '\u{fe}'),
    ("threequarters", '\u{be}'),
    ("threesuperior", '\u{b3}'),
    ("twosuperior", '\u{b2}'),
    ("uacute", '\u{fa}'),
    ("ucircumflex", '\u{fb}'),
    ("udiaeresis", '\u{fc}'),
    ("ugrave", '\u{f9}'),
    ("underscore", '_'),
    ("yacute", '\u{fd}'),
    ("ydiaeresis", '\u{ff}'),
    ("yen", '\u{a5}'),
];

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
                _ => KEYSYM_CHARS
                    .iter()
                    .find_map(|&(n, c)| (n == name).then_some(Key::Char(c)))?,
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
