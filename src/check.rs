use crate::config::Config;
use crate::store::{Issue, Store};
use anyhow::Result;
use std::collections::{BTreeMap, HashMap, HashSet};

pub const SPINE_VERBS: &[&str] = &["implements", "verifies", "refines"];

// implements REQ-016
// implements REQ-017
pub fn check(store: &Store, cfg: &Config) -> Result<Vec<Issue>> {
    let mut out = store.all_issues()?;
    out.extend(duplicate_definitions(store)?);
    out.extend(dangling_refs(store)?);
    out.extend(type_mismatches(store)?);
    out.extend(refines_cycles(store)?);
    out.extend(unverified_with_code(store)?);
    out.extend(orphan_warnings(store)?);
    apply_promotions(&mut out, cfg);
    Ok(out)
}

/// One DUP_DEF per id defined more than once, anchored at its first definition.
fn duplicate_definitions(store: &Store) -> Result<Vec<Issue>> {
    let mut sites: BTreeMap<String, Vec<(String, i64)>> = BTreeMap::new();
    for n in store.all_nodes()? {
        sites.entry(n.id).or_default().push((n.def_file, n.def_line));
    }
    let mut out = Vec::new();
    for (id, mut defs) in sites {
        if defs.len() < 2 { continue; }
        defs.sort();
        let others: Vec<String> = defs[1..].iter().map(|(f, l)| format!("{f}:{l}")).collect();
        out.push(Issue {
            code: "DUP_DEF".into(),
            severity: "error".into(),
            file: defs[0].0.clone(),
            line: Some(defs[0].1),
            message: format!("duplicate definition of {id}; also defined at {}", others.join(", ")),
        });
    }
    Ok(out)
}

fn dangling_refs(store: &Store) -> Result<Vec<Issue>> {
    let nodes: HashSet<String> = store.all_nodes()?.into_iter().map(|n| n.id).collect();
    let mut out = Vec::new();
    for e in store.all_edges()? {
        if !nodes.contains(&e.dst_node) {
            let code = if e.verb == "refers_to" { "DANGLING_REFERS_TO" } else { "DANGLING_REF" };
            let severity = if e.verb == "refers_to" { "warn" } else { "error" };
            out.push(Issue {
                code: code.into(),
                severity: severity.into(),
                file: e.src_file.clone(),
                line: Some(e.src_line),
                message: format!("reference to undefined {}", e.dst_node),
            });
        }
    }
    Ok(out)
}

// implements REQ-021
fn type_mismatches(store: &Store) -> Result<Vec<Issue>> {
    let kinds: HashMap<String, String> = store.all_nodes()?.into_iter()
        .map(|n| (n.id, n.kind)).collect();
    let mut out = Vec::new();
    for e in store.all_edges()? {
        let src_kind = kinds.get(&e.src_node).cloned().unwrap_or_default();
        let dst_kind = kinds.get(&e.dst_node).cloned().unwrap_or_default();
        if src_kind.is_empty() || dst_kind.is_empty() { continue; }
        let allowed = match e.verb.as_str() {
            "refines" => src_kind == "requirement" && dst_kind == "requirement",
            "implements" => (src_kind == "code" || src_kind == "design") && (dst_kind == "requirement" || (src_kind == "code" && dst_kind == "design")),
            "verifies" => src_kind == "test" && (dst_kind == "requirement" || dst_kind == "code"),
            "depends_on" => src_kind == "code" && dst_kind == "code",
            "refers_to" => true,
            _ => true,
        };
        if !allowed {
            out.push(Issue {
                code: "TYPE_MISMATCH".into(),
                severity: "error".into(),
                file: e.src_file.clone(),
                line: Some(e.src_line),
                message: format!(
                    "{verb} from {src_kind} to {dst_kind} is not allowed",
                    verb = e.verb,
                ),
            });
        }
    }
    Ok(out)
}

// implements REQ-020
fn refines_cycles(store: &Store) -> Result<Vec<Issue>> {
    let mut adj: HashMap<String, Vec<String>> = HashMap::new();
    for e in store.all_edges()? {
        if e.verb == "refines" {
            adj.entry(e.src_node).or_default().push(e.dst_node);
        }
    }
    let mut out = Vec::new();
    let mut color: HashMap<String, u8> = HashMap::new();
    for start in adj.keys().cloned().collect::<Vec<_>>() {
        if color.get(&start).copied().unwrap_or(0) != 0 { continue; }
        let mut stack: Vec<(String, usize)> = vec![(start.clone(), 0)];
        color.insert(start.clone(), 1);
        while let Some((node, idx)) = stack.last().cloned() {
            let children = adj.get(&node).cloned().unwrap_or_default();
            if idx < children.len() {
                let next = children[idx].clone();
                let last = stack.last_mut().unwrap();
                last.1 += 1;
                let c = color.get(&next).copied().unwrap_or(0);
                if c == 1 {
                    out.push(Issue {
                        code: "REFINES_CYCLE".into(),
                        severity: "error".into(),
                        file: "".into(),
                        line: None,
                        message: format!("refines cycle through {next}"),
                    });
                } else if c == 0 {
                    color.insert(next.clone(), 1);
                    stack.push((next, 0));
                }
            } else {
                color.insert(node, 2);
                stack.pop();
            }
        }
    }
    Ok(out)
}

