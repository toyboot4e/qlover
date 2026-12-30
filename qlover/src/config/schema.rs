//! Line at the top of a TOML file that names its JSON Schema for editors.
//!
//! The schemas are in `schema/` of the repository. The tests generate them from the types that
//! read the files.

#[cfg(test)]
mod test;

/// First line of a new configuration file, with the schema of the latest release.
pub(super) const CONFIG_LINE: &str =
    "#:schema https://raw.githubusercontent.com/toyboot4e/qlover/release/schema/config.json\n";

/// Splits the text of a TOML file after the line that names its schema, if it starts with one.
///
/// Editors read the line only at the top, but `toml_edit` would move it with the table below it.
pub(super) fn split_line(text: &str) -> (&str, &str) {
    let end = match text.find('\n') {
        Some(end) if text.starts_with("#:schema ") => end + 1,
        _ => 0,
    };
    text.split_at(end)
}
