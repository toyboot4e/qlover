use test_strategy::proptest;

use crate::model::formatting::{Case, meta::Meta};

#[proptest]
fn parses_any_text(meta: String) {
    let _ = Meta::parse(&meta);
}

#[test]
fn parses_metas_like_plover() {
    let cases: &[(&str, Option<Meta>)] = &[
        (",", Some(Meta::Comma(","))),
        (":", Some(Meta::Comma(":"))),
        (".", Some(Meta::Stop("."))),
        ("-|", Some(Meta::Case(Case::CapFirstWord))),
        ("*<", Some(Meta::RetroCase(Case::UpperFirstWord))),
        ("$", Some(Meta::WordEnd)),
        ("#control(c)", Some(Meta::KeyCombo("control(c)"))),
        ("plover:toggle", Some(Meta::Command("toggle"))),
        ("mode:caps", Some(Meta::Mode("caps"))),
        ("*($c)", Some(Meta::RetroCurrency("$c"))),
        ("&a", Some(Meta::Glue("a"))),
        ("~|'^", Some(Meta::CarryCapitalize("~|'^"))),
        ("^~|'", Some(Meta::CarryCapitalize("^~|'"))),
        ("^ing", Some(Meta::Attach("^ing"))),
        ("re^", Some(Meta::Attach("re^"))),
        (":retro_currency:$c", Some(Meta::RetroCurrency("$c"))),
        (":stop:!", Some(Meta::Stop("!"))),
        (":attach:^ing", Some(Meta::Attach("^ing"))),
        (":carry_capitalize:~|'", Some(Meta::CarryCapitalize("~|'"))),
        (":comma:;", Some(Meta::Comma(";"))),
        (":command:toggle", Some(Meta::Command("toggle"))),
        (":glue:a", Some(Meta::Glue("a"))),
        (":key_combo:control(c)", Some(Meta::KeyCombo("control(c)"))),
        (":mode:caps", Some(Meta::Mode("caps"))),
        (
            ":retro_case:lower_first_char",
            Some(Meta::RetroCase(Case::LowerFirstChar)),
        ),
        (":case:bogus", None),
        (":word_end", Some(Meta::WordEnd)),
        (
            ":case:UPPER_FIRST_WORD",
            Some(Meta::Case(Case::UpperFirstWord)),
        ),
        ("=a/b/c", Some(Meta::IfNextMatches("a/b/c"))),
        ("foo", None),
        ("::", None),
    ];
    for (meta, expected) in cases {
        assert_eq!(&Meta::parse(meta), expected, "{meta}");
    }
}
