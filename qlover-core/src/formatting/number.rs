//! Numbers as amounts of a currency.

#[cfg(test)]
mod test;

use alloc::{
    format,
    string::{String, ToString},
    vec::Vec,
};

/// Formats number text for a currency, or returns `None` for other text.
///
/// An integer of any size gets thousands separators, and any other number two decimals, `inf` or
/// `nan`. A `_` may go between digits.
pub(super) fn format_number(number: &str) -> Option<String> {
    let number = number.trim();
    let is_digit = |c: char| c.is_ascii_digit();
    let parts = number.split('_').collect::<Vec<_>>();
    let underscores_between_digits = parts
        .windows(2)
        .all(|pair| pair[0].ends_with(is_digit) && pair[1].starts_with(is_digit));
    if !underscores_between_digits {
        return None;
    }
    let number = parts.concat();

    let (negative, digits) = match number.strip_prefix(['+', '-']) {
        Some(digits) => (number.starts_with('-'), digits),
        None => (false, number.as_str()),
    };
    if !digits.is_empty() && digits.chars().all(is_digit) {
        let digits = digits.trim_start_matches('0');
        let digits = if digits.is_empty() { "0" } else { digits };
        return Some(group_thousands(digits, negative && digits != "0"));
    }

    let x = number.parse::<f64>().ok()?;
    Some(if x.is_nan() {
        "nan".to_string()
    } else if x.is_infinite() {
        if x < 0.0 { "-inf" } else { "inf" }.to_string()
    } else {
        let s = format!("{:.2}", x.abs());
        let (int, frac) = s.split_once('.').unwrap_or((&s, "00"));
        format!("{}.{frac}", group_thousands(int, x.is_sign_negative()))
    })
}

/// Inserts commas between groups of three ASCII digits.
fn group_thousands(digits: &str, negative: bool) -> String {
    let groups = digits.as_bytes().rchunks(3).rev();
    let amount = groups
        .map(String::from_utf8_lossy)
        .collect::<Vec<_>>()
        .join(",");
    if negative {
        format!("-{amount}")
    } else {
        amount
    }
}
