//! Places of steno keys on a drawn keyboard, for showing strokes.

#[cfg(test)]
mod test;

use serde::{Deserialize, Serialize};

use crate::{
    input::{
        Machine,
        keyboard::{KEYS, SPACE},
        plover_hid,
    },
    model::{
        keymap::DeviceKeys,
        keys::{KeySide, LetterWithSide, StenoKeyboardLayout},
    },
};

/// Length of a plain key in the units of a [`Place`], fine enough for the offsets between rows.
pub const KEY: u16 = 4;

/// Place of a key on the board from the top left, in units of which a plain key takes [`KEY`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Place {
    /// Left edge.
    pub x: u16,
    /// Top edge.
    pub y: u16,
    /// Width.
    pub width: u16,
    /// Height.
    pub height: u16,
}

impl Place {
    /// Returns the [`Place`] of a plain key.
    const fn key(x: u16, y: u16) -> Self {
        Self {
            x,
            y,
            width: KEY,
            height: KEY,
        }
    }
}

/// Key of a [`Board`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct BoardKey {
    /// Index of the steno key in its [`StenoKeyboardLayout`], as in a paper tape, or `None` for a
    /// key without a use in the system.
    ///
    /// A steno key can have several keys.
    pub index: Option<usize>,
    /// Letter of the steno key, or a space without one.
    pub letter: char,
    /// Where the key is.
    pub place: Place,
}

/// Keyboard that a [`Board`] is drawn as.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(rename_all = "kebab-case")]
pub enum BoardShape {
    /// Machine of a stenographer, with one wide number bar.
    #[default]
    StenoMachine,
    /// Uni v4 of <https://stenokeyboards.com>.
    #[serde(rename = "uni-v4")]
    UniV4,
    /// Polyglot of <https://stenokeyboards.com>, in its steno mode.
    Polyglot,
    /// Asterisk of <https://stenokeyboards.com>, v1 or v2.
    Asterisk,
    /// Mejiro 31 by JEEBIS27, with its layout for Gemini PR.
    #[serde(rename = "mejiro-31")]
    Mejiro31,
    /// US keyboard, for the machine [`Keyboard`](crate::input::Machine::Keyboard).
    Keyboard,
}

impl BoardShape {
    /// Every [`BoardShape`], in the order that a user interface lists them.
    pub const ALL: [Self; 6] = [
        Self::StenoMachine,
        Self::UniV4,
        Self::Polyglot,
        Self::Asterisk,
        Self::Mejiro31,
        Self::Keyboard,
    ];

    /// Returns the name of the shape in the configuration file, such as `uni-v4`.
    pub fn name(self) -> &'static str {
        match self {
            Self::StenoMachine => "steno-machine",
            Self::UniV4 => "uni-v4",
            Self::Polyglot => "polyglot",
            Self::Asterisk => "asterisk",
            Self::Mejiro31 => "mejiro-31",
            Self::Keyboard => "keyboard",
        }
    }

    /// Returns the kind of device that the drawn keyboard is, whose keymap its keys show.
    pub fn machine(self) -> Machine {
        match self {
            Self::StenoMachine | Self::UniV4 | Self::Polyglot | Self::Asterisk => {
                Machine::PloverHid
            }
            Self::Mejiro31 => Machine::GeminiPr,
            Self::Keyboard => Machine::Keyboard,
        }
    }

    /// Returns what a user interface calls the shape.
    pub fn label(self) -> &'static str {
        match self {
            Self::StenoMachine => "Steno machine",
            Self::UniV4 => "Uni v4",
            Self::Polyglot => "Polyglot",
            Self::Asterisk => "Asterisk",
            Self::Mejiro31 => "Mejiro 31",
            Self::Keyboard => "Keyboard",
        }
    }

    /// Returns the steno key of each key of the device, by its index in a [`DeviceKeymap`], or
    /// `None` for [`BoardShape::StenoMachine`], which stands for no single device.
    fn keys(self, keymap: &DeviceKeymap) -> Option<Vec<(Option<usize>, Place)>> {
        let named = match self {
            Self::StenoMachine => return None,
            Self::UniV4 => uni_v4(),
            Self::Polyglot => polyglot(),
            Self::Asterisk => asterisk(),
            Self::Mejiro31 => mejiro_31(),
            Self::Keyboard => {
                let keys = keyboard().into_iter();
                let keys = keys.map(|(bit, place)| (bit, keymap.keyboard[bit], place));
                return Some(
                    keys.filter(|&(bit, index, _)| bit != SPACE || index.is_some())
                        .map(|(_, index, place)| (index, place))
                        .collect(),
                );
            }
        };
        let index = |name| keymap.hid[plover_hid::key_bit(name)?];
        let keys = named.into_iter();
        Some(
            keys.map(|(name, place)| (name.and_then(index), place))
                .collect(),
        )
    }
}

