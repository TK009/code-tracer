use trace::resolve::{format_ambig_issue, parse_code_ref, resolve, Resolution};
use trace::store::{FileContribution, FileFingerprint, Node, Store};

fn store_with(file: &str, lines: &[(i64, &str)]) -> Store {
    let mut s = Store::open_in_memory().unwrap();
    let fp = FileFingerprint { path: file.into(), size: 1, mtime: 1, hash: "h".into() };
    let nodes: Vec<Node> = lines.iter().map(|(ln, content)| Node {
        id: format!("code:{file}:{ln}"),
        kind: "code".into(),
        title: None,
        line_content: Some((*content).to_string()),
        def_file: file.into(),
        def_line: *ln,
        heading_level: None,
    }).collect();
    s.replace_file(FileContribution { fingerprint: &fp, nodes: &nodes, edges: &[], issues: &[] }).unwrap();
    s
}

// verifies REQ-009
#[test]
fn unique_match_resolves() {
    let s = store_with("src/lib.rs", &[(10, "fn foo() {}"), (20, "fn bar() {}")]);
    let r = resolve(&s, "src/lib.rs", "foo").unwrap();
    assert_eq!(r, Resolution::Unique("code:src/lib.rs:10".into()));
}

#[test]
fn ambiguous_returns_all_candidates() {
    let s = store_with("src/lib.rs", &[(1, "let foo = 1;"), (2, "fn foo() {}"), (3, "let bar = foo + 1;")]);
    match resolve(&s, "src/lib.rs", "foo").unwrap() {
        Resolution::Ambiguous { candidates } => {
            assert_eq!(candidates.len(), 3);
        }
        other => panic!("expected ambiguous, got {other:?}"),
    }
}

#[test]
fn format_ambig_issue_lists_every_candidate_and_remediation() {
    let candidates = vec![
        Node { id: "code:src/lib.rs:1".into(), kind: "code".into(), title: None,
            line_content: Some("let foo = 1;".into()), def_file: "src/lib.rs".into(),
            def_line: 1, heading_level: None },
        Node { id: "code:src/lib.rs:2".into(), kind: "code".into(), title: None,
            line_content: Some("fn foo() {}".into()), def_file: "src/lib.rs".into(),
            def_line: 2, heading_level: None },
    ];
    let issue = format_ambig_issue("docs/n.md", 7, "src/lib.rs", "foo", &candidates);
    assert_eq!(issue.code, "AMBIG_CODE_REF");
    assert_eq!(issue.severity, "error");
    assert_eq!(issue.file, "docs/n.md");
    assert_eq!(issue.line, Some(7));
    assert!(issue.message.contains("src/lib.rs:1 let foo = 1;"));
    assert!(issue.message.contains("src/lib.rs:2 fn foo() {}"));
    assert!(issue.message.contains("tree-sitter"));
    assert!(issue.message.contains("inline comment"));
}

#[test]
fn no_match_returns_notfound() {
    let s = store_with("src/lib.rs", &[(1, "fn foo() {}")]);
    assert_eq!(resolve(&s, "src/lib.rs", "missing").unwrap(), Resolution::NotFound);
}

#[test]
fn substring_does_not_match() {
    let s = store_with("src/lib.rs", &[(1, "fn foobar() {}")]);
    assert_eq!(resolve(&s, "src/lib.rs", "foo").unwrap(), Resolution::NotFound);
}

#[test]
fn case_sensitive() {
    let s = store_with("src/lib.rs", &[(1, "fn Foo() {}")]);
    assert_eq!(resolve(&s, "src/lib.rs", "foo").unwrap(), Resolution::NotFound);
}

#[test]
fn parse_code_ref_detects_name_form() {
    assert_eq!(parse_code_ref("code:src/lib.rs:add"), Some(("src/lib.rs", "add")));
    assert_eq!(parse_code_ref("test:tests/a.rs:my_test"), Some(("tests/a.rs", "my_test")));
}

#[test]
fn parse_code_ref_ignores_line_form_and_other_ids() {
    assert_eq!(parse_code_ref("code:src/lib.rs:42"), None, "numeric tail = already resolved");
    assert_eq!(parse_code_ref("REQ-1"), None);
    assert_eq!(parse_code_ref("code:src/lib.rs:"), None, "empty tail");
}
