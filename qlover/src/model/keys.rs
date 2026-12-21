//! Steno keys, strokes and keyboard layouts, ported from
//! [`plover_stroke`](https://github.com/openstenoproject/plover_stroke).
//!
//! # Notations
//!
//! _n_ denotes the number of keys.

#[cfg(test)]
mod test;

use thiserror::Error;

use std::{fmt, ops};

/// Side of the keyboard that a steno key belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum KeySide {
    /// No side, written without a hyphen, as in `*`.
    None,
    /// Left side, written `<letter>-`.
    Left,
    /// Right side, written `-<letter>`.
    Right,
}

/// Steno key: a letter with its [`KeySide`], written `<letter>`, `<letter>-` or `-<letter>`.
///
/// # Examples
///
/// ```
/// use qlover::model::keys::{KeySide, LetterWithSide};
/// assert_eq!(
///     LetterWithSide::parse("a-"),
///     Some(LetterWithSide {
///         letter: 'a',
///         side: KeySide::Left
///     })
/// );
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct LetterWithSide {
    /// Letter that names the key.
    pub letter: char,
    /// Side of the keyboard that the key belongs to.
    pub side: KeySide,
}

impl fmt::Display for LetterWithSide {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self.side {
            KeySide::None => write!(f, "{}", self.letter),
            KeySide::Left => write!(f, "{}-", self.letter),
            KeySide::Right => write!(f, "-{}", self.letter),
        }
    }
}

impl LetterWithSide {
    /// Parses a [`LetterWithSide`] from `<letter>`, `<letter>-` or `-<letter>`.
    ///
    /// Returns `None` for any other string.
    pub fn parse(s: &str) -> Option<Self> {
        if s.len() > 8 {
            // Apparently too long.
            return None;
        }

        if s == "--" {
            return None;
        }

        let cs = s.chars().collect::<Vec<_>>();
        match cs.len() {
            0 => None,
            1 if s == "-" => None,
            1 => Some(Self {
                letter: cs[0],
                side: KeySide::None,
            }),
            2 if s == "--" => None,
            2 if s.ends_with('-') => Some(Self {
                letter: cs[0],
                side: KeySide::Left,
            }),
            2 if s.starts_with('-') => Some(Self {
                letter: cs[1],
                side: KeySide::Right,
            }),
            _ => None,
        }
    }
}

/// Keys pressed together, as a bitmask over the keys of a [`StenoKeyboardLayout`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Stroke {
    /// Bit `i` is set when the `i`-th key of the [`StenoKeyboardLayout`] is pressed.
    pub mask: usize,
}

impl Stroke {
    /// Creates a [`Stroke`] from a bitmask, without checking it against a layout.
    pub fn new(mask: usize) -> Self {
        Self { mask }
    }

    /// Returns whether no key is pressed.
    pub fn is_empty(&self) -> bool {
        self.mask == 0
    }

    /// Returns whether every key of another [`Stroke`] is pressed too.
    pub fn contains(&self, other: Stroke) -> bool {
        self.mask & other.mask == other.mask
    }

    /// Returns the [`Stroke`] without the keys of another one.
    pub fn without(&self, other: Stroke) -> Stroke {
        Stroke {
            mask: self.mask & !other.mask,
        }
    }
}

/// Steno keys in steno order, with what it takes to parse and render a [`Stroke`].
///
/// Unlike `plover_stroke`, it never renders digits, because numbers belong in dictionary data.
/// [`DigitNotation`] only reads them.
// TODO: rename to keyboard layout?
// TODO: define mapping for each input protocol
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct StenoKeyboardLayout {
    /// Maximum number of keys: 63, which leaves one of 64 bits for the hyphen.
    n_max_keys: usize,
    /// [`n_max_keys`](Self::n_max_keys) plus one for the hyphen.
    n_max_steno: usize,
    /// Bitmask of the contiguous keys whose letters are unique, so that a stroke needs no hyphen
    /// to tell their side.
    implicit_hyphen_mask: usize,
    /// Index of the first right-side key, or the number of keys if there is none.
    right_keys_index: usize,
    /// Keys in steno order, indexed like the bits of a [`Stroke`].
    pub keys: Box<[LetterWithSide]>,
}

