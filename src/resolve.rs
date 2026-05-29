use crate::store::{Issue, Node, Store};
use anyhow::Result;
use regex::Regex;

pub const AMBIG_REMEDIATION: &str =
    "either follow ref-before-function convention, change to an inline comment, or enable tree-sitter in config";

#[derive(Debug, PartialEq, Eq)]
pub enum Resolution {
    Unique(String),
    Ambiguous { candidates: Vec<Node> },
    NotFound,
}

// implements REQ-009
pub fn resolve(store: &Store, file: &str, name: &str) -> Result<Resolution> {
    let pattern = format!(r"\b{}\b", regex::escape(name));
    let re = Regex::new(&pattern)?;
    let candidates: Vec<Node> = store
        .nodes_in_file(file)?
        .into_iter()
        .filter(|n| n.kind == "code" || n.kind == "test")
        .filter(|n| n.line_content.as_deref().map(|s| re.is_match(s)).unwrap_or(false))
        .collect();
    Ok(match candidates.len() {
        0 => Resolution::NotFound,
        1 => Resolution::Unique(candidates.into_iter().next().unwrap().id),
        _ => Resolution::Ambiguous { candidates },
    })
}

/// Parse `code:<file>:<name>` where `<name>` is a non-numeric identifier.
/// `code:<file>:<line>` (numeric tail) is treated as already-resolved and
/// returns None.
pub fn parse_code_ref(id: &str) -> Option<(&str, &str)> {
    let rest = id.strip_prefix("code:").or_else(|| id.strip_prefix("test:"))?;
    let last_colon = rest.rfind(':')?;
    let (file, name) = (&rest[..last_colon], &rest[last_colon + 1..]);
    if name.is_empty() { return None; }
    if name.chars().all(|c| c.is_ascii_digit()) { return None; }
    if !name.chars().next().map(|c| c.is_ascii_alphabetic() || c == '_').unwrap_or(false) {
        return None;
    }
    Some((file, name))
}

pub fn format_ambig_issue(
    src_file: &str,
    src_line: i64,
    file: &str,
    name: &str,
    candidates: &[Node],
) -> Issue {
    let mut msg = format!(
        "ambiguous code reference 'code:{file}:{name}' — {n} candidates:",
        n = candidates.len()
    );
    for c in candidates {
        let lc = c.line_content.as_deref().unwrap_or("");
        msg.push_str(&format!("\n  - {}:{} {}", c.def_file, c.def_line, lc));
    }
    msg.push('\n');
    msg.push_str(AMBIG_REMEDIATION);
    Issue {
        code: "AMBIG_CODE_REF".into(),
        severity: "error".into(),
        file: src_file.into(),
        line: Some(src_line),
        message: msg,
    }
}
