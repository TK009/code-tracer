use trace::check::check;
use trace::config::Config;
use trace::store::{Edge, FileContribution, FileFingerprint, Node, Store};

fn empty_fp(p: &str) -> FileFingerprint {
    FileFingerprint { path: p.into(), size: 1, mtime: 1, hash: "h".into() }
}

fn put(s: &mut Store, file: &str, nodes: Vec<Node>, edges: Vec<Edge>) {
    let fp = empty_fp(file);
    s.replace_file(FileContribution { fingerprint: &fp, nodes: &nodes, edges: &edges, issues: &[] }).unwrap();
}

fn req(id: &str) -> Node {
    Node { id: id.into(), kind: "requirement".into(), title: None, line_content: None,
        def_file: "docs/PRD.md".into(), def_line: 1, heading_level: Some(3) }
}

// verifies REQ-017
#[test]
fn dangling_ref_when_edge_points_to_missing_node() {
    let mut s = Store::open_in_memory().unwrap();
    put(&mut s, "docs/PRD.md", vec![req("REQ-1")], vec![]);
    put(&mut s, "src/lib.rs",
        vec![Node { id: "code:src/lib.rs:2".into(), kind: "code".into(), title: None,
            line_content: Some("fn x(){}".into()), def_file: "src/lib.rs".into(),
            def_line: 2, heading_level: None }],
        vec![Edge { src_node: "code:src/lib.rs:2".into(), dst_node: "REQ-999".into(),
            verb: "implements".into(), src_file: "src/lib.rs".into(), src_line: 1 }]);
    let issues = check(&s, &Config::default()).unwrap();
    assert!(issues.iter().any(|i| i.code == "DANGLING_REF"));
}

// verifies REQ-020
#[test]
fn refines_cycle_is_detected() {
    let mut s = Store::open_in_memory().unwrap();
    put(&mut s, "docs/PRD.md",
        vec![req("REQ-1"), req("REQ-2"), req("REQ-3")],
        vec![
            Edge { src_node: "REQ-1".into(), dst_node: "REQ-2".into(), verb: "refines".into(), src_file: "docs/PRD.md".into(), src_line: 1 },
            Edge { src_node: "REQ-2".into(), dst_node: "REQ-3".into(), verb: "refines".into(), src_file: "docs/PRD.md".into(), src_line: 2 },
            Edge { src_node: "REQ-3".into(), dst_node: "REQ-1".into(), verb: "refines".into(), src_file: "docs/PRD.md".into(), src_line: 3 },
        ]);
    let issues = check(&s, &Config::default()).unwrap();
    assert!(issues.iter().any(|i| i.code == "REFINES_CYCLE"));
}

// verifies REQ-021
#[test]
fn type_mismatch_when_test_implements_requirement() {
    let mut s = Store::open_in_memory().unwrap();
    put(&mut s, "docs/PRD.md", vec![req("REQ-1")], vec![]);
    put(&mut s, "tests/a.rs",
        vec![Node { id: "test:tests/a.rs:2".into(), kind: "test".into(), title: None,
            line_content: Some("fn t(){}".into()), def_file: "tests/a.rs".into(),
            def_line: 2, heading_level: None }],
        vec![Edge { src_node: "test:tests/a.rs:2".into(), dst_node: "REQ-1".into(),
            verb: "implements".into(), src_file: "tests/a.rs".into(), src_line: 1 }]);
    let issues = check(&s, &Config::default()).unwrap();
    assert!(issues.iter().any(|i| i.code == "TYPE_MISMATCH"));
}

#[test]
fn unverified_with_code_warns() {
    let mut s = Store::open_in_memory().unwrap();
    put(&mut s, "docs/PRD.md", vec![req("REQ-1")], vec![]);
    put(&mut s, "src/lib.rs",
        vec![Node { id: "code:src/lib.rs:2".into(), kind: "code".into(), title: None,
            line_content: Some("fn x(){}".into()), def_file: "src/lib.rs".into(),
            def_line: 2, heading_level: None }],
        vec![Edge { src_node: "code:src/lib.rs:2".into(), dst_node: "REQ-1".into(),
            verb: "implements".into(), src_file: "src/lib.rs".into(), src_line: 1 }]);
    let issues = check(&s, &Config::default()).unwrap();
    let uw: Vec<_> = issues.iter().filter(|i| i.code == "UNVERIFIED_WITH_CODE").collect();
    assert_eq!(uw.len(), 1);
    assert_eq!(uw[0].severity, "warn");
}

