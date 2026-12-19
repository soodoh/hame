//! The request envelope. Once the handshake is done, the client asks for things with a
//! [`Request`], and the server answers each with a [`Response`] that carries the same `id`
//! and either a result or a typed [`RequestError`].
//!
//! [`RequestBody`] and [`ResponseBody`] are the extensible enums: each feature spec adds its
//! own variants, and declares in [`RequestBody::mutates`] whether each new request changes
//! anything.
//!
//! A mutating request carries a `client_request_id`, which the server dedupes by: a repeat
//! within [`DEDUPE_WINDOW`] returns the stored response without applying the request again.
//! So the client can re-send every unanswered request after a reconnect, and each still
//! applies exactly once.

use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::UuidV7;
use crate::stream::{Stream, SubscriptionId};

/// How long the server remembers the response to a mutating request, for dedupe: 24 hours.
/// A repeat at least this long after the first was answered is applied again.
pub const DEDUPE_WINDOW: Duration = Duration::from_secs(24 * 60 * 60);

/// A request from the client.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Request {
    /// The client's id for this request, unique on this connection. The response carries
    /// it back. Clients keep it below 2^53, so that it is exact as a TypeScript `number`.
    pub id: u64,
    /// The client's id for this request across connections, which the server dedupes by.
    /// A mutating request must carry one, and keeps it when it is re-sent; other requests
    /// leave it out, and the server ignores it if they don't.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub client_request_id: Option<UuidV7>,
    /// What the client asks for.
    pub body: RequestBody,
}

/// What a [`Request`] asks for.
///
/// Each feature spec adds its own variants, so matches outside this crate need a wildcard
/// arm.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(tag = "type", rename_all = "snake_case")]
#[non_exhaustive]
pub enum RequestBody {
    /// Checks that the connection is alive. The server answers [`ResponseBody::Pong`].
    Ping,
    /// Subscribes to a [`Stream`] under an id the client picks. The server answers
    /// [`ResponseBody::Subscribed`], then delivers the stream's frames. See
    /// [`stream`](crate::stream).
    Subscribe {
        /// The client's id for the subscription, not in use on this connection.
        subscription_id: SubscriptionId,
        /// What to subscribe to.
        stream: Stream,
    },
    /// Ends a subscription. The server answers [`ResponseBody::Unsubscribed`] and delivers
    /// nothing more for it, so the client may reuse its id.
    Unsubscribe {
        /// The subscription to end.
        subscription_id: SubscriptionId,
    },
    /// A request that adds one to a counter, answered with
    /// [`ResponseBody::TestIncremented`]. It exists only with the `test-support` feature,
    /// so that the conformance fixtures can show dedupe before any feature spec adds a
    /// real mutating request.
    #[cfg(feature = "test-support")]
    TestIncrement,
    /// A request of a kind this build doesn't know. It still decodes, so the server can
    /// answer it with [`ErrorCode::UnknownRequest`] instead of closing the connection.
    #[serde(other)]
    Unsupported,
}

impl RequestBody {
    /// Whether this request changes anything, and so must carry a `client_request_id`.
    pub fn mutates(&self) -> bool {
        match self {
            Self::Ping | Self::Subscribe { .. } | Self::Unsubscribe { .. } | Self::Unsupported => {
                false
            }
            #[cfg(feature = "test-support")]
            Self::TestIncrement => true,
        }
    }
}

/// The server's answer to a [`Request`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Response {
    /// The [`Request::id`] this answers.
    pub id: u64,
    /// The result, or why there is none. On the wire it is a `result` or an `error` field.
    #[serde(flatten)]
    pub outcome: Outcome,
}

/// How a request turned out: a result or a typed error.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    /// The request succeeded.
    Result(ResponseBody),
    /// The request failed.
    Error(RequestError),
}

/// The result of a request that succeeded.
///
/// Each feature spec adds its own variants, so matches outside this crate need a wildcard
/// arm.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(tag = "type", rename_all = "snake_case")]
#[non_exhaustive]
pub enum ResponseBody {
    /// The answer to [`RequestBody::Ping`].
    Pong,
    /// The answer to [`RequestBody::Subscribe`]. The stream's frames follow.
    Subscribed,
    /// The answer to [`RequestBody::Unsubscribe`].
    Unsubscribed,
    /// The answer to `test_increment`, with the counter's new value. It exists only with
    /// the `test-support` feature.
    #[cfg(feature = "test-support")]
    TestIncremented {
        /// How many times a `test_increment` has been applied, including this one.
        count: u64,
    },
}

/// Why a request failed: a code for programs and a message for people.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct RequestError {
    /// What went wrong.
    pub code: ErrorCode,
    /// What went wrong, for people rather than programs.
    pub message: String,
}

/// What went wrong with a request.
///
/// Each feature spec adds its own codes, so matches outside this crate need a wildcard arm.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum ErrorCode {
    /// The request mutates, but carries no `client_request_id`. It wasn't applied.
    MissingClientRequestId,
    /// The request is of a kind this build doesn't know. It wasn't applied.
    UnknownRequest,
    /// A `subscribe` asks for a stream of a kind this build doesn't know.
    UnknownStream,
    /// A `subscribe` names a Thread that Steady doesn't have.
    UnknownThread,
    /// A `subscribe` picks a subscription id that is already in use on this connection.
    SubscriptionIdInUse,
    /// An `unsubscribe` names a subscription that isn't open on this connection.
    UnknownSubscription,
}
