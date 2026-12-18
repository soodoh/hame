//! The `fixtures/protocol/<area>/<name>.jsonl` script format.
//!
//! A script is one recorded exchange between a client and Steady, as JSON lines. Each line
//! is one step, tagged by its `step` field, and the steps happen in file order:
//!
//! - `setup`, the first line and only there: how the server side is set up. `about` says
//!   what the script shows. `server` configures the server session: its `environment_id`,
//!   `build`, `capabilities`, `nonce`, and the `listener` the client came through
//!   (`local` for the Unix socket and the SSH bridge, `ws` for `/ws`). The remaining fields
//!   set up the in-memory hooks, and later the in-memory storage traits; `build_mismatch_policy` (`refuse` or
//!   `re_exec`, by default `refuse`) is what the build-mismatch hook answers.
//! - `server`: the server sends `frame`, a JSON control frame.
//! - `client`: the client sends `frame`, a JSON control frame.
//! - `server_closes`: the server closes the connection.
//! - `client_event`: the client state `event` the client emits at this point.
//! - `action`: the client API `action` taken at this point.
//!
//! Run against the server session, `client` frames are inputs and `server` frames and
//! closes are the expected outputs, which must match exactly and in order. Run against the
//! client (#107), it is the mirror image: `server` frames and closes are inputs, `client`
//! frames and client state events are the expected outputs, and actions drive the client
//! API. The server run skips `client_event` and `action` steps; the client mode defines
//! their payloads, and later tickets give the server run the actions that affect it, such
//! as advancing the clock.

use serde::Deserialize;
use serde_json::Value;
use stead_protocol::Nonce;
use stead_protocol::Ulid;
use stead_protocol::handshake::{Build, Capabilities};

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
        #[allow(dead_code, reason = "the client mode (#107) reads it")]
        action: Value,
    },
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
