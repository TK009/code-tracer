use trace::render::human::{render_check, render_orphans, render_path, render_show};
use trace::query::{OrphansResult, PathResult, ShowResult};
use trace::store::{Issue, Node};

#[test]
fn check_with_no_issues_prints_none() {
    let s = render_check(&[]);
    assert!(s.contains("issues: (none)"));
}

#[test]
fn check_lists_one_issue_per_line_with_file_line() {
    let issues = vec![Issue {
        code: "DANGLING_REF".into(), severity: "error".into(),
        file: "src/a.rs".into(), line: Some(3), message: "missing".into(),
    }];
    let s = render_check(&issues);
    assert!(s.contains("src/a.rs:3"));
    assert!(s.contains("[error]"));
    assert!(s.contains("DANGLING_REF"));
}

#[test]
fn show_uses_arrows_to_left_of_verb() {
    let r = ShowResult {
        node: Node { id: "REQ-1".into(), kind: "requirement".into(),
            title: Some("Hello".into()), line_content: None,
            def_file: "docs/PRD.md".into(), def_line: 1, heading_level: Some(3) },
        incoming: vec![trace::store::Edge {
            src_node: "code:x:1".into(), dst_node: "REQ-1".into(),
            verb: "implements".into(), src_file: "x".into(), src_line: 1 }],
        outgoing: vec![],
        issues: vec![],
    };
    let s = render_show(&r);
    assert!(s.contains("<- code:x:1"));
}

#[test]
fn path_lists_node_sequences() {
    let r = PathResult { paths: vec![vec!["A".into(), "B".into(), "C".into()]], truncated: false };
    let s = render_path(&r);
    assert!(s.contains("A > B > C"));
}

#[test]
fn orphans_handles_empty() {
    let s = render_orphans(&OrphansResult { orphans: vec![] });
    assert!(s.contains("(none)"));
}

// verifies REQ-024
#[test]
fn human_output_is_ascii_only() {
    let r = OrphansResult { orphans: vec![] };
    let s = render_orphans(&r);
    assert!(s.is_ascii(), "non-ASCII bytes in output: {s:?}");

    let issues = vec![Issue {
        code: "DANGLING_REF".into(), severity: "error".into(),
        file: "a.rs".into(), line: Some(1), message: "x".into(),
    }];
    let s = render_check(&issues);
    assert!(s.is_ascii());
}
