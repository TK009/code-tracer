pub mod human;
pub mod json;

use crate::store::Issue;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format { Human, Json }

impl std::str::FromStr for Format {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "human" => Ok(Format::Human),
            "json" => Ok(Format::Json),
            other => Err(format!("unknown format: {other}")),
        }
    }
}

pub fn summary_line(scanned: usize, nodes: usize, edges: usize, issues_count: &[Issue]) -> String {
    let errors = issues_count.iter().filter(|i| i.severity == "error").count();
    let warns = issues_count.iter().filter(|i| i.severity == "warn").count();
    format!(
        "scanned {scanned} files, {nodes} nodes, {edges} edges, {} issues ({errors} errors, {warns} warnings)",
        issues_count.len()
    )
}
