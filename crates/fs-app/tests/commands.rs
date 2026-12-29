use std::process::Command;

fn binary() -> Command {
    Command::new(env!("CARGO_BIN_EXE_flameshot-rs"))
}

#[test]
fn help_is_headless_and_explains_preview_scope() {
    let output = binary().arg("--help").output().unwrap();
    assert!(output.status.success());
    let text = String::from_utf8(output.stdout).unwrap();
    assert!(text.contains("synthetic editor preview"));
    assert!(text.contains("CLI parity is not yet implemented"));
    assert!(output.stderr.is_empty());
}

#[test]
fn invalid_invocation_has_nonzero_status() {
    let output = binary().arg("unsupported-command").output().unwrap();
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
    assert!(String::from_utf8(output.stderr).unwrap().contains("error:"));
}

#[test]
fn invalid_capture_options_fail_before_requesting_capture() {
    for arguments in [
        vec!["gui", "--monitor", "-1"],
        vec!["gui", "--monitor"],
        vec!["gui", "--config"],
    ] {
        let output = binary().args(arguments).output().unwrap();
        assert_eq!(output.status.code(), Some(1));
        let error = String::from_utf8(output.stderr).unwrap();
        assert!(!error.contains("Screen Recording"));
        assert!(error.contains("error:"));
    }
}

#[test]
fn checking_a_missing_file_fails_without_creating_it() {
    let path = std::env::temp_dir().join(format!(
        "flameshot-rs-missing-config-{}-{}.ini",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let output = binary()
        .args(["config", "--check"])
        .arg(&path)
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
    assert!(!path.exists());
}

#[test]
fn configuration_validation_is_read_only_on_success_and_failure() {
    let path = std::env::temp_dir().join(format!(
        "flameshot-rs-validation-{}-{}.ini",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    for (text, expected_status) in [
        ("[General]\ndrawThickness=5\n", 0),
        ("[General]\ndrawThickness=invalid\n", 1),
    ] {
        std::fs::write(&path, text).unwrap();
        let output = binary()
            .args(["config", "--check"])
            .arg(&path)
            .output()
            .unwrap();
        let after = std::fs::read_to_string(&path).unwrap();
        std::fs::remove_file(&path).unwrap();
        assert_eq!(output.status.code(), Some(expected_status));
        assert_eq!(after, text);
    }
}
