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

fn write_duplicate_heading_repo(root: &std::path::Path) {
    fs::create_dir_all(root.join("docs")).unwrap();
    fs::create_dir_all(root.join("src")).unwrap();
    fs::write(root.join("docs/a.md"), "### REQ-X_1: first\n").unwrap();
    fs::write(root.join("docs/b.md"), "intro\n\n### REQ-X_1: second\n").unwrap();
    fs::write(root.join("src/lib.rs"), "// implements REQ-X_2\nfn x(){}\n").unwrap();
}

// verifies REQ-017
#[test]
fn heading_defined_in_two_files_is_a_dup_def_and_check_still_runs() {
    let tmp = tempdir().unwrap();
    write_duplicate_heading_repo(tmp.path());
    let out = Command::cargo_bin("trace").unwrap()
        .args(["check", "--quiet"])
        .current_dir(tmp.path())
        .output().unwrap();
    let s = String::from_utf8_lossy(&out.stdout);
    assert_eq!(out.status.code(), Some(1), "stdout = {s}\nstderr = {}", String::from_utf8_lossy(&out.stderr));
    assert!(s.contains(
        "  [error] DUP_DEF -- duplicate definition of REQ-X_1; also defined at docs/b.md:3 (docs/a.md:1)\n"),
        "stdout = {s}");
    assert!(s.contains("  [error] DANGLING_REF -- reference to undefined REQ-X_2 (src/lib.rs:1)\n"),
        "stdout = {s}");
}

#[test]
fn removing_one_definition_clears_dup_def_on_next_check() {
    let tmp = tempdir().unwrap();
    write_duplicate_heading_repo(tmp.path());
    Command::cargo_bin("trace").unwrap()
        .args(["check"])
        .current_dir(tmp.path())
        .assert()
        .stdout(contains("DUP_DEF"));
    fs::write(tmp.path().join("docs/b.md"), "intro\n").unwrap();
    let out = Command::cargo_bin("trace").unwrap()
        .args(["check"])
        .current_dir(tmp.path())
        .output().unwrap();
    let s = String::from_utf8_lossy(&out.stdout);
    assert!(!s.contains("DUP_DEF"), "stdout = {s}");
    assert!(s.contains("DANGLING_REF"), "stdout = {s}");
}

// verifies REQ-031
#[test]
fn hyphenated_ids_resolve_end_to_end_when_enabled() {
    let tmp = tempdir().unwrap();
    let root = tmp.path();
    fs::create_dir_all(root.join("docs")).unwrap();
    fs::create_dir_all(root.join("src")).unwrap();
    fs::create_dir_all(root.join("tests")).unwrap();
    fs::write(root.join("trace.toml"), "[ids]\nhyphenated_tail = true\n").unwrap();
    fs::write(root.join("docs/MAP.md"),
        "## REQ-app-MAP-260: Map\n\n### REQ-app-MAP-260-11: Sub rule\n").unwrap();
    fs::write(root.join("src/map.ts"), "// implements REQ-app-MAP-260-11\nexport const m = 1;\n").unwrap();
    fs::write(root.join("tests/map.test.ts"), "// verifies REQ-app-MAP-260-11\ntest('m', () => {});\n").unwrap();
    Command::cargo_bin("trace").unwrap()
        .args(["check", "--quiet"])
        .current_dir(root)
        .assert()
        .success()
        .stdout("issues: (none)\n");
    Command::cargo_bin("trace").unwrap()
        .args(["show", "REQ-app-MAP-260-11", "--quiet"])
        .current_dir(root)
        .assert()
        .success()
        .stdout(contains("  implements <- code:src/map.ts:2 src/map.ts:1\n"))
        .stdout(contains("  verifies <- test:tests/map.test.ts:2 tests/map.test.ts:1\n"));
}
