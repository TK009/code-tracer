use std::path::Path;
use trace::config::Config;
use trace::parse::parse;

// verifies REQ-002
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

// verifies REQ-004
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
fn duplicate_definition_keeps_both_definitions_for_check() {
    let text = "# REQ-1: first\n## REQ-1: second\n";
    let cfg = Config::default();
    let c = parse(Path::new("a.md"), text.as_bytes(), &cfg);
    let defs: Vec<(&str, i64)> = c.nodes.iter().map(|n| (n.id.as_str(), n.def_line)).collect();
    assert_eq!(defs, vec![("REQ-1", 1), ("REQ-1", 2)]);
    assert!(c.issues.is_empty(), "{:?}", c.issues);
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

// verifies REQ-005
#[test]
fn rust_comment_above_function_defines_code_node_and_implements_edge() {
    let text = "// implements REQ-1\nfn foo() {}\n";
    let cfg = Config::default();
    let c = parse(Path::new("src/lib.rs"), text.as_bytes(), &cfg);
    assert_eq!(c.nodes.len(), 1);
    assert_eq!(c.nodes[0].id, "code:src/lib.rs:2");
    assert_eq!(c.nodes[0].kind, "code");
    assert_eq!(c.nodes[0].line_content.as_deref(), Some("fn foo() {}"));
    assert_eq!(c.edges.len(), 1);
    let e = &c.edges[0];
    assert_eq!(e.src_node, "code:src/lib.rs:2");
    assert_eq!(e.dst_node, "REQ-1");
    assert_eq!(e.verb, "implements");
    assert_eq!(e.src_line, 1);
}

#[test]
fn test_file_default_verb_is_verifies() {
    let text = "# REQ-1\ndef test_thing(): pass\n";
    let cfg = Config::default();
    let c = parse(Path::new("tests/test_a.py"), text.as_bytes(), &cfg);
    assert_eq!(c.edges.len(), 1);
    assert_eq!(c.edges[0].verb, "verifies");
}

#[test]
fn markdown_body_default_verb_is_refers_to() {
    let text = "# Random Heading\n\nThis paragraph refers to REQ-1 inline.\n";
    let cfg = Config::default();
    let c = parse(Path::new("docs/notes.md"), text.as_bytes(), &cfg);
    let mentions: Vec<_> = c.edges.iter().filter(|e| e.dst_node == "REQ-1").collect();
    assert_eq!(mentions.len(), 1, "edges = {:?}", c.edges);
    assert_eq!(mentions[0].verb, "refers_to");
}

// verifies REQ-007
#[test]
fn refines_requires_explicit_verb() {
    let cfg = Config::default();
    let ok = parse(Path::new("docs/a.md"), "refines REQ-1\n".as_bytes(), &cfg);
    assert!(ok.edges.iter().any(|e| e.verb == "refines"), "explicit refines works");

    let body = parse(Path::new("docs/a.md"), "Mention REQ-1\n".as_bytes(), &cfg);
    assert!(body.edges.iter().all(|e| e.verb != "refines"));
}

#[test]
fn prose_lowercase_word_before_id_is_not_misread_as_verb() {
    let cfg = Config::default();
    let c = parse(Path::new("docs/a.md"), "see also REQ-1 below\n".as_bytes(), &cfg);
    let edges_to_req1: Vec<_> = c.edges.iter().filter(|e| e.dst_node == "REQ-1").collect();
    assert_eq!(edges_to_req1.len(), 1, "edges={:?}, issues={:?}", c.edges, c.issues);
    assert_eq!(edges_to_req1[0].verb, "refers_to");
    assert!(c.issues.iter().all(|i| i.code != "UNKNOWN_VERB"));
}

#[test]
fn unknown_verb_is_an_error_only_at_comment_start() {
    let text = "// frobnicates REQ-1\nfn foo() {}\n";
    let cfg = Config::default();
    let c = parse(Path::new("src/lib.rs"), text.as_bytes(), &cfg);
    assert!(c.issues.iter().any(|i| i.code == "UNKNOWN_VERB"));
    assert!(c.edges.is_empty(), "no edge should be created when verb is unknown");
}

#[test]
fn prose_after_known_verb_does_not_create_extra_edges() {
    let text = "// implements REQ-1 alongside REQ-2\nfn foo() {}\n";
    let cfg = Config::default();
    let c = parse(Path::new("src/lib.rs"), text.as_bytes(), &cfg);
    let to_r1: Vec<_> = c.edges.iter().filter(|e| e.dst_node == "REQ-1").collect();
    let to_r2: Vec<_> = c.edges.iter().filter(|e| e.dst_node == "REQ-2").collect();
    assert_eq!(to_r1.len(), 1);
    assert_eq!(to_r1[0].verb, "implements");
    assert_eq!(to_r2.len(), 1);
    assert_eq!(to_r2[0].verb, "implements", "default for code file is `implements`");
}

#[test]
fn inline_comment_targets_its_own_line() {
    let text = "fn foo() {} // implements REQ-1\n";
    let cfg = Config::default();
    let c = parse(Path::new("src/lib.rs"), text.as_bytes(), &cfg);
    assert_eq!(c.nodes.len(), 1);
    assert_eq!(c.nodes[0].def_line, 1);
    assert_eq!(c.edges.len(), 1);
    assert_eq!(c.edges[0].src_node, "code:src/lib.rs:1");
}

// verifies REQ-006
#[test]
fn target_line_skips_blank_and_subsequent_comments() {
    let text = "// implements REQ-1\n// another comment\n\nfn foo() {}\n";
    let cfg = Config::default();
    let c = parse(Path::new("src/lib.rs"), text.as_bytes(), &cfg);
    assert_eq!(c.nodes.len(), 1);
    assert_eq!(c.nodes[0].def_line, 4);
    assert_eq!(c.nodes[0].line_content.as_deref(), Some("fn foo() {}"));
}

// verifies REQ-008
#[test]
fn missing_comment_syntax_warns() {
    let text = "implements REQ-1\nfn foo() {}\n";
    let cfg = Config::default();
    let c = parse(Path::new("src/lib.exotic"), text.as_bytes(), &cfg);
    assert!(c.issues.iter().any(|i| i.code == "MISSING_COMMENT_SYNTAX"));
    assert!(c.edges.iter().any(|e| e.dst_node == "REQ-1"));
}

#[test]
fn classify_globs_override_extension() {
    let text = "// REQ-1\nfn foo() {}\n";
    let cfg = Config::default();
    let c = parse(Path::new("tests/it.rs"), text.as_bytes(), &cfg);
    assert_eq!(c.edges[0].verb, "verifies");
}

#[test]
fn code_ref_inside_url_is_not_extracted() {
    // Regression for I4: the code-ref regex used to match anywhere in the
    // line, so URLs containing colon-separated path segments produced
    // spurious code-ref edges.
    let text = "see https://example.com/test:foo:bar for details\n";
    let cfg = Config::default();
    let c = parse(Path::new("docs/notes.md"), text.as_bytes(), &cfg);
    let code_ref_edges: Vec<_> = c.edges.iter()
        .filter(|e| e.dst_node.starts_with("code:") || e.dst_node.starts_with("test:"))
        .collect();
    assert!(code_ref_edges.is_empty(),
        "URL must not yield a code/test ref edge; got {code_ref_edges:?}");
}

#[test]
fn missing_comment_syntax_does_not_warn_when_no_ids_found() {
    // Regression for I5: a `.toml`/`.lock`/etc file without any IDs should
    // not produce a MISSING_COMMENT_SYNTAX warning.
    let text = "[package]\nname = \"foo\"\nversion = \"0.1.0\"\n";
    let cfg = Config::default();
    let c = parse(Path::new("Cargo.toml"), text.as_bytes(), &cfg);
    assert!(
        c.issues.iter().all(|i| i.code != "MISSING_COMMENT_SYNTAX"),
        "warning must only fire when raw scan actually finds IDs; got {:?}",
        c.issues
    );
}

#[test]
fn duplicate_id_mention_on_same_line_does_not_duplicate_edge() {
    // PRD-style prose where the same REQ appears twice on one line.
    let text = "REQ-1 is described in REQ-1 again.\n";
    let cfg = Config::default();
    let c = parse(Path::new("docs/a.md"), text.as_bytes(), &cfg);
    let to_r1: Vec<_> = c.edges.iter().filter(|e| e.dst_node == "REQ-1").collect();
    assert_eq!(to_r1.len(), 1,
        "same id mentioned twice on one line must produce one edge, not two: {to_r1:?}");
}

// verifies REQ-010
#[cfg(feature = "tree-sitter")]
#[test]
fn tree_sitter_skips_id_inside_string_literal() {
    let text = "fn main() {\n    let _ = \"// implements REQ-1\";\n    // implements REQ-2\n    let _ = ();\n}\n";
    let mut cfg = Config::default();
    cfg.tree_sitter.enable = true;
    let c = parse(Path::new("src/lib.rs"), text.as_bytes(), &cfg);
    let to_r1: Vec<_> = c.edges.iter().filter(|e| e.dst_node == "REQ-1").collect();
    let to_r2: Vec<_> = c.edges.iter().filter(|e| e.dst_node == "REQ-2").collect();
    assert!(to_r1.is_empty(),
        "with tree-sitter enabled, REQ-1 inside a string literal must not produce an edge: {to_r1:?}");
    assert_eq!(to_r2.len(), 1, "real comment REQ-2 must still produce an edge");
}

#[cfg(feature = "tree-sitter")]
#[test]
fn tree_sitter_disabled_still_picks_up_string_literal_id() {
    // Sanity: confirm the heuristic path DOES pick up the string-literal
    // mention. This is the false-positive that tree-sitter mode prevents.
    let text = "fn main() {\n    let _ = \"// implements REQ-1\";\n}\n";
    let cfg = Config::default();
    assert!(!cfg.tree_sitter.enable);
    let c = parse(Path::new("src/lib.rs"), text.as_bytes(), &cfg);
    let to_r1: Vec<_> = c.edges.iter().filter(|e| e.dst_node == "REQ-1").collect();
    assert_eq!(to_r1.len(), 1, "heuristic path matches comment-shaped string contents");
}

fn hyphenated_tail_config() -> Config {
    toml::from_str("[ids]\nhyphenated_tail = true\n").unwrap()
}

fn edge_targets(c: &trace::parse::Contributions) -> Vec<(&str, &str)> {
    c.edges.iter().map(|e| (e.dst_node.as_str(), e.verb.as_str())).collect()
}

// verifies REQ-031
#[test]
fn hyphenated_tail_headings_define_the_whole_id() {
    let text = "## REQ-app-OCCUPANCY-020: Live map\n\
                ### REQ-app-OCCUPANCY-020-11: One sensor kind per zone\n\
                ### REQ-app-MAP-260 - Spaced hyphen title\n\
                ### REQ-app-MAP-270 \u{2014} Dash title\n\
                ### REQ-PFT_1_3: Underscore id\n";
    let c = parse(Path::new("docs/OCCUPANCY.md"), text.as_bytes(), &hyphenated_tail_config());
    let defs: Vec<(&str, Option<&str>)> =
        c.nodes.iter().map(|n| (n.id.as_str(), n.title.as_deref())).collect();
    assert_eq!(defs, vec![
        ("REQ-app-OCCUPANCY-020", Some("Live map")),
        ("REQ-app-OCCUPANCY-020-11", Some("One sensor kind per zone")),
        ("REQ-app-MAP-260", Some("Spaced hyphen title")),
        ("REQ-app-MAP-270", Some("Dash title")),
        ("REQ-PFT_1_3", Some("Underscore id")),
    ]);
    assert!(c.issues.is_empty(), "{:?}", c.issues);
}

// verifies REQ-031
#[test]
fn hyphenated_tail_mentions_stop_at_punctuation_and_rule_letters() {
    let text = "See REQ-app-MAP-260. Then REQ-app-MAP-270-, REQ-app-OCCUPANCY-020-11 and REQ-PFT_1_3(c).\n\
                Rules REQ-OUTDOOR_3(a,b,c); range REQ-app-UI-180\u{2013}190 (REQ-app-UI-190-07).\n";
    let c = parse(Path::new("docs/notes.md"), text.as_bytes(), &hyphenated_tail_config());
    assert_eq!(edge_targets(&c), vec![
        ("REQ-app-MAP-260", "refers_to"),
        ("REQ-app-MAP-270", "refers_to"),
        ("REQ-app-OCCUPANCY-020-11", "refers_to"),
        ("REQ-PFT_1_3", "refers_to"),
        ("REQ-OUTDOOR_3", "refers_to"),
        ("REQ-app-UI-180", "refers_to"),
        ("REQ-app-UI-190-07", "refers_to"),
    ]);
}

// verifies REQ-031
#[test]
fn hyphenated_tail_explicit_verb_binds_to_the_whole_id() {
    let text = "// refines REQ-app-MAP-260-11 with REQ-app-MAP-270\nconst x = 1;\n";
    let c = parse(Path::new("src/map.ts"), text.as_bytes(), &hyphenated_tail_config());
    assert_eq!(edge_targets(&c), vec![
        ("REQ-app-MAP-260-11", "refines"),
        ("REQ-app-MAP-270", "implements"),
    ]);
}

// verifies REQ-031
#[test]
fn hyphenated_tail_rejects_empty_segments_in_headings() {
    let c = parse(Path::new("a.md"), "# REQ-app--MAP: x\n".as_bytes(), &hyphenated_tail_config());
    assert!(c.nodes.is_empty(), "{:?}", c.nodes);
    let codes: Vec<&str> = c.issues.iter().map(|i| i.code.as_str()).collect();
    assert_eq!(codes, vec!["UNSUPPORTED_ID"]);
}

#[test]
fn default_tail_stops_at_the_first_hyphen() {
    let cfg = Config::default();
    let heading = parse(Path::new("a.md"), "# REQ-1-Title\n".as_bytes(), &cfg);
    assert_eq!(heading.nodes[0].id, "REQ-1");
    assert_eq!(heading.nodes[0].title.as_deref(), Some("Title"));
    let prose = parse(Path::new("docs/notes.md"), "See REQ-app-MAP-260.\n".as_bytes(), &cfg);
    assert_eq!(edge_targets(&prose), vec![("REQ-app", "refers_to")]);
}
