use proptest::prelude::*;
use qlover_core::{
    dictionary::Dictionary,
    keyboard::{Event, Keyboard, events},
    spelling::Spelling,
    table::{Options, Table, TableError as ReadError, VERSION, read::Reader, words::Words},
};
use regex::Regex;
use rustc_hash::FxHashMap;
use test_strategy::proptest;

use super::{TableError, Writer, pattern, write_parts, write_words};
use crate::{
    Engine,
    input::chord::ChordMode,
    model::{
        dictionary::{Dictionaries, Outline, Output, StenoDictionary},
        formatting::{FormatOptions, test::TEXTS},
        keys::{StenoKeyboardLayout, Stroke},
        systems::{
            StenoSystem,
            data::DataSystem,
            test::{affixes, english, other},
        },
    },
};

/// Settings of the tests.
const OPTIONS: Options = Options {
    format: FormatOptions {
        spaces_after: false,
        start_capitalized: false,
        start_attached: false,
    },
    chord_mode: ChordMode::AllKeysUp,
    undo_levels: 100,
};

/// Texts that switch output or hide an entry.
const SWITCHES: &[&str] = &[
    "{PLOVER:suspend}",
    "{PLOVER:resume}",
    "{plover:deleted}",
    "é",
];

/// Any stroke over a few of the lowest keys of a system, so that random dictionaries interact.
fn stroke() -> impl Strategy<Value = Stroke> {
    prop_oneof![
        4 => (1_u64..16).prop_map(Stroke::from_bits),
        1 => (1_u64..1 << 18).prop_map(Stroke::from_bits),
    ]
}

/// Any system of the tests.
fn system() -> impl Strategy<Value = DataSystem> {
    prop_oneof![Just(english()), Just(other()), Just(affixes())]
}

/// Any entries of outlines up to a length.
fn entries(
    longest: usize,
    count: usize,
) -> impl Strategy<Value = Vec<(Vec<Stroke>, &'static str)>> {
    let outline = prop::collection::vec(stroke(), 1..=longest);
    let text = prop::sample::select([TEXTS, SWITCHES].concat());
    prop::collection::vec((outline, text), 0..=count)
}

