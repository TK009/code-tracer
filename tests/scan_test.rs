use std::fs;
use tempfile::tempdir;
use trace::config::Config;
use trace::scan::scan;
use trace::store::Store;

#[test]
fn scan_materializes_nodes_from_markdown() {
    let tmp = tempdir().unwrap();
    fs::create_dir_all(tmp.path().join("docs")).unwrap();
    fs::write(tmp.path().join("docs/PRD.md"), "### REQ-1: Hello\n").unwrap();
    let mut s = Store::open_in_memory().unwrap();
    let cfg = Config::default();
    let stats = scan(tmp.path(), &mut s, &cfg).unwrap();
    assert!(stats.scanned >= 1);
    assert_eq!(s.all_nodes().unwrap().len(), 1);
}

#[test]
fn rescan_unchanged_file_is_idempotent() {
    let tmp = tempdir().unwrap();
    fs::write(tmp.path().join("a.md"), "### REQ-1: t\n").unwrap();
    let mut s = Store::open_in_memory().unwrap();
    let cfg = Config::default();
    scan(tmp.path(), &mut s, &cfg).unwrap();
    let stats = scan(tmp.path(), &mut s, &cfg).unwrap();
    assert_eq!(stats.changed, 0, "second scan should detect no changes");
    assert_eq!(s.all_nodes().unwrap().len(), 1);
}

#[test]
fn deleted_file_drops_its_contributions() {
    let tmp = tempdir().unwrap();
    let p = tmp.path().join("a.md");
    fs::write(&p, "### REQ-1: t\n").unwrap();
    let mut s = Store::open_in_memory().unwrap();
    let cfg = Config::default();
    scan(tmp.path(), &mut s, &cfg).unwrap();
    fs::remove_file(&p).unwrap();
    let stats = scan(tmp.path(), &mut s, &cfg).unwrap();
    assert_eq!(stats.deleted, 1);
    assert_eq!(s.all_nodes().unwrap().len(), 0);
}

#[test]
fn code_ref_by_name_resolves_to_concrete_line() {
    let tmp = tempdir().unwrap();
    fs::create_dir_all(tmp.path().join("src")).unwrap();
    fs::write(tmp.path().join("src/lib.rs"),
        "// implements REQ-1\npub fn add(a: i32, b: i32) -> i32 { a + b }\n").unwrap();
    fs::create_dir_all(tmp.path().join("docs")).unwrap();
    fs::write(tmp.path().join("docs/r.md"),
        "### REQ-1: t\n\nNotes: depends_on code:src/lib.rs:add\n").unwrap();
    let mut s = Store::open_in_memory().unwrap();
    let cfg = Config::default();
    scan(tmp.path(), &mut s, &cfg).unwrap();
    let edges = s.all_edges().unwrap();
    let resolved: Vec<_> = edges.iter()
        .filter(|e| e.verb == "depends_on" && e.dst_node == "code:src/lib.rs:2")
        .collect();
    assert_eq!(resolved.len(), 1, "edges = {:?}", edges);
}

#[test]
fn ambiguous_code_ref_emits_ambig_code_ref_issue() {
    let tmp = tempdir().unwrap();
    fs::create_dir_all(tmp.path().join("src")).unwrap();
    fs::write(tmp.path().join("src/lib.rs"),
        "// implements REQ-1\nfn foo() { 1 }\n// implements REQ-1\nfn use_foo() { foo() }\n").unwrap();
    fs::create_dir_all(tmp.path().join("docs")).unwrap();
    fs::write(tmp.path().join("docs/r.md"),
        "### REQ-1: t\n\nNotes: depends_on code:src/lib.rs:foo\n").unwrap();
    let mut s = Store::open_in_memory().unwrap();
    let cfg = Config::default();
    scan(tmp.path(), &mut s, &cfg).unwrap();
    let issues = s.all_issues().unwrap();
    assert!(issues.iter().any(|i| i.code == "AMBIG_CODE_REF"), "issues = {:?}", issues);
}

#[test]
fn scan_in_git_repo_still_finds_initial_files() {
    let tmp = tempdir().unwrap();
    std::process::Command::new("git").args(["init"]).current_dir(tmp.path()).output().unwrap();
    std::process::Command::new("git").args(["config", "user.email", "t@t"]).current_dir(tmp.path()).output().unwrap();
    std::process::Command::new("git").args(["config", "user.name", "t"]).current_dir(tmp.path()).output().unwrap();
    fs::write(tmp.path().join("a.md"), "### REQ-1: t\n").unwrap();
    let mut s = Store::open_in_memory().unwrap();
    let cfg = Config::default();
    let stats = scan(tmp.path(), &mut s, &cfg).unwrap();
    assert!(stats.scanned >= 1);
    assert_eq!(s.all_nodes().unwrap().len(), 1);
}
