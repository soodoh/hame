//! Plays a script against the server session, with in-memory storage traits and hooks.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use serde_json::Value;
use stead_protocol::codec::Frame;
use stead_protocol::handshake::Build;
use stead_protocol::request::{DEDUPE_WINDOW, Outcome, RequestBody, ResponseBody};
use stead_protocol::server::{
    BuildMismatchDecision, BuildMismatchPolicy, DedupeKey, DedupeStore, Listener, Output,
    Principal, RecordedResponse, RequestHandler, ServerConfig, ServerSession,
};
use stead_protocol::{ControlFrame, Timestamp};

use crate::script::{Action, ListenerSetup, PolicyAnswer, Script, Step};

/// Steady core in memory: the hooks, answering as the script's setup says, and the
/// storage, which outlives each connection.
struct InMemorySteady {
    answer: PolicyAnswer,
    storage: Rc<RefCell<Storage>>,
}

#[derive(Default)]
struct Storage {
    count: u64,
    dedupe: HashMap<DedupeKey, RecordedResponse>,
}

impl BuildMismatchPolicy for InMemorySteady {
    fn local_build_mismatch(&mut self, _client_build: &Build) -> BuildMismatchDecision {
        match self.answer {
            PolicyAnswer::Refuse => BuildMismatchDecision::Refuse,
            PolicyAnswer::ReExec => BuildMismatchDecision::ReExec,
        }
    }
}

impl DedupeStore for InMemorySteady {
    fn recorded_response(&mut self, key: &DedupeKey) -> Option<RecordedResponse> {
        self.storage.borrow().dedupe.get(key).cloned()
    }
}

impl RequestHandler for InMemorySteady {
    fn handle_request(
        &mut self,
        _principal: Principal,
        body: RequestBody,
        dedupe_key: Option<DedupeKey>,
        now: Timestamp,
    ) -> Outcome {
        let mut storage = self.storage.borrow_mut();
        // Steady core must look the key up again inside its transaction; one connection at
        // a time can't race, but the in-memory handler keeps the contract anyway.
        if let Some(recorded) = dedupe_key.and_then(|key| storage.dedupe.get(&key)) {
            let age = i128::from(now.unix_millis() - recorded.recorded_at.unix_millis());
            if age < DEDUPE_WINDOW.as_millis() as i128 {
                return recorded.outcome.clone();
            }
        }
        let outcome = match body {
            RequestBody::TestIncrement => {
                storage.count += 1;
                Outcome::Result(ResponseBody::TestIncremented {
                    count: storage.count,
                })
            }
            other => panic!("the in-memory handler can't apply {other:?}"),
        };
        if let Some(key) = dedupe_key {
            let recorded = RecordedResponse {
                recorded_at: now,
                outcome: outcome.clone(),
            };
            storage.dedupe.insert(key, recorded);
        }
        outcome
    }
}

/// What the server session did, in a form a script step can be compared with.
#[derive(Debug, PartialEq)]
enum Observed {
    Sent(Value),
    Closed,
}

fn observe(output: Output) -> Observed {
    match output {
        Output::Send(Frame::Control(frame)) => Observed::Sent(serde_json::to_value(frame).unwrap()),
        Output::Send(Frame::Stream { stream_id, .. }) => {
            panic!("no script step expects a stream frame yet (stream {stream_id})")
        }
        Output::Close => Observed::Closed,
    }
}

/// Plays `script` against a fresh server session, or says where it diverged.
pub fn run(script: &Script) -> Result<(), String> {
    let setup = &script.setup.server;
    let config = ServerConfig {
        environment_id: setup.environment_id,
        build: setup.build.clone(),
        capabilities: setup.capabilities.clone(),
        listener: match setup.listener {
            ListenerSetup::Local => Listener::Local,
            ListenerSetup::Ws => Listener::WebSocket,
        },
    };
    let storage = Rc::default();
    let connect = || {
        let steady = InMemorySteady {
            answer: script.setup.build_mismatch_policy,
            storage: Rc::clone(&storage),
        };
        ServerSession::new(config.clone(), setup.nonce, steady)
    };
    let mut session = connect();
    let mut now = script.setup.now;

    for (index, step) in script.steps.iter().enumerate() {
        // Line 1 is the setup.
        let line = index + 2;
        let expected = match step {
            Step::Server { frame } => Observed::Sent(frame.clone()),
            Step::ServerCloses => Observed::Closed,
            Step::Client { frame } => {
                if let Some(output) = session.poll_output() {
                    return Err(format!(
                        "line {line}: the server did {:?} before the client's frame",
                        observe(output)
                    ));
                }
                let frame: ControlFrame = serde_json::from_value(frame.clone())
                    .map_err(|err| format!("line {line}: not a control frame: {err}"))?;
                session.handle_frame(Frame::Control(frame), now);
                continue;
            }
            Step::Action {
                action: Action::DropTransport,
            } => {
                // Whatever the session still had to send is lost with the transport.
                session = connect();
                continue;
            }
            Step::Action {
                action: Action::AdvanceClock { millis },
            } => {
                now = Timestamp::from_unix_millis(now.unix_millis() + millis)
                    .ok_or(format!("line {line}: the clock left years 0000 to 9999"))?;
                continue;
            }
            Step::ClientEvent { .. }
            | Step::Action {
                action: Action::ClientOnly,
            } => continue,
        };
        match session.poll_output().map(observe) {
            Some(observed) if observed == expected => {}
            Some(observed) => {
                return Err(format!(
                    "line {line}: expected {expected:?}, but the server did {observed:?}"
                ));
            }
            None => {
                return Err(format!(
                    "line {line}: expected {expected:?}, but the server did nothing"
                ));
            }
        }
    }
    match session.poll_output() {
        Some(output) => Err(format!(
            "after the last step, the server did {:?}",
            observe(output)
        )),
        None => Ok(()),
    }
}
