//! Plays a script against the server session, with in-memory storage traits and hooks.

use serde_json::Value;
use stead_protocol::ControlFrame;
use stead_protocol::codec::Frame;
use stead_protocol::handshake::Build;
use stead_protocol::server::{
    BuildMismatchDecision, BuildMismatchPolicy, Listener, Output, ServerConfig, ServerSession,
};

use crate::script::{ListenerSetup, PolicyAnswer, Script, Step};

/// The build-mismatch hook, answering as the script's setup says.
struct InMemoryPolicy {
    answer: PolicyAnswer,
}

impl BuildMismatchPolicy for InMemoryPolicy {
    fn local_build_mismatch(&mut self, _client_build: &Build) -> BuildMismatchDecision {
        match self.answer {
            PolicyAnswer::Refuse => BuildMismatchDecision::Refuse,
            PolicyAnswer::ReExec => BuildMismatchDecision::ReExec,
        }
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
    let policy = InMemoryPolicy {
        answer: script.setup.build_mismatch_policy,
    };
    let mut session = ServerSession::new(config, setup.nonce, policy);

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
                session.handle_frame(Frame::Control(frame));
                continue;
            }
            Step::ClientEvent { .. } | Step::Action { .. } => continue,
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
