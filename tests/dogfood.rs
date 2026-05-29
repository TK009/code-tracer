use std::path::Path;
use trace::config::Config;
use trace::parse::parse;
use trace::scan::scan;
use trace::store::Store;

#[test]
fn prd_headings_materialize_all_thirty_requirements() {
    let cfg = Config::default();
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("docs/PRD.md");
    let bytes = std::fs::read(&path).expect("docs/PRD.md must exist");
    let contributions = parse(Path::new("docs/PRD.md"), &bytes, &cfg);
    let req_ids: Vec<&str> = contributions.nodes.iter()
        .filter(|n| n.kind == "requirement")
        .map(|n| n.id.as_str())
        .collect();
    for n in 1..=30 {
        let id = format!("REQ-{:03}", n);
        assert!(req_ids.iter().any(|r| **r == id), "missing {id}; got {req_ids:?}");
    }
    for n in contributions.nodes.iter().filter(|n| n.kind == "requirement") {
        assert!(n.title.as_ref().map(|t| !t.is_empty()).unwrap_or(false),
                "requirement {} missing title", n.id);
    }
}

#[test]
fn prd_body_prose_produces_refers_to_edges() {
    let cfg = Config::default();
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("docs/PRD.md");
    let bytes = std::fs::read(&path).unwrap();
    let c = parse(Path::new("docs/PRD.md"), &bytes, &cfg);
    let refers_to: Vec<_> = c.edges.iter().filter(|e| e.verb == "refers_to").collect();
    assert!(!refers_to.is_empty(),
        "PRD body must produce at least one `refers_to` edge; got 0 — likely a regression in \
         markdown body classification or the verb regex");
    let bad: Vec<_> = c.issues.iter().filter(|i| i.code == "UNKNOWN_VERB").collect();
    assert!(bad.is_empty(),
        "UNKNOWN_VERB should not fire on PRD prose: {bad:?}");
}

// verifies REQ-029
#[test]
fn scan_self_repo_materializes_all_thirty_requirements() {
    // I7: Run the full scan pipeline against this very repository to catch
    // panics, INSERT failures, and lost requirements. Excludes the
    // superpowers plan because its body restates every REQ as a heading and
    // would conflict with PRD definitions.
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut cfg = Config::default();
    cfg.scan.exclude.push("docs/superpowers/**".into());
    let mut store = Store::open_in_memory().unwrap();
    let stats = scan(root, &mut store, &cfg).expect("scan must not panic");
    assert!(stats.scanned > 0, "expected at least one file scanned");
    let req_ids: Vec<String> = store.all_nodes().unwrap().into_iter()
        .filter(|n| n.kind == "requirement")
        .map(|n| n.id)
        .collect();
    for n in 1..=30 {
        let id = format!("REQ-{:03}", n);
        assert!(req_ids.iter().any(|r| r == &id),
            "missing {id}; got {req_ids:?}");
    }
}
