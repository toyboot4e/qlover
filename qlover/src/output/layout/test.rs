use proptest::prelude::*;
use test_strategy::proptest;

use super::{LayoutChars, parse_list, split};

/// Layouts with their variants, by names as XKB has them.
fn layouts() -> impl Strategy<Value = Vec<(String, Vec<String>)>> {
    let variants = prop::collection::vec("[a-z][a-z0-9_-]{0,8}", 0..4);
    prop::collection::btree_map("[a-z]{2,3}", variants, 0..6)
        .prop_map(|layouts| layouts.into_iter().collect())
}

#[proptest]
fn the_list_has_every_layout_with_its_variants(
    #[strategy(layouts())] layouts: Vec<(String, Vec<String>)>,
    #[strategy(any::<prop::sample::Index>())] start: prop::sample::Index,
) {
    let mut variants = layouts
        .iter()
        .flat_map(|(layout, variants)| variants.iter().map(move |v| (layout, v)))
        .collect::<Vec<_>>();
    // The file has them in an order of its own.
    if !variants.is_empty() {
        let start = start.index(variants.len());
        variants.rotate_left(start);
    }
    let mut text = "! model\n  pc104           Generic 104-key PC\n\n! layout\n".to_owned();
    for (layout, _) in &layouts {
        text += &format!("  {layout}              Some language ({layout})\n");
    }
    text += "  custom          A user-defined custom Layout\n\n! variant\n";
    for (layout, variant) in variants {
        text += &format!("  {variant}             {layout}: Name: (with a colon)\n");
    }
    text += "\n! option\n  grp             Switching to another layout\n";

    let mut expected = Vec::new();
    for (layout, variants) in &layouts {
        expected.push((layout.as_str(), ""));
        expected.extend(variants.iter().map(|v| (layout.as_str(), v.as_str())));
    }
    let found = parse_list(&text);
    let mut found = found.iter().map(|n| split(n).unwrap()).collect::<Vec<_>>();
    expected.sort_unstable();
    found.sort_unstable();
    prop_assert_eq!(found, expected);
}

#[test]
fn names_that_no_layout_has_are_refused() {
    assert_eq!(split("us"), Some(("us", "")));
    assert_eq!(split("de(neo)"), Some(("de", "neo")));
    assert_eq!(split("us(dvorak-intl)"), Some(("us", "dvorak-intl")));
    for name in [
        "", "de()", "(neo)", "de(neo", "de)", "us,de", "d\0e", "a b", "de(a)(b)",
    ] {
        assert_eq!(split(name), None, "{name:?}");
    }
}

/// Checks that a layout has its characters and those that other keys type, and no more.
#[proptest]
fn a_layout_has_only_its_characters(
    #[strategy(prop::collection::hash_set(any::<char>(), 0..8))] chars: std::collections::HashSet<
        char,
    >,
    other: char,
    #[strategy(0..128u8)] ascii: u8,
) {
    let layout = LayoutChars::new(chars.iter().copied());
    for c in chars.iter().copied().chain([other, ascii.into()]) {
        let has_key = chars.contains(&c) || "\n\r\t".contains(c);
        prop_assert_eq!(layout.contains(c), has_key, "{:?}", c);
    }
}
