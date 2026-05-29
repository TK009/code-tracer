use crate::config::Config;
use anyhow::Result;
use globset::{Glob, GlobSetBuilder};
use ignore::WalkBuilder;
use std::path::{Path, PathBuf};

pub fn walk(root: &Path, cfg: &Config) -> Result<Vec<PathBuf>> {
    let mut include = GlobSetBuilder::new();
    for p in &cfg.scan.include { include.add(Glob::new(p)?); }
    let include = include.build()?;
    let mut exclude = GlobSetBuilder::new();
    for p in &cfg.scan.exclude { exclude.add(Glob::new(p)?); }
    let exclude = exclude.build()?;

    let mut out = Vec::new();
    for entry in WalkBuilder::new(root).hidden(true).add_custom_ignore_filename(".gitignore").build() {
        let entry = entry?;
        if !entry.file_type().map(|t| t.is_file()).unwrap_or(false) { continue; }
        let path = entry.path();
        let rel = path.strip_prefix(root).unwrap_or(path);
        let rel_str = rel.to_string_lossy();
        if !include.is_match(rel_str.as_ref()) { continue; }
        if exclude.is_match(rel_str.as_ref()) { continue; }
        out.push(rel.to_path_buf());
    }
    out.sort();
    Ok(out)
}

use git2::Repository;

// implements REQ-014
pub fn git_changed_files(root: &Path, since: &str) -> Option<Vec<PathBuf>> {
    let repo = Repository::discover(root).ok()?;
    let head = repo.head().ok()?.peel_to_commit().ok()?;
    let since_oid = repo.revparse_single(since).ok()?.id();
    let since_commit = repo.find_commit(since_oid).ok()?;
    let diff = repo.diff_tree_to_tree(
        Some(&since_commit.tree().ok()?),
        Some(&head.tree().ok()?),
        None,
    ).ok()?;
    let mut files: Vec<PathBuf> = Vec::new();
    // For renames git reports `old_file` and `new_file` as different paths;
    // we want both endpoints in the candidate set so whichever side is on
    // disk gets re-parsed. The trailing sort + dedup drops any duplicates
    // from non-rename deltas (where old/new are the same).
    diff.foreach(&mut |d, _| {
        if let Some(p) = d.new_file().path() { files.push(p.to_path_buf()); }
        if let Some(p) = d.old_file().path() { files.push(p.to_path_buf()); }
        true
    }, None, None, None).ok()?;
    let mut opts = git2::StatusOptions::new();
    opts.include_untracked(true);
    if let Ok(statuses) = repo.statuses(Some(&mut opts)) {
        for entry in statuses.iter() {
            if let Some(p) = entry.path() { files.push(PathBuf::from(p)); }
        }
    }
    files.sort();
    files.dedup();
    Some(files)
}

pub fn head_commit(root: &Path) -> Option<String> {
    let repo = Repository::discover(root).ok()?;
    let head = repo.head().ok()?.peel_to_commit().ok()?;
    Some(head.id().to_string())
}
