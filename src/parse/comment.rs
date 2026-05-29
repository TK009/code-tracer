use crate::config::{CommentSyntax, Config};
use crate::parse::verb::{
    classify_with, requires_explicit, resolve_verb, Classification, ClassificationContext,
};
use crate::parse::Contributions;
use crate::store::{Edge, Issue, Node};
use regex::Regex;
use std::collections::HashSet;
use std::sync::OnceLock;

fn id_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"\b(?P<id>[A-Z][A-Z0-9_]*-[A-Za-z0-9_]+)\b").unwrap()
    })
}

fn code_ref_with_verb_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        // Require either start-of-text or a non-URL-ish delimiter before the
        // verb/id. This prevents matches inside URLs like
        // `https://example.com/test:foo:bar`.
        Regex::new(r"(?:^|[\s,(\[])(?:(?P<verb>[a-z_]+)\s+)?(?P<id>(?:code|test):[^\s:]+:[A-Za-z_][A-Za-z0-9_]*)").unwrap()
    })
}

fn leading_verb_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"^\s*(?P<verb>[a-z_]+)\s+(?P<id>[A-Z][A-Z0-9_]*-[A-Za-z0-9_]+)\b").unwrap()
    })
}

// implements REQ-005
pub fn parse_mentions(path: &str, text: &str, ext: &str, cfg: &Config, out: &mut Contributions) {
    let syntax = cfg.comments.by_ext.get(ext).cloned();
    // Defer the MISSING_COMMENT_SYNTAX warning until we know the raw scan
    // actually produced at least one edge — otherwise we'd spam warnings on
    // every `.toml`/`.lock` file that contains no IDs at all.
    let missing_syntax_warn = syntax.is_none() && ext != "md";
    let edges_before = out.edges.len();
    let lines: Vec<&str> = text.lines().collect();
    let line_kinds = if ext == "md" {
        classify_markdown_lines(&lines)
    } else if let Some(ts_kinds) = ts_classify_if_enabled(cfg, ext, text) {
        ts_kinds
    } else {
        classify_lines(&lines, syntax.as_ref())
    };
    let ctx = ClassificationContext::new(cfg);
    let classification = classify_with(path, &ctx);
    let mut seen_node_ids: HashSet<String> = HashSet::new();
    let mut seen_edges: HashSet<(String, String, String, i64)> = HashSet::new();

    for (idx, raw_line) in lines.iter().enumerate() {
        let kind = line_kinds[idx];

        let (scan_text, leading_verb_text): (&str, &str) = match kind {
            LineKind::Code | LineKind::HtmlComment | LineKind::Blank => continue,
            LineKind::Heading => continue,
            LineKind::CommentOnly(start) => (&raw_line[start..], &raw_line[start..]),
            LineKind::CommentInline(start) => {
                (&raw_line[start..], &raw_line[start..])
            }
            LineKind::MarkdownBody => (raw_line, raw_line),
        };

        let leading = leading_verb_re().captures(leading_verb_text);
        let leading_id: Option<&str> = leading.as_ref().and_then(|c| c.name("id")).map(|m| m.as_str());
        let mut leading_verb: Option<&str> = leading.as_ref().and_then(|c| c.name("verb")).map(|m| m.as_str());

        if let Some(ev) = leading_verb {
            if !cfg.verbs.known.iter().any(|k| k == ev) {
                if matches!(kind, LineKind::MarkdownBody) {
                    // In prose, unknown leading word isn't a verb; ignore it
                    // and fall back to default mention behavior.
                    leading_verb = None;
                } else {
                    out.issues.push(Issue {
                        code: "UNKNOWN_VERB".into(),
                        severity: "error".into(),
                        file: path.into(),
                        line: Some((idx + 1) as i64),
                        message: format!("unknown verb '{ev}'"),
                    });
                    continue;
                }
            }
        }

        for cap in id_re().captures_iter(scan_text) {
            let id = cap.name("id").unwrap().as_str();
            let prefix = id.split('-').next().unwrap();
            if cfg.kind_for_prefix(prefix).is_none() {
                continue;
            }

            let explicit: Option<&str> = if Some(id) == leading_id { leading_verb } else { None };
            let in_md_body = matches!(kind, LineKind::MarkdownBody);
            let (verb, _src) = resolve_verb(explicit, in_md_body, classification);
            if verb.is_empty() { continue; }
            if requires_explicit(&verb) && explicit.is_none() {
                continue;
            }

            let target_line = match kind {
                LineKind::CommentInline(_) => idx + 1,
                LineKind::CommentOnly(_) => find_target_line(&lines, &line_kinds, idx),
                LineKind::MarkdownBody => idx + 1,
                LineKind::Code | LineKind::Heading | LineKind::HtmlComment | LineKind::Blank => unreachable!(),
            };
            let target_content = lines.get(target_line - 1).copied().unwrap_or("").to_string();

            let (src_id, node_kind): (String, &str) = if ext == "md" {
                (format!("md:{path}:{}", target_line), "markdown_body")
            } else {
                let label = match classification {
                    Classification::Test => "test",
                    _ => "code",
                };
                let kind_str = if matches!(classification, Classification::Test) { "test" } else { "code" };
                (format!("{label}:{path}:{target_line}"), kind_str)
            };
            if seen_node_ids.insert(src_id.clone()) {
                out.nodes.push(Node {
                    id: src_id.clone(),
                    kind: node_kind.to_string(),
                    title: None,
                    line_content: Some(target_content),
                    def_file: path.into(),
                    def_line: target_line as i64,
                    heading_level: None,
                });
            }

            let src_line = (idx + 1) as i64;
            if seen_edges.insert((src_id.clone(), id.to_string(), verb.clone(), src_line)) {
                out.edges.push(Edge {
                    src_node: src_id,
                    dst_node: id.to_string(),
                    verb,
                    src_file: path.into(),
                    src_line,
                });
            }
        }

        // Also extract `code:<file>:<name>` / `test:<file>:<name>` references,
        // optionally preceded by an explicit verb token. These remain in
        // unresolved form; the scan conductor rewrites them to concrete
        // `code:<file>:<line>` IDs once all files are parsed.
        for cap in code_ref_with_verb_re().captures_iter(scan_text) {
            let id = cap.name("id").unwrap().as_str();
            let explicit_verb = cap.name("verb").map(|m| m.as_str());
            let known_explicit: Option<&str> = explicit_verb
                .filter(|v| cfg.verbs.known.iter().any(|k| k == *v));
            let in_md_body = matches!(kind, LineKind::MarkdownBody);
            let (verb, _src) = resolve_verb(known_explicit, in_md_body, classification);
            if verb.is_empty() { continue; }
            if requires_explicit(&verb) && known_explicit.is_none() { continue; }

            let target_line = match kind {
                LineKind::CommentInline(_) => idx + 1,
                LineKind::CommentOnly(_) => find_target_line(&lines, &line_kinds, idx),
                LineKind::MarkdownBody => idx + 1,
                LineKind::Code | LineKind::Heading | LineKind::HtmlComment | LineKind::Blank => unreachable!(),
            };
            let target_content = lines.get(target_line - 1).copied().unwrap_or("").to_string();

            let (src_id, node_kind): (String, &str) = if ext == "md" {
                (format!("md:{path}:{}", target_line), "markdown_body")
            } else {
                let label = match classification {
                    Classification::Test => "test",
                    _ => "code",
                };
                let kind_str = if matches!(classification, Classification::Test) { "test" } else { "code" };
                (format!("{label}:{path}:{target_line}"), kind_str)
            };
            if seen_node_ids.insert(src_id.clone()) {
                out.nodes.push(Node {
                    id: src_id.clone(),
                    kind: node_kind.to_string(),
                    title: None,
                    line_content: Some(target_content),
                    def_file: path.into(),
                    def_line: target_line as i64,
                    heading_level: None,
                });
            }

            let src_line = (idx + 1) as i64;
            if seen_edges.insert((src_id.clone(), id.to_string(), verb.clone(), src_line)) {
                out.edges.push(Edge {
                    src_node: src_id,
                    dst_node: id.to_string(),
                    verb,
                    src_file: path.into(),
                    src_line,
                });
            }
        }
    }

    if missing_syntax_warn && out.edges.len() > edges_before {
        out.issues.push(Issue {
            code: "MISSING_COMMENT_SYNTAX".into(),
            severity: "warn".into(),
            file: path.into(),
            line: None,
            message: format!("no comment syntax configured for .{ext}; falling back to raw scan"),
        });
    }
}

