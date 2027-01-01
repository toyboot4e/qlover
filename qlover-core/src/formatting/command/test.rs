use test_strategy::proptest;

use crate::formatting::{
    command::{Command, ModeChange},
    paper::TextCase,
    words::WordCase,
};

#[proptest]
fn parses_any_text(inside: String) {
    let _ = Command::parse(&inside);
}

/// Returns [`Command::Punctuate`] of a mark.
fn mark(mark: &str, ends_sentence: bool) -> Command<'_> {
    Command::Punctuate {
        mark,
        ends_sentence,
    }
}

/// Returns [`Command::Affix`] of a text.
fn affix(text: &str, before: bool, after: bool) -> Command<'_> {
    Command::Affix {
        text,
        before,
        after,
    }
}

/// Returns [`Command::Opening`] of a text.
fn opening(text: &str, before: bool, after: bool) -> Command<'_> {
    Command::Opening {
        text,
        before,
        after,
    }
}

#[test]
fn parses_commands() {
    let caps = Command::Mode(ModeChange::Case(Some(TextCase::Upper)));
    let cases = [
        (",", mark(",", false)),
        (":", mark(":", false)),
        (".", mark(".", true)),
        (":stop:!", mark("!", true)),
        (":comma:;", mark(";", false)),
        ("-|", Command::NextCase(WordCase::Capital)),
        ("*<", Command::LastCase(WordCase::Shout)),
        (":case:UPPER_FIRST_WORD", Command::NextCase(WordCase::Shout)),
        (
            ":retro_case:lower_first_char",
            Command::LastCase(WordCase::Uncapital),
        ),
        (":case:bogus", Command::Unknown),
        ("$", Command::EndWord),
        (":word_end", Command::EndWord),
        ("#control(c)", Command::Press("control(c)")),
        (":key_combo:control(c)", Command::Press("control(c)")),
        ("@ime_on", Command::Act("ime_on")),
        ("@ ime_off ", Command::Act("ime_off")),
        ("plover:toggle", Command::Run("toggle")),
        (":command:toggle", Command::Run("toggle")),
        ("mode:caps", caps.clone()),
        (":mode:caps", caps),
        ("MODE:set_space:-", Command::Mode(ModeChange::Space("-"))),
        ("MODE:bogus", Command::Mode(ModeChange::Unknown)),
        ("MODE:caps:x", Command::Mode(ModeChange::Unknown)),
        ("*($c)", Command::Currency("$c")),
        (":retro_currency:$c", Command::Currency("$c")),
        (":erase:2", Command::Erase(2)),
        (":erase:-1", Command::Unknown),
        ("&a", Command::Glue("a")),
        (":glue:a", Command::Glue("a")),
        ("~|'^", opening("'", false, true)),
        ("^~|'", opening("'", true, false)),
        (":carry_capitalize:~|'", opening("'", false, false)),
        ("^ing", affix("ing", true, false)),
        ("re^", affix("re", false, true)),
        ("^", affix("", true, true)),
        (":attach:^ing", affix("ing", true, false)),
        (":attach:ing", affix("ing", true, true)),
        (
            "=a/b/c",
            Command::Choose(["a", "b", "c"].map(str::to_owned)),
        ),
        ("=a/b", Command::Unknown),
        ("foo", Command::Unknown),
        ("::", Command::Unknown),
        ("", Command::Unknown),
    ];
    for (inside, expected) in cases {
        assert_eq!(Command::parse(inside), expected, "{inside}");
    }
}

#[test]
fn parses_every_mode() {
    let cases = [
        ("lower", ModeChange::Case(Some(TextCase::Lower))),
        ("Title", ModeChange::Case(Some(TextCase::Title))),
        ("reset_case", ModeChange::Case(None)),
        ("snake", ModeChange::Space("_")),
        ("reset_space", ModeChange::Space(" ")),
        ("set_space", ModeChange::Space("")),
        ("camel", ModeChange::Camel),
        ("reset", ModeChange::Reset),
    ];
    for (mode, expected) in cases {
        let inside = format!("MODE:{mode}");
        assert_eq!(Command::parse(&inside), Command::Mode(expected), "{mode}");
    }
}