// verifies REQ-023
#[test]
fn promotion_upgrades_warning_to_error() {
    let mut s = Store::open_in_memory().unwrap();
    put(&mut s, "docs/PRD.md", vec![req("REQ-1")], vec![]);
    put(&mut s, "src/lib.rs",
        vec![Node { id: "code:src/lib.rs:2".into(), kind: "code".into(), title: None,
            line_content: Some("fn x(){}".into()), def_file: "src/lib.rs".into(),
            def_line: 2, heading_level: None }],
        vec![Edge { src_node: "code:src/lib.rs:2".into(), dst_node: "REQ-1".into(),
            verb: "implements".into(), src_file: "src/lib.rs".into(), src_line: 1 }]);
    let mut cfg = Config::default();
    cfg.check.promote.insert("UNVERIFIED_WITH_CODE".into(), "error".into());
    let issues = check(&s, &cfg).unwrap();
    let uw: Vec<_> = issues.iter().filter(|i| i.code == "UNVERIFIED_WITH_CODE").collect();
    assert_eq!(uw[0].severity, "error");
}

fn happy_graph(s: &mut Store) {
    put(s, "docs/PRD.md", vec![req("REQ-1")], vec![]);
    put(s, "src/lib.rs",
        vec![Node { id: "code:src/lib.rs:2".into(), kind: "code".into(), title: None,
            line_content: Some("fn x(){}".into()), def_file: "src/lib.rs".into(),
            def_line: 2, heading_level: None }],
        vec![Edge { src_node: "code:src/lib.rs:2".into(), dst_node: "REQ-1".into(),
            verb: "implements".into(), src_file: "src/lib.rs".into(), src_line: 1 }]);
    put(s, "tests/a.rs",
        vec![Node { id: "test:tests/a.rs:2".into(), kind: "test".into(), title: None,
            line_content: Some("fn t(){}".into()), def_file: "tests/a.rs".into(),
            def_line: 2, heading_level: None }],
        vec![Edge { src_node: "test:tests/a.rs:2".into(), dst_node: "REQ-1".into(),
            verb: "verifies".into(), src_file: "tests/a.rs".into(), src_line: 1 }]);
}

#[test]
fn happy_graph_has_no_dangling_ref() {
    let mut s = Store::open_in_memory().unwrap();
    happy_graph(&mut s);
    let issues = check(&s, &Config::default()).unwrap();
    assert!(issues.iter().all(|i| i.code != "DANGLING_REF"),
        "spurious DANGLING_REF: {:?}", issues);
}

#[test]
fn happy_graph_has_no_type_mismatch() {
    let mut s = Store::open_in_memory().unwrap();
    happy_graph(&mut s);
    let issues = check(&s, &Config::default()).unwrap();
    assert!(issues.iter().all(|i| i.code != "TYPE_MISMATCH"),
        "spurious TYPE_MISMATCH: {:?}", issues);
}

#[test]
fn happy_graph_has_no_unverified_or_orphans() {
    let mut s = Store::open_in_memory().unwrap();
    happy_graph(&mut s);
    let issues = check(&s, &Config::default()).unwrap();
    for code in ["UNVERIFIED_WITH_CODE", "ORPHAN_CODE", "ORPHAN_TEST", "ORPHAN_DESIGN"] {
        assert!(issues.iter().all(|i| i.code != code),
            "spurious {code}: {:?}", issues);
    }
}

#[test]
fn dag_with_diamond_is_not_a_refines_cycle() {
    let mut s = Store::open_in_memory().unwrap();
    put(&mut s, "docs/PRD.md",
        vec![req("REQ-1"), req("REQ-2"), req("REQ-3"), req("REQ-4")],
        vec![
            Edge { src_node: "REQ-2".into(), dst_node: "REQ-1".into(), verb: "refines".into(), src_file: "docs/PRD.md".into(), src_line: 1 },
            Edge { src_node: "REQ-3".into(), dst_node: "REQ-1".into(), verb: "refines".into(), src_file: "docs/PRD.md".into(), src_line: 2 },
            Edge { src_node: "REQ-4".into(), dst_node: "REQ-2".into(), verb: "refines".into(), src_file: "docs/PRD.md".into(), src_line: 3 },
            Edge { src_node: "REQ-4".into(), dst_node: "REQ-3".into(), verb: "refines".into(), src_file: "docs/PRD.md".into(), src_line: 4 },
        ]);
    let issues = check(&s, &Config::default()).unwrap();
    assert!(issues.iter().all(|i| i.code != "REFINES_CYCLE"),
        "false REFINES_CYCLE on a diamond DAG: {:?}", issues);
}

#[test]
fn self_loop_refines_is_a_cycle() {
    let mut s = Store::open_in_memory().unwrap();
    put(&mut s, "docs/PRD.md", vec![req("REQ-1")],
        vec![Edge { src_node: "REQ-1".into(), dst_node: "REQ-1".into(),
            verb: "refines".into(), src_file: "docs/PRD.md".into(), src_line: 1 }]);
    let issues = check(&s, &Config::default()).unwrap();
    assert!(issues.iter().any(|i| i.code == "REFINES_CYCLE"));
}