/// Error returned by [`StenoKeyboardLayout::new`].
#[derive(Debug, Error)]
pub enum StenoKeyboardLayoutError {
    /// Implicit hyphen keys invalid for a reason that no other variant names.
    ///
    /// Not returned yet.
    #[error("invalid implicit hyphen keys")]
    InvalidImplicitHyphenKeys,
    /// The implicit hyphen key range goes past the last key.
    #[error("given out of range implicit hyphen key range")]
    OutOfRangeImplicitHyphenKeyRange,
    /// A letter of an implicit hyphen key appears on another key too.
    #[error("not all implicit hyphen keys are unique")]
    NotAllImplicitHyphenKeysUnique,
    /// A left-side key, with its letter, follows a right-side key.
    #[error("found left side key in right side: {0}")]
    FoundLeftSideKeyInRightSide(char),
}

impl StenoKeyboardLayout {
    /// _O(n)_ Creates a [`StenoKeyboardLayout`] from keys in steno order.
    ///
    /// The [`ops::Range`] gives the indices of the implicit hyphen keys. A missing range is read as
    /// empty.
    ///
    /// # Errors
    ///
    /// Returns a [`StenoKeyboardLayoutError`] if a left-side key follows a right-side key, or if
    /// the implicit hyphen keys are out of range or not unique.
    pub fn new(
        letters: &[LetterWithSide],
        implicit_hyphen_key_range: Option<ops::Range<usize>>,
    ) -> Result<Self, StenoKeyboardLayoutError> {
        let implicit_hyphen_key_range = implicit_hyphen_key_range.unwrap_or(0..0);

        // Now, for simplicity, I'll iterate through the `keys_input` multple times.
        let n_keys = letters.len();
        let keys = Vec::<LetterWithSide>::from(letters);

        // Find the first right-side key index:
        let right_keys_index = letters
            .iter()
            .position(|LetterWithSide { side, .. }| *side == KeySide::Right)
            .unwrap_or(n_keys);

        // Left hand side keys must not appear after the first right side key:
        if let Some(k) = letters
            .iter()
            .skip(right_keys_index + 1)
            .cloned()
            .find(|k| k.side == KeySide::Left)
        {
            return Err(StenoKeyboardLayoutError::FoundLeftSideKeyInRightSide(
                k.letter,
            ));
        }

        // TODO: Use it for validation
        let unique_key_mask = crate::util::retain_unique_indices(
            letters.iter().map(|k| k.letter).collect::<Vec<_>>(),
        )
        .iter()
        .fold(0usize, |mask, i| mask | (1 << i));

        let implicit_hyphen_mask = {
            if !crate::util::contains_range(0..keys.len(), implicit_hyphen_key_range.clone()) {
                return Err(StenoKeyboardLayoutError::OutOfRangeImplicitHyphenKeyRange);
            }

            // Create implicit hyphen key mask with an assumption that all of the keys are unique
            // (ensured later)
            let implicit_hyphen_mask = implicit_hyphen_key_range
                .clone()
                .into_iter()
                .fold(0usize, |mask, i| mask | (1 << i));

            // All of the implicit hyphen keys must be unique so that we can auto insert hyphens
            if (implicit_hyphen_mask & unique_key_mask) != implicit_hyphen_mask {
                return Err(StenoKeyboardLayoutError::NotAllImplicitHyphenKeysUnique);
            }

            implicit_hyphen_mask
        };

        Ok(Self {
            n_max_keys: 63,
            n_max_steno: 64,
            implicit_hyphen_mask,
            right_keys_index,
            keys: keys.into_boxed_slice(),
        })
    }

