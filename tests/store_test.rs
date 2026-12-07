use trace::store::{Edge, FileContribution, FileFingerprint, Issue, Node, Store, SCHEMA_VERSION};

fn fp(path: &str) -> FileFingerprint {
    FileFingerprint { path: path.into(), size: 1, mtime: 1, hash: "h".into() }
}

// verifies REQ-011
#[test]
fn open_in_memory_sets_schema_version() {
    let s = Store::open_in_memory().unwrap();
    assert_eq!(s.get_meta("schema_version").unwrap().as_deref(), Some(SCHEMA_VERSION.to_string().as_str()));
}

#[test]
fn replace_file_inserts_nodes_edges_issues() {
    let mut s = Store::open_in_memory().unwrap();
    let fingerprint = fp("a.md");
    let nodes = vec![Node {
        id: "REQ-1".into(), kind: "requirement".into(), title: Some("T".into()),
        line_content: None, def_file: "a.md".into(), def_line: 1, heading_level: Some(1),
    }];
    let edges = vec![];
    let issues = vec![Issue {
        code: "X".into(), severity: "warn".into(), file: "a.md".into(),
        line: Some(2), message: "m".into(),
    }];
    s.replace_file(FileContribution {
        fingerprint: &fingerprint, nodes: &nodes, edges: &edges, issues: &issues,
    }).unwrap();

    assert_eq!(s.all_nodes().unwrap().len(), 1);
    assert_eq!(s.all_issues().unwrap().len(), 1);
    assert_eq!(s.get_node("REQ-1").unwrap().unwrap().kind, "requirement");
}

// verifies REQ-012
#[test]
fn replace_file_is_idempotent_and_cascades() {
    let mut s = Store::open_in_memory().unwrap();
    let fingerprint = fp("a.md");
    let nodes_v1 = vec![Node {
        id: "REQ-1".into(), kind: "requirement".into(), title: Some("V1".into()),
        line_content: None, def_file: "a.md".into(), def_line: 1, heading_level: Some(1),
    }];
    s.replace_file(FileContribution { fingerprint: &fingerprint, nodes: &nodes_v1, edges: &[], issues: &[] }).unwrap();
    assert_eq!(s.get_node("REQ-1").unwrap().unwrap().title.as_deref(), Some("V1"));

    let nodes_v2 = vec![Node {
        id: "REQ-1".into(), kind: "requirement".into(), title: Some("V2".into()),
        line_content: None, def_file: "a.md".into(), def_line: 1, heading_level: Some(1),
    }];
    s.replace_file(FileContribution { fingerprint: &fingerprint, nodes: &nodes_v2, edges: &[], issues: &[] }).unwrap();
    assert_eq!(s.get_node("REQ-1").unwrap().unwrap().title.as_deref(), Some("V2"));
    assert_eq!(s.all_nodes().unwrap().len(), 1);
}

#[test]
fn delete_file_cascades_to_nodes_edges_issues() {
    let mut s = Store::open_in_memory().unwrap();
    let fingerprint = fp("a.md");
    let nodes = vec![Node {
        id: "REQ-1".into(), kind: "requirement".into(), title: None,
        line_content: None, def_file: "a.md".into(), def_line: 1, heading_level: Some(1),
    }];
    let edges = vec![Edge {
        src_node: "REQ-1".into(), dst_node: "REQ-1".into(),
        verb: "refines".into(), src_file: "a.md".into(), src_line: 2,
    }];
    let issues = vec![Issue {
        code: "X".into(), severity: "warn".into(), file: "a.md".into(),
        line: Some(2), message: "m".into(),
    }];
    s.replace_file(FileContribution { fingerprint: &fingerprint, nodes: &nodes, edges: &edges, issues: &issues }).unwrap();

    s.delete_file("a.md").unwrap();
    assert!(s.all_nodes().unwrap().is_empty());
    assert!(s.all_edges().unwrap().is_empty());
    assert!(s.all_issues().unwrap().is_empty());
}

#[test]
fn cache_from_another_schema_version_is_rebuilt_on_open() {
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join(".trace/cache.db");
    {
        let mut s = Store::open(&db).unwrap();
        let nodes = vec![Node {
            id: "REQ-1".into(), kind: "requirement".into(), title: None,
            line_content: None, def_file: "a.md".into(), def_line: 1, heading_level: Some(1),
        }];
        s.replace_file(FileContribution { fingerprint: &fp("a.md"), nodes: &nodes, edges: &[], issues: &[] }).unwrap();
        s.set_meta("schema_version", "0").unwrap();
        s.set_meta("config_hash", "stale").unwrap();
    }
    let s = Store::open(&db).unwrap();
    assert!(s.all_nodes().unwrap().is_empty());
    assert_eq!(s.get_meta("config_hash").unwrap(), None);
    assert_eq!(s.get_meta("schema_version").unwrap(), Some(SCHEMA_VERSION.to_string()));
}
