use stark_bard::note::{NOTE_BYTE_LEN, Note};
use stark_bard::protocol::{self, HEADER_LEN, TAIL_LEN};
use stark_bard::transport::{DEFAULT_ESP_PORT, EspClient, REPLY_ACK, REPLY_NACK, TransportError};
use std::io::{Read, Write};
use std::net::TcpListener;
use std::thread;
use std::time::Duration;

fn spawn_mock_esp(
    reply: u8,
    expected_frame_len: usize,
) -> (std::net::SocketAddr, thread::JoinHandle<Vec<u8>>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind mock ESP listener");
    let addr = listener.local_addr().expect("read mock listener addr");

    let handle = thread::spawn(move || {
        let (mut stream, _) = listener.accept().expect("accept sender connection");
        let mut received = vec![0u8; expected_frame_len];
        stream
            .read_exact(&mut received)
            .expect("read complete frame from sender");
        stream.write_all(&[reply]).expect("write reply byte");
        stream.flush().expect("flush reply byte");
        received
    });

    (addr, handle)
}

#[test]
fn from_addr_str_handles_default_and_explicit_ports() {
    let default_port = EspClient::from_addr_str("127.0.0.1").expect("parse bare IP");
    assert_eq!(default_port.addr().port(), DEFAULT_ESP_PORT);

    let custom_port = EspClient::from_addr_str("127.0.0.1:9000").expect("parse IP with port");
    assert_eq!(custom_port.addr().port(), 9000);

    assert!(matches!(
        EspClient::from_addr_str("   "),
        Err(TransportError::InvalidAddress(_))
    ));
}

#[test]
fn send_song_streams_valid_frame_and_accepts_ack() {
    let notes = vec![
        Note::from_midi_note(74, 400),
        Note::empty(20),
        Note::from_midi_note(86, 600),
    ];
    let expected_len = HEADER_LEN + notes.len() * NOTE_BYTE_LEN + TAIL_LEN;
    let (addr, server) = spawn_mock_esp(REPLY_ACK, expected_len);

    let client = EspClient::new(addr).with_timeouts(Duration::from_secs(2), Duration::from_secs(2));
    client
        .send_song(&notes, 0x01)
        .expect("send_song should succeed on ACK");

    let raw_frame = server.join().expect("mock server thread panicked");
    let decoded = protocol::decode(&raw_frame).expect("mock ESP should decode valid frame");
    assert_eq!(decoded.flags, 0x01);
    assert_eq!(decoded.notes, notes);
}

#[test]
fn send_song_returns_rejected_on_nack() {
    let notes = vec![Note::from_midi_note(74, 250)];
    let expected_len = HEADER_LEN + notes.len() * NOTE_BYTE_LEN + TAIL_LEN;
    let (addr, server) = spawn_mock_esp(REPLY_NACK, expected_len);

    let client = EspClient::new(addr);
    let err = client
        .send_song(&notes, 0)
        .expect_err("NACK should return TransportError::Rejected");
    assert!(matches!(err, TransportError::Rejected));

    server.join().expect("mock server thread panicked");
}

#[test]
fn send_song_returns_unexpected_reply_on_unknown_byte() {
    let notes = vec![Note::empty(100)];
    let expected_len = HEADER_LEN + notes.len() * NOTE_BYTE_LEN + TAIL_LEN;
    let (addr, server) = spawn_mock_esp(0x42, expected_len);

    let client = EspClient::new(addr);
    let err = client
        .send_song(&notes, 0)
        .expect_err("unknown reply byte should fail");
    assert!(matches!(err, TransportError::UnexpectedReply(0x42)));

    server.join().expect("mock server thread panicked");
}

#[test]
fn live_session_handshakes_streams_masks_and_sends_zero_on_drop() {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind mock live listener");
    let addr = listener.local_addr().expect("read mock listener addr");

    let server = thread::spawn(move || {
        let (mut stream, _) = listener.accept().expect("accept live connection");
        let mut header = [0u8; HEADER_LEN];
        stream.read_exact(&mut header).expect("read live header");
        assert_eq!(header, protocol::encode_live_header());

        stream.write_all(&[REPLY_ACK]).expect("write ACK");
        stream.flush().expect("flush ACK");

        let mut received = Vec::new();
        stream
            .read_to_end(&mut received)
            .expect("read streamed live masks");
        received
    });

    let client = EspClient::new(addr);
    {
        let mut session = client
            .connect_live()
            .expect("live handshake should succeed");
        session.send_mask(0b1000_0001).expect("send hole A");
        session.send_mask(0b1000_0011).expect("send holes A+S");
        session.send_heartbeat().expect("send heartbeat");
    } // Drop sends fail-safe 0x00

    let streamed = server.join().expect("mock live server panicked");
    assert_eq!(streamed, vec![0b1000_0001, 0b1000_0011, 0b1000_0011, 0x00]);
}
