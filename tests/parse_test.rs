use std::path::Path;
use trace::config::Config;
use trace::parse::parse;

#[test]
fn markdown_heading_defines_requirement() {
    let text = "### REQ-042: My Title\n\nbody\n";
    let cfg = Config::default();
    let c = parse(Path::new("docs/PRD.md"), text.as_bytes(), &cfg);
    assert_eq!(c.nodes.len(), 1);
    let n = &c.nodes[0];
    assert_eq!(n.id, "REQ-042");
    assert_eq!(n.kind, "requirement");
    assert_eq!(n.title.as_deref(), Some("My Title"));
    assert_eq!(n.def_line, 1);
    assert_eq!(n.heading_level, Some(3));
}

#[test]
fn markdown_heading_without_title() {
    let text = "# REQ-1\n";
    let cfg = Config::default();
    let c = parse(Path::new("a.md"), text.as_bytes(), &cfg);
    assert_eq!(c.nodes.len(), 1);
    assert_eq!(c.nodes[0].title, None);
}

#[test]
fn lowercase_prefix_is_not_recognized_but_emits_case_mismatch() {
    let text = "# req-1: lowercase\n";
    let cfg = Config::default();
    let c = parse(Path::new("a.md"), text.as_bytes(), &cfg);
    assert!(c.nodes.is_empty());
    assert!(c.issues.iter().any(|i| i.code == "CASE_MISMATCH" && i.severity == "info"));
}

#[test]
fn unknown_prefix_emits_skipped_prefix() {
    let text = "# TICKET-1234: from jira\n";
    let cfg = Config::default();
    let c = parse(Path::new("a.md"), text.as_bytes(), &cfg);
    assert!(c.nodes.is_empty());
    assert!(c.issues.iter().any(|i| i.code == "SKIPPED_PREFIX" && i.severity == "info"));
}

#[test]
fn malformed_id_emits_unsupported_id() {
    let text = "# REQ-1.2.3: malformed\n";
    let cfg = Config::default();
    let c = parse(Path::new("a.md"), text.as_bytes(), &cfg);
    assert!(c.nodes.is_empty());
    assert!(c.issues.iter().any(|i| i.code == "UNSUPPORTED_ID" && i.severity == "error"));
}

#[test]
fn duplicate_definition_emits_dup_def() {
    let text = "# REQ-1: first\n## REQ-1: second\n";
    let cfg = Config::default();
    let c = parse(Path::new("a.md"), text.as_bytes(), &cfg);
    assert_eq!(c.nodes.len(), 1, "first definition wins, second becomes an issue");
    assert_eq!(c.issues.len(), 1);
    assert_eq!(c.issues[0].code, "DUP_DEF");
    assert_eq!(c.issues[0].line, Some(2));
}

#[test]
fn separator_variants_accepted() {
    for sep in [":", "—", "–", "-"] {
        let text = format!("# REQ-1 {sep} Title\n");
        let cfg = Config::default();
        let c = parse(Path::new("a.md"), text.as_bytes(), &cfg);
        assert_eq!(c.nodes.len(), 1, "sep={sep:?}");
        assert_eq!(c.nodes[0].title.as_deref(), Some("Title"), "sep={sep:?}");
    }
}
