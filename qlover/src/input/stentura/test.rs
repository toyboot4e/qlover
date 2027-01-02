use std::{
    cell::Cell,
    collections::VecDeque,
    io::{self, Read, Write},
};

use proptest::prelude::*;
use serde_json::json;
use test_strategy::proptest;

use super::{
    BLOCK_LEN, CHORD_BYTE, OPEN, READ, REQUEST_LEN, RESPONSE_LEN, Response, ResponseReader, START,
    checksum, open_request, parse_chords, read_chords, read_request,
};
use crate::input::{
    Machine,
    steno_keys::test::{ask_plover, names},
};

/// Returns the packet of a response.
pub(in crate::input) fn response(seq: u8, action: u16, data: &[u8]) -> Vec<u8> {
    let data_len = if data.is_empty() { 0 } else { data.len() + 2 };
    let len = u16::try_from(RESPONSE_LEN + data_len).unwrap();
    let read = u16::try_from(data.len()).unwrap();
    let mut packet = vec![START, seq];
    for number in [len, action, 0, read, 0] {
        packet.extend(number.to_le_bytes());
    }
    packet.extend(checksum(&packet[1..]).to_le_bytes());
    if !data.is_empty() {
        packet.extend(data);
        packet.extend(checksum(data).to_le_bytes());
    }
    packet
}

/// Any chords as a file has them.
fn chords(len: std::ops::Range<usize>) -> impl Strategy<Value = Vec<u8>> {
    let chord = any::<[u8; 4]>().prop_map(|chord| chord.map(|byte| byte | CHORD_BYTE));
    prop::collection::vec(chord, len).prop_map(|chords| chords.concat())
}

#[test]
fn checksums_are_crc_16() {
    assert_eq!(checksum(b"123456789"), 0xBB3D);
}

#[proptest]
fn packets_are_those_of_plover(
    seq: u8,
    block: u16,
    #[strategy(0..BLOCK_LEN)] byte: usize,
    #[strategy(chords(0..8))] data: Vec<u8>,
    #[strategy(prop::option::of((any::<prop::sample::Index>(), 0..8u8)))] flipped: Option<(
        prop::sample::Index,
        u8,
    )>,
) {
    let mut packet = response(seq, READ, &data);
    if let Some((index, bit)) = flipped {
        let index = index.index(packet.len());
        packet[index] ^= 1 << bit;
    }
    let query = json!({
        "machine": "stentura", "seq": seq, "block": block, "byte": byte,
        "response": packet, "data": data,
    });
    let Some(plover) = ask_plover(&query) else {
        return Ok(());
    };
    prop_assert_eq!(&plover["open"], &json!(open_request(seq)));
    let position = usize::from(block) * BLOCK_LEN + byte;
    prop_assert_eq!(
        &plover["read"],
        &json!(read_request(seq, position).unwrap())
    );
    let strokes = names(Machine::Stentura, &parse_chords(&data).unwrap());
    let expected = plover["strokes"].as_array().unwrap().iter();
    let expected = expected.filter(|keys| **keys != json!([]));
    prop_assert!(strokes.as_array().unwrap().iter().eq(expected));
    // Plover does not look at the first byte.
    if packet[0] == START {
        let mut reader = ResponseReader { bytes: packet };
        let whole = Response {
            seq,
            action: READ,
            data,
        };
        prop_assert_eq!(
            json!(reader.next() == Some(whole)),
            plover["is_valid"].clone()
        );
    }
}

#[proptest]
fn responses_are_read_through_noise(
    #[strategy(prop::collection::vec(2..=255u8, 0..20))] noise: Vec<u8>,
    #[strategy(prop::collection::vec((any::<u8>(), chords(0..8)), 1..4))] sent: Vec<(u8, Vec<u8>)>,
) {
    let mut reader = ResponseReader::default();
    let mut read = Vec::new();
    for (seq, data) in &sent {
        // Each byte arrives alone.
        for byte in noise.iter().copied().chain(response(*seq, READ, data)) {
            reader.bytes.push(byte);
            read.extend(reader.next());
        }
    }
    let expected = sent.into_iter().map(|(seq, data)| Response {
        seq,
        action: READ,
        data,
    });
    prop_assert_eq!(read, expected.collect::<Vec<_>>());
}

#[test]
fn only_whole_chords_are_read() {
    assert_eq!(parse_chords(&[0xFF; 3]), None);
    assert_eq!(parse_chords(&[0xFF, 0xFF, 0x3F, 0xFF]), None);
    let chords = parse_chords(&[0xE8, 0xC0, 0xC0, 0xC1]).unwrap();
    assert_eq!(
        names(Machine::Stentura, &chords),
        json!([["-Z", "S-", "^"]])
    );
}

/// Writer with a file of chords, as the port that it is at.
pub(in crate::input) struct FakeWriter {
    /// Chords that the file has before it is opened.
    old: Vec<u8>,
    /// Chords stroked later, those that come with each response.
    new: VecDeque<Vec<u8>>,
    /// Number of bytes of the old chords that were read.
    position: usize,
    /// Whether the end of the old chords was read.
    is_at_end: bool,
    /// Numbers of the responses to drop.
    lost: Vec<usize>,
    /// Number of responses so far.
    responses: usize,
    /// Last request with its response, which the same request gets again.
    last: Option<(Vec<u8>, Vec<u8>)>,
    /// Bytes to read from the port.
    output: VecDeque<u8>,
}

