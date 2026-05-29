use crate::config::Config;
use crate::parse::Contributions;
use crate::store::{Issue, Node};
use regex::Regex;
use std::collections::HashSet;
use std::sync::OnceLock;

fn heading_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"^(#+)\s+([A-Za-z][A-Za-z0-9_]*)-([A-Za-z0-9_]\S*?)(?:\s*[:\u{2014}\u{2013}\-]\s*(.*))?\s*$").unwrap()
    })
}

fn well_formed_tail(tail: &str) -> bool {
    !tail.is_empty() && tail.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

// implements REQ-002
// implements REQ-004
pub fn parse_headings(path: &str, text: &str, cfg: &Config, out: &mut Contributions) {
    let re = heading_re();
    let mut seen: HashSet<String> = HashSet::new();
    for (idx, line) in text.lines().enumerate() {
        let line_no = (idx + 1) as i64;
        let Some(cap) = re.captures(line) else { continue };
        let level = cap[1].len() as i64;
        let prefix = cap[2].to_string();
        let id_tail = cap[3].to_string();
        let title = cap.get(4).map(|m| m.as_str().trim().to_string()).filter(|s| !s.is_empty());

        if prefix != prefix.to_uppercase() {
            out.issues.push(Issue {
                code: "CASE_MISMATCH".into(),
                severity: "info".into(),
                file: path.into(),
                line: Some(line_no),
                message: format!("'{prefix}-{id_tail}' uses lowercase prefix; IDs must be uppercase"),
            });
            continue;
        }

        if !well_formed_tail(&id_tail) {
            out.issues.push(Issue {
                code: "UNSUPPORTED_ID".into(),
                severity: "error".into(),
                file: path.into(),
                line: Some(line_no),
                message: format!("'{prefix}-{id_tail}' has malformed id tail; allowed: [A-Za-z0-9_]+"),
            });
            continue;
        }

        let Some(kind) = cfg.kind_for_prefix(&prefix) else {
            out.issues.push(Issue {
                code: "SKIPPED_PREFIX".into(),
                severity: "info".into(),
                file: path.into(),
                line: Some(line_no),
                message: format!("unknown prefix '{prefix}' (skipped)"),
            });
            continue;
        };

        let id = format!("{prefix}-{id_tail}");
        if !seen.insert(id.clone()) {
            out.issues.push(Issue {
                code: "DUP_DEF".into(),
                severity: "error".into(),
                file: path.into(),
                line: Some(line_no),
                message: format!("duplicate definition of {id}"),
            });
            continue;
        }
        out.nodes.push(Node {
            id,
            kind: kind.to_string(),
            title,
            line_content: None,
            def_file: path.into(),
            def_line: line_no,
            heading_level: Some(level),
        });
    }
}
