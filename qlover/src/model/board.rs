//! Places of steno keys on a drawn keyboard, for showing strokes.

pub(crate) mod file;
#[cfg(test)]
mod test;

use std::sync::LazyLock;

use serde::{Deserialize, Serialize};

use self::file::DrawnKeyboard;
use crate::{
    input::{Machine, keyboard::SPACE, plover_hid},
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
    /// Asterisk of <https://stenokeyboards.com>, v1 or v2, or Picosteno of
    /// <https://nolltronics.com>, whose keys lie the same.
    Asterisk,
    /// Leversteno of <https://nollelectronics.com>.
    Leversteno,
    /// Multisteno of <https://nolltronics.com>, with its layout for Gemini PR.
    Multisteno,
    /// Ecosteno of <https://nolltronics.com>, with its layout for Gemini PR.
    Ecosteno,
    /// Jarne of <https://lim.au>, in its steno layer.
    Jarne,
    /// Jaffle of <https://lim.au>, in its steno layer, with the halves closer together.
    Jaffle,
    /// Mejiro 31 by JEEBIS27, with its layout for Gemini PR.
    #[serde(rename = "mejiro-31")]
    Mejiro31,
    /// US keyboard, for the machine [`Keyboard`](crate::input::Machine::Keyboard).
    Keyboard,
}

impl BoardShape {
    /// Every [`BoardShape`], in the order that a user interface lists them.
    pub const ALL: [Self; 11] = [
        Self::StenoMachine,
        Self::UniV4,
        Self::Polyglot,
        Self::Asterisk,
        Self::Leversteno,
        Self::Multisteno,
        Self::Ecosteno,
        Self::Jarne,
        Self::Jaffle,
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
            Self::Leversteno => "leversteno",
            Self::Multisteno => "multisteno",
            Self::Ecosteno => "ecosteno",
            Self::Jarne => "jarne",
            Self::Jaffle => "jaffle",
            Self::Mejiro31 => "mejiro-31",
            Self::Keyboard => "keyboard",
        }
    }

    /// Returns the kind of device that the drawn keyboard is, whose keymap its keys show.
    pub fn machine(self) -> Machine {
        self.drawn().map_or(Machine::PloverHid, |k| k.machine)
    }

    /// Returns what a user interface calls the shape.
    pub fn label(self) -> &'static str {
        self.drawn().map_or("Steno machine", |k| &k.name)
    }

    /// Returns the keyboard, or `None` for [`BoardShape::StenoMachine`], which stands for no single
    /// device and lies as the keys of the system.
    fn drawn(self) -> Option<&'static DrawnKeyboard> {
        match self {
            Self::StenoMachine => None,
            Self::UniV4 => Some(&UNI_V4),
            Self::Polyglot => Some(&POLYGLOT),
            Self::Asterisk => Some(&ASTERISK),
            Self::Leversteno => Some(&LEVERSTENO),
            Self::Multisteno => Some(&MULTISTENO),
            Self::Ecosteno => Some(&ECOSTENO),
            Self::Jarne => Some(&JARNE),
            Self::Jaffle => Some(&JAFFLE),
            Self::Mejiro31 => Some(&MEJIRO_31),
            Self::Keyboard => Some(&KEYBOARD),
        }
    }
}

/// Reads a keyboard that is built in.
fn builtin(text: &str) -> DrawnKeyboard {
    DrawnKeyboard::from_toml(text).unwrap_or_else(|e| unreachable!("the file is valid: {e}"))
}

/// Keyboard of [`BoardShape::UniV4`].
static UNI_V4: LazyLock<DrawnKeyboard> =
    LazyLock::new(|| builtin(include_str!("board/uni-v4.toml")));

/// Keyboard of [`BoardShape::Polyglot`].
static POLYGLOT: LazyLock<DrawnKeyboard> =
    LazyLock::new(|| builtin(include_str!("board/polyglot.toml")));

/// Keyboard of [`BoardShape::Asterisk`].
static ASTERISK: LazyLock<DrawnKeyboard> =
    LazyLock::new(|| builtin(include_str!("board/asterisk.toml")));

/// Keyboard of [`BoardShape::Leversteno`].
static LEVERSTENO: LazyLock<DrawnKeyboard> =
    LazyLock::new(|| builtin(include_str!("board/leversteno.toml")));

/// Keyboard of [`BoardShape::Multisteno`].
static MULTISTENO: LazyLock<DrawnKeyboard> =
    LazyLock::new(|| builtin(include_str!("board/multisteno.toml")));

/// Keyboard of [`BoardShape::Ecosteno`].
static ECOSTENO: LazyLock<DrawnKeyboard> =
    LazyLock::new(|| builtin(include_str!("board/ecosteno.toml")));

/// Keyboard of [`BoardShape::Jarne`].
static JARNE: LazyLock<DrawnKeyboard> = LazyLock::new(|| builtin(include_str!("board/jarne.toml")));

/// Keyboard of [`BoardShape::Jaffle`].
static JAFFLE: LazyLock<DrawnKeyboard> =
    LazyLock::new(|| builtin(include_str!("board/jaffle.toml")));

/// Keyboard of [`BoardShape::Mejiro31`].
static MEJIRO_31: LazyLock<DrawnKeyboard> =
    LazyLock::new(|| builtin(include_str!("board/mejiro-31.toml")));

/// Keyboard of [`BoardShape::Keyboard`].
static KEYBOARD: LazyLock<DrawnKeyboard> =
    LazyLock::new(|| builtin(include_str!("board/keyboard.toml")));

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

/// Returns every key of a [`Machine`] by its bit, with a place to show it at.
///
/// Those of a keyboard lie as on a US one. The other machines come in many shapes, so theirs lie as
/// on a steno machine, with the keys that it lacks in rows below.
pub fn key_places(machine: Machine) -> Vec<(usize, Place)> {
    const RIGHT: u16 = 7 * KEY;
    const COLUMNS: u16 = 12;
    if machine == Machine::Keyboard {
        let keys = KEYBOARD.keys.iter();
        return keys.filter_map(|k| Some((k.bit?, k.place))).collect();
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
    /// Steno key of each key of [`Machine::Keyboard`], by its bit.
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

    /// Returns the steno key of a key of a machine, by its bit.
    fn get(&self, machine: Machine, bit: usize) -> Option<usize> {
        match machine {
            Machine::Keyboard => self.keyboard[bit],
            Machine::PloverHid | Machine::GeminiPr => self.hid[machine.hid_bit(bit)?],
        }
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
        let mut keys = match shape.drawn() {
            None => machine(layout).unwrap_or_default(),
            Some(drawn) => drawn
                .keys
                .iter()
                .map(|key| {
                    let index = key.bit.and_then(|bit| keymap.get(drawn.machine, bit));
                    (index, key)
                })
                .filter(|(index, key)| index.is_some() || !key.optional)
                .map(|(index, key)| BoardKey {
                    index,
                    letter: index.map_or(' ', |i| layout.keys[i].letter),
                    place: key.place,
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
