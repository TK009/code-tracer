use std::fs;
use tempfile::tempdir;
use trace::fingerprint::{decide, full, Decision};
use trace::store::FileFingerprint;

#[test]
fn full_returns_stable_hash() {
    let tmp = tempdir().unwrap();
    let p = tmp.path().join("x");
    fs::write(&p, b"hello").unwrap();
    let a = full(&p, "x").unwrap();
    let b = full(&p, "x").unwrap();
    assert_eq!(a.hash, b.hash);
    assert_eq!(a.size, 5);
}

// verifies REQ-013
#[test]
fn decide_unchanged_when_prior_matches() {
    let f = FileFingerprint { path: "x".into(), size: 5, mtime: 100, hash: "h".into() };
    assert_eq!(decide(Some(&f), f.clone()), Decision::Unchanged);
}

#[test]
fn decide_changed_when_hash_differs() {
    let prior = FileFingerprint { path: "x".into(), size: 5, mtime: 100, hash: "h1".into() };
    let cur = FileFingerprint { path: "x".into(), size: 5, mtime: 100, hash: "h2".into() };
    assert!(matches!(decide(Some(&prior), cur), Decision::Changed(_)));
}

#[test]
fn decide_changed_when_no_prior() {
    let cur = FileFingerprint { path: "x".into(), size: 5, mtime: 100, hash: "h2".into() };
    assert!(matches!(decide(None, cur), Decision::Changed(_)));
}
