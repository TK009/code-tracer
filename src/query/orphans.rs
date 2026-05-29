use crate::check::{is_orphan, spine_adjacency};
use crate::store::{Node, Store};
use anyhow::Result;
use serde::Serialize;
use std::collections::{HashMap, HashSet};

#[derive(Debug, Default)]
pub struct OrphansArgs<'a> {
    pub kind: Option<&'a str>,
    pub without: Option<&'a str>,
    pub unreferenced: bool,
}

#[derive(Debug, Serialize)]
pub struct OrphansResult {
    pub orphans: Vec<Node>,
}

// implements REQ-018
// implements REQ-030
pub fn orphans(store: &Store, args: &OrphansArgs<'_>) -> Result<OrphansResult> {
    let nodes = store.all_nodes()?;
    let edges = store.all_edges()?;

    if args.unreferenced {
        let any: HashSet<String> = edges.iter()
            .flat_map(|e| [e.src_node.clone(), e.dst_node.clone()]).collect();
        let result = nodes.into_iter()
            .filter(|n| args.kind.map(|k| k == n.kind).unwrap_or(true))
            .filter(|n| !any.contains(&n.id))
            .collect();
        return Ok(OrphansResult { orphans: result });
    }
    if let Some(without_kind) = args.without {
        let kinds_by_id: HashMap<String, String> =
            nodes.iter().map(|n| (n.id.clone(), n.kind.clone())).collect();
        let result: Vec<Node> = nodes.iter()
            .filter(|n| args.kind.map(|k| k == n.kind).unwrap_or(true))
            .filter(|n| {
                !edges.iter().any(|e|
                    e.dst_node == n.id
                    && kinds_by_id.get(&e.src_node).map(|k| k == without_kind).unwrap_or(false))
            })
            .cloned()
            .collect();
        return Ok(OrphansResult { orphans: result });
    }
    if let Some(kind) = args.kind {
        let result = nodes.into_iter().filter(|n| n.kind == kind).collect();
        return Ok(OrphansResult { orphans: result });
    }

    let (outgoing, incoming) = spine_adjacency(store)?;
    let by_id: HashMap<String, Node> = nodes.iter().map(|n| (n.id.clone(), n.clone())).collect();
    let result: Vec<Node> = nodes.iter()
        .filter(|n| is_orphan(n, &by_id, &outgoing, &incoming))
        .cloned()
        .collect();
    Ok(OrphansResult { orphans: result })
}
