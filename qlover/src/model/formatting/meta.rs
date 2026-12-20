//! Metas: the `{…}` commands of dictionary text, following Plover's meta plugins.

#[cfg(test)]
mod test;

use crate::model::formatting::{
    Action, Case, Context,
    conditional::{self, LookAhead},
    words::{common_prefix_len, has_word_boundary, rightmost_word, take_chars},
};

/// Flag of attaching to the previous or next word.
const ATTACH: &str = "^";
/// Flag of carrying the capitalization over to the next word.
const CARRY_CAPITALIZATION: &str = "~|";
/// Flag of gluing to neighboring glued text.
const GLUE: &str = "&";

/// Meta of dictionary text, parsed from the contents of `{…}`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Meta<'a> {
    /// `{^…^}`: text attached to the previous or next word.
    Attach(&'a str),
    /// `{-|}`, `{>}` and `{<}`: a case for the next word.
    Case(Case),
    /// `{~|…}`: text that passes the capitalization of the next word on.
    CarryCapitalize(&'a str),
    /// `{,}`, `{:}` and `{;}`: punctuation attached to the previous word.
    Comma(&'a str),
    /// `{PLOVER:…}`: a command of the engine.
    Command(&'a str),
    /// `{&…}`: text glued to neighboring glued text.
    Glue(&'a str),
    /// `{#…}`: a key combination.
    KeyCombo(&'a str),
    /// `{MODE:…}`: a case or space mode for the following text.
    Mode(&'a str),
    /// `{*-|}`, `{*>}` and `{*<}`: a case for the previous word.
    RetroCase(Case),
    /// `{*(…)}`: a currency format for the previous number.
    RetroCurrency(&'a str),
    /// `{.}`, `{!}` and `{?}`: punctuation that capitalizes the next word.
    Stop(&'a str),
    /// `{$}`: the end of a word.
    WordEnd,
    /// `{=pattern/then/else}`: text chosen by whether the text that follows matches.
    IfNextMatches(&'a str),
}

impl<'a> Meta<'a> {
    /// Parses a [`Meta`] from the contents of `{…}`.
    ///
    /// Returns `None` for an unknown meta.
    pub fn parse(meta: &'a str) -> Option<Self> {
        if let Some(rest) = meta.strip_prefix(':')
            && let Some(name_len) = rest.find(':').or(Some(rest.len())).filter(|&n| n > 0)
        {
            let name = &rest[..name_len];
            let arg = rest[name_len..]
                .strip_prefix(':')
                .unwrap_or(&rest[name_len..]);
            return Self::by_name(name, arg);
        }
        if let Some(command) = strip_prefix_ignore_case(meta, "PLOVER:") {
            return Some(Self::Command(command));
        }
        if let Some(combo) = meta.strip_prefix('#') {
            return Some(Self::KeyCombo(combo));
        }
        Some(match meta {
            "," | ":" | ";" => Self::Comma(meta),
            "." | "!" | "?" => Self::Stop(meta),
            "-|" => Self::Case(Case::CapFirstWord),
            ">" => Self::Case(Case::LowerFirstChar),
            "<" => Self::Case(Case::UpperFirstWord),
            "*-|" => Self::RetroCase(Case::CapFirstWord),
            "*>" => Self::RetroCase(Case::LowerFirstChar),
            "*<" => Self::RetroCase(Case::UpperFirstWord),
            "$" => Self::WordEnd,
            _ if meta.starts_with('=') => Self::IfNextMatches(&meta[1..]),
            _ => {
                if let Some(mode) = strip_prefix_ignore_case(meta, "MODE:") {
                    Self::Mode(mode)
                } else if let Some(format) =
                    meta.strip_prefix("*(").and_then(|m| m.strip_suffix(')'))
                {
                    Self::RetroCurrency(format)
                } else if let Some(text) = meta.strip_prefix(GLUE) {
                    Self::Glue(text)
                } else if meta.starts_with(CARRY_CAPITALIZATION)
                    || meta
                        .strip_prefix(ATTACH)
                        .is_some_and(|m| m.starts_with(CARRY_CAPITALIZATION))
                {
                    Self::CarryCapitalize(meta)
                } else if meta.starts_with(ATTACH) || meta.ends_with(ATTACH) {
                    Self::Attach(meta)
                } else {
                    return None;
                }
            }
        })
    }

    /// Looks up a [`Meta`] by the name of its Plover plugin, as in `{:retro_currency:$c}`.
    fn by_name(name: &str, arg: &'a str) -> Option<Self> {
        Some(match name {
            "attach" => Self::Attach(arg),
            "case" => Self::Case(Case::from_name(arg)?),
            "carry_capitalize" => Self::CarryCapitalize(arg),
            "comma" => Self::Comma(arg),
            "command" => Self::Command(arg),
            "glue" => Self::Glue(arg),
            "key_combo" => Self::KeyCombo(arg),
            "mode" => Self::Mode(arg),
            "retro_case" => Self::RetroCase(Case::from_name(arg)?),
            "retro_currency" => Self::RetroCurrency(arg),
            "stop" => Self::Stop(arg),
            "word_end" => Self::WordEnd,
            _ => {
                log::warn!("unknown meta: {name}");
                return None;
            }
        })
    }

    /// Creates the [`Action`] of the meta in a [`Context`].
    pub(super) fn to_action(&self, ctx: &Context) -> Action {
        match *self {
            Self::Attach(meta) => attach(ctx, meta),
            Self::Case(case) => Action {
                next_case: Some(case),
                ..ctx.copy_last_action()
            },
            Self::CarryCapitalize(meta) => carry_capitalize(ctx, meta),
            Self::Comma(text) => Action {
                text: Some(text.to_string()),
                prev_attach: true,
                ..ctx.new_action()
            },
            Self::Command(command) => Action {
                command: Some(command.to_string()),
                ..ctx.copy_last_action()
            },
            Self::Glue(text) => {
                let action = ctx.new_action();
                Action {
                    glue: true,
                    text: Some(text.to_string()),
                    prev_attach: action.prev_attach || ctx.last_action.glue,
                    ..action
                }
            }
            Self::KeyCombo(combo) => Action {
                combo: Some(combo.to_string()),
                ..ctx.copy_last_action()
            },
            Self::Mode(mode) => self::mode(ctx, mode),
            Self::IfNextMatches(meta) => if_next_matches(ctx, meta),
            Self::RetroCase(case) => {
                let mut action = Action {
                    prev_attach: true,
                    text: Some(String::new()),
                    ..ctx.copy_last_action()
                };
                if let Some(word) = ctx.last_words(1).pop() {
                    action.text = Some(case.apply(&word));
                    action.prev_replace = word;
                }
                action
            }
            Self::RetroCurrency(format) => retro_currency(ctx, format),
            Self::Stop(text) => Action {
                prev_attach: true,
                text: Some(text.to_string()),
                next_case: Some(Case::CapFirstWord),
                ..ctx.new_action()
            },
            Self::WordEnd => Action {
                word_is_finished: true,
                ..ctx.copy_last_action()
            },
        }
    }
}

/// Strips a prefix of ASCII letters in any case.
fn strip_prefix_ignore_case<'a>(s: &'a str, prefix: &str) -> Option<&'a str> {
    let head = s.get(..prefix.len())?;
    head.eq_ignore_ascii_case(prefix)
        .then(|| &s[prefix.len()..])
}

/// Attaches text to the previous or next word, adding it to the previous word as a suffix by the
/// orthography rules.
fn attach(ctx: &Context, meta: &str) -> Action {
    let mut action = ctx.new_action();
    let (mut begin, mut end) = (meta.starts_with(ATTACH), meta.ends_with(ATTACH));
    let mut meta = meta;
    if !(begin || end) {
        begin = true;
        end = true;
    } else {
        if begin {
            meta = &meta[ATTACH.len()..];
        }
        if end {
            meta = meta.strip_suffix(ATTACH).unwrap_or(meta);
        }
    }
    if begin {
        action.prev_attach = true;
    }
    if end {
        action.next_attach = true;
        action.word_is_finished = false;
    }

    let mut last_word = ctx.last_action.word.clone().unwrap_or_default();
    let mut text = meta.to_string();
    if meta.is_empty() {
        // An empty attach stops the orthography rules from changing the previous word.
        action.orthography = false;
    } else if !last_word.is_empty()
        && !meta.chars().all(char::is_whitespace)
        && ctx.last_action.orthography
        && begin
        && (!end || has_word_boundary(meta))
    {
        let new_word = ctx.orthography.add_suffix(&last_word, meta);
        let common = common_prefix_len(&last_word, &new_word);
        let replaced_len = last_word.chars().count() - common;
        action.prev_replace = ctx.last_text(replaced_len);
        last_word = take_chars(&last_word, common).to_string();
        text = new_word.chars().skip(common).collect();
    }
    if action.prev_attach {
        action.word = Some(rightmost_word(&(last_word + &text)));
    }
    action.text = Some(text);
    action
}

/// Writes text that passes the capitalization of the next word on, as in `{~|'}`.
fn carry_capitalize(ctx: &Context, meta: &str) -> Action {
    let mut action = ctx.new_action();
    if ctx.last_action.next_case == Some(Case::CapFirstWord) {
        action.next_case = Some(Case::CapFirstWord);
    }
    let mut meta = meta;
    let begin = meta.starts_with(ATTACH);
    if begin {
        meta = &meta[ATTACH.len()..];
        action.prev_attach = true;
    }
    meta = meta.strip_prefix(CARRY_CAPITALIZATION).unwrap_or(meta);
    let end = meta.ends_with(ATTACH);
    if end {
        meta = &meta[..meta.len() - ATTACH.len()];
        action.next_attach = true;
        action.word_is_finished = false;
    }
    if !meta.is_empty() || begin || end {
        action.text = Some(meta.to_string());
    }
    action
}

/// Changes the case or space mode of the following text.
fn mode(ctx: &Context, cmdline: &str) -> Action {
    let mut action = ctx.copy_last_action();
    let (mode, arg) = match cmdline.split_once(':') {
        Some((mode, arg)) => (mode.to_lowercase(), Some(arg)),
        None => (cmdline.to_lowercase(), None),
    };
    if mode == "set_space" {
        action.space_char = arg.unwrap_or_default().to_string();
        return action;
    }
    if arg.is_some() {
        log::warn!("invalid mode: {cmdline}");
        return action;
    }
    match mode.as_str() {
        "caps" => action.case = Some(Case::Upper),
        "title" => action.case = Some(Case::Title),
        "lower" => action.case = Some(Case::Lower),
        "snake" => action.space_char = "_".to_string(),
        "camel" => {
            action.case = Some(Case::Title);
            action.space_char = String::new();
            action.next_case = Some(Case::LowerFirstChar);
        }
        "reset" => {
            action.space_char = " ".to_string();
            action.case = None;
        }
        "reset_space" => action.space_char = " ".to_string(),
        "reset_case" => action.case = None,
        _ => log::warn!("invalid mode: {cmdline}"),
    }
    action
}

/// Formats the previous number as currency, where `c` in the format stands for the number.
///
/// An integer gets thousands separators and any other number two decimals, as in `$1,000` and
/// `$3.50`.
fn retro_currency(ctx: &Context, format: &str) -> Action {
    let mut action = ctx.copy_last_action();
    let Some(word) = ctx.last_words(1).pop() else {
        return action;
    };
    let Some(formatted) = format_number(&word.replace(',', "")) else {
        return action;
    };
    action.prev_attach = true;
    action.prev_replace = word;
    action.text = Some(format.replace('c', &formatted));
    action.word = None;
    action
}

/// Formats number text as Plover's `retro_currency` does with Python's `int` and `float`, or
/// returns `None` for other text.
///
/// An integer of any size gets thousands separators, and any other number two decimals, `inf` or
/// `nan`. As in Python, `_` may go between digits.
fn format_number(number: &str) -> Option<String> {
    let number = number.trim();
    let chars = number.chars().collect::<Vec<_>>();
    let underscores_between_digits = chars.iter().enumerate().all(|(i, &c)| {
        c != '_'
            || (i > 0
                && chars[i - 1].is_ascii_digit()
                && chars.get(i + 1).is_some_and(char::is_ascii_digit))
    });
    if !underscores_between_digits {
        return None;
    }
    let number = number.replace('_', "");

    let (negative, digits) = match number.strip_prefix(['+', '-']) {
        Some(digits) => (number.starts_with('-'), digits),
        None => (false, number.as_str()),
    };
    if !digits.is_empty() && digits.chars().all(|c| c.is_ascii_digit()) {
        let digits = digits.trim_start_matches('0');
        let digits = if digits.is_empty() { "0" } else { digits };
        return Some(group_thousands(digits, negative && digits != "0"));
    }

    let x = number.parse::<f64>().ok()?;
    Some(if x.is_nan() {
        "nan".to_string()
    } else if x.is_infinite() {
        if x < 0.0 { "-inf" } else { "inf" }.to_string()
    } else {
        let s = format!("{:.2}", x.abs());
        let (int, frac) = s.split_once('.').unwrap_or((&s, "00"));
        format!("{}.{frac}", group_thousands(int, x.is_sign_negative()))
    })
}

/// Inserts commas between groups of three digits.
fn group_thousands(digits: &str, negative: bool) -> String {
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    if negative { format!("-{out}") } else { out }
}

/// `{=pattern/then/else}`: an action whose text is chosen by the text that follows.
///
/// Plover raises an error for a missing or empty part, which writes nothing here.
fn if_next_matches(ctx: &Context, meta: &str) -> Action {
    let Some([pattern, then, otherwise]) = conditional::split(meta) else {
        log::warn!("invalid conditional {{={meta}}}");
        return ctx.new_action();
    };
    let choices = [then, otherwise].map(|text| Action {
        text: Some(text),
        ..ctx.new_action()
    });
    Action {
        look_ahead: Some(Box::new(LookAhead::new(pattern, choices))),
        ..Action::default()
    }
}
