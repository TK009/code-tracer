use crate::query::{OrphansResult, PathResult, ShowResult};
use crate::store::Issue;
use anyhow::Result;
use serde::Serialize;

#[derive(Serialize)]
struct CheckPayload<'a> { issues: &'a [Issue] }

// implements REQ-025
pub fn render_check(issues: &[Issue]) -> Result<String> {
    Ok(serde_json::to_string_pretty(&CheckPayload { issues })?)
}

pub fn render_show(r: &ShowResult) -> Result<String> {
    Ok(serde_json::to_string_pretty(r)?)
}

pub fn render_path(r: &PathResult) -> Result<String> {
    Ok(serde_json::to_string_pretty(r)?)
}

pub fn render_orphans(r: &OrphansResult) -> Result<String> {
    Ok(serde_json::to_string_pretty(r)?)
}
