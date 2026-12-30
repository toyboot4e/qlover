//! Arguments of `{=pattern/then/else}`, text chosen by whether the text after it matches a pattern.

#[cfg(test)]
mod test;

use alloc::string::String;

/// Splits the argument of `{=…}` at its first two slashes into a pattern and two texts.
///
/// `\/` and `\\` stand for a slash and a backslash. Returns `None` if a part is missing or empty.
///
/// A backslash before anything else is plain text, so that `\w` works in a pattern. Plover splits
/// the argument there instead.
pub(super) fn split(arg: &str) -> Option<[String; 3]> {
    let mut parts = <[String; 3]>::default();
    let mut current = 0;
    let mut chars = arg.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '/' if current + 1 < parts.len() => current += 1,
            '\\' => {
                let escaped = chars.next_if(|next| matches!(next, '\\' | '/'));
                parts[current].push(escaped.unwrap_or(c));
            }
            _ => parts[current].push(c),
        }
    }
    parts.iter().all(|part| !part.is_empty()).then_some(parts)
}
