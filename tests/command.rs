//! The command as a user sees it.

use std::path::PathBuf;
use std::process::{Command, Output};

fn bellwise(arguments: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_bellwise")).args(arguments).output().unwrap()
}

fn data(name: &str) -> String {
    format!("{}/tests/data/{name}", env!("CARGO_MANIFEST_DIR"))
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8(bytes.to_vec()).unwrap()
}

fn result_path(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!("bellwise-{}-{name}", std::process::id()))
}

#[test]
fn solves_and_checks_an_archive() {
    let path = result_path("a.xml");
    let result = path.to_str().unwrap();
    let output = bellwise(&["solve", &data("school.xml"), "-o", result, "-s", "2", "-t", "2"]);
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    assert!(text(&output.stdout).starts_with("Every mandatory rule is met."));
    let check = bellwise(&["check", result]);
    assert_eq!(check.status.code(), Some(0));
    assert!(text(&check.stdout).starts_with("Timetable 1. Every mandatory rule is met."));
    std::fs::remove_file(path).unwrap();
}

#[test]
fn prints_json() {
    let path = result_path("b.fet");
    let output = bellwise(&["solve", &data("school.fet"), "-o", path.to_str().unwrap(), "-s", "2", "--json"]);
    let json = text(&output.stdout);
    assert!(json.contains("\"valid\": true") && json.contains("\"event\": \"32\""), "{json}");
    std::fs::remove_file(path).unwrap();
}

#[test]
fn describes_a_school() {
    let output = bellwise(&["info", &data("school.fet")]);
    let text = text(&output.stdout);
    assert!(text.contains("Small school (FET)") && text.contains("20 times"), "{text}");
}

#[test]
fn fails_with_a_message() {
    for arguments in [
        &["solve"][..],
        &["solve", "missing.fet"],
        &["solve", "a", "b"],
        &["solve", "a", "--seconds", "0"],
        &["fly"],
        &["check", &data("school.fet")],
    ] {
        let output = bellwise(arguments);
        assert_eq!(output.status.code(), Some(2), "{arguments:?}");
        assert!(text(&output.stderr).starts_with("bellwise: "));
    }
}
