use crate::store::Store;
use anyhow::Result;
use serde::Serialize;
use std::collections::HashMap;

pub const DEFAULT_MAX_DEPTH: usize = 8;
pub const DEFAULT_PRINT_CAP: usize = 10;

#[derive(Debug, Serialize)]
pub struct PathResult {
    pub paths: Vec<Vec<String>>,
    pub truncated: bool,
}

/// Enumerate simple paths between `from` and any node matching `to_pattern`.
///
/// Spine edges (`implements`, `verifies`, `refines`) are treated as
/// **undirected** for pathfinding: the adjacency list inserts both
/// `(src -> dst)` and `(dst -> src)`. This is deliberate so callers can
/// query for paths regardless of which end they're starting from; the
/// existing test suite (e.g. `query_test.rs`) relies on this behavior.
// implements REQ-019
pub fn paths(
    store: &Store,
    from: &str,
    to_pattern: &str,
    max_depth: usize,
    print_cap: Option<usize>,
) -> Result<PathResult> {
    let edges = store.all_edges()?;
    let nodes: Vec<String> = store.all_nodes()?.into_iter().map(|n| n.id).collect();
    let spine = ["implements", "verifies", "refines"];
    use std::collections::BTreeSet;
    let mut adj: HashMap<String, BTreeSet<String>> = HashMap::new();
    for e in &edges {
        if spine.iter().any(|s| *s == e.verb) {
            adj.entry(e.src_node.clone()).or_default().insert(e.dst_node.clone());
            adj.entry(e.dst_node.clone()).or_default().insert(e.src_node.clone());
        }
    }
    let adj: HashMap<String, Vec<String>> = adj.into_iter()
        .map(|(k, v)| (k, v.into_iter().collect())).collect();
    let targets: Vec<String> = nodes.into_iter().filter(|n| matches(n, to_pattern)).collect();
    let mut results: Vec<Vec<String>> = Vec::new();
    let mut current = vec![from.to_string()];
    dfs(&adj, from, &targets, max_depth, &mut current, &mut results);
    results.sort();
    results.dedup();
    results.sort_by_key(|p| p.len());
    let truncated = print_cap.map(|c| results.len() > c).unwrap_or(false);
    if let Some(c) = print_cap { results.truncate(c); }
    Ok(PathResult { paths: results, truncated })
}

fn matches(id: &str, pattern: &str) -> bool {
    if let Some(prefix) = pattern.strip_suffix('*') {
        id.starts_with(prefix)
    } else {
        id == pattern
    }
}

fn dfs(
    adj: &HashMap<String, Vec<String>>,
    here: &str,
    targets: &[String],
    max_depth: usize,
    current: &mut Vec<String>,
    out: &mut Vec<Vec<String>>,
) {
    if targets.iter().any(|t| t == here) && current.len() > 1 {
        out.push(current.clone());
        return;
    }
    if current.len() > max_depth { return; }
    for next in adj.get(here).cloned().unwrap_or_default() {
        if current.contains(&next) { continue; }
        current.push(next.clone());
        dfs(adj, &next, targets, max_depth, current, out);
        current.pop();
    }
}
