//! Reading of numbers and text from bytes.

use alloc::vec::Vec;

/// Position in the bytes of a table, which moves past what is read.
///
/// Each method returns `None` past the end.
#[derive(Debug, Clone)]
pub struct Reader<'a> {
    /// Bytes from the position on.
    rest: &'a [u8],
}

impl<'a> Reader<'a> {
    /// Reads bytes from their start.
    pub fn new(bytes: &'a [u8]) -> Self {
        Self { rest: bytes }
    }

    /// Reads bytes from an offset.
    pub fn at(bytes: &'a [u8], offset: usize) -> Option<Self> {
        bytes.get(offset..).map(Self::new)
    }

    /// Returns the bytes from the position on.
    pub fn rest(&self) -> &'a [u8] {
        self.rest
    }

    /// Reads a number of bytes.
    pub fn bytes(&mut self, count: usize) -> Option<&'a [u8]> {
        let (read, rest) = self.rest.split_at_checked(count)?;
        self.rest = rest;
        Some(read)
    }

    /// Reads an array of bytes.
    pub fn array<const N: usize>(&mut self) -> Option<[u8; N]> {
        let (read, rest) = self.rest.split_first_chunk()?;
        self.rest = rest;
        Some(*read)
    }

    /// Reads a number of 8 bits.
    pub fn u8(&mut self) -> Option<u8> {
        self.array().map(u8::from_le_bytes)
    }

    /// Reads a number of 16 bits.
    pub fn u16(&mut self) -> Option<u16> {
        self.array().map(u16::from_le_bytes)
    }

    /// Reads a number of 32 bits.
    pub fn u32(&mut self) -> Option<u32> {
        self.array().map(u32::from_le_bytes)
    }

    /// Reads a number of 64 bits.
    pub fn u64(&mut self) -> Option<u64> {
        self.array().map(u64::from_le_bytes)
    }

    /// Reads a number of 32 bits as a size or an offset.
    pub fn usize(&mut self) -> Option<usize> {
        self.u32()?.try_into().ok()
    }

    /// Reads a size of 7 bits per byte, the lowest first, where the top bit tells that more follow.
    pub fn varint(&mut self) -> Option<usize> {
        let mut size = 0;
        for shift in (0..28).step_by(7) {
            let byte = self.u8()?;
            size |= usize::from(byte & 0x7F) << shift;
            if byte & 0x80 == 0 {
                return Some(size);
            }
        }
        None
    }

    /// Reads text after its size.
    pub fn str(&mut self) -> Option<&'a str> {
        let size = self.varint()?;
        core::str::from_utf8(self.bytes(size)?).ok()
    }

    /// Reads items after their number of 16 bits.
    pub fn list<T>(&mut self, mut read: impl FnMut(&mut Self) -> Option<T>) -> Option<Vec<T>> {
        let count = self.u16()?;
        (0..count).map(|_| read(self)).collect()
    }
}
