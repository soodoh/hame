//! Framing round trips through the public codec, for both framings.

use stead_protocol::ControlFrame;
use stead_protocol::codec::websocket::{self, Message};
use stead_protocol::codec::{Frame, ProtocolError, length_prefixed};

fn protocol_error(reason: &str) -> Frame {
    Frame::Control(ControlFrame::ProtocolError {
        reason: reason.to_owned(),
    })
}

#[test]
fn a_length_prefixed_control_frame_is_its_length_kind_0_and_json() {
    let bytes = length_prefixed::encode(&protocol_error("bye")).unwrap();
    let json = br#"{"type":"protocol_error","reason":"bye"}"#;
    let mut expected = ((json.len() + 1) as u32).to_be_bytes().to_vec();
    expected.push(0);
    expected.extend_from_slice(json);
    assert_eq!(bytes, expected);

    let mut decoder = length_prefixed::Decoder::new();
    decoder.push(&bytes);
    assert_eq!(decoder.next_frame(), Ok(Some(protocol_error("bye"))));
    assert_eq!(decoder.next_frame(), Ok(None));
}

fn stream(stream_id: u32, bytes: &[u8]) -> Frame {
    Frame::Stream {
        stream_id,
        bytes: bytes.to_vec(),
    }
}

/// Feeds `bytes` to a fresh decoder in reads of `read_len` bytes, collecting every frame.
fn decode_in_reads(bytes: &[u8], read_len: usize) -> Vec<Frame> {
    let mut decoder = length_prefixed::Decoder::new();
    let mut frames = Vec::new();
    for read in bytes.chunks(read_len) {
        decoder.push(read);
        while let Some(frame) = decoder.next_frame().unwrap() {
            frames.push(frame);
        }
    }
    frames
}

#[test]
fn a_length_prefixed_stream_frame_is_its_length_kind_1_stream_id_and_raw_bytes() {
    let bytes = length_prefixed::encode(&stream(0x0102_0304, b"\x1b[0m\xff")).unwrap();
    assert_eq!(
        bytes,
        [0, 0, 0, 10, 1, 1, 2, 3, 4, 0x1b, b'[', b'0', b'm', 0xff]
    );
    assert_eq!(
        decode_in_reads(&bytes, bytes.len()),
        [stream(0x0102_0304, b"\x1b[0m\xff")]
    );
}

#[test]
fn frames_split_across_reads_and_coalesced_into_one_read_all_decode_in_order() {
    let frames = [
        protocol_error("first"),
        stream(7, b"terminal output"),
        stream(8, b""),
        protocol_error("last, with \u{e9}"),
    ];
    let mut bytes = Vec::new();
    for frame in &frames {
        bytes.extend(length_prefixed::encode(frame).unwrap());
    }
    // One read per byte splits every header and payload; one read of everything
    // coalesces all four frames; the others split and coalesce at once.
    for read_len in [1, 2, 3, 5, 7, 64, bytes.len()] {
        assert_eq!(
            decode_in_reads(&bytes, read_len),
            frames,
            "reads of {read_len}"
        );
    }
}

// Spelled out rather than taken from `codec::MAX_FRAME_LEN`, so the tests pin the
// spec's 16 MiB independently of the code.
const MIB_16: usize = 16 * 1024 * 1024;

/// The length-prefixed error a decoder reports for `bytes`.
fn length_prefixed_error(bytes: &[u8]) -> ProtocolError {
    let mut decoder = length_prefixed::Decoder::new();
    decoder.push(bytes);
    decoder.next_frame().unwrap_err()
}

#[test]
fn a_length_prefixed_frame_of_exactly_16_mib_round_trips() {
    // The length counts the kind byte and the 4-byte stream id.
    let frame = stream(1, &vec![0xab; MIB_16 - 5]);
    let bytes = length_prefixed::encode(&frame).unwrap();
    assert_eq!(bytes[..4], (MIB_16 as u32).to_be_bytes());
    assert_eq!(decode_in_reads(&bytes, 64 * 1024), [frame]);
}

#[test]
fn a_length_prefixed_frame_over_16_mib_is_refused_from_its_prefix_alone() {
    let err = length_prefixed_error(&(MIB_16 as u32 + 1).to_be_bytes());
    assert_eq!(err, ProtocolError::FrameTooLarge { len: MIB_16 + 1 });
    assert_eq!(
        err.reason(),
        "frame of 16777217 bytes is over the 16777216-byte (16 MiB) limit"
    );
    assert_eq!(
        err.closing_frame(),
        ControlFrame::ProtocolError {
            reason: "frame of 16777217 bytes is over the 16777216-byte (16 MiB) limit".to_owned()
        }
    );
}