/// Places plain keys next to each other from a place on.
fn row(
    x: u16,
    y: u16,
    names: &'static [&'static str],
) -> impl Iterator<Item = (Option<&'static str>, Place)> {
    (0..)
        .zip(names)
        .map(move |(i, &name)| (Some(name), Place::key(x + i * KEY, y)))
}

/// Returns the keys of a Uni v4.
fn uni_v4() -> Vec<(Option<&'static str>, Place)> {
    const RIGHT: u16 = 6 * KEY;
    const THUMBS: u16 = 2 * KEY + KEY / 2;
    [
        row(0, 0, &["S1-", "T-", "P-", "H-", "*1"]),
        row(RIGHT, 0, &["*3", "-F", "-P", "-L", "-T", "-D"]),
        row(0, KEY, &["S2-", "K-", "W-", "R-", "*2"]),
        row(RIGHT, KEY, &["*4", "-R", "-B", "-G", "-S", "-Z"]),
        row(2 * KEY, THUMBS, &["#1", "A-", "O-"]),
        row(RIGHT, THUMBS, &["-E", "-U", "#2"]),
    ]
    .into_iter()
    .flatten()
    .collect()
}

/// Returns the keys of a Polyglot.
fn polyglot() -> Vec<(Option<&'static str>, Place)> {
    const RIGHT: u16 = 7 * KEY;
    const THUMBS: u16 = 3 * KEY;
    // Keys that type or switch modes instead of stroking: the left column and the third row.
    let others = [(0, 0), (0, KEY)]
        .into_iter()
        .chain((0..6).flat_map(|i| [(i * KEY, 2 * KEY), (RIGHT + i * KEY, 2 * KEY)]))
        .map(|(x, y)| (None, Place::key(x, y)));
    [
        row(KEY, 0, &["S1-", "T-", "P-", "H-", "*1"]),
        row(RIGHT, 0, &["*3", "-F", "-P", "-L", "-T", "-D"]),
        row(KEY, KEY, &["S2-", "K-", "W-", "R-", "*2"]),
        row(RIGHT, KEY, &["*4", "-R", "-B", "-G", "-S", "-Z"]),
        row(3 * KEY, THUMBS, &["#1", "A-", "O-"]),
        row(RIGHT, THUMBS, &["-E", "-U", "#2"]),
    ]
    .into_iter()
    .flatten()
    .chain(others)
    .collect()
}

/// Returns the keys of an Asterisk, with a number bar over four keys of each hand.
fn asterisk() -> Vec<(Option<&'static str>, Place)> {
    const RIGHT: u16 = 8 * KEY;
    const THUMBS: u16 = 3 * KEY + KEY / 2;
    let bar = |name, x| {
        let place = Place {
            width: 4 * KEY,
            ..Place::key(x, 0)
        };
        (Some(name), place)
    };
    let star = |name, x| {
        let place = Place {
            height: 2 * KEY,
            ..Place::key(x, KEY)
        };
        (Some(name), place)
    };
    [
        row(0, KEY, &["S1-", "T-", "P-", "H-"]),
        row(RIGHT, KEY, &["-F", "-P", "-L", "-T", "-D"]),
        row(0, 2 * KEY, &["S2-", "K-", "W-", "R-"]),
        row(RIGHT, 2 * KEY, &["-R", "-B", "-G", "-S", "-Z"]),
        row(3 * KEY, THUMBS, &["A-", "O-"]),
        row(RIGHT - KEY, THUMBS, &["-E", "-U"]),
    ]
    .into_iter()
    .flatten()
    .chain([
        bar("#1", 0),
        bar("#2", RIGHT),
        star("*1", 4 * KEY),
        star("*3", RIGHT - KEY),
    ])
    .collect()
}

/// Returns the keys of a Mejiro 31.
fn mejiro_31() -> Vec<(Option<&'static str>, Place)> {
    const RIGHT: u16 = 7 * KEY;
    const THUMBS: u16 = 2 * KEY + KEY / 2;
    const VOWELS: u16 = THUMBS + KEY;
    let wide = |name, x| {
        let place = Place {
            width: 2 * KEY,
            ..Place::key(x, THUMBS)
        };
        (Some(name), place)
    };
    // The key in the middle switches the layers of the device.
    let layer = (None, Place::key(6 * KEY, VOWELS));
    [
        row(0, 0, &["#1", "S1-", "T-", "P-", "H-", "*1"]),
        row(RIGHT, 0, &["*3", "-F", "-P", "-L", "-T", "-D"]),
        row(0, KEY, &["#2", "S2-", "K-", "W-", "R-", "*2"]),
        row(RIGHT, KEY, &["*4", "-R", "-B", "-G", "-S", "-Z"]),
        row(4 * KEY, VOWELS, &["A-", "O-"]),
        row(RIGHT, VOWELS, &["-E", "-U"]),
    ]
    .into_iter()
    .flatten()
    .chain([wide("#3", 4 * KEY), wide("#4", RIGHT), layer])
    .collect()
}

