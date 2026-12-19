//! The handshake's messages. The server speaks first, so the client can pin the Environment
//! id before it proves anything:
//!
//! 1. the server sends a [`ServerHello`];
//! 2. the client answers with a [`Hello`];
//! 3. the server sends [`ControlFrame::Welcome`](crate::ControlFrame::Welcome), or
//!    [`ControlFrame::Rejected`](crate::ControlFrame::Rejected) with a [`RejectReason`].
//!
//! While the protocol major is 0, the two builds must match exactly. Capability flags
//! travel, but nothing checks them yet.

use std::cmp::Ordering;
use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::{Nonce, Ulid};

/// The protocol major this build speaks. It stays 0 until the v1 release.
pub const PROTOCOL_MAJOR: u32 = 0;

/// Capability flags, sorted so that equal sets encode to equal bytes.
pub type Capabilities = BTreeSet<String>;

/// The build of a `stead` or Steady binary: the workspace version and the git commit it
/// was built from. While the protocol major is 0, a client and Steady talk only when
/// their builds are equal.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Build {
    /// The workspace version, such as `0.1.0`.
    pub version: String,
    /// The full git commit sha.
    pub git_sha: String,
}

/// The server's first frame.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct ServerHello {
    /// The protocol major the server speaks.
    pub protocol_major: u32,
    /// The server's build.
    pub build: Build,
    /// The Environment the server belongs to, which the client pins.
    pub environment_id: Ulid,
    /// The server's capability flags.
    pub capabilities: Capabilities,
    /// A fresh nonce for this connection, which network auth signs (M3).
    pub nonce: Nonce,
}

/// The client's first frame, the answer to [`ServerHello`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
pub struct Hello {
    /// The protocol major the client speaks.
    pub protocol_major: u32,
    /// The client's build.
    pub build: Build,
    /// The client's capability flags.
    pub capabilities: Capabilities,
    /// What kind of client this is.
    pub client_kind: ClientKind,
    /// How the client proves who it is.
    pub auth: Auth,
}

/// What kind of client sent a [`Hello`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum ClientKind {
    /// The `stead` terminal client.
    Stead,
    /// The web UI.
    Web,
    /// Anything else, including a kind this build doesn't know, so that a client of a
    /// newer build still decodes and is told about the build mismatch.
    #[serde(other)]
    Other,
}

/// The auth block of a [`Hello`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Auth {
    /// For the Unix socket and SSH: the listener has already checked the peer's uid, so
    /// the client proves nothing more. It isn't allowed over `/ws`.
    Local,
    /// An auth block of a kind this build doesn't know, such as one from a newer build.
    /// It never authenticates, but it still decodes, so a client of another build is told
    /// about the build mismatch rather than failing to parse.
    #[serde(other)]
    Unsupported,
}

/// Why the server refused a [`Hello`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum RejectReason {
    /// The client speaks another protocol major.
    MajorMismatch,
    /// The protocol major is 0 and the two builds differ.
    BuildMismatch {
        /// The server's build.
        server_build: Build,
        /// Which side to upgrade so the builds match.
        upgrade: Upgrade,
    },
    /// The auth block didn't prove who the client is.
    AuthFailed,
    /// The client sent [`Auth::Local`] over a connection that isn't local, such as `/ws`.
    LocalAuthNotAllowed,
}

/// Which side of a build mismatch to upgrade.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[serde(rename_all = "snake_case")]
pub enum Upgrade {
    /// The client has the older version.
    Client,
    /// The server has the older version.
    Server,
    /// Nothing says which build is newer: they share a version (two commits of a dev
    /// build), or a version isn't `MAJOR.MINOR.PATCH[-PRERELEASE]`. Either side can move
    /// to the other's build.
    Either,
}

impl Upgrade {
    /// The side to upgrade when `client` and `server` differ: the one whose version has
    /// the lower semver precedence.
    pub fn between(client: &Build, server: &Build) -> Self {
        match (
            Version::parse(&client.version),
            Version::parse(&server.version),
        ) {
            (Some(client), Some(server)) => match client.cmp(&server) {
                Ordering::Less => Self::Client,
                Ordering::Greater => Self::Server,
                Ordering::Equal => Self::Either,
            },
            _ => Self::Either,
        }
    }
}

/// A `MAJOR.MINOR.PATCH[-PRERELEASE][+BUILD]` version, ordered by semver precedence.
#[derive(PartialEq, Eq)]
struct Version<'a> {
    numbers: [u64; 3],
    prerelease: Option<&'a str>,
}

impl<'a> Version<'a> {
    fn parse(text: &'a str) -> Option<Self> {
        let text = text.split_once('+').map_or(text, |(version, _)| version);
        let (core, prerelease) = match text.split_once('-') {
            Some((core, prerelease)) => (core, Some(prerelease)),
            None => (text, None),
        };
        let mut parts = core.split('.');
        let mut numbers = [0; 3];
        for number in &mut numbers {
            *number = parse_number(parts.next()?)?;
        }
        let prerelease_ok = prerelease.is_none_or(|prerelease| {
            prerelease.split('.').all(|identifier| {
                !identifier.is_empty()
                    && identifier
                        .bytes()
                        .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
            })
        });
        (parts.next().is_none() && prerelease_ok).then_some(Self {
            numbers,
            prerelease,
        })
    }
}

fn parse_number(text: &str) -> Option<u64> {
    if text.is_empty() || !text.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    text.parse().ok()
}

impl Ord for Version<'_> {
    fn cmp(&self, other: &Self) -> Ordering {
        self.numbers.cmp(&other.numbers).then_with(|| {
            match (self.prerelease, other.prerelease) {
                (None, None) => Ordering::Equal,
                // A release ranks above its prereleases.
                (None, Some(_)) => Ordering::Greater,
                (Some(_), None) => Ordering::Less,
                (Some(ours), Some(theirs)) => {
                    let ours = ours.split('.').map(Identifier::new);
                    let theirs = theirs.split('.').map(Identifier::new);
                    ours.cmp(theirs)
                }
            }
        })
    }
}

impl PartialOrd for Version<'_> {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// One dot-separated prerelease identifier. Numeric identifiers compare numerically and
/// rank below alphanumeric ones, which compare in ASCII order.
#[derive(PartialEq, Eq, PartialOrd, Ord)]
enum Identifier<'a> {
    Numeric(u64),
    Alphanumeric(&'a str),
}

impl<'a> Identifier<'a> {
    fn new(text: &'a str) -> Self {
        parse_number(text).map_or(Self::Alphanumeric(text), Self::Numeric)
    }
}
