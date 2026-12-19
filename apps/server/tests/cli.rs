use std::process::Command;

fn polvo_bin() -> &'static str {
    env!("CARGO_BIN_EXE_polvo")
}

#[test]
fn help_describes_live_default_and_optional_serve() {
    let output = Command::new(polvo_bin())
        .arg("--help")
        .output()
        .expect("run polvo --help");
    assert!(output.status.success(), "polvo --help failed");
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains("live"),
        "help should mention the live runtime:\n{stdout}"
    );
    assert!(
        stdout.contains("[default: live]") || stdout.contains("default: live"),
        "help should show live as the default runtime:\n{stdout}"
    );
}

#[test]
fn rejects_unknown_runtime() {
    let output = Command::new(polvo_bin())
        .args(["--runtime", "mock"])
        .output()
        .expect("run polvo --runtime mock");
    assert!(!output.status.success());
}