impl FakeWriter {
    /// Creates a writer with chords in its file, and those stroked later.
    pub(in crate::input) fn new(old: Vec<u8>, new: Vec<Vec<u8>>) -> Self {
        Self {
            old,
            new: new.into(),
            position: 0,
            is_at_end: false,
            lost: Vec::new(),
            responses: 0,
            last: None,
            output: VecDeque::new(),
        }
    }

    /// Takes the bytes to read from the port.
    #[cfg(unix)]
    pub(in crate::input) fn take_output(&mut self) -> VecDeque<u8> {
        std::mem::take(&mut self.output)
    }

    /// Returns whether all chords were sent.
    fn is_done(&self) -> bool {
        self.is_at_end && self.new.is_empty() && self.output.is_empty()
    }

    /// Returns the response to a request.
    fn answer(&mut self, request: &[u8]) -> Vec<u8> {
        let number = |i| u16::from_le_bytes([request[i], request[i + 1]]);
        let (seq, action) = (request[1], number(4));
        if let Some((_, answer)) = self.last.as_ref().filter(|last| last.0 == request) {
            return answer.clone();
        }
        let data = if action == OPEN {
            assert_eq!(request, open_request(seq));
            self.position = 0;
            Vec::new()
        } else {
            assert_eq!(request.len(), REQUEST_LEN);
            let position = usize::from(number(12)) * BLOCK_LEN + usize::from(number(14));
            if self.is_at_end {
                self.new.pop_front().unwrap_or_default()
            } else {
                assert_eq!(position, self.position);
                let end = self.old.len().min(position + BLOCK_LEN);
                self.position = end;
                self.is_at_end = position == end;
                self.old[position..end].to_vec()
            }
        };
        let answer = response(seq, action, &data);
        self.last = Some((request.to_vec(), answer.clone()));
        answer
    }
}

impl Write for FakeWriter {
    fn write(&mut self, request: &[u8]) -> io::Result<usize> {
        let answer = self.answer(request);
        if !self.lost.contains(&self.responses) {
            self.output.extend(answer);
        }
        self.responses += 1;
        Ok(request.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl Read for FakeWriter {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.output.is_empty() {
            std::thread::sleep(std::time::Duration::from_millis(20));
            return Err(io::ErrorKind::TimedOut.into());
        }
        self.output.read(buf)
    }
}

/// Reads the chords of a writer until all were sent, and returns the names of their keys.
fn read_all(writer: FakeWriter) -> serde_json::Value {
    /// Port that tells when its writer is done.
    struct Port<'a>(FakeWriter, &'a Cell<bool>);

    impl Read for Port<'_> {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            let n = self.0.read(buf)?;
            self.1.set(self.0.is_done());
            Ok(n)
        }
    }

    impl Write for Port<'_> {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            self.0.write(buf)
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    let is_done = Cell::new(false);
    let mut chords = Vec::new();
    read_chords(
        &mut Port(writer, &is_done),
        || !is_done.get(),
        |keys| chords.push(keys),
    )
    .unwrap();
    names(Machine::Stentura, &chords)
}

/// Checks that only the chords stroked after the connection are read, each once.
#[proptest(cases = 32)]
fn only_new_chords_are_strokes(
    #[strategy(chords(0..400))] old: Vec<u8>,
    #[strategy(prop::collection::vec(chords(1..5), 1..6))] new: Vec<Vec<u8>>,
) {
    let expected = names(Machine::Stentura, &parse_chords(&new.concat()).unwrap());
    prop_assert_eq!(read_all(FakeWriter::new(old, new)), expected);
}

#[test]
fn a_lost_response_is_asked_for_again() {
    let old = vec![0xFF; 8];
    let new = [[0xC8, 0xC0, 0xC0, 0xC0], [0xC4, 0xC0, 0xC0, 0xC0]].map(|chord| chord.to_vec());
    let mut writer = FakeWriter::new(old, new.to_vec());
    writer.lost = vec![0, 4];
    assert_eq!(read_all(writer), json!([["S-"], ["T-"]]));
}

#[test]
fn a_closed_port_is_an_error() {
    let mut port = io::Cursor::new(Vec::new());
    port.set_position(1000);
    let error = read_chords(&mut port, || true, |_| {}).unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::UnexpectedEof);
}

/// Checks that a port that takes no bytes for now is tried again, as it is not broken.
#[test]
fn a_port_that_takes_no_bytes_is_tried_again() {
    /// Port that times out a number of times before it fails.
    struct Full(usize);

    impl Read for Full {
        fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
            unreachable!("nothing was sent")
        }
    }

    impl Write for Full {
        fn write(&mut self, _: &[u8]) -> io::Result<usize> {
            let Some(left) = self.0.checked_sub(1) else {
                return Err(io::ErrorKind::BrokenPipe.into());
            };
            self.0 = left;
            Err(io::ErrorKind::TimedOut.into())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    let mut port = Full(5);
    let error = read_chords(&mut port, || true, |_| {}).unwrap_err();
    assert_eq!((error.kind(), port.0), (io::ErrorKind::BrokenPipe, 0));
}
