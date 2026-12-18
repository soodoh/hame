//! Golden JSON for the request envelope: `request` and `response`, with a result or a typed
//! error.

use serde_json::{Value, json};
use stead_protocol::ControlFrame;
use stead_protocol::request::{
    ErrorCode, Outcome, Request, RequestBody, RequestError, Response, ResponseBody,
};

/// Asserts that `frame` is exactly `golden` on the wire, both ways.
fn assert_golden(frame: ControlFrame, golden: Value) {
    assert_eq!(serde_json::to_value(&frame).unwrap(), golden);
    assert_eq!(
        serde_json::from_value::<ControlFrame>(golden).unwrap(),
        frame
    );
}

const CLIENT_REQUEST_ID: &str = "017f22e2-79b0-7cc3-98c4-dc0c0c07398f";

#[test]
fn a_request_carries_its_connection_scoped_id_and_body() {
    assert_golden(
        ControlFrame::Request(Request {
            id: 7,
            client_request_id: None,
            body: RequestBody::Ping,
        }),
        json!({ "type": "request", "id": 7, "body": { "type": "ping" } }),
    );
}

#[test]
fn a_mutating_request_also_carries_its_client_request_id() {
    assert_golden(
        ControlFrame::Request(Request {
            id: 8,
            client_request_id: Some(CLIENT_REQUEST_ID.parse().unwrap()),
            body: RequestBody::TestIncrement,
        }),
        json!({
            "type": "request",
            "id": 8,
            "client_request_id": CLIENT_REQUEST_ID,
            "body": { "type": "test_increment" },
        }),
    );
}

#[test]
fn a_request_body_this_build_does_not_know_decodes_as_unsupported() {
    let frame: ControlFrame = serde_json::from_value(json!({
        "type": "request",
        "id": 1,
        "body": { "type": "future_request", "detail": 3 },
    }))
    .unwrap();
    assert_eq!(
        frame,
        ControlFrame::Request(Request {
            id: 1,
            client_request_id: None,
            body: RequestBody::Unsupported,
        })
    );
}

#[test]
fn each_request_body_declares_whether_it_mutates() {
    assert!(!RequestBody::Ping.mutates());
    assert!(!RequestBody::Unsupported.mutates());
    assert!(RequestBody::TestIncrement.mutates());
}

#[test]
fn a_response_carries_the_request_id_and_a_result() {
    assert_golden(
        ControlFrame::Response(Response {
            id: 7,
            outcome: Outcome::Result(ResponseBody::Pong),
        }),
        json!({ "type": "response", "id": 7, "result": { "type": "pong" } }),
    );
    assert_golden(
        ControlFrame::Response(Response {
            id: 8,
            outcome: Outcome::Result(ResponseBody::TestIncremented { count: 2 }),
        }),
        json!({
            "type": "response",
            "id": 8,
            "result": { "type": "test_incremented", "count": 2 },
        }),
    );
}

#[test]
fn a_response_carries_the_request_id_and_a_typed_error() {
    for (code, name) in [
        (
            ErrorCode::MissingClientRequestId,
            "missing_client_request_id",
        ),
        (ErrorCode::UnknownRequest, "unknown_request"),
    ] {
        assert_golden(
            ControlFrame::Response(Response {
                id: 9,
                outcome: Outcome::Error(RequestError {
                    code,
                    message: "why".to_owned(),
                }),
            }),
            json!({
                "type": "response",
                "id": 9,
                "error": { "code": name, "message": "why" },
            }),
        );
    }
}
