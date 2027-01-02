//! Protocol of Stentura writers: steno chords read from a file on the writer, over a serial port.
//!
//! The writer appends each chord to a file, and only answers requests. Opening the file starts at
//! its first chord, so those from before the connection are read and dropped. All numbers are
//! little endian:
//!
//! | Packet | Header |
//! |--------|--------|
//! | Request | `0x01`, sequence number, length `u16`, action `u16`, five parameters `u16`, checksum `u16` |
//! | Response | `0x01`, sequence number, length `u16`, action `u16`, error `u16`, two parameters `u16`, checksum `u16` |
//!
//! Data with a checksum of its own may follow either.

#[cfg(test)]
pub(super) mod test;

use std::{
    io::{self, Read, Write},
    thread,
    time::{Duration, Instant},
};

use crate::input::{plover_hid::Bitmask, steno_keys::KEY_NAMES};

/// First byte of every packet.
const START: u8 = 1;

/// Action that opens the file named in the data.
const OPEN: u16 = 0xA;

/// Action that reads the open file.
const READ: u16 = 0xB;

/// File that the writer appends each chord to.
const REALTIME_FILE: &[u8] = b"REALTIME.000";

/// Number of bytes in a block of a file, which is also the most to read at once.
const BLOCK_LEN: usize = 512;

/// Number of bytes of a request without data.
const REQUEST_LEN: usize = 18;

/// Number of bytes of a response without data.
const RESPONSE_LEN: usize = 14;

/// Number of bytes of a checksum.
const CHECKSUM_LEN: usize = 2;

/// Number of bytes of a chord in a file.
const CHORD_LEN: usize = 4;

/// Bits that every byte of a chord has, above those of six keys.
const CHORD_BYTE: u8 = 0b1100_0000;

/// Longest wait for a response, which a writer without new chords holds back for half a second.
const RESPONSE_TIMEOUT: Duration = Duration::from_secs(1);

/// Number of times to send a request before the file is opened again.
const MAX_TRIES: usize = 3;

/// Wait between requests while there are no new chords, for a writer that answers at once.
const IDLE: Duration = Duration::from_millis(10);

/// Returns the checksum of bytes, known as CRC-16/ARC.
///
/// That of bytes followed by their checksum is 0.
fn checksum(bytes: &[u8]) -> u16 {
    bytes.iter().fold(0, |crc, &byte| {
        (0..8).fold(crc ^ u16::from(byte), |crc, _| {
            let shifted = crc >> 1;
            if crc & 1 == 0 {
                shifted
            } else {
                shifted ^ 0xA001
            }
        })
    })
}

/// Returns the packet of a request.
fn request(seq: u8, action: u16, parameters: [u16; 5], data: &[u8]) -> Vec<u8> {
    let data_len = if data.is_empty() {
        0
    } else {
        data.len() + CHECKSUM_LEN
    };
    let len = u16::try_from(REQUEST_LEN + data_len).expect("requests have little data");
    let mut packet = vec![START, seq];
    for number in [len, action].into_iter().chain(parameters) {
        packet.extend(number.to_le_bytes());
    }
    let crc = checksum(&packet[1..]);
    packet.extend(crc.to_le_bytes());
    if !data.is_empty() {
        packet.extend(data);
        packet.extend(checksum(data).to_le_bytes());
    }
    packet
}

/// Returns the request to open the file of the chords.
fn open_request(seq: u8) -> Vec<u8> {
    request(seq, OPEN, [u16::from(b'A'), 0, 0, 0, 0], REALTIME_FILE)
}

/// Returns the request to read the open file from a position.
///
/// Returns `None` past the last block that a request can name.
fn read_request(seq: u8, position: usize) -> Option<Vec<u8>> {
    let block = u16::try_from(position / BLOCK_LEN).ok()?;
    let byte = (position % BLOCK_LEN) as u16;
    Some(request(
        seq,
        READ,
        [1, 0, BLOCK_LEN as u16, block, byte],
        &[],
    ))
}

/// Response of a writer.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Response {
    /// Sequence number of the request.
    seq: u8,
    /// Action of the request.
    action: u16,
    /// Data without its checksum.
    data: Vec<u8>,
}

/// Splits the bytes of a serial port into responses.
#[derive(Debug, Clone, Default)]
struct ResponseReader {
    /// Bytes that are yet to be read.
    bytes: Vec<u8>,
}

impl ResponseReader {
    /// Takes the next valid response out of the bytes so far, if there is a whole one.
    ///
    /// Bytes that start no valid response are dropped, so that reading recovers from lost ones.
    fn next(&mut self) -> Option<Response> {
        loop {
            let start = self.bytes.iter().position(|&b| b == START);
            self.bytes.drain(..start.unwrap_or(self.bytes.len()));
            let &[_, seq, a, b, ..] = self.bytes.as_slice() else {
                return None;
            };
            let len = usize::from(u16::from_le_bytes([a, b]));
            let longest = RESPONSE_LEN + BLOCK_LEN + CHECKSUM_LEN;
            if (RESPONSE_LEN..=longest).contains(&len) {
                let packet = self.bytes.get(..len)?;
                let (header, data) = packet.split_at(RESPONSE_LEN);
                // No data has no checksum, and that of no bytes is 0.
                if checksum(&header[1..]) == 0 && checksum(data) == 0 && data.len() != 1 {
                    let response = Response {
                        seq,
                        action: u16::from_le_bytes([header[4], header[5]]),
                        data: data[..data.len().saturating_sub(CHECKSUM_LEN)].to_vec(),
                    };
                    self.bytes.drain(..len);
                    return Some(response);
                }
            }
            self.bytes.remove(0);
        }
    }
}

