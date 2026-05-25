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
    for entry in WalkBuilder::new(root).hidden(false).add_custom_ignore_filename(".gitignore").build() {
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
