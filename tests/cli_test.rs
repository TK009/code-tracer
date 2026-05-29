use assert_cmd::Command;
use predicates::str::contains;
use std::fs;
use tempfile::tempdir;

// verifies REQ-026
#[test]
fn bare_trace_in_empty_repo_shows_onboarding() {
    let tmp = tempdir().unwrap();
    Command::cargo_bin("trace").unwrap()
        .current_dir(tmp.path())
        .assert()
        .success()
        .stdout(contains("trace: no nodes found yet"));
}

#[test]
fn init_writes_starter_toml() {
    let tmp = tempdir().unwrap();
    Command::cargo_bin("trace").unwrap()
        .arg("init")
        .current_dir(tmp.path())
        .assert()
        .success();
    assert!(tmp.path().join("trace.toml").exists());
}

#[test]
fn check_passes_on_clean_repo() {
    let tmp = tempdir().unwrap();
    fs::create_dir_all(tmp.path().join("docs")).unwrap();
    fs::write(tmp.path().join("docs/r.md"), "### REQ-1: Hello\n").unwrap();
    fs::create_dir_all(tmp.path().join("src")).unwrap();
    fs::write(tmp.path().join("src/lib.rs"), "// implements REQ-1\nfn x(){}\n").unwrap();
    fs::create_dir_all(tmp.path().join("tests")).unwrap();
    fs::write(tmp.path().join("tests/a.rs"), "// REQ-1\nfn t(){}\n").unwrap();
    Command::cargo_bin("trace").unwrap()
        .args(["check"])
        .current_dir(tmp.path())
        .assert()
        .success();
}

// verifies REQ-016
#[test]
fn check_fails_on_dangling_ref() {
    let tmp = tempdir().unwrap();
    fs::create_dir_all(tmp.path().join("src")).unwrap();
    fs::write(tmp.path().join("src/lib.rs"), "// implements REQ-999\nfn x(){}\n").unwrap();
    Command::cargo_bin("trace").unwrap()
        .args(["check"])
        .current_dir(tmp.path())
        .assert()
        .failure()
        .stdout(contains("DANGLING_REF"));
}

#[test]
fn fail_on_warnings_promotes_unverified_with_code() {
    let tmp = tempdir().unwrap();
    fs::create_dir_all(tmp.path().join("docs")).unwrap();
    fs::write(tmp.path().join("docs/r.md"), "### REQ-1: Hello\n").unwrap();
    fs::create_dir_all(tmp.path().join("src")).unwrap();
    fs::write(tmp.path().join("src/lib.rs"), "// implements REQ-1\nfn x(){}\n").unwrap();
    Command::cargo_bin("trace").unwrap()
        .args(["check", "--fail-on-warnings"])
        .current_dir(tmp.path())
        .assert()
        .failure();
}

// verifies REQ-025
#[test]
fn export_json_emits_graph() {
    let tmp = tempdir().unwrap();
    fs::write(tmp.path().join("r.md"), "### REQ-1: t\n").unwrap();
    let out = Command::cargo_bin("trace").unwrap()
        .args(["export", "--kind", "json"])
        .current_dir(tmp.path())
        .output().unwrap();
    let s = String::from_utf8_lossy(&out.stdout);
    let v: serde_json::Value = serde_json::from_str(&s).expect("valid json");
    assert!(v.get("nodes").is_some());
}

#[test]
fn bare_trace_does_not_scan_or_create_cache() {
    let tmp = tempdir().unwrap();
    fs::write(tmp.path().join("r.md"), "### REQ-1: t\n").unwrap();
    Command::cargo_bin("trace").unwrap()
        .current_dir(tmp.path())
        .assert()
        .success();
    assert!(!tmp.path().join(".trace").exists(),
        "bare trace must not write the cache (user story 20)");
}

#[test]
fn bad_config_renders_as_issue() {
    let tmp = tempdir().unwrap();
    fs::write(tmp.path().join("trace.toml"), "this = not = valid\n").unwrap();
    let out = Command::cargo_bin("trace").unwrap()
        .args(["check"])
        .current_dir(tmp.path())
        .output().unwrap();
    let s = String::from_utf8_lossy(&out.stdout);
    assert!(s.contains("BAD_CONFIG"), "stdout = {s}");
}
