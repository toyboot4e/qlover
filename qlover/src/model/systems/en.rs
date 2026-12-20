//! The default English stenography system.

use crate::{
    input::plover_hid,
    model::{
        keys::{self, LetterWithSide, StenoKeyboardLayout, Stroke},
        systems::StenoSystem,
    },
};

/// English stenography system with the 23 keys of the Ward Stone Ireland layout.
pub struct EnglishStenoSystem {
    /// Keys from `#` to `-Z`, with `A-` to `-U` as the implicit hyphen keys.
    kbd: StenoKeyboardLayout,
    /// `*`.
    undo: Stroke,
    /// `-Z`, `-D`, `-S` and `-G`, in Plover's order.
    suffixes: [Stroke; 4],
}

impl EnglishStenoSystem {
    /// Creates the [`EnglishStenoSystem`].
    ///
    /// # Panics
    ///
    /// Panics if the builtin English keys do not form a valid [`StenoKeyboardLayout`], which is a
    /// bug.
    pub fn new() -> Self {
        let kbd = StenoKeyboardLayout::new(&english_system_keys(), Some(8..13)).unwrap();
        let stroke = |s: &str| kbd.parse_stroke(s).unwrap();
        Self {
            undo: stroke("*"),
            suffixes: ["-Z", "-D", "-S", "-G"].map(stroke),
            kbd,
        }
    }
}

impl Default for EnglishStenoSystem {
    fn default() -> Self {
        Self::new()
    }
}

impl StenoSystem for EnglishStenoSystem {
    fn keyboard(&self) -> &StenoKeyboardLayout {
        &self.kbd
    }

    fn hid_to_keys(&self, bits: u64) -> Vec<LetterWithSide> {
        // TODO: use a bit iterator over bits
        (0..64)
            .into_iter()
            .filter_map(|i| {
                if bits & (1u64 << i) == 0 {
                    return None;
                }
                // This is the physical key position, indirectly represented with English System key
                // names:
                let physical = plover_hid::STENO_KEY_CHART[i]?;
                let canonical = hid_key_to_canonical_english_system(physical)?;
                Some(canonical)
            })
            .collect::<Vec<_>>()
    }

    fn undo_stroke(&self) -> Option<Stroke> {
        Some(self.undo)
    }

    fn suffix_keys(&self) -> &[Stroke] {
        &self.suffixes
    }
}

/// Returns the English steno keys in steno order.
fn english_system_keys() -> Vec<LetterWithSide> {
    let s = r##"
        #
        S- T- K- P- W- H- R-
        A- O-
        *
        -E -U
        -F -R -P -B -L -G -T -S -D -Z
"##;

    keys::parse_keys(s).unwrap()
}

/// Maps a key name of [`plover_hid::STENO_KEY_CHART`] to an English steno key.
///
/// Returns `None` for an unknown name.
fn hid_key_to_canonical_english_system(physical: &str) -> Option<LetterWithSide> {
    match physical {
        "S1-" | "S2-" => Some(LetterWithSide::parse("S-").unwrap()),
        "*1" | "*2" | "*3" | "*4" => Some(LetterWithSide::parse("*").unwrap()),
        "#1" | "#2" | "#3" | "#4" | "#5" | "#6" | "#7" | "#8" | "#9" | "#A" | "#B" | "#C" => {
            Some(LetterWithSide::parse("#").unwrap())
        }
        "T-" => Some(LetterWithSide::parse("T-").unwrap()),
        "K-" => Some(LetterWithSide::parse("K-").unwrap()),
        "P-" => Some(LetterWithSide::parse("P-").unwrap()),
        "W-" => Some(LetterWithSide::parse("W-").unwrap()),
        "H-" => Some(LetterWithSide::parse("H-").unwrap()),
        "R-" => Some(LetterWithSide::parse("R-").unwrap()),
        "A-" => Some(LetterWithSide::parse("A-").unwrap()),
        "O-" => Some(LetterWithSide::parse("O-").unwrap()),
        "-E" => Some(LetterWithSide::parse("-E").unwrap()),
        "-U" => Some(LetterWithSide::parse("-U").unwrap()),
        "-F" => Some(LetterWithSide::parse("-F").unwrap()),
        "-R" => Some(LetterWithSide::parse("-R").unwrap()),
        "-P" => Some(LetterWithSide::parse("-P").unwrap()),
        "-B" => Some(LetterWithSide::parse("-B").unwrap()),
        "-L" => Some(LetterWithSide::parse("-L").unwrap()),
        "-G" => Some(LetterWithSide::parse("-G").unwrap()),
        "-T" => Some(LetterWithSide::parse("-T").unwrap()),
        "-S" => Some(LetterWithSide::parse("-S").unwrap()),
        "-D" => Some(LetterWithSide::parse("-D").unwrap()),
        "-Z" => Some(LetterWithSide::parse("-Z").unwrap()),
        _ => None,
    }
}