    /// _O(n)_ Returns the keys whose side needs no hyphen in notation, in steno order.
    pub fn implicit_hyphen_keys(&self) -> impl Iterator<Item = LetterWithSide> + '_ {
        self.keys
            .iter()
            .enumerate()
            .filter(|&(i, _)| self.implicit_hyphen_mask & (1 << i) != 0)
            .map(|(_, &k)| k)
    }

    /// _O(min(64, n))_ Parses a [`Stroke`] from its notation, which lists keys in steno order.
    ///
    /// The notation must be a subsequence of the keys, where a `-` skips to the right-side keys.
    /// Returns `None` otherwise. Say the keys are `ABCDE` and the notation is `AE`. `AE` is a
    /// subsequence:
    ///
    /// ```txt
    /// A B C D E
    /// A       E
    /// ```
    ///
    /// ```
    /// use qlover::model::keys::{LetterWithSide, StenoKeyboardLayout, Stroke};
    /// let keys = "A- B- C -D -E"
    ///     .split_whitespace()
    ///     .map(LetterWithSide::parse)
    ///     .collect::<Option<Vec<_>>>()
    ///     .unwrap();
    /// let system = StenoKeyboardLayout::new(&keys, Some(2..3)).unwrap();
    /// assert_eq!(system.parse_stroke("AE"), Some(Stroke { mask: 17 }));
    /// ```
    pub fn parse_stroke(&self, stroke_notation: &str) -> Option<Stroke> {
        self.parse_stroke_with_digits(stroke_notation, None)
    }

    /// _O(min(64, n))_ Parses a [`Stroke`] like [`Self::parse_stroke`], also reading the digits of
    /// a [`DigitNotation`].
    ///
    /// A digit stands for its key and presses the number key too, so that `12K` reads as `#STK`.
    /// A missing [`DigitNotation`] is read as no digits.
    pub fn parse_stroke_with_digits(
        &self,
        stroke_notation: &str,
        digits: Option<&DigitNotation>,
    ) -> Option<Stroke> {
        let mut mask = 0;
        // Index of the key that the next letter is searched from.
        let mut next = 0;
        let mut has_digit = false;

        for c in stroke_notation.chars() {
            if c == '-' {
                // A hyphen after the first right-side key, as in `-FR-P`, is not in steno order.
                if next > self.right_keys_index + 1 {
                    return None;
                }
                next = next.max(self.right_keys_index);
                continue;
            }

            let digit_key = digits.and_then(|d| d.key_of(c));
            let i = next
                + match digit_key {
                    Some(key) => {
                        has_digit = true;
                        self.keys[next..].iter().position(|k| *k == key)?
                    }
                    None => self.keys[next..].iter().position(|k| k.letter == c)?,
                };
            mask |= 1 << i;
            next = i + 1;
        }

        if has_digit {
            let number_key = digits?.number_key;
            mask |= 1 << self.keys.iter().position(|k| *k == number_key)?;
        }

        Some(Stroke { mask })
    }

    /// _O(1)_ Creates a [`Stroke`] from a bitmask, or `None` if a bit is past the last key.
    pub fn stroke_from_bitmask(&self, mask: usize) -> Option<Stroke> {
        if mask >> self.keys.len() == 0 {
            Some(Stroke { mask })
        } else {
            None
        }
    }

    /// _O(kn)_ Creates a [`Stroke`] from [`LetterWithSide`] keys in any order.
    ///
    /// _k_ is the number of given keys. Returns `None` if a key is not in the layout.
    pub fn stroke_from_keys(&self, keys: &[LetterWithSide]) -> Option<Stroke> {
        let mut mask = 0;

        // TODO: do not call rev() (it's for higher bits-first Plover HID mapping definition?)
        for LetterWithSide { letter, side } in keys.iter().rev().cloned() {
            let (start, end) = match side {
                KeySide::None => (0, self.keys.len()),
                KeySide::Left => (0, self.right_keys_index),
                KeySide::Right => (self.right_keys_index, self.keys.len()),
            };

            // TODO: It should be more strict about steno order, e.g., it accepts `A- -A
            // A-`? It is the design of original `stroke` though.
            let k = self.keys[start..end]
                .iter()
                .position(|steno_key| steno_key.letter == letter && steno_key.side == side)?
                + start;
            mask |= 1 << k;
        }

        Some(Stroke { mask })
    }

    /// _O(64)_ Iterates the [`LetterWithSide`] keys of a [`Stroke`] in steno order.
    pub fn stroke_to_keys(&self, stroke: Stroke) -> impl Iterator<Item = LetterWithSide> {
        (0..64).into_iter().filter_map(move |i| {
            if stroke.mask as u64 & (1u64 << i) == 0 {
                return None;
            }

            Some(self.keys[i])
        })
    }

    /// Renders a [`Stroke`] in canonical steno notation, such as `R-R` or `KAT`.
    ///
    /// Keys are written in steno order, with a hyphen before the first right-side key unless an
    /// implicit hyphen key is pressed, matching `plover_stroke`.
    pub fn canoncial_from_stroke(&self, stroke: Stroke) -> String {
        let mut needs_hyphen = stroke.mask & self.implicit_hyphen_mask == 0;
        let mut s = String::new();
        for (i, key) in self.keys.iter().enumerate() {
            if stroke.mask & (1 << i) == 0 {
                continue;
            }
            if needs_hyphen && i >= self.right_keys_index {
                s.push('-');
                needs_hyphen = false;
            }
            s.push(key.letter);
        }
        s
    }

    /// Returns the letters of all keys in steno order, the header of [`paper_tape`].
    ///
    /// [`paper_tape`]: Self::paper_tape
    pub fn paper_tape_header(&self) -> String {
        self.keys.iter().map(|k| k.letter).collect()
    }

    /// Renders a [`Stroke`] as a line of Plover's paper tape: the letter of each pressed key in
    /// its column under [`paper_tape_header`], and a space for each other key.
    ///
    /// [`paper_tape_header`]: Self::paper_tape_header
    pub fn paper_tape(&self, stroke: Stroke) -> String {
        self.keys
            .iter()
            .enumerate()
            .map(|(i, k)| {
                if stroke.mask & (1 << i) == 0 {
                    ' '
                } else {
                    k.letter
                }
            })
            .collect()
    }

    /// _O(kn)_ Renders [`LetterWithSide`] keys in any order in canonical steno notation.
    ///
    /// Returns `None` if a key is not in the layout.
    pub fn canoncial_from_keys(&self, keys: &[LetterWithSide]) -> Option<String> {
        // convert to stroke first, because it does sorting and validaton:
        let stroke = self.stroke_from_keys(keys)?;
        Some(self.canoncial_from_stroke(stroke))
    }
}

