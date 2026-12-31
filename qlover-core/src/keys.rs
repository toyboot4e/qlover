//! Steno keys, strokes and keyboard layouts, which read and write steno notation.
//!
//! # Notations
//!
//! _n_ denotes the number of keys.

#[cfg(test)]
mod test;

use thiserror::Error;

use alloc::{boxed::Box, string::String, vec::Vec};
use core::{fmt, ops};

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
/// use qlover_core::keys::{KeySide, LetterWithSide};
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
        let (letter, side) = match s.strip_prefix('-') {
            Some(letter) => (letter, KeySide::Right),
            None => match s.strip_suffix('-') {
                Some(letter) => (letter, KeySide::Left),
                None => (s, KeySide::None),
            },
        };
        let mut letters = letter.chars();
        match (letters.next(), letters.next()) {
            (Some(letter), None) if letter != '-' => Some(Self { letter, side }),
            _ => None,
        }
    }
}

/// Set of keys pressed together, each the index of a key of a [`StenoKeyboardLayout`] under 64.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Stroke(u64);

impl Stroke {
    /// [`Stroke`] without keys.
    pub const EMPTY: Self = Self(0);

    /// Creates a [`Stroke`] with the key `i` for each set bit `i`, without checking it against a
    /// layout.
    pub const fn from_bits(bits: u64) -> Self {
        Self(bits)
    }

    /// Returns the [`Stroke`] as bits, where bit `i` stands for the key `i`.
    pub const fn bits(self) -> u64 {
        self.0
    }

    /// Adds a key.
    pub fn insert(&mut self, key: usize) {
        self.0 |= 1 << key;
    }

    /// Returns whether a key is pressed.
    pub fn has(self, key: usize) -> bool {
        self.0 & (1 << key) != 0
    }

    /// Iterates the pressed keys in steno order.
    pub fn keys(self) -> impl Iterator<Item = usize> {
        (0..64).filter(move |&key| self.has(key))
    }

    /// Returns whether no key is pressed.
    pub fn is_empty(self) -> bool {
        self == Self::EMPTY
    }

    /// Returns whether every key of another [`Stroke`] is pressed too.
    pub fn contains(self, other: Self) -> bool {
        self & other == other
    }

    /// Returns the [`Stroke`] without the keys of another one.
    pub fn without(self, other: Self) -> Self {
        Self(self.0 & !other.0)
    }
}

impl FromIterator<usize> for Stroke {
    fn from_iter<I: IntoIterator<Item = usize>>(keys: I) -> Self {
        let mut stroke = Self::EMPTY;
        stroke.extend(keys);
        stroke
    }
}

impl Extend<usize> for Stroke {
    fn extend<I: IntoIterator<Item = usize>>(&mut self, keys: I) {
        keys.into_iter().for_each(|key| self.insert(key));
    }
}

impl ops::BitAnd for Stroke {
    type Output = Self;

    fn bitand(self, other: Self) -> Self {
        Self(self.0 & other.0)
    }
}

impl ops::BitOr for Stroke {
    type Output = Self;

    fn bitor(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }
}

impl ops::BitXor for Stroke {
    type Output = Self;

    fn bitxor(self, other: Self) -> Self {
        Self(self.0 ^ other.0)
    }
}

/// Steno keys in steno order, with what it takes to parse and render a [`Stroke`].
///
/// It never renders digits, because numbers belong in dictionary data.
/// [`DigitNotation`] only reads them.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct StenoKeyboardLayout {
    /// Contiguous keys whose letters are unique, so that a stroke needs no hyphen to tell their
    /// side.
    implicit_hyphen_keys: Stroke,
    /// Index of the first right-side key, or the number of keys if there is none.
    right_keys_index: usize,
    /// Keys in steno order, indexed by the keys of a [`Stroke`].
    pub keys: Box<[LetterWithSide]>,
}

/// Error returned by [`StenoKeyboardLayout::new`].
#[derive(Debug, Error)]
pub enum StenoKeyboardLayoutError {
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
    /// _O(kn)_ Creates a [`StenoKeyboardLayout`] from keys in steno order.
    ///
    /// _k_ is the number of implicit hyphen keys, whose indices the [`ops::Range`] gives. A missing
    /// range is read as empty.
    ///
    /// # Errors
    ///
    /// Returns a [`StenoKeyboardLayoutError`] if a left-side key follows a right-side key, or if
    /// the implicit hyphen keys are out of range or not unique.
    pub fn new(
        letters: &[LetterWithSide],
        implicit_hyphen_key_range: Option<ops::Range<usize>>,
    ) -> Result<Self, StenoKeyboardLayoutError> {
        let right_keys_index = letters
            .iter()
            .position(|k| k.side == KeySide::Right)
            .unwrap_or(letters.len());
        if let Some(k) = letters[right_keys_index..]
            .iter()
            .find(|k| k.side == KeySide::Left)
        {
            return Err(StenoKeyboardLayoutError::FoundLeftSideKeyInRightSide(
                k.letter,
            ));
        }

        let implicit = implicit_hyphen_key_range.unwrap_or(0..0);
        if implicit.end > letters.len() {
            return Err(StenoKeyboardLayoutError::OutOfRangeImplicitHyphenKeyRange);
        }
        let is_repeated =
            |key: &LetterWithSide| letters.iter().filter(|k| k.letter == key.letter).count() > 1;
        if letters[implicit.clone()].iter().any(is_repeated) {
            return Err(StenoKeyboardLayoutError::NotAllImplicitHyphenKeysUnique);
        }

        Ok(Self {
            implicit_hyphen_keys: implicit.collect(),
            right_keys_index,
            keys: letters.into(),
        })
    }

