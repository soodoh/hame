use std::process::Command;

#[test]
fn prints_its_version() {
    let output = Command::new(env!("CARGO_BIN_EXE_steady"))
        .arg("--version")
        .output()
        .expect("run steady");
    assert!(output.status.success());
    assert_eq!(
        String::from_utf8(output.stdout).unwrap(),
        format!("steady {}\n", env!("CARGO_PKG_VERSION"))
    );
}
