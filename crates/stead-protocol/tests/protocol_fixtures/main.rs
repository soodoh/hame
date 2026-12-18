//! The conformance fixtures in `fixtures/protocol/`, played against the server session.
//!
//! [`script`] describes the format. The client mode, which plays the same scripts in mirror
//! image against the client, comes with the client session (#107).

mod script;
mod server;

use std::fs;
use std::path::{Path, PathBuf};

fn fixtures_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/protocol")
}

/// Every `.jsonl` file under `dir`, recursively, in a stable order.
fn scripts_under(dir: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    for entry in fs::read_dir(dir).unwrap_or_else(|err| panic!("{}: {err}", dir.display())) {
        let path = entry.unwrap().path();
        if path.is_dir() {
            found.extend(scripts_under(&path));
        } else if path
            .extension()
            .is_some_and(|extension| extension == "jsonl")
        {
            found.push(path);
        }
    }
    found.sort();
    found
}

fn play_against_the_server(text: &str) -> Result<(), String> {
    server::run(&script::parse(text)?)
}

#[test]
fn every_fixture_passes_against_the_server_session() {
    let dir = fixtures_dir();
    let scripts = scripts_under(&dir);
    assert!(!scripts.is_empty(), "no scripts under {}", dir.display());
    let failures: Vec<String> = scripts
        .iter()
        .filter_map(|path| {
            let name = path.strip_prefix(&dir).unwrap().display();
            let text = fs::read_to_string(path).unwrap();
            play_against_the_server(&text)
                .err()
                .map(|err| format!("{name}: {err}"))
        })
        .collect();
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// The fixtures spec #92 requires, by area.
#[test]
fn the_required_fixtures_exist() {
    let required: &[(&str, &[&str])] = &[
        (
            "version",
            &[
                "match",
                "major_mismatch",
                "build_mismatch",
                "build_mismatch_re_exec",
            ],
        ),
        ("dedupe", &["resend_after_reconnect", "expires_after_24h"]),
    ];
    for (area, names) in required {
        for name in *names {
            let path = fixtures_dir().join(area).join(format!("{name}.jsonl"));
            assert!(path.is_file(), "{} is missing", path.display());
        }
    }
}

/// A script whose server step expects `welcome` from a session that will say `rejected`,
/// so the runner must report it.
const DIVERGING: &str = r#"
{"step":"setup","about":"a client of another major","server":{"environment_id":"01ARZ3NDEKTSV4RRFFQ69G5FAV","build":{"version":"0.1.0","git_sha":"64e27120f2dfc4734c4b01a32f7f2ed8be3ed9be"},"capabilities":[],"nonce":"000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f","listener":"local"}}
{"step":"server","frame":{"type":"server_hello","protocol_major":0,"build":{"version":"0.1.0","git_sha":"64e27120f2dfc4734c4b01a32f7f2ed8be3ed9be"},"environment_id":"01ARZ3NDEKTSV4RRFFQ69G5FAV","capabilities":[],"nonce":"000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f"}}
{"step":"client","frame":{"type":"hello","protocol_major":7,"build":{"version":"0.1.0","git_sha":"64e27120f2dfc4734c4b01a32f7f2ed8be3ed9be"},"capabilities":[],"client_kind":"stead","auth":{"type":"local"}}}
{"step":"server","frame":{"type":"welcome"}}
"#;

#[test]
fn the_runner_reports_a_frame_the_server_did_not_send() {
    let err = play_against_the_server(DIVERGING).unwrap_err();
    assert!(err.starts_with("line 4: expected Sent("), "{err}");
}

#[test]
fn the_runner_reports_a_server_frame_the_script_does_not_expect() {
    // Without its last step, the script leaves the rejection and the close unexpected.
    let truncated = DIVERGING.trim().rsplit_once('\n').unwrap().0;
    let err = play_against_the_server(truncated).unwrap_err();
    assert!(
        err.starts_with("after the last step, the server did Sent("),
        "{err}"
    );
}

#[test]
fn the_server_run_skips_client_events_and_actions() {
    let with_client_steps = DIVERGING.trim().rsplit_once('\n').unwrap().0.to_owned()
        + "\n"
        + r#"{"step":"client_event","event":{"type":"anything"}}"#
        + "\n"
        + r#"{"step":"action","action":{"type":"anything"}}"#;
    let err = play_against_the_server(&with_client_steps).unwrap_err();
    assert!(err.starts_with("after the last step"), "{err}");
}
