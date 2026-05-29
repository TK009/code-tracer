use trace::query::{orphans, paths, show, OrphansArgs};
use trace::store::{Edge, FileContribution, FileFingerprint, Node, Store};

fn fp(p: &str) -> FileFingerprint {
    FileFingerprint { path: p.into(), size: 1, mtime: 1, hash: "h".into() }
}

fn put(s: &mut Store, f: &str, ns: Vec<Node>, es: Vec<Edge>) {
    let fingerprint = fp(f);
    s.replace_file(FileContribution { fingerprint: &fingerprint, nodes: &ns, edges: &es, issues: &[] }).unwrap();
}

fn req(id: &str) -> Node {
    Node { id: id.into(), kind: "requirement".into(), title: Some("t".into()),
        line_content: None, def_file: "docs/PRD.md".into(), def_line: 1, heading_level: Some(3) }
}

fn code(id: &str, file: &str, line: i64) -> Node {
    Node { id: id.into(), kind: "code".into(), title: None,
        line_content: Some("fn x(){}".into()), def_file: file.into(),
        def_line: line, heading_level: None }
}

fn test(id: &str, file: &str, line: i64) -> Node {
    Node { id: id.into(), kind: "test".into(), title: None,
        line_content: Some("fn t(){}".into()), def_file: file.into(),
        def_line: line, heading_level: None }
}

fn edge(src: &str, dst: &str, verb: &str, file: &str, line: i64) -> Edge {
    Edge { src_node: src.into(), dst_node: dst.into(), verb: verb.into(), src_file: file.into(), src_line: line }
}

#[test]
fn show_returns_incoming_and_outgoing() {
    let mut s = Store::open_in_memory().unwrap();
    put(&mut s, "docs/PRD.md", vec![req("REQ-1"), req("REQ-2")],
        vec![edge("REQ-2", "REQ-1", "refines", "docs/PRD.md", 1)]);
    let r = show(&s, "REQ-1").unwrap().unwrap();
    assert_eq!(r.incoming.len(), 1);
    assert_eq!(r.outgoing.len(), 0);
}

// verifies REQ-019
#[test]
fn path_finds_simple_chain() {
    let mut s = Store::open_in_memory().unwrap();
    put(&mut s, "docs/PRD.md", vec![req("REQ-1")], vec![]);
    put(&mut s, "src/lib.rs", vec![code("code:src/lib.rs:2", "src/lib.rs", 2)],
        vec![edge("code:src/lib.rs:2", "REQ-1", "implements", "src/lib.rs", 1)]);
    put(&mut s, "tests/a.rs", vec![test("test:tests/a.rs:2", "tests/a.rs", 2)],
        vec![edge("test:tests/a.rs:2", "code:src/lib.rs:2", "verifies", "tests/a.rs", 1)]);
    let r = paths(&s, "test:tests/a.rs:2", "REQ-1", 8, Some(10)).unwrap();
    assert!(!r.paths.is_empty());
    assert_eq!(r.paths[0].last().unwrap(), "REQ-1");
}

#[test]
fn path_wildcard_destination() {
    let mut s = Store::open_in_memory().unwrap();
    put(&mut s, "docs/PRD.md", vec![req("REQ-1")], vec![]);
    put(&mut s, "tests/a.rs",
        vec![Node { id: "TST-1".into(), kind: "test".into(), title: Some("t".into()),
            line_content: None, def_file: "tests/a.rs".into(), def_line: 1, heading_level: Some(3) }],
        vec![edge("TST-1", "REQ-1", "verifies", "tests/a.rs", 1)]);
    let r = paths(&s, "REQ-1", "TST-*", 8, Some(10)).unwrap();
    assert!(!r.paths.is_empty());
}

// verifies REQ-018
#[test]
fn default_orphans_flags_unverified_requirement() {
    let mut s = Store::open_in_memory().unwrap();
    put(&mut s, "docs/PRD.md", vec![req("REQ-1")], vec![]);
    let r = orphans(&s, &OrphansArgs::default()).unwrap();
    assert!(r.orphans.iter().any(|n| n.id == "REQ-1"));
}

#[test]
fn default_orphans_clears_when_test_reaches_requirement() {
    let mut s = Store::open_in_memory().unwrap();
    put(&mut s, "docs/PRD.md", vec![req("REQ-1")], vec![]);
    put(&mut s, "tests/a.rs", vec![test("test:tests/a.rs:2", "tests/a.rs", 2)],
        vec![edge("test:tests/a.rs:2", "REQ-1", "verifies", "tests/a.rs", 1)]);
    let r = orphans(&s, &OrphansArgs::default()).unwrap();
    assert!(!r.orphans.iter().any(|n| n.id == "REQ-1"));
}

#[test]
fn path_dedupes_node_sequences_when_duplicate_edges_exist() {
    let mut s = Store::open_in_memory().unwrap();
    put(&mut s, "docs/PRD.md", vec![req("REQ-1")], vec![]);
    put(&mut s, "src/lib.rs", vec![code("code:src/lib.rs:2", "src/lib.rs", 2)],
        vec![
            edge("code:src/lib.rs:2", "REQ-1", "implements", "src/lib.rs", 1),
            edge("code:src/lib.rs:2", "REQ-1", "implements", "src/lib.rs", 5),
        ]);
    let r = paths(&s, "code:src/lib.rs:2", "REQ-1", 8, Some(10)).unwrap();
    assert_eq!(r.paths.len(), 1, "duplicate edges must not duplicate node-sequence paths: {:?}", r.paths);
}

// verifies REQ-030
#[test]
fn orphans_default_agrees_with_check_orphan_warnings() {
    use trace::check::check;
    use trace::config::Config;
    let mut s = Store::open_in_memory().unwrap();
    put(&mut s, "tests/a.rs", vec![test("test:tests/a.rs:2", "tests/a.rs", 2)],
        vec![edge("test:tests/a.rs:2", "code:x:1", "verifies", "tests/a.rs", 1)]);
    put(&mut s, "src/x.rs", vec![code("code:x:1", "src/x.rs", 1)], vec![]);

    let issues = check(&s, &Config::default()).unwrap();
    let orphan_ids_from_check: std::collections::BTreeSet<String> = issues.iter()
        .filter(|i| i.code.starts_with("ORPHAN_"))
        .map(|i| i.message.split_whitespace().next().unwrap_or("").to_string())
        .collect();
    let r = orphans(&s, &OrphansArgs::default()).unwrap();
    let orphan_ids_from_query: std::collections::BTreeSet<String> = r.orphans.iter()
        .filter(|n| matches!(n.kind.as_str(), "code" | "test" | "design"))
        .map(|n| n.id.clone())
        .collect();
    assert_eq!(orphan_ids_from_check, orphan_ids_from_query,
        "check::orphan_warnings and query::orphans (default) must report the same set");
}
