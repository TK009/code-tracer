use std::fs;
use tempfile::tempdir;
use trace::config::Config;
use trace::walk::walk;

#[test]
fn finds_markdown_and_rust_skips_target() {
    let tmp = tempdir().unwrap();
    fs::create_dir_all(tmp.path().join("src")).unwrap();
    fs::create_dir_all(tmp.path().join("target/debug")).unwrap();
    fs::write(tmp.path().join("src/lib.rs"), "fn x(){}").unwrap();
    fs::write(tmp.path().join("README.md"), "# x").unwrap();
    fs::write(tmp.path().join("target/debug/x"), "binary").unwrap();
    let cfg = Config::default();
    let files = walk(tmp.path(), &cfg).unwrap();
    let names: Vec<String> = files.iter().map(|p| p.to_string_lossy().to_string()).collect();
    assert!(names.contains(&"src/lib.rs".to_string()));
    assert!(names.contains(&"README.md".to_string()));
    assert!(!names.iter().any(|n| n.starts_with("target/")));
}

#[test]
fn respects_gitignore() {
    let tmp = tempdir().unwrap();
    fs::write(tmp.path().join(".gitignore"), "secret.txt\n").unwrap();
    fs::write(tmp.path().join("secret.txt"), "shh").unwrap();
    fs::write(tmp.path().join("ok.md"), "# ok").unwrap();
    let cfg = Config::default();
    let files = walk(tmp.path(), &cfg).unwrap();
    let names: Vec<String> = files.iter().map(|p| p.to_string_lossy().to_string()).collect();
    assert!(names.contains(&"ok.md".to_string()));
    assert!(!names.contains(&"secret.txt".to_string()));
}
