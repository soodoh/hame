//! Length-prefixed framing, for byte streams: the Unix socket and SSH stdio.
//!
//! Each frame is a u32 big-endian length, then a u8 kind, then the payload. The length
//! counts the kind byte and the payload. Kind `0` is a UTF-8 JSON control frame. Kind `1`
//! is a binary stream frame: a u32 big-endian stream id, then raw bytes.

use super::{Frame, ProtocolError, check_len};

const KIND_CONTROL: u8 = 0;
const KIND_STREAM: u8 = 1;
const HEADER_LEN: usize = 4;

/// Encodes one frame, length prefix included.
///
/// Fails with [`ProtocolError::FrameTooLarge`] rather than produce a frame the peer must
/// refuse.
pub fn encode(frame: &Frame) -> Result<Vec<u8>, ProtocolError> {
    let mut out = vec![0; HEADER_LEN];
    match frame {
        Frame::Control(control) => {
            out.push(KIND_CONTROL);
            out.extend_from_slice(&super::encode_control(control));
        }
        Frame::Stream { stream_id, bytes } => {
            out.push(KIND_STREAM);
            super::encode_stream(*stream_id, bytes, &mut out);
        }
    }
    let len = out.len() - HEADER_LEN;
    check_len(len)?;
    let len = u32::try_from(len).expect("MAX_FRAME_LEN fits in a u32");
    out[..HEADER_LEN].copy_from_slice(&len.to_be_bytes());
    Ok(out)
}

/// Splits a byte stream into frames, however its reads split or coalesce them.
///
/// [`push`](Decoder::push) each read's bytes, then call
/// [`next_frame`](Decoder::next_frame) until it returns `Ok(None)`. A frame's length is
/// checked as soon as its prefix arrives, so an oversized frame is refused before its
/// payload is buffered. After an error the stream can't be resynchronised:
/// `next_frame` keeps returning that error, and the connection should close.
#[derive(Debug, Default)]
pub struct Decoder {
    buf: Vec<u8>,
    start: usize,
    failed: Option<ProtocolError>,
}

impl Decoder {
    /// A decoder with nothing buffered.
    pub fn new() -> Self {
        Self::default()
    }

    /// Buffers bytes read from the stream.
    pub fn push(&mut self, bytes: &[u8]) {
        if self.start > 0 {
            self.buf.drain(..self.start);
            self.start = 0;
        }
        self.buf.extend_from_slice(bytes);
    }

    /// Returns the next complete frame, or `Ok(None)` when more bytes are needed.
    pub fn next_frame(&mut self) -> Result<Option<Frame>, ProtocolError> {
        if let Some(err) = &self.failed {
            return Err(err.clone());
        }
        match self.decode() {
            Err(err) => {
                self.failed = Some(err.clone());
                Err(err)
            }
            ok => ok,
        }
    }

    fn decode(&mut self) -> Result<Option<Frame>, ProtocolError> {
        let pending = &self.buf[self.start..];
        let Some((header, rest)) = pending.split_first_chunk::<HEADER_LEN>() else {
            return Ok(None);
        };
        // A u32 always fits in usize on the 32- and 64-bit targets Stead builds for.
        let len = u32::from_be_bytes(*header) as usize;
        check_len(len)?;
        let Some(body) = rest.get(..len) else {
            return Ok(None);
        };
        let Some((&kind, payload)) = body.split_first() else {
            return Err(ProtocolError::EmptyFrame);
        };
        let frame = match kind {
            KIND_CONTROL => Frame::Control(super::decode_control(payload)?),
            KIND_STREAM => super::decode_stream(payload)?,
            kind => return Err(ProtocolError::UnknownKind { kind }),
        };
        self.start += HEADER_LEN + len;
        Ok(Some(frame))
    }
}
