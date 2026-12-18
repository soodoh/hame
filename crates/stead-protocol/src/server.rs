//! The server session: a sans-IO state machine for one connection, which Steady core wires
//! to its listeners and its storage.
//!
//! Steady core feeds the session every frame the client sends, through
//! [`handle_frame`](ServerSession::handle_frame), and after each call drains
//! [`poll_output`](ServerSession::poll_output), sending each frame in order and closing the
//! connection when told to. The session never touches a socket, a clock or a database: it
//! reaches Steady core only through the traits and hooks it is given.
//!
//! So far the session runs the [handshake](crate::handshake). It speaks first, with a
//! `server_hello`, then answers the client's `hello` with `welcome` or `rejected`.

use std::collections::VecDeque;

use crate::codec::Frame;
use crate::handshake::{
    Auth, Build, Capabilities, Hello, PROTOCOL_MAJOR, RejectReason, ServerHello, Upgrade,
};
use crate::{ControlFrame, Nonce, Ulid};

/// What the server session needs to know about Steady and about the connection.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServerConfig {
    /// The Environment this Steady belongs to.
    pub environment_id: Ulid,
    /// This Steady's build.
    pub build: Build,
    /// This Steady's capability flags.
    pub capabilities: Capabilities,
    /// The listener the client connected through.
    pub listener: Listener,
}

/// The listener a connection came through, which decides how the client may authenticate.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Listener {
    /// The Unix socket, or the SSH bridge. The listener has already checked that the peer
    /// runs as Steady's own user, so the client may use `local` auth.
    Local,
    /// `/ws`, which anyone who can reach a Route may connect to.
    WebSocket,
}

/// Steady core's build-mismatch policy hook.
///
/// While the protocol major is 0, a client of another build is refused. On a local
/// connection, the session first asks this hook, so that a newer `stead` can make Steady
/// re-exec into its build instead.
pub trait BuildMismatchPolicy {
    /// Decides what to do about a local client whose build isn't this Steady's.
    fn local_build_mismatch(&mut self, client_build: &Build) -> BuildMismatchDecision;
}

/// What the [`BuildMismatchPolicy`] decided.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BuildMismatchDecision {
    /// Refuse the client with `build_mismatch`.
    Refuse,
    /// Steady core is re-executing into the client's build. The session closes the
    /// connection without a `rejected` frame, so the client reconnects, as it would after
    /// any restart, and meets the new build.
    ReExec,
}

/// Something Steady core must do for the session, in order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Output {
    /// Send this frame to the client.
    Send(Frame),
    /// Close the connection, after sending every frame before this one. The session
    /// produces nothing more.
    Close,
}

/// Where the connection is in its life.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    AwaitingHello,
    Open,
    Closed,
}

/// One connection's server session.
#[derive(Debug)]
pub struct ServerSession<P> {
    config: ServerConfig,
    policy: P,
    state: State,
    outputs: VecDeque<Output>,
}

impl<P: BuildMismatchPolicy> ServerSession<P> {
    /// Starts a session for a new connection. The server speaks first, so its
    /// `server_hello` is already waiting in [`poll_output`](Self::poll_output).
    ///
    /// `nonce` must be fresh for every connection: Steady core draws it from a CSPRNG.
    pub fn new(config: ServerConfig, nonce: Nonce, policy: P) -> Self {
        let server_hello = ServerHello {
            protocol_major: PROTOCOL_MAJOR,
            build: config.build.clone(),
            environment_id: config.environment_id,
            capabilities: config.capabilities.clone(),
            nonce,
        };
        let mut session = Self {
            config,
            policy,
            state: State::AwaitingHello,
            outputs: VecDeque::new(),
        };
        session.send(ControlFrame::ServerHello(server_hello));
        session
    }

    /// Handles one frame from the client. Frames after the session has closed are
    /// ignored.
    pub fn handle_frame(&mut self, frame: Frame) {
        match (self.state, frame) {
            (State::Closed, _) => {}
            (State::AwaitingHello, Frame::Control(ControlFrame::Hello(hello))) => {
                self.handle_hello(hello);
            }
            (State::AwaitingHello, _) => {
                self.close_with_protocol_error("the client's first frame must be a hello");
            }
            (State::Open, _) => {
                self.close_with_protocol_error("the session doesn't handle any frame yet");
            }
        }
    }

    /// The next thing Steady core must do, or `None` until the session is fed more input.
    pub fn poll_output(&mut self) -> Option<Output> {
        self.outputs.pop_front()
    }

    /// Whether the handshake has succeeded and the connection hasn't closed since.
    pub fn is_open(&self) -> bool {
        self.state == State::Open
    }

    fn handle_hello(&mut self, hello: Hello) {
        if hello.protocol_major != PROTOCOL_MAJOR {
            return self.reject(RejectReason::MajorMismatch);
        }
        // While the major is 0, the builds must match exactly.
        if hello.build != self.config.build {
            if self.config.listener == Listener::Local
                && self.policy.local_build_mismatch(&hello.build) == BuildMismatchDecision::ReExec
            {
                return self.close();
            }
            return self.reject(RejectReason::BuildMismatch {
                server_build: self.config.build.clone(),
                upgrade: Upgrade::between(&hello.build, &self.config.build),
            });
        }
        match (hello.auth, self.config.listener) {
            (Auth::Local, Listener::Local) => {
                self.state = State::Open;
                self.send(ControlFrame::Welcome {});
            }
            (Auth::Local, Listener::WebSocket) => self.reject(RejectReason::LocalAuthNotAllowed),
            (Auth::Unsupported, _) => self.reject(RejectReason::AuthFailed),
        }
    }

    fn send(&mut self, frame: ControlFrame) {
        self.outputs.push_back(Output::Send(Frame::Control(frame)));
    }

    fn reject(&mut self, reason: RejectReason) {
        self.send(ControlFrame::Rejected { reason });
        self.close();
    }

    fn close_with_protocol_error(&mut self, reason: &str) {
        self.send(ControlFrame::ProtocolError {
            reason: reason.to_owned(),
        });
        self.close();
    }

    fn close(&mut self) {
        self.state = State::Closed;
        self.outputs.push_back(Output::Close);
    }
}
