use std::process::Command;

#[test]
fn prints_its_version() {
    let output = Command::new(env!("CARGO_BIN_EXE_stead"))
        .arg("--version")
        .output()
        .expect("run stead");
    assert!(output.status.success());
    assert_eq!(
        String::from_utf8(output.stdout).unwrap(),
        format!("stead {}\n", env!("CARGO_PKG_VERSION"))
    );
}
