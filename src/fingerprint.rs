use crate::store::FileFingerprint;
use anyhow::Result;
use std::path::Path;
use std::time::UNIX_EPOCH;

pub fn fast(path: &Path, rel: &str) -> Result<(i64, i64)> {
    let m = std::fs::metadata(path)?;
    let size = m.len() as i64;
    let mtime = m.modified()?.duration_since(UNIX_EPOCH).unwrap_or_default().as_secs() as i64;
    let _ = rel;
    Ok((size, mtime))
}

pub fn full(path: &Path, rel: &str) -> Result<FileFingerprint> {
    let bytes = std::fs::read(path)?;
    let m = std::fs::metadata(path)?;
    let size = m.len() as i64;
    let mtime = m.modified()?.duration_since(UNIX_EPOCH).unwrap_or_default().as_secs() as i64;
    let hash = blake3::hash(&bytes).to_hex().to_string();
    Ok(FileFingerprint { path: rel.to_string(), size, mtime, hash })
}

#[derive(Debug, PartialEq, Eq)]
pub enum Decision {
    Unchanged,
    Changed(FileFingerprint),
}

// implements REQ-013
pub fn decide(prior: Option<&FileFingerprint>, current_full: FileFingerprint) -> Decision {
    match prior {
        Some(p) if p.size == current_full.size && p.mtime == current_full.mtime && p.hash == current_full.hash => Decision::Unchanged,
        _ => Decision::Changed(current_full),
    }
}