#[test]
fn encoding_a_frame_over_16_mib_fails_instead_of_sending_it() {
    let frame = stream(1, &vec![0; MIB_16 - 4]);
    assert_eq!(
        length_prefixed::encode(&frame),
        Err(ProtocolError::FrameTooLarge { len: MIB_16 + 1 })
    );
}

#[test]
fn a_decoder_keeps_failing_after_a_protocol_error() {
    let mut decoder = length_prefixed::Decoder::new();
    decoder.push(&[0, 0, 0, 1, 9]);
    assert_eq!(
        decoder.next_frame(),
        Err(ProtocolError::UnknownKind { kind: 9 })
    );
    decoder.push(&length_prefixed::encode(&protocol_error("late")).unwrap());
    assert_eq!(
        decoder.next_frame(),
        Err(ProtocolError::UnknownKind { kind: 9 })
    );
}

#[test]
fn malformed_length_prefixed_frames_are_protocol_errors_with_reasons() {
    let cases: [(&[u8], &str); 5] = [
        (&[0, 0, 0, 0], "frame of length 0 has no kind byte"),
        (&[0, 0, 0, 1, 2], "frame kind 2 is unknown"),
        // An unknown kind is refused before the rest of its frame arrives.
        (&[0, 0, 1, 0, 2], "frame kind 2 is unknown"),
        (
            &[0, 0, 0, 4, 1, 0, 0, 7],
            "stream frame of 3 bytes is too short for its 4-byte stream id",
        ),
        (
            b"\0\0\0\x03\0{}",
            "invalid control frame: missing field `type` at line 1 column 2",
        ),
    ];
    for (bytes, reason) in cases {
        assert_eq!(length_prefixed_error(bytes).reason(), reason, "{bytes:?}");
    }
}

#[test]
fn a_control_frame_that_is_not_utf_8_is_a_protocol_error() {
    let err = length_prefixed_error(b"\0\0\0\x04\0\"\xff\"");
    assert_eq!(
        err.reason(),
        "invalid control frame: invalid unicode code point at line 1 column 2"
    );
}

#[test]
fn a_websocket_text_message_is_a_json_control_frame() {
    let message = websocket::encode(&protocol_error("bye")).unwrap();
    assert_eq!(
        message,
        Message::Text(r#"{"type":"protocol_error","reason":"bye"}"#.to_owned())
    );
    assert_eq!(websocket::decode(message), Ok(protocol_error("bye")));
}

#[test]
fn a_websocket_binary_message_is_a_stream_id_and_raw_bytes() {
    let message = websocket::encode(&stream(0x0102_0304, b"\x1b[0m\xff")).unwrap();
    assert_eq!(
        message,
        Message::Binary(vec![1, 2, 3, 4, 0x1b, b'[', b'0', b'm', 0xff])
    );
    assert_eq!(
        websocket::decode(message),
        Ok(stream(0x0102_0304, b"\x1b[0m\xff"))
    );
}

#[test]
fn a_websocket_message_of_exactly_16_mib_round_trips() {
    let frame = stream(1, &vec![0xab; MIB_16 - 4]);
    let message = websocket::encode(&frame).unwrap();
    assert_eq!(websocket::decode(message), Ok(frame));
}

#[test]
fn a_websocket_message_over_16_mib_is_a_protocol_error() {
    let too_large = ProtocolError::FrameTooLarge { len: MIB_16 + 1 };
    assert_eq!(
        websocket::encode(&stream(1, &vec![0; MIB_16 - 3])),
        Err(too_large.clone())
    );
    assert_eq!(
        websocket::decode(Message::Binary(vec![0; MIB_16 + 1])),
        Err(too_large.clone())
    );
    assert_eq!(
        websocket::decode(Message::Text(" ".repeat(MIB_16 + 1))),
        Err(too_large)
    );
}

#[test]
fn malformed_websocket_messages_are_protocol_errors_with_reasons() {
    assert_eq!(
        websocket::decode(Message::Binary(vec![0, 0, 7])).map_err(|err| err.reason()),
        Err("stream frame of 3 bytes is too short for its 4-byte stream id".to_owned())
    );
    // serde goes on to list every control frame type, which grows with the protocol.
    let reason = websocket::decode(Message::Text(r#"{"type":"nope"}"#.to_owned()))
        .unwrap_err()
        .reason();
    assert!(
        reason.starts_with("invalid control frame: unknown variant `nope`, expected "),
        "{reason}"
    );
}
