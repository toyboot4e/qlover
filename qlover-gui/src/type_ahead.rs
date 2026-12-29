//! Search of a list by typing the start of an item.

#[cfg(test)]
mod test;

/// Seconds without typing after which the next letter starts a new search.
const PAUSE: f64 = 1.0;

/// What the user typed to search a list.
#[derive(Debug, Clone, Default)]
pub(crate) struct TypeAhead {
    /// Text typed so far, in lowercase.
    typed: String,
    /// Time of the last text, in seconds.
    last: f64,
}

impl TypeAhead {
    /// Returns whether text typed at a time would continue the search.
    pub(crate) fn is_active(&self, now: f64) -> bool {
        !self.typed.is_empty() && now - self.last <= PAUSE
    }

    /// Adds typed text to the search, and returns the item that it finds.
    ///
    /// A first letter looks for the next item after the current one, as does the same letter
    /// typed again, unless an item starts with all of them.
    pub(crate) fn find(
        &mut self,
        items: &[String],
        current: Option<usize>,
        text: &str,
        now: f64,
    ) -> Option<usize> {
        if !self.is_active(now) {
            self.typed.clear();
        }
        self.typed.push_str(&text.to_lowercase());
        if self.typed.trim_start().len() < self.typed.len() {
            self.typed = self.typed.trim_start().to_owned();
        }
        self.last = now;
        let first = self.typed.chars().next()?;
        let items = items.iter().map(|i| i.to_lowercase()).collect::<Vec<_>>();
        let next = current.map_or(0, |i| i + 1);
        if self.typed.chars().nth(1).is_none() {
            return search(&items, next, &self.typed);
        }
        search(&items, current.unwrap_or(0), &self.typed).or_else(|| {
            let repeated = self.typed.chars().all(|c| c == first);
            repeated.then(|| search(&items, next, &first.to_string()))?
        })
    }
}

/// Finds the first item from a position on, and around the end, that starts with a text, or else
/// that has a word which does.
fn search(items: &[String], from: usize, typed: &str) -> Option<usize> {
    let order = || (from..items.len()).chain(0..from.min(items.len()));
    order()
        .find(|&i| items[i].starts_with(typed))
        .or_else(|| order().find(|&i| has_word(&items[i], typed)))
}

/// Returns whether a text continues with another one from the start of a word.
fn has_word(text: &str, typed: &str) -> bool {
    let mut in_word = false;
    text.char_indices().any(|(i, c)| {
        let starts = c.is_alphanumeric() && !in_word;
        in_word = c.is_alphanumeric();
        starts && text[i..].starts_with(typed)
    })
}
