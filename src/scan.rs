use crate::config::Config;
use crate::fingerprint::{decide, full, Decision};
use crate::parse::parse;
use crate::resolve::{format_ambig_issue, parse_code_ref, resolve, Resolution};
use crate::store::{Edge, FileContribution, Issue, Store};
use crate::walk::walk;
use anyhow::Result;
use std::path::{Path, PathBuf};

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct ScanStats {
    pub scanned: usize,
    pub changed: usize,
    pub deleted: usize,
}

// TODO(I6): The git fast-path can leave stale resolved edges. When file B
// changes (line numbers shift), file A's edges that have already been
// rewritten to `code:B:<old-line>` are not re-resolved because A itself is
// unchanged and so is skipped. The cleanest fix is to stop storing resolved
// IDs and always resolve at query time. A simpler middle ground is to
// invalidate any file whose edges reference a changed file. See the
// `#[ignore]`d test `git_fast_path_re_resolves_stale_line_form` in
// tests/scan_test.rs documenting the failing scenario.
// implements REQ-001
pub fn scan(root: &Path, store: &mut Store, cfg: &Config) -> Result<ScanStats> {
    let cfg_hash = cfg.hash();
    let prior_cfg = store.get_meta("config_hash")?;
    let force_all = prior_cfg.as_deref() != Some(cfg_hash.as_str());
    store.set_meta("config_hash", &cfg_hash)?;

    let all_files = walk(root, cfg)?;
    let candidate_set: Option<std::collections::HashSet<PathBuf>> = if force_all {
        None
    } else if let Some(since) = store.get_meta("last_scanned_commit")? {
        crate::walk::git_changed_files(root, &since)
            .map(|v| v.into_iter().collect())
    } else { None };

    let mut stats = ScanStats::default();
    let mut seen: Vec<String> = Vec::with_capacity(all_files.len());

    for rel in &all_files {
        let rel_str = rel.to_string_lossy().to_string();
        seen.push(rel_str.clone());
    }

    for rel in all_files {
        let abs = root.join(&rel);
        let rel_str = rel.to_string_lossy().to_string();
        let in_candidate_set = candidate_set.as_ref().map(|s| s.contains(&rel)).unwrap_or(true);
        let prior = store.get_fingerprint(&rel_str)?;

        if !force_all && !in_candidate_set {
            if let Some(p) = &prior {
                let m = std::fs::metadata(&abs)?;
                let size = m.len() as i64;
                let mtime = m.modified()?.duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_secs() as i64;
                if p.size == size && p.mtime == mtime {
                    stats.scanned += 1;
                    continue;
                }
            }
        }

        let cur = full(&abs, &rel_str)?;
        let decision = if force_all { Decision::Changed(cur.clone()) } else { decide(prior.as_ref(), cur.clone()) };
        match decision {
            Decision::Unchanged => {}
            Decision::Changed(fp) => {
                let bytes = std::fs::read(&abs)?;
                let contrib = parse(Path::new(&rel_str), &bytes, cfg);
                store.replace_file(FileContribution {
                    fingerprint: &fp,
                    nodes: &contrib.nodes,
                    edges: &contrib.edges,
                    issues: &contrib.issues,
                })?;
                stats.changed += 1;
            }
        }
        stats.scanned += 1;
    }

    let known: Vec<String> = files_in_store(store)?;
    for k in known {
        if !seen.iter().any(|s| s == &k) {
            store.delete_file(&k)?;
            stats.deleted += 1;
        }
    }

    if let Some(head) = crate::walk::head_commit(root) {
        store.set_meta("last_scanned_commit", &head)?;
    }
    resolve_references(store)?;
    Ok(stats)
}

fn resolve_references(store: &mut Store) -> Result<()> {
    let edges = store.all_edges()?;
    use std::collections::HashMap;
    let mut by_file: HashMap<String, Vec<Edge>> = HashMap::new();
    for e in edges { by_file.entry(e.src_file.clone()).or_default().push(e); }

    for (src_file, file_edges) in by_file {
        let mut rewrote = false;
        let mut new_edges: Vec<Edge> = Vec::with_capacity(file_edges.len());
        let mut new_issues: Vec<Issue> = Vec::new();
        for e in file_edges {
            let Some((target_file, name)) = parse_code_ref(&e.dst_node) else {
                new_edges.push(e);
                continue;
            };
            match resolve(store, target_file, name)? {
                Resolution::Unique(id) => {
                    rewrote = true;
                    new_edges.push(Edge { dst_node: id, ..e });
                }
                Resolution::Ambiguous { candidates } => {
                    rewrote = true;
                    new_issues.push(format_ambig_issue(&e.src_file, e.src_line, target_file, name, &candidates));
                }
                Resolution::NotFound => {
                    new_edges.push(e);
                }
            }
        }
        if !rewrote { continue; }
        let Some(fp) = store.get_fingerprint(&src_file)? else { continue };
        let nodes = store.nodes_in_file(&src_file)?;
        let mut existing_issues = store.issues_in_file(&src_file)?;
        existing_issues.extend(new_issues);
        store.replace_file(FileContribution {
            fingerprint: &fp,
            nodes: &nodes,
            edges: &new_edges,
            issues: &existing_issues,
        })?;
    }
    Ok(())
}

fn files_in_store(store: &Store) -> Result<Vec<String>> {
    let mut stmt = store.conn().prepare("SELECT path FROM files")?;
    let rows = stmt.query_map([], |row| row.get::<_, String>(0))?;
    Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
}

pub fn force_rescan(root: &Path, store: &mut Store, cfg: &Config) -> Result<ScanStats> {
    store.conn().execute("DELETE FROM files", [])?;
    scan(root, store, cfg)
}

// implements REQ-028
pub fn cache_path(root: &Path) -> PathBuf {
    root.join(".trace/cache.db")
}