/// Digits that stand for keys in steno notation, with the number key they imply.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DigitNotation<'a> {
    /// Key that every digit presses.
    pub number_key: LetterWithSide,
    /// Each digit with the key it stands for.
    pub digits: &'a [(char, LetterWithSide)],
}

impl DigitNotation<'_> {
    /// Looks up the [`LetterWithSide`] key of a digit.
    pub fn key_of(&self, digit: char) -> Option<LetterWithSide> {
        self.digits
            .iter()
            .find_map(|&(c, key)| (c == digit).then_some(key))
    }

    /// Looks up the digit of a [`LetterWithSide`] key.
    pub fn digit_of(&self, key: LetterWithSide) -> Option<char> {
        self.digits
            .iter()
            .find_map(|&(c, k)| (k == key).then_some(c))
    }
}

/// Parses whitespace-separated [`LetterWithSide`] keys.
///
/// Returns `None` if a key does not parse.
///
/// # Examples
///
/// The English steno keys parse as follows:
///
/// ```
/// let s = r##"
///     #
///     S- T- K- P- W- H- R-
///     A- O-
///     *
///     -E -U
///     -F -R -P -B -L -G -T -S -D -Z
/// "##;
/// let _ = qlover::model::keys::parse_keys(s);
/// ```
pub fn parse_keys(s: &str) -> Option<Vec<LetterWithSide>> {
    s.split_whitespace()
        .map(LetterWithSide::parse)
        .collect::<Option<Vec<_>>>()
}

/// Parses a [`StenoKeyboardLayout`] from whitespace-separated keys.
///
/// Returns `None` if a key does not parse, and the error of [`StenoKeyboardLayout::new`] if the
/// layout is invalid.
///
/// # Examples
///
/// The English steno keys parse as follows:
///
/// ```
/// let s = r##"
///     #
///     S- T- K- P- W- H- R-
///     A- O-
///     *
///     -E -U
///     -F -R -P -B -L -G -T -S -D -Z
/// "##;
///
/// // A-, O-, *, -E, -U are the implicit hyphen keys (unique keys where the side is deterministic):
/// let r = 8..13;
///
/// let _ = qlover::model::keys::parse_keyboard_layout(s, Some(r));
/// ```
pub fn parse_keyboard_layout(
    s: &str,
    implicit_hyphen_keys: Option<ops::Range<usize>>,
) -> Option<Result<StenoKeyboardLayout, StenoKeyboardLayoutError>> {
    let keys = self::parse_keys(s)?;
    Some(StenoKeyboardLayout::new(&keys, implicit_hyphen_keys))
}
