//! Entries of a dictionary, found by the hash of their outlines.
//!
//! | Field | Size |
//! |-------|------|
//! | Bytes per stroke | 1 byte |
//! | Number of buckets | 4 bytes |
//! | Offset in the entries of each bucket, and of their end | 4 bytes each |
//! | Entries: number of strokes, strokes, text after its size | |

use crate::{keys::Stroke, table::read::Reader};

/// Entries of a dictionary in a table.
#[derive(Debug, Clone)]
pub struct Map<'a> {
    /// Number of bytes that a stroke takes.
    stroke_size: usize,
    /// Number of buckets.
    buckets: u32,
    /// Offsets of the buckets.
    offsets: &'a [u8],
    /// Entries of all buckets.
    entries: &'a [u8],
}

/// Returns the hash that the entries of an outline are found by, FNV-1a of the bits of its strokes.
pub fn hash(outline: &[Stroke]) -> u32 {
    let bytes = outline
        .iter()
        .flat_map(|stroke| stroke.bits().to_le_bytes());
    bytes.fold(0x811C_9DC5, |hash, byte| {
        (hash ^ u32::from(byte)).wrapping_mul(0x0100_0193)
    })
}

impl<'a> Map<'a> {
    /// Opens the map at an offset of a table.
    pub fn new(table: &'a [u8], offset: usize) -> Option<Self> {
        let mut r = Reader::at(table, offset)?;
        let stroke_size = usize::from(r.u8()?);
        let buckets = r.u32()?;
        if buckets == 0 || !(1..=size_of::<u64>()).contains(&stroke_size) {
            return None;
        }
        let count = usize::try_from(buckets).ok()?.checked_add(1)?;
        let offsets = r.bytes(count.checked_mul(size_of::<u32>())?)?;
        Some(Self {
            stroke_size,
            buckets,
            offsets,
            entries: r.rest(),
        })
    }

    /// Looks up the text of an outline.
    pub fn get(&self, outline: &[Stroke]) -> Option<&'a str> {
        let bucket = usize::try_from(hash(outline) % self.buckets).ok()?;
        let mut bounds = Reader::at(self.offsets, bucket * size_of::<u32>())?;
        let mut entries = Reader::new(self.entries.get(bounds.usize()?..bounds.usize()?)?);
        while let Some(count) = entries.u8() {
            let strokes = entries.bytes(usize::from(count) * self.stroke_size)?;
            let size = entries.varint()?;
            let text = entries.bytes(size)?;
            if self.is(strokes, outline) {
                return core::str::from_utf8(text).ok();
            }
        }
        None
    }

    /// Returns whether the bytes of strokes are those of an outline.
    fn is(&self, strokes: &[u8], outline: &[Stroke]) -> bool {
        strokes.len() == outline.len() * self.stroke_size
            && outline.iter().enumerate().all(|(i, stroke)| {
                let bits = stroke.bits().to_le_bytes();
                let (low, high) = bits.split_at(self.stroke_size);
                let start = i * self.stroke_size;
                strokes[start..start + self.stroke_size] == *low && high.iter().all(|&b| b == 0)
            })
    }
}
