use std::process::Command;

#[test]
fn prints_its_version() {
    let output = Command::new(env!("CARGO_BIN_EXE_stead-fake-harness"))
        .arg("--version")
        .output()
        .expect("run stead-fake-harness");
    assert!(output.status.success());
    assert_eq!(
        String::from_utf8(output.stdout).unwrap(),
        format!("stead-fake-harness {}\n", env!("CARGO_PKG_VERSION"))
    );
}
