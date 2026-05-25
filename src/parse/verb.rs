use crate::config::Config;
use globset::{Glob, GlobSet, GlobSetBuilder};
use std::sync::OnceLock;

#[derive(Debug, Clone, Copy)]
pub enum Classification { Test, Code, Other }

fn build_set(patterns: &[String]) -> GlobSet {
    let mut b = GlobSetBuilder::new();
    for p in patterns {
        if let Ok(g) = Glob::new(p) { b.add(g); }
    }
    b.build().unwrap_or_else(|_| GlobSetBuilder::new().build().unwrap())
}

/// Caches a (tests, code) globset pair so `classify` is O(1) per call. The
/// cache assumes `cfg` is stable for the lifetime of the process — which is
/// true for both CLI runs and tests. If a future caller needs to switch configs
/// mid-process, plumb the globsets through `Contributions` instead.
fn cached_sets(cfg: &Config) -> &'static (GlobSet, GlobSet) {
    static SETS: OnceLock<(GlobSet, GlobSet)> = OnceLock::new();
    SETS.get_or_init(|| (build_set(&cfg.classify.tests), build_set(&cfg.classify.code)))
}

pub fn classify(path: &str, cfg: &Config) -> Classification {
    let (tests, code) = cached_sets(cfg);
    if tests.is_match(path) { return Classification::Test; }
    if code.is_match(path) { return Classification::Code; }
    Classification::Other
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VerbSource {
    Explicit,
    TestDefault,
    CodeDefault,
    MarkdownBody,
    NoDefault,
}

/// Resolve a verb given an optional explicit verb token and the context.
/// Returns (verb, source). `explicit` is `Some` only when the caller has
/// already confirmed it's a known verb (see `parse_mentions`).
pub fn resolve_verb(
    explicit: Option<&str>,
    in_markdown_body: bool,
    classification: Classification,
) -> (String, VerbSource) {
    if let Some(v) = explicit {
        return (v.to_string(), VerbSource::Explicit);
    }
    match classification {
        Classification::Test => ("verifies".into(), VerbSource::TestDefault),
        Classification::Code => ("implements".into(), VerbSource::CodeDefault),
        Classification::Other if in_markdown_body =>
            ("refers_to".into(), VerbSource::MarkdownBody),
        _ => ("".into(), VerbSource::NoDefault),
    }
}

pub fn requires_explicit(verb: &str) -> bool {
    matches!(verb, "refines" | "depends_on")
}
