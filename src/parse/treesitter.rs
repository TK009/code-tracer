//! AST-based comment classification using tree-sitter.
//!
//! When `[tree_sitter] enable = true` and the `tree-sitter` Cargo feature is
//! compiled, supported file types route through this module instead of the
//! heuristic line classifier in `parse::comment::classify_lines`.
//!
//! The point (per REQ-010): mentions inside string literals must NOT be
//! detected, so this classifier marks only the byte ranges covered by
//! tree-sitter `line_comment` / `block_comment` nodes as comment lines.

#![cfg(feature = "tree-sitter")]

use tree_sitter::{Parser, Tree};

/// Per-line classification produced by walking the AST. The line-relative
/// `start` column points at the byte position of the first character after
/// the comment opener (e.g. just after `//` or `/*`) on that line. For a
/// block comment spanning multiple lines, intermediate lines have `start = 0`.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum TsLine {
    Code,
    CommentOnly(usize),
    CommentInline(usize),
    Blank,
}

/// Returns Some(per-line classification) for supported extensions, None for
/// unsupported ones (caller should fall back to the heuristic path).
// implements REQ-010
pub fn classify(ext: &str, text: &str) -> Option<Vec<TsLine>> {
    let lang = language_for(ext)?;
    let mut parser = Parser::new();
    parser.set_language(&lang).ok()?;
    let tree: Tree = parser.parse(text, None)?;
    Some(classify_with_tree(text, &tree))
}

fn language_for(ext: &str) -> Option<tree_sitter::Language> {
    match ext {
        "rs" => Some(tree_sitter_rust::language()),
        _ => None,
    }
}

fn classify_with_tree(text: &str, tree: &Tree) -> Vec<TsLine> {
    let lines: Vec<&str> = text.lines().collect();
    let mut out: Vec<TsLine> = lines
        .iter()
        .map(|l| if l.trim().is_empty() { TsLine::Blank } else { TsLine::Code })
        .collect();

    let line_starts = line_start_offsets(text);
    let mut cursor = tree.walk();
    let mut stack = vec![tree.root_node()];
    while let Some(node) = stack.pop() {
        let kind = node.kind();
        if kind == "line_comment" || kind == "block_comment" {
            mark_comment(&line_starts, &lines, node.start_byte(), node.end_byte(), &mut out);
            continue;
        }
        for child in node.children(&mut cursor) {
            stack.push(child);
        }
    }
    out
}

fn line_start_offsets(text: &str) -> Vec<usize> {
    let mut starts = vec![0usize];
    for (i, b) in text.bytes().enumerate() {
        if b == b'\n' {
            starts.push(i + 1);
        }
    }
    starts
}

fn mark_comment(
    line_starts: &[usize],
    lines: &[&str],
    start: usize,
    end: usize,
    out: &mut [TsLine],
) {
    let start_line = line_for_offset(line_starts, start);
    let end_line = line_for_offset(line_starts, end.saturating_sub(1).max(start));
    for line_idx in start_line..=end_line {
        if line_idx >= out.len() {
            break;
        }
        let line_start = line_starts[line_idx];
        let raw = lines[line_idx];
        // The "interior start" is the byte offset within the line at which
        // we should begin scanning for IDs. For the first line of the
        // comment that is `start - line_start` plus the length of the opener
        // (// or /*); we approximate by just using `start - line_start`,
        // since the existing regex tolerates the leading `//` / `/*` chars.
        let col = start.saturating_sub(line_start).min(raw.len());

        // Decide CommentOnly vs CommentInline based on whether anything
        // non-whitespace precedes the comment on this line.
        let is_first_line = line_idx == start_line;
        let new_kind = if is_first_line {
            let prefix = &raw[..col];
            if prefix.trim().is_empty() {
                TsLine::CommentOnly(col)
            } else {
                TsLine::CommentInline(col)
            }
        } else {
            TsLine::CommentOnly(0)
        };

        // Promote in priority: CommentInline > CommentOnly > Code > Blank.
        out[line_idx] = match (out[line_idx], new_kind) {
            (TsLine::CommentInline(_), _) => out[line_idx],
            (_, TsLine::CommentInline(_)) => new_kind,
            (TsLine::CommentOnly(_), _) => out[line_idx],
            (_, _) => new_kind,
        };
    }
}

fn line_for_offset(line_starts: &[usize], offset: usize) -> usize {
    match line_starts.binary_search(&offset) {
        Ok(i) => i,
        Err(i) => i.saturating_sub(1),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn comment_in_string_literal_is_not_classified_as_comment() {
        let src = r#"
fn main() {
    let s = "// implements REQ-{1}";
    // implements REQ-{2}
    let _ = s;
}
"#;
        let lines = classify("rs", src).expect("rust supported");
        // Lines are 1-indexed in the source: line 3 is the string literal,
        // line 4 is the actual comment. classify() returns 0-indexed.
        let kinds: Vec<&str> = lines
            .iter()
            .map(|k| match k {
                TsLine::Code => "code",
                TsLine::CommentOnly(_) => "co",
                TsLine::CommentInline(_) => "ci",
                TsLine::Blank => "blank",
            })
            .collect();
        // Index 2 holds `let s = "// implements REQ-{1}";` — must be Code,
        // not a comment, even though it contains `// implements REQ-{1}`.
        assert_eq!(kinds[2], "code", "string literal must not be classified as comment");
        // Index 3 holds `    // implements REQ-{2}` — must be CommentOnly.
        assert_eq!(kinds[3], "co", "real comment must be classified as comment");
    }

    #[test]
    fn block_comment_spans_multiple_lines() {
        let src = "fn x() {\n    /* implements\n       REQ-7 */\n}\n";
        let lines = classify("rs", src).unwrap();
        assert!(matches!(lines[1], TsLine::CommentOnly(_)));
        assert!(matches!(lines[2], TsLine::CommentOnly(_)));
    }

    #[test]
    fn inline_trailing_comment_is_inline() {
        let src = "fn foo() {} // implements REQ-3\n";
        let lines = classify("rs", src).unwrap();
        assert!(matches!(lines[0], TsLine::CommentInline(_)));
    }

    #[test]
    fn unsupported_extension_returns_none() {
        assert!(classify("py", "# implements REQ-{1}\n").is_none());
    }
}
