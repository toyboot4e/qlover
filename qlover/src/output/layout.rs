//! Keyboard layouts by their XKB names, for the backend that types by the keys of one.

#[cfg(test)]
mod test;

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