/// Parts of a random dictionary: entries, sustained entries, whether it is enabled, and texts of a
/// bank.
type Parts = (
    Vec<(Vec<Stroke>, &'static str)>,
    Vec<(Vec<Stroke>, &'static str)>,
    bool,
    Option<Vec<(u64, String)>>,
);

/// Any parts of dictionaries in search order.
fn parts() -> impl Strategy<Value = Vec<Parts>> {
    let sustained = prop_oneof![2 => Just(Vec::new()), 1 => entries(1, 6)];
    let bank = prop::collection::vec((0_u64..8, "[a-z]{0,3}"), 0..=6);
    let bank = prop::option::weighted(0.3, bank);
    let dictionary = (entries(3, 20), sustained, prop::bool::weighted(0.8), bank);
    prop::collection::vec(dictionary, 0..=4)
}

/// Builds dictionaries from their parts.
fn dictionaries(parts: Vec<Parts>, layout: &StenoKeyboardLayout) -> Dictionaries {
    let map = |entries: Vec<(Vec<Stroke>, &str)>| {
        let entries = entries.into_iter();
        entries
            .map(|(outline, text)| {
                let outline = Outline::from_strokes(&outline, layout);
                (outline, Output::String(text.to_owned()))
            })
            .collect::<FxHashMap<_, _>>()
    };
    let build = |(entries, sustained, enabled, bank): Parts| {
        let mut dictionary = match bank {
            Some(outputs) => {
                let banks = [0b111, 0b1_1000].map(Stroke::from_bits).map(|keys| {
                    let outputs = outputs.iter();
                    let outputs =
                        outputs.map(|(bits, text)| (Stroke::from_bits(*bits) & keys, text.clone()));
                    (keys, outputs.collect())
                });
                let mut dictionary = StenoDictionary::from_banks_json("[]", layout).unwrap();
                dictionary.banks.as_mut().unwrap().banks = banks.into();
                for (outline, output) in map(entries) {
                    dictionary.insert(outline, output);
                }
                dictionary
            }
            None => StenoDictionary::new(map(entries)),
        };
        dictionary.sustained = map(sustained);
        dictionary.enabled = enabled;
        dictionary
    };
    Dictionaries {
        stack: parts.into_iter().map(build).collect(),
    }
}

/// Writes the table of a system with dictionaries.
fn table_of(system: &DataSystem, dicts: &Dictionaries, options: Options) -> Vec<u8> {
    write_parts(system, dicts, options, true).unwrap()
}

#[proptest]
fn a_table_finds_what_the_dictionaries_do(
    #[strategy(system())] system: DataSystem,
    #[strategy(parts())] parts: Vec<Parts>,
    #[strategy(prop::collection::vec(prop::collection::vec(stroke(), 1..=4), 40))] outlines: Vec<
        Vec<Stroke>,
    >,
) {
    let layout = system.keyboard();
    let known = parts.iter().flat_map(|p| p.0.iter().chain(&p.1));
    let known = known
        .map(|(outline, _)| outline.clone())
        .collect::<Vec<_>>();
    let dicts = dictionaries(parts, layout);
    let bytes = table_of(&system, &dicts, OPTIONS);
    let table = Table::new(&bytes).unwrap();

    prop_assert_eq!(table.longest_outline(), Dictionary::longest_outline(&dicts));
    for outline in outlines.iter().chain(&known) {
        let found = Dictionary::get(&dicts, outline, layout);
        prop_assert_eq!(table.get(outline, table.keyboard()), found.clone());
        let Some(last) = found else { continue };
        for next in outlines.iter().chain(&known) {
            prop_assert_eq!(
                table.get_sustained(next[0], outline, &last, table.keyboard()),
                Dictionary::get_sustained(&dicts, next[0], outline, &last, layout)
            );
        }
    }
}

#[proptest]
fn a_keyboard_types_what_the_engine_does(
    #[strategy(system())] system: DataSystem,
    #[strategy(parts())] parts: Vec<Parts>,
    #[strategy(prop::collection::vec(stroke(), 0..=30))] strokes: Vec<Stroke>,
    spaces_after: bool,
    start_capitalized: bool,
    start_attached: bool,
    #[strategy(1_u16..=5)] undo_levels: u16,
) {
    let format = FormatOptions {
        spaces_after,
        start_capitalized,
        start_attached,
    };
    let options = Options {
        format,
        undo_levels,
        ..OPTIONS
    };
    let dicts = dictionaries(parts, system.keyboard());
    let bytes = table_of(&system, &dicts, options);
    let mut keyboard = Keyboard::new(Table::new(&bytes).unwrap());
    let undo = system.undo_stroke().unwrap();
    let mut engine = Engine::new(Box::new(system), options.chord_mode);
    engine.dicts = dicts;
    engine.set_format_options(format);
    engine.set_undo_levels(undo_levels.into());

    for stroke in strokes.into_iter().flat_map(|s| [s, s, undo]) {
        let expected = engine.stroke(stroke).1.into_iter().flat_map(events);
        prop_assert_eq!(keyboard.stroke(stroke), expected.collect::<Vec<Event>>());
    }
}

#[proptest]
fn a_table_reads_keys_as_the_system_does(#[strategy(system())] system: DataSystem, bits: u64) {
    let bytes = table_of(&system, &Dictionaries::default(), OPTIONS);
    let table = Table::new(&bytes).unwrap();
    let strokes = [&system as &dyn StenoSystem, &table]
        .map(|s| s.keyboard().stroke_from_keys(&s.hid_to_keys(bits)));
    prop_assert_eq!(strokes[0], strokes[1]);
    prop_assert_eq!(table.name(), system.name());
    prop_assert_eq!(table.undo_stroke(), system.undo_stroke());
    prop_assert_eq!(table.suffix_keys(), system.suffix_keys());
    prop_assert_eq!(table.options, OPTIONS);
}

#[proptest]
fn a_table_spells_as_the_orthography_does(
    #[strategy("(cat|box|cit|happ|gentl|bak|run|sens|Ré|[a-z]{0,4})(y|e|s|)")] word: String,
    #[strategy("s|ed|ing|ness|ly|able|ability|[a-z]{0,3}")] suffix: String,
) {
    let system = english();
    let orthography = system.orthography();
    let bytes = table_of(&system, &Dictionaries::default(), OPTIONS);
    let table = Table::new(&bytes).unwrap();
    prop_assert_eq!(table.alias(&suffix), orthography.alias(&suffix));
    prop_assert_eq!(
        table.spellings(&word, &suffix),
        orthography.spellings(&word, &suffix)
    );
    prop_assert_eq!(
        table.add_suffix(&word, &suffix),
        orthography.add_suffix(&word, &suffix)
    );
}

#[proptest]
fn a_table_ranks_the_words_of_the_list(
    #[strategy(prop::collection::hash_map("[a-zé]{1,6}", 0_u32..=255, 1..=200))]
    ranks: std::collections::HashMap<String, u32>,
) {
    let ranks = ranks.into_iter().collect::<FxHashMap<_, _>>();
    let mut w = Writer::default();
    write_words(&mut w, &ranks).unwrap();
    let words = Words::new(Reader::new(&w.bytes)).unwrap();
    for (word, rank) in &ranks {
        prop_assert_eq!(words.rank(word), Some(*rank));
    }
    prop_assert_eq!(words.rank("no such word"), None);
}

#[test]
fn a_rank_that_does_not_fit_is_refused() {
    let ranks = FxHashMap::from_iter([("word".to_owned(), 256)]);
    let error = write_words(&mut Writer::default(), &ranks).unwrap_err();
    assert!(matches!(error, TableError::Rank(256)));
}

/// Any regular expression that keyboards match, over few letters so that they match often.
fn regexes() -> impl Strategy<Value = String> {
    let atom = prop::sample::select(&["a", "b", "é", ".", "[ab]", "[^a]", "^", "$", "\\w", ""][..]);
    atom.prop_map(str::to_owned)
        .prop_recursive(4, 16, 3, |inner| {
            let repeat = prop::sample::select(&["*", "+", "?", "*?", "+?", "??", "{2}"][..]);
            prop_oneof![
                prop::collection::vec(inner.clone(), 1..=3).prop_map(|parts| parts.concat()),
                prop::collection::vec(inner.clone(), 1..=3)
                    .prop_map(|parts| format!("(?:{})", parts.join("|"))),
                inner.clone().prop_map(|inner| format!("({inner})")),
                (inner, repeat).prop_map(|(inner, repeat)| format!("(?:{inner}){repeat}")),
            ]
        })
}

#[proptest]
fn patterns_match_as_the_regex_crate_does(
    #[strategy(regexes())] regex: String,
    #[strategy("[abéA]{0,8}")] text: String,
) {
    let anchored = pattern::anchored(&regex);
    let mut w = Writer::default();
    pattern::write(&mut w, &anchored, false).unwrap();
    let found = qlover_core::table::pattern::Pattern::new(&w.bytes, 0).unwrap();
    let expected = Regex::new(&anchored).unwrap().captures(&text).map(|c| {
        c.iter()
            .map(|group| group.map(|g| g.range()))
            .collect::<Vec<_>>()
    });
    prop_assert_eq!(found.captures(&text), expected);
}

#[proptest]
fn damaged_tables_do_not_panic(
    #[strategy(parts())] parts: Vec<Parts>,
    #[strategy(prop::collection::vec((any::<prop::sample::Index>(), any::<u8>()), 1..=8))]
    damage: Vec<(prop::sample::Index, u8)>,
    end: prop::sample::Index,
    #[strategy(prop::collection::vec(stroke(), 0..=10))] strokes: Vec<Stroke>,
) {
    let system = english();
    let dicts = dictionaries(parts, system.keyboard());
    let mut bytes = write_parts(&system, &dicts, OPTIONS, false).unwrap();
    prop_assert!(Table::new(&bytes[..end.index(bytes.len())]).is_err());
    for (at, byte) in damage {
        let at = at.index(bytes.len());
        bytes[at] = byte;
    }
    if let Ok(table) = Table::new(&bytes) {
        let mut keyboard = Keyboard::new(table);
        for stroke in strokes {
            keyboard.stroke(stroke);
        }
    }
}

#[test]
fn a_table_of_another_version_is_told_apart() {
    let mut bytes = table_of(&english(), &Dictionaries::default(), OPTIONS);
    // Flash after a table is not a part of it.
    bytes.extend([0xFF; 16]);
    assert!(Table::new(&bytes).is_ok());
    bytes[4] += 1;
    let error = Table::new(&bytes).unwrap_err();
    assert_eq!(error, ReadError::Version(VERSION + 1));
    bytes[0] = 0;
    assert_eq!(Table::new(&bytes).unwrap_err(), ReadError::Magic);
}

#[test]
fn a_word_boundary_is_refused() {
    let error = pattern::write(&mut Writer::default(), r"a\b", false).unwrap_err();
    assert!(matches!(error, TableError::UnsupportedPattern(..)));
}
