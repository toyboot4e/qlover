//! Reading the valid parts of a TOML file.

#[cfg(test)]
mod test;

use std::ops::Range;

use serde::de::DeserializeOwned;
use toml::{
    Deserializer, Spanned,
    de::{DeArray, DeTable, DeValue, Error},
};

/// Reads a TOML text without the entries that are not valid, and returns the errors of those.
///
/// An entry is a key with its value or an element of an array, and the smallest one with an error
/// is left out. What it leaves out reads as if it was not in the text.
///
/// # Errors
///
/// Returns an [`Error`] if the text is not TOML, or if the type does not read without an entry that
/// is missing.
pub(super) fn read<T: DeserializeOwned>(text: &str) -> Result<(T, Vec<Error>), Error> {
    let mut table = DeTable::parse(text)?;
    let mut errors = Vec::new();
    loop {
        let error = match T::deserialize(Deserializer::from(table.clone())) {
            Ok(read) => return Ok((read, errors)),
            Err(e) => e,
        };
        let place = error.span().and_then(|span| {
            let mut found = Smallest { span, best: None };
            found.search_table(table.get_ref(), &mut Vec::new());
            found.best
        });
        let Some((_, place)) = place else {
            let mut error = error;
            error.set_input(Some(text));
            return Err(error);
        };
        remove(table.get_mut(), &place);
        errors.push(error);
    }
}

/// Search for the smallest entry around a part of the text.
struct Smallest {
    /// Part of the text to look for.
    span: Range<usize>,
    /// Length of the smallest entry so far, with its place: the position in each table and array
    /// from the outermost.
    best: Option<(usize, Vec<usize>)>,
}

impl Smallest {
    /// Looks at the entries of a table, given its place.
    fn search_table(&mut self, table: &DeTable<'_>, place: &mut Vec<usize>) {
        for (i, (key, value)) in table.iter().enumerate() {
            place.push(i);
            self.consider(&key.span(), place);
            self.search_value(value, place);
            place.pop();
        }
    }

    /// Looks at a value and what is in it, given its place.
    fn search_value(&mut self, value: &Spanned<DeValue<'_>>, place: &mut Vec<usize>) {
        self.consider(&value.span(), place);
        match value.get_ref() {
            DeValue::Table(table) => self.search_table(table, place),
            DeValue::Array(array) => {
                for (i, element) in array.iter().enumerate() {
                    place.push(i);
                    self.search_value(element, place);
                    place.pop();
                }
            }
            _ => {}
        }
    }

    /// Takes an entry if its key or value is around the part and no larger than the smallest one.
    fn consider(&mut self, entry: &Range<usize>, place: &[usize]) {
        let is_around = entry.start <= self.span.start && self.span.end <= entry.end;
        let is_smallest = self.best.as_ref().is_none_or(|b| entry.len() <= b.0);
        if is_around && is_smallest {
            self.best = Some((entry.len(), place.to_vec()));
        }
    }
}

/// Removes the entry at a place of a table, as [`Smallest`] finds it.
fn remove(table: &mut DeTable<'_>, place: &[usize]) {
    let Some((&position, rest)) = place.split_first() else {
        return;
    };
    let Some(key) = table.keys().nth(position).cloned() else {
        return;
    };
    if rest.is_empty() {
        table.remove(&key);
    } else if let Some(value) = table.get_mut(&key) {
        remove_within(value.get_mut(), rest);
    }
}

/// Removes the entry at a place of a value, which is a table or an array.
fn remove_within(value: &mut DeValue<'_>, place: &[usize]) {
    match (value, place) {
        (DeValue::Table(table), _) => remove(table, place),
        (DeValue::Array(array), &[position]) => {
            let elements = std::mem::replace(array, DeArray::new()).into_iter();
            *array = elements
                .enumerate()
                .filter_map(|(i, element)| (i != position).then_some(element))
                .collect();
        }
        (DeValue::Array(array), &[position, ref rest @ ..]) => {
            if let Some(element) = array.get_mut(position) {
                remove_within(element.get_mut(), rest);
            }
        }
        _ => {}
    }
}
