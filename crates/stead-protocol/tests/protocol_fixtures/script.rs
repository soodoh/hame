//! The `fixtures/protocol/<area>/<name>.jsonl` script format.
//!
//! A script is one recorded exchange between a client and Steady, as JSON lines. Each line
//! is one step, tagged by its `step` field, and the steps happen in file order:
//!
//! - `setup`, the first line and only there: how the server side is set up. `about` says
//!   what the script shows. `server` configures the server session: its `environment_id`,
//!   `build`, `capabilities`, `nonce`, and the `listener` the client came through
//!   (`local` for the Unix socket and the SSH bridge, `ws` for `/ws`). The remaining fields
//!   set up the in-memory hooks and storage traits, and the clock:
//!   - `build_mismatch_policy` (`refuse` or `re_exec`, by default `refuse`) is what the
//!     build-mismatch hook answers;
//!   - `now` is the time the script starts at, by default `2026-01-01T00:00:00.000Z`.
//!
//!   The in-memory storage starts empty. Its request handler answers `test_increment` by
//!   adding one to a counter, and records the response for dedupe.
//! - `server`: the server sends `frame`, a JSON control frame.
//! - `client`: the client sends `frame`, a JSON control frame.
//! - `server_closes`: the server closes the connection.
//! - `client_event`: the client state `event` the client emits at this point.
//! - `action`: the client API `action` taken at this point, tagged by its `type`:
//!   - `drop_transport`: the transport dies, and frames still in flight are lost. The
//!     client reconnects, so the next connection begins, with the same setup and the same
//!     storage.
//!   - `advance_clock`: the clock moves on by `millis` milliseconds.
//!
//! Run against the server session, `client` frames are inputs and `server` frames and
//! closes are the expected outputs, which must match exactly and in order. Run against the
//! client (#107), it is the mirror image: `server` frames and closes are inputs, `client`
//! frames and client state events are the expected outputs, and actions drive the client
//! API. The server run skips `client_event` steps and actions it doesn't know, which only
//! drive the client.

use serde::Deserialize;
use serde_json::Value;
use stead_protocol::handshake::{Build, Capabilities};
use stead_protocol::{Nonce, Timestamp, Ulid};

/// One parsed script.
#[derive(Debug)]
pub struct Script {
    pub setup: Setup,
    pub steps: Vec<Step>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Setup {
    #[allow(dead_code, reason = "documents the script for people")]
    pub about: String,
    pub server: ServerSetup,
    #[serde(default)]
    pub build_mismatch_policy: PolicyAnswer,
    #[serde(default = "default_now")]
    pub now: Timestamp,
}

fn default_now() -> Timestamp {
    "2026-01-01T00:00:00.000Z".parse().unwrap()
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ServerSetup {
    pub environment_id: Ulid,
    pub build: Build,
    pub capabilities: Capabilities,
    pub nonce: Nonce,
    pub listener: ListenerSetup,
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ListenerSetup {
    Local,
    Ws,
}

#[derive(Clone, Copy, Debug, Default, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PolicyAnswer {
    #[default]
    Refuse,
    ReExec,
}

/// One step after `setup`. Frames stay raw JSON, so that a server step checks the exact
/// wire shape and not just an equal value.
#[derive(Debug, Deserialize)]
#[serde(tag = "step", rename_all = "snake_case", deny_unknown_fields)]
pub enum Step {
    Server {
        frame: Value,
    },
    Client {
        frame: Value,
    },
    ServerCloses,
    ClientEvent {
        #[allow(dead_code, reason = "the client mode (#107) reads it")]
        event: Value,
    },
    Action {
        action: Action,
    },
}

/// What an `action` step does.
#[derive(Debug, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Action {
    DropTransport,
    AdvanceClock {
        millis: i64,
    },
    /// An action that only drives the client, which the client mode (#107) defines.
    #[serde(other)]
    ClientOnly,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "step", rename_all = "snake_case")]
enum SetupLine {
    Setup(Setup),
}

/// Parses a script, or says which line is wrong.
pub fn parse(text: &str) -> Result<Script, String> {
    let mut lines = text
        .lines()
        .enumerate()
        .filter(|(_, line)| !line.trim().is_empty());
    let (_, first) = lines.next().ok_or("the script is empty")?;
    let SetupLine::Setup(setup) = serde_json::from_str(first)
        .map_err(|err| format!("line 1 must be the setup step: {err}"))?;
    let steps = lines
        .map(|(index, line)| {
            serde_json::from_str(line).map_err(|err| format!("line {}: {err}", index + 1))
        })
        .collect::<Result<_, _>>()?;
    Ok(Script { setup, steps })
}
