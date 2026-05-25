use crate::store::{Edge, Issue, Node, Store};
use anyhow::Result;
use serde::Serialize;

#[derive(Debug, Serialize)]
pub struct ShowResult {
    pub node: Node,
    pub incoming: Vec<Edge>,
    pub outgoing: Vec<Edge>,
    pub issues: Vec<Issue>,
}

pub fn show(store: &Store, id: &str) -> Result<Option<ShowResult>> {
    let Some(node) = store.get_node(id)? else { return Ok(None); };
    let edges = store.all_edges()?;
    let incoming = edges.iter().filter(|e| e.dst_node == id).cloned().collect();
    let outgoing = edges.iter().filter(|e| e.src_node == id).cloned().collect();
    let issues = store.all_issues()?.into_iter()
        .filter(|i| i.file == node.def_file)
        .collect();
    Ok(Some(ShowResult { node, incoming, outgoing, issues }))
}
