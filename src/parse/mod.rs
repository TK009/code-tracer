pub mod markdown;
pub mod comment;
pub mod ids;
pub mod verb;
#[cfg(feature = "tree-sitter")]
pub mod treesitter;

use crate::config::Config;
use crate::store::{Edge, Issue, Node};
use std::path::Path;

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Contributions {
    pub nodes: Vec<Node>,
    pub edges: Vec<Edge>,
    pub issues: Vec<Issue>,
}

pub fn parse(path: &Path, bytes: &[u8], cfg: &Config) -> Contributions {
    let mut out = Contributions::default();
    let path_str = path.to_string_lossy().into_owned();
    let text = match std::str::from_utf8(bytes) {
        Ok(s) => s,
        Err(_) => return out, // binary file, skip silently
    };

    let ext = path.extension().and_then(|s| s.to_str()).unwrap_or("");
    if ext == "md" {
        markdown::parse_headings(&path_str, text, cfg, &mut out);
        // markdown body mentions handled in Task 4 via comment::parse_mentions
    }
    comment::parse_mentions(&path_str, text, ext, cfg, &mut out);
    out
}
