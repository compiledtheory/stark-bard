use crate::note::{NOTE_BYTE_LEN, Note};
use std::fmt;

pub const HEADER_MAGIC: [u8; 4] = *b"SBRD";
pub const TAIL_MAGIC: [u8; 4] = *b"ENDS";
pub const PROTOCOL_VERSION: u8 = 1;
pub const FLAG_LIVE_MODE: u8 = 0x01;
pub const HEADER_LEN: usize = 12;
pub const TAIL_LEN: usize = 8;
pub const MIN_FRAME_LEN: usize = HEADER_LEN + TAIL_LEN;

const CRC32_TABLE: [u32; 256] = build_crc32_table();

const fn build_crc32_table() -> [u32; 256] {
    let mut table = [0u32; 256];
    let mut i = 0;
    while i < 256 {
        let mut crc = i as u32;
        let mut bit = 0;
        while bit < 8 {
            if (crc & 1) != 0 {
                crc = (crc >> 1) ^ 0xEDB8_8320;
            } else {
                crc >>= 1;
            }
            bit += 1;
        }
        table[i] = crc;
        i += 1;
    }
    table
}

pub fn crc32_ieee(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFF_u32;
    for &byte in data {
        let idx = ((crc ^ u32::from(byte)) & 0xFF) as usize;
        crc = (crc >> 8) ^ CRC32_TABLE[idx];
    }
    !crc
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SongFrame {
    pub flags: u8,
    pub notes: Vec<Note>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProtocolError {
    TooManyNotes(usize),
    FrameTooShort { actual: usize, expected_min: usize },
    InvalidHeaderMagic([u8; 4]),
    UnsupportedVersion(u8),
    LengthMismatch { expected: usize, actual: usize },
    InvalidTailMagic([u8; 4]),
    CrcMismatch { expected: u32, actual: u32 },
}

impl fmt::Display for ProtocolError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooManyNotes(count) => write!(f, "note count {count} exceeds u32::MAX"),
            Self::FrameTooShort {
                actual,
                expected_min,
            } => write!(
                f,
                "frame too short: got {actual} bytes, need at least {expected_min}"
            ),
            Self::InvalidHeaderMagic(magic) => write!(f, "invalid header magic: {magic:?}"),
            Self::UnsupportedVersion(v) => write!(f, "unsupported protocol version: {v}"),
            Self::LengthMismatch { expected, actual } => {
                write!(
                    f,
                    "frame length mismatch: expected {expected} bytes, got {actual}"
                )
            }
            Self::InvalidTailMagic(magic) => write!(f, "invalid tail magic: {magic:?}"),
            Self::CrcMismatch { expected, actual } => write!(
                f,
                "CRC-32 mismatch: expected 0x{expected:08x}, computed 0x{actual:08x}"
            ),
        }
    }
}

impl std::error::Error for ProtocolError {}

struct FrameHeader {
    flags: u8,
    note_count: usize,
}

pub fn encode_live_header() -> [u8; HEADER_LEN] {
    [
        HEADER_MAGIC[0],
        HEADER_MAGIC[1],
        HEADER_MAGIC[2],
        HEADER_MAGIC[3],
        PROTOCOL_VERSION,
        FLAG_LIVE_MODE,
        0,
        0,
        0,
        0,
        0,
        0,
    ]
}

pub fn encode(notes: &[Note], flags: u8) -> Result<Vec<u8>, ProtocolError> {
    let note_count =
        u32::try_from(notes.len()).map_err(|_| ProtocolError::TooManyNotes(notes.len()))?;
    let total_len = expected_frame_len(notes.len())?;
    let mut buf = Vec::with_capacity(total_len);

    write_header(&mut buf, flags, note_count);
    write_notes(&mut buf, notes);
    write_tail(&mut buf);

    Ok(buf)
}

pub fn decode(bytes: &[u8]) -> Result<SongFrame, ProtocolError> {
    let header = parse_header(bytes)?;
    let expected_len = expected_frame_len(header.note_count)?;
    if bytes.len() != expected_len {
        return Err(ProtocolError::LengthMismatch {
            expected: expected_len,
            actual: bytes.len(),
        });
    }

    let (body, tail) = bytes.split_at(bytes.len() - TAIL_LEN);
    verify_tail(body, tail)?;

    let notes = decode_notes(&body[HEADER_LEN..], header.note_count);
    Ok(SongFrame {
        flags: header.flags,
        notes,
    })
}

fn write_header(buf: &mut Vec<u8>, flags: u8, note_count: u32) {
    buf.extend_from_slice(&HEADER_MAGIC);
    buf.push(PROTOCOL_VERSION);
    buf.push(flags);
    buf.extend_from_slice(&0u16.to_le_bytes());
    buf.extend_from_slice(&note_count.to_le_bytes());
}

fn write_notes(buf: &mut Vec<u8>, notes: &[Note]) {
    for note in notes {
        buf.extend_from_slice(&note.to_bytes());
    }
}

fn write_tail(buf: &mut Vec<u8>) {
    let crc = crc32_ieee(buf);
    buf.extend_from_slice(&crc.to_le_bytes());
    buf.extend_from_slice(&TAIL_MAGIC);
}

fn parse_header(bytes: &[u8]) -> Result<FrameHeader, ProtocolError> {
    if bytes.len() < MIN_FRAME_LEN {
        return Err(ProtocolError::FrameTooShort {
            actual: bytes.len(),
            expected_min: MIN_FRAME_LEN,
        });
    }

    let header_magic: [u8; 4] = bytes[0..4].try_into().expect("slice is 4 bytes");
    if header_magic != HEADER_MAGIC {
        return Err(ProtocolError::InvalidHeaderMagic(header_magic));
    }

    let version = bytes[4];
    if version != PROTOCOL_VERSION {
        return Err(ProtocolError::UnsupportedVersion(version));
    }

    let flags = bytes[5];
    let note_count = u32::from_le_bytes([bytes[8], bytes[9], bytes[10], bytes[11]]) as usize;
    Ok(FrameHeader { flags, note_count })
}

fn expected_frame_len(note_count: usize) -> Result<usize, ProtocolError> {
    note_count
        .checked_mul(NOTE_BYTE_LEN)
        .and_then(|payload_len| HEADER_LEN.checked_add(payload_len))
        .and_then(|body_len| body_len.checked_add(TAIL_LEN))
        .ok_or(ProtocolError::TooManyNotes(note_count))
}

fn verify_tail(body: &[u8], tail: &[u8]) -> Result<(), ProtocolError> {
    let expected_crc = u32::from_le_bytes([tail[0], tail[1], tail[2], tail[3]]);
    let tail_magic: [u8; 4] = tail[4..8].try_into().expect("slice is 4 bytes");
    if tail_magic != TAIL_MAGIC {
        return Err(ProtocolError::InvalidTailMagic(tail_magic));
    }

    let actual_crc = crc32_ieee(body);
    if actual_crc != expected_crc {
        return Err(ProtocolError::CrcMismatch {
            expected: expected_crc,
            actual: actual_crc,
        });
    }

    Ok(())
}

fn decode_notes(payload: &[u8], note_count: usize) -> Vec<Note> {
    let (chunks, _) = payload.as_chunks::<NOTE_BYTE_LEN>();
    let mut notes = Vec::with_capacity(note_count);
    for &note_bytes in chunks {
        notes.push(Note::from_bytes(note_bytes));
    }
    notes
}