fn unverified_with_code(store: &Store) -> Result<Vec<Issue>> {
    let mut incoming: HashMap<String, HashSet<String>> = HashMap::new();
    for e in store.all_edges()? {
        incoming.entry(e.dst_node).or_default().insert(e.verb);
    }
    let mut out = Vec::new();
    for n in store.all_nodes()? {
        if n.kind != "requirement" { continue; }
        let inc = incoming.get(&n.id);
        let has_impl = inc.map(|s| s.contains("implements")).unwrap_or(false);
        let has_verify = inc.map(|s| s.contains("verifies")).unwrap_or(false);
        if has_impl && !has_verify {
            out.push(Issue {
                code: "UNVERIFIED_WITH_CODE".into(),
                severity: "warn".into(),
                file: n.def_file.clone(),
                line: Some(n.def_line),
                message: format!("{} has implementing code but no verifying test", n.id),
            });
        }
    }
    Ok(out)
}

pub fn is_orphan(node: &crate::store::Node, by_id: &HashMap<String, crate::store::Node>,
                 outgoing: &HashMap<String, Vec<String>>,
                 incoming: &HashMap<String, Vec<String>>) -> bool {
    fn reaches(start: &str, want: &str,
               by_id: &HashMap<String, crate::store::Node>,
               adj: &HashMap<String, Vec<String>>) -> bool {
        let mut visited: HashSet<String> = HashSet::new();
        let mut stack = vec![start.to_string()];
        while let Some(id) = stack.pop() {
            if !visited.insert(id.clone()) { continue; }
            if id != start {
                if let Some(n) = by_id.get(&id) {
                    if n.kind == want { return true; }
                }
            }
            for next in adj.get(&id).cloned().unwrap_or_default() {
                stack.push(next);
            }
        }
        false
    }
    match node.kind.as_str() {
        "requirement" => !reaches(&node.id, "test", by_id, incoming),
        "test" | "code" | "design" => !reaches(&node.id, "requirement", by_id, outgoing),
        _ => false,
    }
}

#[allow(clippy::type_complexity)]
pub fn spine_adjacency(store: &Store)
    -> Result<(HashMap<String, Vec<String>>, HashMap<String, Vec<String>>)> {
    let mut outgoing: HashMap<String, Vec<String>> = HashMap::new();
    let mut incoming: HashMap<String, Vec<String>> = HashMap::new();
    for e in store.all_edges()? {
        if SPINE_VERBS.contains(&e.verb.as_str()) {
            outgoing.entry(e.src_node.clone()).or_default().push(e.dst_node.clone());
            incoming.entry(e.dst_node).or_default().push(e.src_node);
        }
    }
    Ok((outgoing, incoming))
}

fn orphan_warnings(store: &Store) -> Result<Vec<Issue>> {
    let (outgoing, incoming) = spine_adjacency(store)?;
    let nodes = store.all_nodes()?;
    let by_id: HashMap<String, crate::store::Node> =
        nodes.iter().map(|n| (n.id.clone(), n.clone())).collect();
    let mut out = Vec::new();
    for n in &nodes {
        let code = match n.kind.as_str() {
            "code" => "ORPHAN_CODE",
            "design" => "ORPHAN_DESIGN",
            "test" => "ORPHAN_TEST",
            _ => continue,
        };
        if is_orphan(n, &by_id, &outgoing, &incoming) {
            out.push(Issue {
                code: code.into(),
                severity: "warn".into(),
                file: n.def_file.clone(),
                line: Some(n.def_line),
                message: format!("{} has no spine-edge path to a Requirement", n.id),
            });
        }
    }
    Ok(out)
}

// implements REQ-023
fn apply_promotions(issues: &mut [Issue], cfg: &Config) {
    for issue in issues.iter_mut() {
        if let Some(v) = cfg.check.promote.get(&issue.code) {
            if v == "error" { issue.severity = "error".into(); }
        }
    }
}
