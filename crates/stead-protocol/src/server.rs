//! The server session: a sans-IO state machine for one connection, which Steady core wires
//! to its listeners and its storage.
//!
//! Steady core feeds the session every frame the client sends, through
//! [`handle_frame`](ServerSession::handle_frame), with the current time, and after each
//! call drains [`poll_output`](ServerSession::poll_output), sending each frame in order and
//! closing the connection when told to. The session never touches a socket, a clock or a
//! database: it reaches Steady core only through the traits and hooks it is given, which
//! one value, the session's `steady`, implements.
//!
//! The session runs the [handshake](crate::handshake): it speaks first, with a
//! `server_hello`, then answers the client's `hello` with `welcome` or `rejected`. Once the
//! connection is open, it answers each [request](crate::request):
//!
//! - It answers `ping` itself.
//! - It refuses a mutating request without a `client_request_id`.
//! - It answers a mutating request whose [`DedupeKey`] the [`DedupeStore`] has a response
//!   for, recorded within [`DEDUPE_WINDOW`], with that response, and doesn't apply it.
//! - It hands every other request to the [`RequestHandler`].

use std::collections::VecDeque;

use crate::codec::Frame;
use crate::handshake::{
    Auth, Build, Capabilities, Hello, PROTOCOL_MAJOR, RejectReason, ServerHello, Upgrade,
};
use crate::request::{
    DEDUPE_WINDOW, ErrorCode, Outcome, Request, RequestBody, RequestError, Response, ResponseBody,
};
use crate::{ControlFrame, Nonce, Timestamp, Ulid, UuidV7};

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

/// Who a connection acts for, which Steady core authorizes requests by and dedupes them
/// under.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Principal {
    /// A local connection, through the Unix socket or the SSH bridge.
    Local,
    /// A paired Device, by its id.
    Device(Ulid),
}

/// What a mutating request is deduped by: who sent it and the client's id for it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct DedupeKey {
    /// Who sent the request.
    pub principal: Principal,
    /// The request's `client_request_id`.
    pub client_request_id: UuidV7,
}

/// A response that Steady core recorded for a [`DedupeKey`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RecordedResponse {
    /// When the request was applied and its response recorded.
    pub recorded_at: Timestamp,
    /// The response, without the connection-scoped id it was first sent under.
    pub outcome: Outcome,
}

/// Steady core's dedupe store: the responses to mutating requests, by [`DedupeKey`].
///
/// Steady core writes to it from its [`RequestHandler`], in the same transaction as the
/// change each response records. The session only reads it, and ignores a response
/// recorded [`DEDUPE_WINDOW`] or longer ago, so Steady core may prune old entries whenever
/// it likes.
pub trait DedupeStore {
    /// The response recorded for `key`, if there is one.
    fn recorded_response(&mut self, key: &DedupeKey) -> Option<RecordedResponse>;
}

/// Steady core's request handler, which applies every request the session doesn't answer
/// itself.
pub trait RequestHandler {
    /// Applies `body` for `principal` at `now`, and returns its outcome.
    ///
    /// For a mutating request, `dedupe_key` is set. The session has checked that the
    /// [`DedupeStore`] has no response for it within [`DEDUPE_WINDOW`], and the handler
    /// must record the outcome under it, with `now` as the time, in the same transaction
    /// as the change the request makes, so that a request is never applied without its
    /// response being recorded, or the other way round.
    ///
    /// Another connection of the same principal may have recorded a response for the key
    /// since the session checked: a re-send can race its original when Steady hasn't yet
    /// noticed the old connection drop. So inside that transaction the handler must look
    /// the key up again and, if it finds a response within [`DEDUPE_WINDOW`], return it
    /// without applying the request.
    fn handle_request(
        &mut self,
        principal: Principal,
        body: RequestBody,
        dedupe_key: Option<DedupeKey>,
        now: Timestamp,
    ) -> Outcome;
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
    Open(Principal),
    Closed,
}

/// One connection's server session, which reaches Steady core through `steady`.
#[derive(Debug)]
pub struct ServerSession<S> {
    config: ServerConfig,
    steady: S,
    state: State,
    outputs: VecDeque<Output>,
}

