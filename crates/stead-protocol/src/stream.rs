//! Streams: what a client subscribes to, the cursors it resumes from, and the frames a
//! subscription delivers.
//!
//! There is one subscription mechanism. The client sends a
//! [`subscribe`](crate::request::RequestBody::Subscribe) request with a [`SubscriptionId`]
//! it picks and the [`Stream`] it wants, and the server answers `subscribed`. Every frame
//! the subscription then delivers carries that id, and a binary stream frame reuses it as
//! its stream id. An [`unsubscribe`](crate::request::RequestBody::Unsubscribe) request ends
//! it.
//!
//! A stream that can resume does so from a [`Cursor`]. The server resumes with the events
//! after the cursor, then live events. It sends a snapshot instead when the client sends no
//! cursor, the cursor's epoch isn't the stream's, the cursor's seq is ahead of the stream's
//! head, or the seq is older than what the stream still holds.
//!
//! # The Thread log stream
//!
//! A [`Stream::ThreadLog`] subscription delivers, in order:
//!
//! - when it resumes, a [`ThreadLogEntry`] for each entry after the cursor, up to the head;
//! - when it can't, a snapshot: zero or more [`ThreadLogSnapshotChunk`]s, whose items
//!   together are the [fold](crate::thread_log::fold) of the log up to the snapshot's
//!   cursor, then one [`ThreadLogSnapshotEnd`] carrying that cursor;
//! - then a [`ThreadLogEntry`] for each live entry.
//!
//! The client keeps a snapshot's chunks aside until its end frame, then replaces everything
//! it held for the subscription with their items and commits the end frame's cursor. It
//! [folds](crate::thread_log::fold) each entry into its items and commits the entry's
//! cursor with them. A snapshot can arrive at any point, not only first, for example when
//! Steady's database is restored and the epoch changes.

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::thread_log::{Entry, Item, ThreadId};

/// The id the client picks for a subscription, unique among its subscriptions on this
/// connection. Binary stream frames reuse it as their stream id.
pub type SubscriptionId = u32;

/// A stream's epoch: an opaque id, fixed when the stream's storage is created, that changes
/// when that storage is replaced, for example by a database restore. Seqs from two epochs
/// can't be compared.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Epoch(pub String);

impl Epoch {
    /// Wraps an epoch received from or assigned by Steady.
    pub fn new(epoch: impl Into<String>) -> Self {
        Self(epoch.into())
    }

    /// The epoch as it appears on the wire.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for Epoch {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// A position in a stream: everything up to and including `seq`, in `epoch`.
///
/// Seq 0 is the position before the first event.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Cursor {
    /// The stream storage's epoch.
    pub epoch: Epoch,
    /// The seq of the last event applied.
    pub seq: u64,
}

/// What a client subscribes to.
///
/// Later work adds the Environment index and Terminals, so matches outside this crate need
/// a wildcard arm.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
#[non_exhaustive]
pub enum Stream {
    /// A Thread's log.
    ThreadLog {
        /// The Thread.
        thread_id: ThreadId,
        /// Where the client stopped, or `None` for a snapshot.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        cursor: Option<Cursor>,
    },
    /// A stream of a kind this build doesn't know. It still decodes, so the server can
    /// answer it with [`ErrorCode::UnknownStream`](crate::request::ErrorCode::UnknownStream)
    /// instead of closing the connection.
    #[serde(other)]
    Unsupported,
}

/// One chunk of a Thread log snapshot.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ThreadLogSnapshotChunk {
    /// The subscription it belongs to.
    pub subscription_id: SubscriptionId,
    /// The next items, in order.
    pub items: Vec<Item>,
}

/// The end of a Thread log snapshot.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ThreadLogSnapshotEnd {
    /// The subscription it belongs to.
    pub subscription_id: SubscriptionId,
    /// The cursor of the last entry the snapshot's items fold in.
    pub cursor: Cursor,
}

/// One Thread log entry, delivered when a subscription resumes or as it happens.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ThreadLogEntry {
    /// The subscription it belongs to.
    pub subscription_id: SubscriptionId,
    /// The entry's cursor: the log's epoch and the entry's seq.
    pub cursor: Cursor,
    /// The entry.
    pub entry: Entry,
}
