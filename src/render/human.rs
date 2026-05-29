use crate::query::{OrphansResult, PathResult, ShowResult};
use crate::store::Issue;
use std::fmt::Write;

// implements REQ-024
pub fn render_check(issues: &[Issue]) -> String {
    let mut out = String::new();
    if issues.is_empty() {
        out.push_str("issues: (none)\n");
        return out;
    }
    out.push_str("issues:\n");
    for i in issues {
        let line = i.line.map(|n| n.to_string()).unwrap_or_default();
        let loc = if line.is_empty() { i.file.clone() } else { format!("{}:{}", i.file, line) };
        let _ = writeln!(out, "  [{}] {} -- {} ({})", i.severity, i.code, i.message, loc);
    }
    out
}

pub fn render_show(r: &ShowResult) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "node: {} ({}) {}:{}", r.node.id, r.node.kind, r.node.def_file, r.node.def_line);
    if let Some(t) = &r.node.title {
        let _ = writeln!(out, "title: {}", t);
    }
    out.push_str("incoming:\n");
    if r.incoming.is_empty() { out.push_str("  (none)\n"); }
    for e in &r.incoming {
        let _ = writeln!(out, "  {} <- {} {}:{}", e.verb, e.src_node, e.src_file, e.src_line);
    }
    out.push_str("outgoing:\n");
    if r.outgoing.is_empty() { out.push_str("  (none)\n"); }
    for e in &r.outgoing {
        let _ = writeln!(out, "  {} -> {} {}:{}", e.verb, e.dst_node, e.src_file, e.src_line);
    }
    out.push_str("issues:\n");
    if r.issues.is_empty() { out.push_str("  (none)\n"); }
    for i in &r.issues {
        let line = i.line.map(|n| n.to_string()).unwrap_or_default();
        let loc = if line.is_empty() { i.file.clone() } else { format!("{}:{}", i.file, line) };
        let _ = writeln!(out, "  [{}] {} -- {} ({})", i.severity, i.code, i.message, loc);
    }
    out
}

pub fn render_path(r: &PathResult) -> String {
    let mut out = String::new();
    if r.paths.is_empty() { out.push_str("paths: (none)\n"); return out; }
    out.push_str("paths:\n");
    for (i, p) in r.paths.iter().enumerate() {
        // Use " > " (ASCII per REQ-024) so the separator doesn't collide
        // with " -- " used between issue code and message in render_check.
        let _ = writeln!(out, "  {}. {}", i + 1, p.join(" > "));
    }
    if r.truncated { out.push_str("(more paths omitted; pass --all)\n"); }
    out
}

pub fn render_orphans(r: &OrphansResult) -> String {
    let mut out = String::new();
    if r.orphans.is_empty() { out.push_str("orphans: (none)\n"); return out; }
    out.push_str("orphans:\n");
    for n in &r.orphans {
        let _ = writeln!(out, "  {} ({}) {}:{}", n.id, n.kind, n.def_file, n.def_line);
    }
    out
}
