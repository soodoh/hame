//! Golden JSON for the handshake's control frames: `server_hello`, `hello`, `welcome` and
//! `rejected`.

use serde_json::{Value, json};
use stead_protocol::handshake::{
    Auth, Build, ClientKind, Hello, RejectReason, ServerHello, Upgrade,
};
use stead_protocol::{ControlFrame, Nonce};

/// Asserts that `frame` is exactly `golden` on the wire, both ways.
fn assert_golden(frame: ControlFrame, golden: Value) {
    assert_eq!(serde_json::to_value(&frame).unwrap(), golden);
    assert_eq!(
        serde_json::from_value::<ControlFrame>(golden).unwrap(),
        frame
    );
}

fn build(version: &str, git_sha: &str) -> Build {
    Build {
        version: version.to_owned(),
        git_sha: git_sha.to_owned(),
    }
}

const SHA: &str = "64e27120f2dfc4734c4b01a32f7f2ed8be3ed9be";

#[test]
fn server_hello_carries_the_major_build_environment_id_capabilities_and_nonce() {
    let nonce: Vec<u8> = (0..32).collect();
    assert_golden(
        ControlFrame::ServerHello(ServerHello {
            protocol_major: 0,
            build: build("0.1.0", SHA),
            environment_id: "01ARZ3NDEKTSV4RRFFQ69G5FAV".parse().unwrap(),
            capabilities: ["a".to_owned(), "b".to_owned()].into(),
            nonce: Nonce::from_bytes(nonce.try_into().unwrap()),
        }),
        json!({
            "type": "server_hello",
            "protocol_major": 0,
            "build": { "version": "0.1.0", "git_sha": SHA },
            "environment_id": "01ARZ3NDEKTSV4RRFFQ69G5FAV",
            "capabilities": ["a", "b"],
            "nonce": "000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f",
        }),
    );
}

#[test]
fn hello_carries_the_major_build_capabilities_client_kind_and_auth() {
    for (client_kind, name) in [
        (ClientKind::Stead, "stead"),
        (ClientKind::Web, "web"),
        (ClientKind::Other, "other"),
    ] {
        assert_golden(
            ControlFrame::Hello(Hello {
                protocol_major: 0,
                build: build("0.1.0", SHA),
                capabilities: Default::default(),
                client_kind,
                auth: Auth::Local,
            }),
            json!({
                "type": "hello",
                "protocol_major": 0,
                "build": { "version": "0.1.0", "git_sha": SHA },
                "capabilities": [],
                "client_kind": name,
                "auth": { "type": "local" },
            }),
        );
    }
}

#[test]
fn an_auth_block_this_build_does_not_know_decodes_as_unsupported() {
    let hello = json!({
        "type": "hello",
        "protocol_major": 0,
        "build": { "version": "0.2.0", "git_sha": SHA },
        "capabilities": [],
        "client_kind": "stead",
        "auth": { "type": "device", "device_id": "01ARZ3NDEKTSV4RRFFQ69G5FAV" },
    });
    let ControlFrame::Hello(hello) = serde_json::from_value(hello).unwrap() else {
        panic!("not a hello");
    };
    assert_eq!(hello.auth, Auth::Unsupported);
}

#[test]
fn a_client_kind_this_build_does_not_know_decodes_as_other() {
    // A client of a newer build must still reach the version check, to be told about
    // the build mismatch.
    let hello = json!({
        "type": "hello",
        "protocol_major": 0,
        "build": { "version": "0.2.0", "git_sha": SHA },
        "capabilities": [],
        "client_kind": "desktop",
        "auth": { "type": "local" },
    });
    let ControlFrame::Hello(hello) = serde_json::from_value(hello).unwrap() else {
        panic!("not a hello");
    };
    assert_eq!(hello.client_kind, ClientKind::Other);
}

#[test]
fn welcome_is_just_its_type() {
    assert_golden(ControlFrame::Welcome {}, json!({ "type": "welcome" }));
}

#[test]
fn rejected_carries_its_reason() {
    for (upgrade, name) in [
        (Upgrade::Client, "client"),
        (Upgrade::Server, "server"),
        (Upgrade::Either, "either"),
    ] {
        assert_golden(
            ControlFrame::Rejected {
                reason: RejectReason::BuildMismatch {
                    server_build: build("0.1.0", SHA),
                    upgrade,
                },
            },
            json!({
                "type": "rejected",
                "reason": {
                    "type": "build_mismatch",
                    "server_build": { "version": "0.1.0", "git_sha": SHA },
                    "upgrade": name,
                },
            }),
        );
    }
    for (reason, name) in [
        (RejectReason::MajorMismatch, "major_mismatch"),
        (RejectReason::AuthFailed, "auth_failed"),
        (RejectReason::LocalAuthNotAllowed, "local_auth_not_allowed"),
    ] {
        assert_golden(
            ControlFrame::Rejected { reason },
            json!({ "type": "rejected", "reason": { "type": name } }),
        );
    }
}

#[test]
fn upgrade_names_the_side_with_the_older_version() {
    let server = build("0.2.0", SHA);
    let cases = [
        ("0.1.9", Upgrade::Client),
        ("0.10.0", Upgrade::Server),
        ("1.0.0", Upgrade::Server),
        ("0.2.0-next.1", Upgrade::Client),
        ("0.2.1-next.1", Upgrade::Server),
        // The same version from another commit: nothing says which is newer.
        ("0.2.0", Upgrade::Either),
        ("not-a-version", Upgrade::Either),
    ];
    for (client_version, upgrade) in cases {
        let client = build(client_version, "0000000000000000000000000000000000000000");
        assert_eq!(
            Upgrade::between(&client, &server),
            upgrade,
            "{client_version}"
        );
    }
}

#[test]
fn prereleases_are_ordered_by_semver_precedence() {
    // The example from semver 2.0.0, item 11, in ascending order.
    let ascending = [
        "1.0.0-alpha",
        "1.0.0-alpha.1",
        "1.0.0-alpha.beta",
        "1.0.0-beta",
        "1.0.0-beta.2",
        "1.0.0-beta.11",
        "1.0.0-rc.1",
        "1.0.0",
    ];
    for pair in ascending.windows(2) {
        let (older, newer) = (build(pair[0], SHA), build(pair[1], SHA));
        assert_eq!(
            Upgrade::between(&older, &newer),
            Upgrade::Client,
            "{pair:?}"
        );
        assert_eq!(
            Upgrade::between(&newer, &older),
            Upgrade::Server,
            "{pair:?}"
        );
    }
}
