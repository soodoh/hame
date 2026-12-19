//! The client session core, where the conformance fixtures can't reach: an owner that
//! reconnects before draining every output.

use stead_protocol::client::{ClientConfig, ClientSession, Output};
use stead_protocol::codec::Frame;
use stead_protocol::handshake::{Build, Capabilities, ClientKind, PROTOCOL_MAJOR, ServerHello};
use stead_protocol::request::RequestBody;
use stead_protocol::{ControlFrame, Nonce};

fn build() -> Build {
    Build {
        version: "0.1.0".to_owned(),
        git_sha: "64e27120f2dfc4734c4b01a32f7f2ed8be3ed9be".to_owned(),
    }
}

fn server_hello() -> Frame {
    Frame::Control(ControlFrame::ServerHello(ServerHello {
        protocol_major: PROTOCOL_MAJOR,
        build: build(),
        environment_id: "01ARZ3NDEKTSV4RRFFQ69G5FAV".parse().unwrap(),
        capabilities: Capabilities::new(),
        nonce: Nonce::from_bytes([0; Nonce::LEN]),
    }))
}

fn drain(session: &mut ClientSession) -> Vec<Output> {
    std::iter::from_fn(|| session.poll_output()).collect()
}

#[test]
fn a_request_queued_when_the_connection_drops_waits_for_the_next_handshake() {
    let mut session = ClientSession::new(ClientConfig::local(build(), ClientKind::Stead));
    session.connected();
    session.handle_frame(server_hello());
    session.handle_frame(Frame::Control(ControlFrame::Welcome {}));
    drain(&mut session);

    // The request's frame is queued, but the owner reconnects before sending it.
    session.request(RequestBody::Ping, None);
    session.disconnected();
    session.connected();
    let before_the_handshake: Vec<Output> = drain(&mut session)
        .into_iter()
        .filter(|output| !matches!(output, Output::Event(_)))
        .collect();
    assert_eq!(before_the_handshake, []);

    session.handle_frame(server_hello());
    let outputs = drain(&mut session);
    assert!(
        matches!(
            outputs.as_slice(),
            [Output::Send(Frame::Control(ControlFrame::Hello(_)))]
        ),
        "{outputs:?}"
    );
}
