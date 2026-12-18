//! WebSocket framing, for `/ws`: one protocol frame per WebSocket message.
//!
//! A text message is a JSON control frame. A binary message is a binary stream frame: a
//! u32 big-endian stream id, then raw bytes. The transport maps [`Message`] to and from
//! its WebSocket library's messages, and answers pings and closes itself.

use super::{Frame, ProtocolError, check_len};

/// A WebSocket data message.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Message {
    /// A text message, which carries a control frame.
    Text(String),
    /// A binary message, which carries a stream frame.
    Binary(Vec<u8>),
}

/// Encodes one frame as one message.
///
/// Fails with [`ProtocolError::FrameTooLarge`] rather than produce a message the peer must
/// refuse.
pub fn encode(frame: &Frame) -> Result<Message, ProtocolError> {
    let message = match frame {
        Frame::Control(control) => {
            let json = super::encode_control(control);
            Message::Text(String::from_utf8(json).expect("serde_json writes UTF-8"))
        }
        Frame::Stream { stream_id, bytes } => {
            let mut out = Vec::with_capacity(4 + bytes.len());
            super::encode_stream(*stream_id, bytes, &mut out);
            Message::Binary(out)
        }
    };
    check_len(message_len(&message))?;
    Ok(message)
}

/// Decodes one message into its frame.
pub fn decode(message: Message) -> Result<Frame, ProtocolError> {
    check_len(message_len(&message))?;
    match message {
        Message::Text(json) => Ok(Frame::Control(super::decode_control(json.as_bytes())?)),
        Message::Binary(bytes) => super::decode_stream(&bytes),
    }
}

fn message_len(message: &Message) -> usize {
    match message {
        Message::Text(text) => text.len(),
        Message::Binary(bytes) => bytes.len(),
    }
}
