//! The control-frame envelope: the JSON messages that aren't stream bytes.

use serde::{Deserialize, Serialize};

/// A control frame: one JSON message on the wire.
///
/// Like every enum on the wire, it is internally tagged with a `type` field, and its
/// names are snake_case. Later work adds the handshake, requests and streams as variants.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ControlFrame {
    /// Sent just before a peer closes the connection because the other side broke the
    /// protocol, for example with a frame over [`MAX_FRAME_LEN`](crate::codec::MAX_FRAME_LEN).
    /// This is how a length-prefixed connection "closes with a reason"; a WebSocket
    /// transport may also put the reason, truncated, in its close frame.
    ProtocolError {
        /// Why the connection is closing, for people rather than programs.
        reason: String,
    },
}
