//! Regular expressions compiled to states, which a keyboard matches without compiling them.
//!
//! The states are those of a Thompson NFA over the bytes of UTF-8. A state follows another by its
//! number.
//!
//! | Field | Size |
//! |-------|------|
//! | Number of the first state | 2 bytes |
//! | Number of capture groups, the whole match included | 1 byte |
//! | Number of states | 2 bytes |
//! | Offset of each state from the first one | 4 bytes each |
//! | States: a byte of [`tags`], then its fields | |

use alloc::{vec, vec::Vec};
use core::ops::Range;

use crate::table::read::Reader;

/// Kinds of states.
pub mod tags {
    /// The pattern matches.
    pub const MATCH: u8 = 0;
    /// Reads a byte of one of some ranges, by their number of 16 bits.
    ///
    /// Each range has its first and last byte and the state after it.
    pub const RANGES: u8 = 1;
    /// Goes to one of some states, by their number of 16 bits, the first one that leads to a match.
    pub const UNION: u8 = 2;
    /// Goes to a state, noting the position in a slot of 8 bits.
    pub const CAPTURE: u8 = 3;
    /// Goes to a state at the start of the text.
    pub const START: u8 = 4;
    /// Goes to a state at the end of the text.
    pub const END: u8 = 5;
}

/// Most bytes to spend on the states that a match has tried, more than any pattern of use needs.
const MAX_TRIED: usize = 0x8000;

/// Regular expression in a table, matched from the start of a text.
#[derive(Debug, Clone)]
pub struct Pattern<'a> {
    /// Number of the first state.
    start: u16,
    /// Number of capture groups.
    groups: usize,
    /// Number of states.
    count: usize,
    /// Offsets of the states.
    offsets: &'a [u8],
    /// States, each a byte of [`tags`] and then its fields.
    states: &'a [u8],
}

/// What is left to do while matching.
enum Task {
    /// Goes on from a state at a position.
    Try(u16, usize),
    /// Puts back what a slot had.
    Restore(usize, Option<usize>),
}

impl<'a> Pattern<'a> {
    /// Opens the pattern at an offset of a table.
    pub fn new(table: &'a [u8], offset: usize) -> Option<Self> {
        let mut r = Reader::at(table, offset)?;
        let start = r.u16()?;
        let groups = usize::from(r.u8()?);
        let count = usize::from(r.u16()?);
        Some(Self {
            start,
            groups,
            count,
            offsets: r.bytes(count * size_of::<u32>())?,
            states: r.rest(),
        })
    }

    /// Matches the start of a text, and returns where each capture group matched, the whole match
    /// first.
    ///
    /// Of several matches it finds the one that a backtracking matcher finds first. It tries no
    /// state twice at a position, so the time grows only with the size of the pattern and the text.
    pub fn captures(&self, text: &str) -> Option<Vec<Option<Range<usize>>>> {
        let text = text.as_bytes();
        let width = text.len() + 1;
        let tried_size = (self.count * width).div_ceil(8);
        if tried_size > MAX_TRIED {
            return None;
        }
        let mut tried = vec![0_u8; tried_size];
        let mut slots = vec![None; self.groups * 2];
        let mut tasks = vec![Task::Try(self.start, 0)];
        while let Some(task) = tasks.pop() {
            let (state, at) = match task {
                Task::Try(state, at) => (state, at),
                Task::Restore(slot, old) => {
                    slots[slot] = old;
                    continue;
                }
            };
            let state = usize::from(state);
            let bit = state * width + at;
            let byte = tried.get_mut(bit / 8)?;
            if *byte & (1 << (bit % 8)) != 0 {
                continue;
            }
            *byte |= 1 << (bit % 8);

            let offset = Reader::at(self.offsets, state * size_of::<u32>())?.usize()?;
            let mut r = Reader::at(self.states, offset)?;
            match r.u8()? {
                tags::MATCH => {
                    let ends = slots.as_chunks().0.iter();
                    return Some(ends.map(|&[start, end]| Some(start?..end?)).collect());
                }
                tags::RANGES => {
                    let Some(&byte) = text.get(at) else {
                        continue;
                    };
                    for _ in 0..r.u16()? {
                        let (first, last, next) = (r.u8()?, r.u8()?, r.u16()?);
                        if (first..=last).contains(&byte) {
                            tasks.push(Task::Try(next, at + 1));
                            break;
                        }
                    }
                }
                tags::UNION => {
                    let first = tasks.len();
                    for _ in 0..r.u16()? {
                        tasks.push(Task::Try(r.u16()?, at));
                    }
                    tasks[first..].reverse();
                }
                tags::CAPTURE => {
                    let (next, slot) = (r.u16()?, usize::from(r.u8()?));
                    let old = slots.get_mut(slot)?.replace(at);
                    tasks.push(Task::Restore(slot, old));
                    tasks.push(Task::Try(next, at));
                }
                tags::START if at == 0 => tasks.push(Task::Try(r.u16()?, at)),
                tags::END if at == text.len() => tasks.push(Task::Try(r.u16()?, at)),
                _ => {}
            }
        }
        None
    }
}
