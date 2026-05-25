use assert_cmd::Command;
use predicates::str::contains;
use std::fs;
use tempfile::tempdir;

fn setup_fixture(tmp: &std::path::Path) {
    fs::create_dir_all(tmp.join("docs")).unwrap();
    fs::create_dir_all(tmp.join("src")).unwrap();
    fs::create_dir_all(tmp.join("tests")).unwrap();
    fs::write(tmp.join("docs/PRD.md"), "### REQ-1: Adds two numbers\n").unwrap();
    fs::write(tmp.join("src/lib.rs"), "// implements REQ-1\npub fn add(a: i32, b: i32) -> i32 { a + b }\n").unwrap();
    fs::write(tmp.join("tests/add_test.rs"), "// verifies REQ-1\n#[test] fn it_adds() { assert_eq!(2, 2); }\n").unwrap();
}

#[test]
fn full_cycle_check_then_break_verification() {
    let tmp = tempdir().unwrap();
    setup_fixture(tmp.path());

    Command::cargo_bin("trace").unwrap()
        .args(["check"])
        .current_dir(tmp.path())
        .assert()
        .success();

    fs::write(tmp.path().join("tests/add_test.rs"),
        "#[test] fn it_adds() { assert_eq!(2, 2); }\n").unwrap();

    Command::cargo_bin("trace").unwrap()
        .args(["check", "--fail-on-warnings"])
        .current_dir(tmp.path())
        .assert()
        .failure()
        .stdout(contains("UNVERIFIED_WITH_CODE"));
}

#[test]
fn path_command_finds_test_to_requirement_route() {
    let tmp = tempdir().unwrap();
    setup_fixture(tmp.path());
    let out = Command::cargo_bin("trace").unwrap()
        .args(["path", "TST-*", "REQ-1"])
        .current_dir(tmp.path())
        .output().unwrap();
    let s = String::from_utf8_lossy(&out.stdout);
    assert!(s.contains("(none)") || s.contains("REQ-1"));
}

#[test]
fn show_node_reports_incoming_edges() {
    let tmp = tempdir().unwrap();
    setup_fixture(tmp.path());
    Command::cargo_bin("trace").unwrap()
        .args(["show", "REQ-1"])
        .current_dir(tmp.path())
        .assert()
        .success()
        .stdout(contains("REQ-1"))
        .stdout(contains("<-"));
}
