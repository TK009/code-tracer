use crate::config::Config;
use regex::Regex;
use std::sync::OnceLock;

/// The id grammar `<PREFIX>-<tail>`, compiled once per tail mode. The tail is
/// one word of `[A-Za-z0-9_]`; with `[ids] hyphenated_tail = true` it is one
/// or more such words joined by single hyphens.
pub struct IdSyntax {
    /// The tail grammar as a regex fragment, also shown in UNSUPPORTED_ID.
    pub tail_pattern: &'static str,
    tail: Regex,
    pub mention: Regex,
    pub leading_verb: Regex,
    pub heading: Regex,
}

impl IdSyntax {
    // implements REQ-031
    pub fn for_config(cfg: &Config) -> &'static IdSyntax {
        static WORD: OnceLock<IdSyntax> = OnceLock::new();
        static HYPHENATED: OnceLock<IdSyntax> = OnceLock::new();
        let hyphenated = cfg.ids.hyphenated_tail;
        let cell = if hyphenated { &HYPHENATED } else { &WORD };
        cell.get_or_init(|| Self::build(hyphenated))
    }

    fn build(hyphenated: bool) -> Self {
        let (tail_pattern, title_sep) = if hyphenated {
            // A hyphen inside the id is not a title separator; only one after
            // whitespace is (`### <id> - Title`).
            (
                r"[A-Za-z0-9_]+(?:-[A-Za-z0-9_]+)*",
                r"(?:\s*[:\u{2014}\u{2013}]|\s+-)",
            )
        } else {
            (r"[A-Za-z0-9_]+", r"\s*[:\u{2014}\u{2013}\-]")
        };
        let re = |s: String| Regex::new(&s).unwrap();
        Self {
            tail_pattern,
            tail: re(format!("^{tail_pattern}$")),
            mention: re(format!(r"\b(?P<id>[A-Z][A-Z0-9_]*-{tail_pattern})\b")),
            leading_verb: re(format!(
                r"^\s*(?P<verb>[a-z_]+)\s+(?P<id>[A-Z][A-Z0-9_]*-{tail_pattern})\b"
            )),
            heading: re(format!(
                r"^(#+)\s+([A-Za-z][A-Za-z0-9_]*)-([A-Za-z0-9_]\S*?)(?:{title_sep}\s*(.*))?\s*$"
            )),
        }
    }

    pub fn well_formed_tail(&self, tail: &str) -> bool {
        self.tail.is_match(tail)
    }
}
