use crate::config::Config;
use globset::{Glob, GlobSet, GlobSetBuilder};

#[derive(Debug, Clone, Copy)]
pub enum Classification { Test, Code, Other }

fn build_set(patterns: &[String]) -> GlobSet {
    let mut b = GlobSetBuilder::new();
    for p in patterns {
        if let Ok(g) = Glob::new(p) { b.add(g); }
    }
    b.build().unwrap_or_else(|_| GlobSetBuilder::new().build().unwrap())
}

/// A (tests, code) globset pair built from a `Config`. Build once per
/// `parse()` call and pass into `classify_with`; avoids any process-global
/// state that could leak between configs.
pub struct ClassificationContext {
    pub tests: GlobSet,
    pub code: GlobSet,
}

impl ClassificationContext {
    pub fn new(cfg: &Config) -> Self {
        Self {
            tests: build_set(&cfg.classify.tests),
            code: build_set(&cfg.classify.code),
        }
    }
}

pub fn classify(path: &str, cfg: &Config) -> Classification {
    classify_with(path, &ClassificationContext::new(cfg))
}

pub fn classify_with(path: &str, ctx: &ClassificationContext) -> Classification {
    if ctx.tests.is_match(path) { return Classification::Test; }
    if ctx.code.is_match(path) { return Classification::Code; }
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
// implements REQ-007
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