/// Returns the [`KEYS`] of a US keyboard and the space bar, by their bits.
fn keyboard() -> Vec<(usize, Place)> {
    // Keys of each row and the offset of its first one.
    const ROWS: [(&str, u16); 4] = [
        ("1234567890-=", 0),
        ("qwertyuiop[]\\", KEY / 2),
        ("asdfghjkl;'", 3 * KEY / 4),
        ("zxcvbnm,./", KEY + KEY / 4),
    ];
    let space = Place {
        width: 6 * KEY,
        ..Place::key(3 * KEY, 4 * KEY)
    };
    let keys = KEYS.iter().enumerate().filter_map(|(bit, &(c, _))| {
        (0..).zip(ROWS).find_map(|(y, (keys, x))| {
            let column = u16::try_from(keys.chars().position(|k| k == c)?).ok()?;
            Some((bit, Place::key(x + column * KEY, y * KEY)))
        })
    });
    keys.chain([(SPACE, space)]).collect()
}

/// Returns every key of a [`Machine`] by its bit, with a place to show it at.
///
/// Those of a keyboard lie as on a US one. The other machines come in many shapes, so theirs lie as
/// on a steno machine, with the keys that it lacks in rows below.
pub fn key_places(machine: Machine) -> Vec<(usize, Place)> {
    const RIGHT: u16 = 7 * KEY;
    const COLUMNS: u16 = 12;
    if machine == Machine::Keyboard {
        return keyboard();
    }
    let mut keys = [
        row(0, 0, &["#1", "#2", "#3", "#4", "#5", "#6"]),
        row(RIGHT, 0, &["#7", "#8", "#9", "#A", "#B", "#C"]),
        row(KEY, KEY, &["S1-", "T-", "P-", "H-", "*1"]),
        row(RIGHT, KEY, &["*3", "-F", "-P", "-L", "-T", "-D"]),
        row(KEY, 2 * KEY, &["S2-", "K-", "W-", "R-", "*2"]),
        row(RIGHT, 2 * KEY, &["*4", "-R", "-B", "-G", "-S", "-Z"]),
        row(4 * KEY, 3 * KEY, &["A-", "O-"]),
        row(RIGHT, 3 * KEY, &["-E", "-U"]),
    ]
    .into_iter()
    .flatten()
    .filter_map(|(name, place)| Some((machine.key_bit(name?)?, place)))
    .collect::<Vec<_>>();
    let others = (0..64)
        .rev()
        .filter(|&bit| machine.key_name(bit).is_some())
        .filter(|&bit| keys.iter().all(|k| k.0 != bit))
        .collect::<Vec<_>>();
    let place = |i: u16| Place::key(i % COLUMNS * KEY, (4 + i / COLUMNS) * KEY + KEY / 2);
    keys.extend((0..).zip(others).map(|(i, bit)| (bit, place(i))));
    keys
}

/// Index of the steno key in its [`StenoKeyboardLayout`] for each key of a drawn keyboard.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceKeymap {
    /// Steno key of each bit of a Plover HID report.
    hid: [Option<usize>; 64],
    /// Steno key of each of [`KEYS`], and of the space bar.
    keyboard: [Option<usize>; SPACE + 1],
}

impl DeviceKeymap {
    /// Reads the keymap of [`DeviceKeys`].
    ///
    /// Each key of another keyboard than the device shows what the key that stands for it presses.
    pub fn of(layout: &StenoKeyboardLayout, keys: &DeviceKeys) -> Self {
        let machine = keys.machine();
        let index = |bit| {
            let key = keys.get(bit)?;
            layout.keys.iter().position(|&k| k == key)
        };
        let mut hid = [None; 64];
        for bit in 0..64 {
            if let Some(hid_bit) = machine.hid_bit(bit) {
                hid[hid_bit] = index(bit);
            }
        }
        let mut keymap = Self::from_hid(hid);
        if machine == Machine::Keyboard {
            keymap.keyboard = std::array::from_fn(index);
        }
        keymap
    }

