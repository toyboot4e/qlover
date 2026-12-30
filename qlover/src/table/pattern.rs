//! Writing of regular expressions as [`Pattern`](qlover_core::table::pattern::Pattern)s.

use qlover_core::table::pattern::tags;
use regex::Regex;
use regex_automata::{
    PatternID,
    nfa::thompson::{NFA, State, Transition},
    util::{interpolate, look::Look, primitives::StateID, syntax},
};

use super::{TableError, Writer};

/// Returns a pattern that matches as another does at the start of a text.
pub(super) fn anchored(pattern: &str) -> String {
    format!("^(?:{pattern})")
}

/// Writes a pattern that is [`anchored`].
pub(super) fn write(
    w: &mut Writer,
    pattern: &str,
    case_insensitive: bool,
) -> Result<(), TableError> {
    let nfa = NFA::compiler()
        .syntax(syntax::Config::new().case_insensitive(case_insensitive))
        .build(pattern)
        .map_err(|e| TableError::Pattern(pattern.to_owned(), Box::new(e)))?;
    let id = |w: &mut Writer, state: StateID| w.size16(state.as_usize(), "states of a pattern");
    id(w, nfa.start_anchored())?;
    let groups = nfa.group_info().group_len(PatternID::ZERO);
    w.size8(groups, "groups of a pattern")?;
    w.size16(nfa.states().len(), "states of a pattern")?;

    let mut states = Writer::default();
    for state in nfa.states() {
        w.size32(states.bytes.len())?;
        let s = &mut states;
        let ranges = |s: &mut Writer, ranges: &[Transition]| {
            s.put([tags::RANGES]);
            s.size16(ranges.len(), "ranges of a pattern")?;
            for range in ranges {
                s.put([range.start, range.end]);
                id(s, range.next)?;
            }
            Ok(())
        };
        let union = |s: &mut Writer, states: &[StateID]| {
            s.put([tags::UNION]);
            s.size16(states.len(), "alternatives of a pattern")?;
            states.iter().try_for_each(|&state| id(s, state))
        };
        match state {
            State::ByteRange { trans } => ranges(s, &[*trans])?,
            State::Sparse(sparse) => ranges(s, &sparse.transitions)?,
            State::Dense(dense) => {
                let bytes = 0..=u8::MAX;
                let each = bytes.filter_map(|byte| {
                    let next = dense.matches_byte(byte)?;
                    Some(Transition {
                        start: byte,
                        end: byte,
                        next,
                    })
                });
                ranges(s, &each.collect::<Vec<_>>())?;
            }
            State::Look { look, next } => {
                s.put([match look {
                    Look::Start => tags::START,
                    Look::End => tags::END,
                    _ => {
                        let what = "a word boundary or a line";
                        return Err(TableError::UnsupportedPattern(pattern.to_owned(), what));
                    }
                }]);
                id(s, *next)?;
            }
            State::Union { alternates } => union(s, alternates)?,
            State::BinaryUnion { alt1, alt2 } => union(s, &[*alt1, *alt2])?,
            State::Capture { next, slot, .. } => {
                s.put([tags::CAPTURE]);
                id(s, *next)?;
                s.size8(slot.as_usize(), "groups of a pattern")?;
            }
            State::Fail => ranges(s, &[])?,
            State::Match { .. } => s.put([tags::MATCH]),
        }
    }
    w.put(states.bytes);
    Ok(())
}

/// Writes a replacement as pieces of text, each with the number of the group after it.
pub(super) fn write_replacement(
    w: &mut Writer,
    pattern: &Regex,
    replacement: &str,
) -> Result<(), TableError> {
    let mut ends = Vec::new();
    let mut text = String::new();
    interpolate::string(
        replacement,
        |group, text| ends.push((text.len(), group)),
        |name| pattern.capture_names().position(|n| n == Some(name)),
        &mut text,
    );
    // No pattern has this group, so nothing follows the last piece.
    ends.push((text.len(), usize::from(u8::MAX)));
    w.size8(ends.len(), "groups of a replacement")?;
    let mut start = 0;
    for (end, group) in ends {
        w.str(&text[start..end])?;
        w.put([u8::try_from(group).unwrap_or(u8::MAX)]);
        start = end;
    }
    Ok(())
}