/// Reads the chords in the data of a file, or returns `None` if it has anything else.
fn parse_chords(data: &[u8]) -> Option<Vec<Bitmask>> {
    let (chords, rest) = data.as_chunks::<CHORD_LEN>();
    if !rest.is_empty() || data.iter().any(|b| b & CHORD_BYTE != CHORD_BYTE) {
        return None;
    }
    let parse = |chord: &[u8; CHORD_LEN]| {
        let keys = chord
            .iter()
            .fold(0, |keys, b| keys << 6 | u32::from(b & !CHORD_BYTE));
        // The stenomark comes first here, but last in `KEY_NAMES`.
        let count = KEY_NAMES.len();
        let held = (0..count).filter(|i| keys & (1 << (count - 1 - i)) != 0);
        Bitmask(held.fold(0, |bits, i| bits | 1 << ((i + count - 1) % count)))
    };
    Some(chords.iter().map(parse).collect())
}

/// Connection to a writer over a serial port, which should time out soon when there is nothing to
/// read.
struct Writer<'a, P: ?Sized, A> {
    /// Serial port.
    port: &'a mut P,
    /// Returns whether to go on.
    is_alive: A,
    /// Sequence number of the next request.
    seq: u8,
    /// Responses received so far.
    responses: ResponseReader,
}

impl<P: Read + Write + ?Sized, A: Fn() -> bool> Writer<'_, P, A> {
    /// Waits for the data of the response to a request, or returns `None` if none comes in time.
    fn receive(&mut self, seq: u8, action: u16) -> io::Result<Option<Vec<u8>>> {
        let start = Instant::now();
        let mut buf = [0; BLOCK_LEN];
        while (self.is_alive)() && start.elapsed() < RESPONSE_TIMEOUT {
            match self.port.read(&mut buf) {
                Ok(0) => return Err(io::ErrorKind::UnexpectedEof.into()),
                Ok(n) => self.responses.bytes.extend(&buf[..n]),
                Err(e)
                    if matches!(
                        e.kind(),
                        io::ErrorKind::TimedOut | io::ErrorKind::Interrupted
                    ) => {}
                Err(e) => return Err(e),
            }
            // A late response to an earlier request may come first.
            while let Some(response) = self.responses.next() {
                if (response.seq, response.action) == (seq, action) {
                    return Ok(Some(response.data));
                }
            }
        }
        // The rest of a response cut short would never come.
        self.responses.bytes.clear();
        Ok(None)
    }

    /// Sends a request until its response comes, and returns the data of that, or `None` if the
    /// writer does not answer.
    fn ask(&mut self, action: u16, packet: &[u8]) -> io::Result<Option<Vec<u8>>> {
        let seq = self.seq;
        self.seq = seq.wrapping_add(1);
        for _ in 0..MAX_TRIES {
            if !(self.is_alive)() {
                break;
            }
            match self.port.write_all(packet) {
                // Nothing takes the bytes, as with a writer that is off.
                Err(e) if e.kind() == io::ErrorKind::TimedOut => continue,
                sent => sent?,
            }
            if let Some(data) = self.receive(seq, action)? {
                return Ok(Some(data));
            }
        }
        Ok(None)
    }

    /// Opens the file of the chords, and sends each new one on until the writer stops to answer.
    fn read_file(&mut self, send: &mut impl FnMut(Bitmask)) -> io::Result<()> {
        if self.ask(OPEN, &open_request(self.seq))?.is_none() {
            return Ok(());
        }
        let mut position = 0;
        let mut is_new = false;
        while let Some(packet) = read_request(self.seq, position) {
            let Some(data) = self.ask(READ, &packet)? else {
                break;
            };
            position += data.len();
            if data.is_empty() {
                is_new = true;
                thread::sleep(IDLE);
            } else if is_new {
                match parse_chords(&data) {
                    Some(chords) => chords.into_iter().for_each(&mut *send),
                    None => log::warn!("the Stentura writer sent something other than strokes"),
                }
            }
        }
        Ok(())
    }
}

/// Sends the keys of each chord stroked on a writer from now on, until told to stop.
///
/// A writer that does not answer may be off, so it is asked again and again.
///
/// # Errors
///
/// Returns an error if the port fails.
pub fn read_chords(
    port: &mut (impl Read + Write + ?Sized),
    is_alive: impl Fn() -> bool,
    mut send: impl FnMut(Bitmask),
) -> io::Result<()> {
    let mut writer = Writer {
        port,
        is_alive,
        seq: 0,
        responses: ResponseReader::default(),
    };
    while (writer.is_alive)() {
        writer.read_file(&mut send)?;
    }
    Ok(())
}
