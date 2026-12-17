use stark_bard::note::{NOTE_BYTE_LEN, Note};
use stark_bard::protocol::{
    FLAG_LIVE_MODE, HEADER_LEN, MIN_FRAME_LEN, ProtocolError, TAIL_LEN, crc32_ieee, decode, encode,
    encode_live_header,
};

#[test]
fn live_header_matches_golden_bytes() {
    let header = encode_live_header();
    assert_eq!(
        header,
        [b'S', b'B', b'R', b'D', 1, FLAG_LIVE_MODE, 0, 0, 0, 0, 0, 0]
    );
}

#[test]
fn crc32_matches_ieee_standard_test_vector() {
    assert_eq!(crc32_ieee(b"123456789"), 0xCBF4_3926);
}

#[test]
fn encode_decode_roundtrip() {
    let notes = vec![
        Note::from_midi_note(74, 400),
        Note::empty(20),
        Note::from_midi_note(86, 600),
    ];

    let encoded = encode(&notes, 0x01).expect("encoding should succeed");
    assert_eq!(
        encoded.len(),
        HEADER_LEN + notes.len() * NOTE_BYTE_LEN + TAIL_LEN
    );
    assert_eq!(&encoded[0..4], b"SBRD");
    assert_eq!(&encoded[encoded.len() - 4..], b"ENDS");

    let decoded = decode(&encoded).expect("decoding should succeed");
    assert_eq!(decoded.flags, 0x01);
    assert_eq!(decoded.notes, notes);
}

#[test]
fn encode_decode_empty_song() {
    let encoded = encode(&[], 0).expect("empty song should encode");
    assert_eq!(encoded.len(), MIN_FRAME_LEN);

    let decoded = decode(&encoded).expect("empty song should decode");
    assert_eq!(decoded.flags, 0);
    assert!(decoded.notes.is_empty());
}

#[test]
fn decode_rejects_bad_header_magic() {
    let mut frame = encode(&[Note::empty(100)], 0).unwrap();
    frame[0] = b'X';
    assert_eq!(
        decode(&frame),
        Err(ProtocolError::InvalidHeaderMagic(*b"XBRD"))
    );
}

#[test]
fn decode_rejects_unsupported_version() {
    let mut frame = encode(&[Note::empty(100)], 0).unwrap();
    frame[4] = 99;
    assert_eq!(decode(&frame), Err(ProtocolError::UnsupportedVersion(99)));
}

#[test]
fn decode_rejects_truncated_frame() {
    let frame = encode(&[Note::empty(100)], 0).unwrap();
    assert_eq!(
        decode(&frame[..frame.len() - 1]),
        Err(ProtocolError::LengthMismatch {
            expected: frame.len(),
            actual: frame.len() - 1,
        })
    );
    assert_eq!(
        decode(&frame[..10]),
        Err(ProtocolError::FrameTooShort {
            actual: 10,
            expected_min: MIN_FRAME_LEN,
        })
    );
}

#[test]
fn decode_rejects_corrupted_payload_crc() {
    let mut frame = encode(&[Note::from_midi_note(74, 300)], 0).unwrap();
    frame[HEADER_LEN] ^= 0x01;
    assert!(matches!(
        decode(&frame),
        Err(ProtocolError::CrcMismatch { .. })
    ));
}

#[test]
fn decode_rejects_bad_tail_magic() {
    let mut frame = encode(&[Note::empty(100)], 0).unwrap();
    let last = frame.len() - 1;
    frame[last] = b'!';
    assert_eq!(
        decode(&frame),
        Err(ProtocolError::InvalidTailMagic(*b"END!"))
    );
}