    /// Maps the keys of a keyboard as those of Plover HID that they stand for.
    fn from_hid(hid: [Option<usize>; 64]) -> Self {
        let keyboard = std::array::from_fn(|bit| hid[Machine::Keyboard.hid_bit(bit)?]);
        Self { hid, keyboard }
    }

    /// Maps each device key to the steno key that it is named after, as `S1-` to `S-`, to show the
    /// keys of a layout without a system.
    pub(crate) fn by_name(layout: &StenoKeyboardLayout) -> Self {
        Self::from_hid(std::array::from_fn(|bit| {
            let name = plover_hid::key_name(bit)?;
            let name = match name.chars().next()? {
                '#' => "#".to_owned(),
                _ => name.replace(|c: char| c.is_ascii_digit(), ""),
            };
            let key = LetterWithSide::parse(&name)?;
            layout.keys.iter().position(|&k| k == key)
        }))
    }
}

/// Keys of a [`StenoKeyboardLayout`] with their places.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Board {
    /// Keys, none of which overlap.
    pub keys: Vec<BoardKey>,
    /// Width in the units of a [`Place`].
    pub width: u16,
    /// Height in the units of a [`Place`].
    pub height: u16,
}

/// Rows of a steno machine for the keys of English Stenotype, below the number bar: the letter of
/// each column, or a space where the key above goes on.
const ROWS: [(u16, [(u16, &str); 2]); 3] = [
    (1, [(0, "STPH*"), (5, "FPLTD")]),
    (2, [(1, "KWR"), (5, "RBGSZ")]),
    (3, [(2, "AO"), (5, "EU")]),
];

/// Returns the place of a key of a steno machine, or `None` for a key that English lacks.
fn machine_place(key: LetterWithSide) -> Option<Place> {
    if key.letter == '#' {
        return Some(Place {
            width: 10 * KEY,
            ..Place::key(0, 0)
        });
    }
    ROWS.iter().find_map(|&(y, halves)| {
        halves.iter().enumerate().find_map(|(half, &(x, letters))| {
            let side = match half {
                _ if key.letter == '*' => KeySide::None,
                0 => KeySide::Left,
                _ => KeySide::Right,
            };
            let column = letters.chars().position(|c| c == key.letter)?;
            // `S-` and `*` take both rows.
            let tall = y == 1 && (column == 0 && half == 0 || key.letter == '*');
            (key.side == side).then_some(Place {
                height: if tall { 2 * KEY } else { KEY },
                ..Place::key((x + u16::try_from(column).ok()?) * KEY, y * KEY)
            })
        })
    })
}

/// Places the keys of a layout as on a steno machine, or returns `None` if the layout has keys that
/// the machine lacks or two at one place.
fn machine(layout: &StenoKeyboardLayout) -> Option<Vec<BoardKey>> {
    let keys = (0..)
        .zip(&*layout.keys)
        .map(|(i, &key)| {
            Some(BoardKey {
                index: Some(i),
                letter: key.letter,
                place: machine_place(key)?,
            })
        })
        .collect::<Option<Vec<_>>>()?;
    let mut places = keys
        .iter()
        .map(|k| (k.place.x, k.place.y))
        .collect::<Vec<_>>();
    places.sort_unstable();
    places.windows(2).all(|w| w[0] != w[1]).then_some(keys)
}

impl Board {
    /// Places the keys of a layout as on a keyboard.
    ///
    /// Keys that the keyboard lacks go to a row below it. If any do on a
    /// [`BoardShape::StenoMachine`], all are in one row.
    pub fn new(layout: &StenoKeyboardLayout, keymap: &DeviceKeymap, shape: BoardShape) -> Self {
        let mut keys = match shape.keys(keymap) {
            None => machine(layout).unwrap_or_default(),
            Some(keys) => keys
                .into_iter()
                .map(|(index, place)| BoardKey {
                    index,
                    letter: index.map_or(' ', |i| layout.keys[i].letter),
                    place,
                })
                .collect(),
        };
        let below = bottom(&keys);
        let missing = (0..layout.keys.len())
            .filter(|&i| keys.iter().all(|k| k.index != Some(i)))
            .collect::<Vec<_>>();
        keys.extend((0..).zip(missing).map(|(x, i)| BoardKey {
            index: Some(i),
            letter: layout.keys[i].letter,
            place: Place::key(x * KEY, below),
        }));
        Self {
            width: keys
                .iter()
                .map(|k| k.place.x + k.place.width)
                .max()
                .unwrap_or(0),
            height: bottom(&keys),
            keys,
        }
    }
}

/// Returns the bottom edge of the lowest key.
fn bottom(keys: &[BoardKey]) -> u16 {
    keys.iter()
        .map(|k| k.place.y + k.place.height)
        .max()
        .unwrap_or(0)
}
