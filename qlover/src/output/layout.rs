//! Keyboard layouts by their XKB names, for the backend that types by the keys of one.

#[cfg(test)]
mod test;

use rustc_hash::FxHashSet;

use super::{Key, char_key};

/// Characters that the keys of a layout type.
#[derive(Debug, Clone)]
pub struct LayoutChars {
    /// Whether each ASCII character is among them, as most text has no others.
    ascii: [bool; 128],
    /// Characters that are not ASCII.
    others: FxHashSet<char>,
}

impl LayoutChars {
    /// Creates [`LayoutChars`] of the characters that have a key, besides those such as a line
    /// break that [`char_key`] has a key of its own for.
    pub fn new(chars: impl IntoIterator<Item = char>) -> Self {
        let mut ascii = [false; 128];
        for (c, has_key) in ('\0'..).zip(&mut ascii) {
            *has_key = !matches!(char_key(c), Key::Char(_));
        }
        let mut others = FxHashSet::default();
        for c in chars {
            match ascii.get_mut(c as usize) {
                Some(has_key) => *has_key = true,
                None => {
                    others.insert(c);
                }
            }
        }
        Self { ascii, others }
    }

    /// Returns whether a key types a character.
    pub fn contains(&self, c: char) -> bool {
        let ascii = self.ascii.get(c as usize).copied();
        ascii.unwrap_or_else(|| self.others.contains(&c))
    }
}

/// Splits a layout as `de(neo)` into the names of the layout and its variant, which is empty
/// without one.
///
/// Returns `None` for what cannot name a layout.
#[cfg_attr(
    not(all(target_os = "linux", feature = "uinput")),
    allow(dead_code, reason = "only the uinput backend types by a layout")
)]
pub(super) fn split(name: &str) -> Option<(&str, &str)> {
    let is_name = |s: &str| {
        let mut chars = s.chars();
        !s.is_empty() && chars.all(|c| c.is_ascii_alphanumeric() || "_-+.".contains(c))
    };
    let (layout, variant) = match name.strip_suffix(')') {
        Some(name) => name.split_once('(').filter(|(_, v)| is_name(v))?,
        None => (name, ""),
    };
    is_name(layout).then_some((layout, variant))
}

/// Returns the lines of a section of a rules file, split after their first word.
fn section<'a>(text: &'a str, name: &str) -> impl Iterator<Item = (&'a str, &'a str)> {
    let is_heading = move |line: &&str| line.strip_prefix('!').map(str::trim) == Some(name);
    text.lines()
        .skip_while(move |line| !is_heading(line))
        .skip(1)
        .take_while(|line| !line.starts_with('!'))
        .filter_map(|line| line.trim().split_once(char::is_whitespace))
}

/// Lists the layouts in the text of a rules file of XKB, such as `evdev.lst`, each followed by its
/// variants as [`split`] reads them.
pub(super) fn parse_list(text: &str) -> Vec<String> {
    let variants = section(text, "variant")
        .filter_map(|(variant, rest)| Some((rest.split_once(':')?.0.trim(), variant)))
        .collect::<Vec<_>>();
    let mut names = Vec::new();
    for (layout, _) in section(text, "layout") {
        // It stands for a layout that the user writes, which most do not have.
        if layout == "custom" {
            continue;
        }
        names.push(layout.to_owned());
        let of_layout = variants.iter().filter(|(of, _)| *of == layout);
        names.extend(of_layout.map(|(_, variant)| format!("{layout}({variant})")));
    }
    names
}

/// Returns the layouts that XKB has on this computer, none where qlover does not type by them.
pub fn installed() -> Vec<String> {
    #[cfg(all(target_os = "linux", feature = "uinput"))]
    let list = super::uinput::layout_list();
    #[cfg(not(all(target_os = "linux", feature = "uinput")))]
    let list = None::<String>;
    list.map_or_else(Vec::new, |text| parse_list(&text))
}

/// Returns the name of the keyboard layout in use as the system has it, if it tells.
///
/// On macOS, only the main thread can ask for it.
pub fn current() -> Option<String> {
    #[cfg(target_os = "macos")]
    {
        super::macos::layout_name()
    }
    #[cfg(windows)]
    {
        super::windows::layout_name()
    }
    #[cfg(target_os = "linux")]
    {
        #[cfg(feature = "x11")]
        if super::is_x11_session() {
            return super::x11::layout_name();
        }
        #[cfg(feature = "uinput")]
        return super::uinput::layout_name();
        #[cfg(not(feature = "uinput"))]
        None
    }
    #[cfg(not(any(target_os = "macos", windows, target_os = "linux")))]
    {
        None
    }
}

/// Returns whether the layout of a profile changes what qlover types in this session.
pub fn is_used() -> bool {
    #[cfg(all(target_os = "linux", feature = "uinput"))]
    {
        !super::is_x11_session()
    }
    #[cfg(not(all(target_os = "linux", feature = "uinput")))]
    {
        false
    }
}