    /// Returns the keys whose letters are unique, in a row, so that a stroke with one of them needs
    /// no hyphen.
    pub fn implicit_hyphen_keys(&self) -> Stroke {
        self.implicit_hyphen_keys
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
    /// use qlover_core::keys::{LetterWithSide, StenoKeyboardLayout, Stroke};
    /// let keys = "A- B- C -D -E"
    ///     .split_whitespace()
    ///     .map(LetterWithSide::parse)
    ///     .collect::<Option<Vec<_>>>()
    ///     .unwrap();
    /// let system = StenoKeyboardLayout::new(&keys, Some(2..3)).unwrap();
    /// assert_eq!(system.parse_stroke("AE"), Some(Stroke::from_bits(17)));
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
        let mut stroke = Stroke::EMPTY;
        let mut search_from = 0;
        let mut has_digit = false;

        for c in stroke_notation.chars() {
            if c == '-' {
                // A hyphen after the first right-side key, as in `-FR-P`, is not in steno order.
                if search_from > self.right_keys_index + 1 {
                    return None;
                }
                // Plover reads the first right-side key again after a hyphen, as in `E-E`.
                search_from = self.right_keys_index;
                continue;
            }

            let digit_key = digits.and_then(|d| d.key_of(c));
            let i = search_from
                + match digit_key {
                    Some(key) => {
                        has_digit = true;
                        self.keys[search_from..].iter().position(|k| *k == key)?
                    }
                    None => self.keys[search_from..]
                        .iter()
                        .position(|k| k.letter == c)?,
                };
            stroke.insert(i);
            search_from = i + 1;
        }

        if has_digit {
            let number_key = digits?.number_key;
            stroke.insert(self.keys.iter().position(|k| *k == number_key)?);
        }

        Some(stroke)
    }

    /// Creates a [`Stroke`] from bits, or returns `None` if a bit is past the last key.
    pub fn stroke_from_bits(&self, bits: u64) -> Option<Stroke> {
        let stroke = Stroke::from_bits(bits);
        stroke
            .keys()
            .all(|key| key < self.keys.len())
            .then_some(stroke)
    }

    /// _O(kn)_ Creates a [`Stroke`] from [`LetterWithSide`] keys in any order.
    ///
    /// _k_ is the number of given keys. Returns `None` if a key is not in the layout.
    pub fn stroke_from_keys(&self, keys: &[LetterWithSide]) -> Option<Stroke> {
        keys.iter()
            .map(|key| self.keys.iter().position(|k| k == key))
            .collect()
    }

    /// _O(n)_ Iterates the [`LetterWithSide`] keys of a [`Stroke`] in steno order.
    pub fn stroke_to_keys(&self, stroke: Stroke) -> impl Iterator<Item = LetterWithSide> {
        stroke.keys().map(|i| self.keys[i])
    }

    /// Renders a [`Stroke`] in canonical steno notation, such as `R-R` or `KAT`.
    ///
    /// Keys are written in steno order, with a hyphen before the first right-side key unless an
    /// implicit hyphen key is pressed, matching `plover_stroke`.
    pub fn canoncial_from_stroke(&self, stroke: Stroke) -> String {
        let mut needs_hyphen = (stroke & self.implicit_hyphen_keys).is_empty();
        let mut s = String::new();
        for i in stroke.keys() {
            if needs_hyphen && i >= self.right_keys_index {
                s.push('-');
                needs_hyphen = false;
            }
            s.push(self.keys[i].letter);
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
            .map(|(i, k)| if stroke.has(i) { k.letter } else { ' ' })
            .collect()
    }

    /// _O(kn)_ Renders [`LetterWithSide`] keys in any order in canonical steno notation.
    ///
    /// Returns `None` if a key is not in the layout.
    pub fn canoncial_from_keys(&self, keys: &[LetterWithSide]) -> Option<String> {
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
/// let _ = qlover_core::keys::parse_keys(s);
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
/// let _ = qlover_core::keys::parse_keyboard_layout(s, Some(r));
/// ```
pub fn parse_keyboard_layout(
    s: &str,
    implicit_hyphen_keys: Option<ops::Range<usize>>,
) -> Option<Result<StenoKeyboardLayout, StenoKeyboardLayoutError>> {
    let keys = self::parse_keys(s)?;
    Some(StenoKeyboardLayout::new(&keys, implicit_hyphen_keys))
}