#[derive(Copy, Clone)]
enum LineKind {
    Code,
    CommentOnly(usize),
    CommentInline(usize),
    MarkdownBody,
    Heading,
    HtmlComment,
    Blank,
}

#[cfg(feature = "tree-sitter")]
fn ts_classify_if_enabled(cfg: &Config, ext: &str, text: &str) -> Option<Vec<LineKind>> {
    if !cfg.tree_sitter.enable {
        return None;
    }
    let ts = crate::parse::treesitter::classify(ext, text)?;
    Some(ts.into_iter().map(|k| match k {
        crate::parse::treesitter::TsLine::Code => LineKind::Code,
        crate::parse::treesitter::TsLine::Blank => LineKind::Blank,
        crate::parse::treesitter::TsLine::CommentOnly(c) => LineKind::CommentOnly(c),
        crate::parse::treesitter::TsLine::CommentInline(c) => LineKind::CommentInline(c),
    }).collect())
}

#[cfg(not(feature = "tree-sitter"))]
fn ts_classify_if_enabled(_cfg: &Config, _ext: &str, _text: &str) -> Option<Vec<LineKind>> {
    None
}

fn classify_lines(lines: &[&str], syntax: Option<&CommentSyntax>) -> Vec<LineKind> {
    let Some(syn) = syntax else {
        return lines.iter().map(|_| LineKind::MarkdownBody).collect();
    };
    let mut out = Vec::with_capacity(lines.len());
    let mut in_block = false;
    let block = syn.block.as_ref();
    for raw in lines {
        let trimmed_start = raw.trim_start();
        let leading = raw.len() - trimmed_start.len();
        if !in_block && trimmed_start.is_empty() {
            out.push(LineKind::Blank);
            continue;
        }
        if in_block {
            if let Some((_, close)) = block {
                if raw.contains(close.as_str()) {
                    in_block = false;
                }
            }
            out.push(LineKind::CommentOnly(0));
            continue;
        }
        if let Some(line_marker) = syn.line.as_deref() {
            if trimmed_start.starts_with(line_marker) {
                let start = leading + line_marker.len();
                out.push(LineKind::CommentOnly(start));
                continue;
            }
            if let Some(pos) = raw.find(line_marker) {
                let start = pos + line_marker.len();
                out.push(LineKind::CommentInline(start));
                continue;
            }
        }
        if let Some((open, close)) = block {
            if trimmed_start.starts_with(open.as_str()) {
                if raw[leading..].contains(close.as_str()) {
                    out.push(LineKind::CommentOnly(leading + open.len()));
                } else {
                    in_block = true;
                    out.push(LineKind::CommentOnly(leading + open.len()));
                }
                continue;
            }
            if let Some(pos) = raw.find(open.as_str()) {
                let start = pos + open.len();
                if !raw[start..].contains(close.as_str()) { in_block = true; }
                out.push(LineKind::CommentInline(start));
                continue;
            }
        }
        out.push(LineKind::Code);
    }
    out
}

fn classify_markdown_lines(lines: &[&str]) -> Vec<LineKind> {
    let mut out = Vec::with_capacity(lines.len());
    let mut in_html = false;
    for raw in lines {
        let t = raw.trim_start();
        if in_html {
            if raw.contains("-->") { in_html = false; }
            out.push(LineKind::HtmlComment);
            continue;
        }
        if t.starts_with("<!--") {
            if !raw.contains("-->") { in_html = true; }
            out.push(LineKind::HtmlComment);
            continue;
        }
        if t.starts_with('#') {
            out.push(LineKind::Heading);
            continue;
        }
        out.push(LineKind::MarkdownBody);
    }
    out
}

// implements REQ-006
fn find_target_line(lines: &[&str], kinds: &[LineKind], from: usize) -> usize {
    for i in (from + 1)..lines.len() {
        match kinds[i] {
            LineKind::Code => return i + 1,
            LineKind::CommentInline(_) => return i + 1,
            LineKind::CommentOnly(_) => continue,
            LineKind::Blank => continue,
            LineKind::MarkdownBody | LineKind::Heading | LineKind::HtmlComment => {
                if !lines[i].trim().is_empty() { return i + 1; }
            }
        }
    }
    from + 1
}