impl<S: BuildMismatchPolicy + DedupeStore + RequestHandler> ServerSession<S> {
    /// Starts a session for a new connection. The server speaks first, so its
    /// `server_hello` is already waiting in [`poll_output`](Self::poll_output).
    ///
    /// `nonce` must be fresh for every connection: Steady core draws it from a CSPRNG.
    pub fn new(config: ServerConfig, nonce: Nonce, steady: S) -> Self {
        let server_hello = ServerHello {
            protocol_major: PROTOCOL_MAJOR,
            build: config.build.clone(),
            environment_id: config.environment_id,
            capabilities: config.capabilities.clone(),
            nonce,
        };
        let mut session = Self {
            config,
            steady,
            state: State::AwaitingHello,
            outputs: VecDeque::new(),
        };
        session.send(ControlFrame::ServerHello(server_hello));
        session
    }

    /// Handles one frame from the client, which arrived at `now`. Frames after the session
    /// has closed are ignored.
    pub fn handle_frame(&mut self, frame: Frame, now: Timestamp) {
        match (self.state, frame) {
            (State::Closed, _) => {}
            (State::AwaitingHello, Frame::Control(ControlFrame::Hello(hello))) => {
                self.handle_hello(hello);
            }
            (State::AwaitingHello, _) => {
                self.close_with_protocol_error("the client's first frame must be a hello");
            }
            (State::Open(principal), Frame::Control(ControlFrame::Request(request))) => {
                self.answer_request(principal, request, now);
            }
            (State::Open(_), _) => {
                self.close_with_protocol_error(
                    "after the handshake, the client may only send requests",
                );
            }
        }
    }

    /// The next thing Steady core must do, or `None` until the session is fed more input.
    pub fn poll_output(&mut self) -> Option<Output> {
        self.outputs.pop_front()
    }

    /// Whether the handshake has succeeded and the connection hasn't closed since.
    pub fn is_open(&self) -> bool {
        matches!(self.state, State::Open(_))
    }

    fn handle_hello(&mut self, hello: Hello) {
        if hello.protocol_major != PROTOCOL_MAJOR {
            return self.reject(RejectReason::MajorMismatch);
        }
        // While the major is 0, the builds must match exactly.
        if hello.build != self.config.build {
            if self.config.listener == Listener::Local
                && self.steady.local_build_mismatch(&hello.build) == BuildMismatchDecision::ReExec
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
                self.state = State::Open(Principal::Local);
                self.send(ControlFrame::Welcome {});
            }
            (Auth::Local, Listener::WebSocket) => self.reject(RejectReason::LocalAuthNotAllowed),
            (Auth::Unsupported, _) => self.reject(RejectReason::AuthFailed),
        }
    }

    fn answer_request(&mut self, principal: Principal, request: Request, now: Timestamp) {
        let Request {
            id,
            client_request_id,
            body,
        } = request;
        let outcome = match body {
            RequestBody::Ping => Outcome::Result(ResponseBody::Pong),
            RequestBody::Unsupported => request_error(
                ErrorCode::UnknownRequest,
                "this build doesn't know the request type",
            ),
            #[cfg_attr(
                not(feature = "test-support"),
                expect(
                    unreachable_patterns,
                    reason = "ping is the only request yet, until a feature spec adds one"
                )
            )]
            body => self.dedupe_or_hand_over(principal, client_request_id, body, now),
        };
        self.send(ControlFrame::Response(Response { id, outcome }));
    }

    /// Hands a request to Steady core, unless it mutates and must be refused or deduped.
    fn dedupe_or_hand_over(
        &mut self,
        principal: Principal,
        client_request_id: Option<UuidV7>,
        body: RequestBody,
        now: Timestamp,
    ) -> Outcome {
        if !body.mutates() {
            return self.steady.handle_request(principal, body, None, now);
        }
        let Some(client_request_id) = client_request_id else {
            return request_error(
                ErrorCode::MissingClientRequestId,
                "a mutating request must carry a client_request_id",
            );
        };
        let key = DedupeKey {
            principal,
            client_request_id,
        };
        match self.steady.recorded_response(&key) {
            Some(recorded) if within_dedupe_window(recorded.recorded_at, now) => recorded.outcome,
            _ => self.steady.handle_request(principal, body, Some(key), now),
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

fn request_error(code: ErrorCode, message: &str) -> Outcome {
    Outcome::Error(RequestError {
        code,
        message: message.to_owned(),
    })
}

/// Whether a response recorded at `recorded_at` still answers a repeat at `now`. A
/// response recorded in the future, after the clock stepped back, still does.
fn within_dedupe_window(recorded_at: Timestamp, now: Timestamp) -> bool {
    let age = i128::from(now.unix_millis()) - i128::from(recorded_at.unix_millis());
    age < DEDUPE_WINDOW.as_millis() as i128
}
