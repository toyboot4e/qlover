//! Ranks of a word list, found by the hashes of the words.
//!
//! The words themselves take too much space, so another word is taken for a listed one in about one
//! of a million cases.
//!
//! | Field | Size |
//! |-------|------|
//! | Seed of the hash | 4 bytes |
//! | Number of buckets | 4 bytes |
//! | Number of words before each bucket, and of all | 4 bytes each |
//! | Words: fingerprint, rank | 3 bytes, 1 byte |

use crate::table::read::Reader;

/// Number of bytes that a word takes.
pub const WORD_SIZE: usize = 4;

/// Ranks of a word list in a table.
#[derive(Debug, Clone)]
pub struct Words<'a> {
    /// Seed of the hash.
    seed: u32,
    /// Number of buckets.
    buckets: u32,
    /// Number of words before each bucket.
    starts: &'a [u8],
    /// Words of all buckets.
    words: &'a [u8],
}

/// Returns the bucket of a word among a number of them, and its fingerprint there.
pub fn locate(word: &str, seed: u32, buckets: u32) -> (u32, [u8; 3]) {
    let start = 0xCBF2_9CE4_8422_2325 ^ u64::from(seed);
    let hash = word.bytes().fold(start, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01B3)
    });
    let [a, b, c, _, high @ ..] = hash.to_le_bytes();
    (u32::from_le_bytes(high) % buckets, [a, b, c])
}

impl<'a> Words<'a> {
    /// Reads a word list.
    pub fn new(mut r: Reader<'a>) -> Option<Self> {
        let (seed, buckets) = (r.u32()?, r.u32()?);
        if buckets == 0 {
            return None;
        }
        let count = usize::try_from(buckets).ok()?.checked_add(1)?;
        let starts = r.bytes(count.checked_mul(size_of::<u32>())?)?;
        Some(Self {
            seed,
            buckets,
            starts,
            words: r.rest(),
        })
    }

    /// Looks up the rank of a word.
    pub fn rank(&self, word: &str) -> Option<u32> {
        let (bucket, fingerprint) = locate(word, self.seed, self.buckets);
        let offset = usize::try_from(bucket).ok()? * size_of::<u32>();
        let mut bounds = Reader::at(self.starts, offset)?;
        let mut bound = || bounds.usize()?.checked_mul(WORD_SIZE);
        let words = self.words.get(bound()?..bound()?)?;
        words
            .as_chunks::<WORD_SIZE>()
            .0
            .iter()
            .find_map(|&[a, b, c, rank]| ([a, b, c] == fingerprint).then_some(u32::from(rank)))
    }
}
