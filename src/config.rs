use anyhow::{anyhow, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct Config {
    #[serde(default)]
    pub scan: ScanConfig,
    #[serde(default)]
    pub classify: ClassifyConfig,
    #[serde(default)]
    pub ids: IdsConfig,
    #[serde(default)]
    pub verbs: VerbsConfig,
    #[serde(default)]
    pub comments: CommentsConfig,
    #[serde(default)]
    pub check: CheckConfig,
    #[serde(default)]
    pub tree_sitter: TreeSitterConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ScanConfig {
    #[serde(default = "default_include")]
    pub include: Vec<String>,
    #[serde(default = "default_exclude")]
    pub exclude: Vec<String>,
}

fn default_include() -> Vec<String> { vec!["**/*".to_string()] }
fn default_exclude() -> Vec<String> {
    vec![
        "target/**".to_string(),
        ".trace/**".to_string(),
        ".git/**".to_string(),
        ".hg/**".to_string(),
        ".svn/**".to_string(),
    ]
}

impl Default for ScanConfig {
    fn default() -> Self { Self { include: default_include(), exclude: default_exclude() } }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ClassifyConfig {
    #[serde(default = "default_tests")]
    pub tests: Vec<String>,
    #[serde(default = "default_code")]
    pub code: Vec<String>,
}

fn default_tests() -> Vec<String> {
    vec!["tests/**".to_string(), "**/*_test.*".to_string(), "**/test_*.*".to_string()]
}
fn default_code() -> Vec<String> {
    vec!["src/**".to_string(), "lib/**".to_string()]
}

impl Default for ClassifyConfig {
    fn default() -> Self { Self { tests: default_tests(), code: default_code() } }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct IdsConfig {
    /// Let the tail after the prefix hold more hyphen-joined words, as in
    /// `app-MAP-260-11`. Off by default: the tail ends at its first hyphen.
    #[serde(default)]
    pub hyphenated_tail: bool,
    #[serde(default = "default_prefixes")]
    pub prefixes: BTreeMap<String, String>,
}

// implements REQ-003
fn default_prefixes() -> BTreeMap<String, String> {
    let mut m = BTreeMap::new();
    m.insert("REQ".into(), "requirement".into());
    m.insert("DES".into(), "design".into());
    m.insert("TST".into(), "test".into());
    m
}

impl Default for IdsConfig {
    fn default() -> Self { Self { hyphenated_tail: false, prefixes: default_prefixes() } }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct VerbsConfig {
    #[serde(default = "default_verbs")]
    pub known: Vec<String>,
}

fn default_verbs() -> Vec<String> {
    ["implements", "verifies", "refers_to", "refines", "depends_on"]
        .iter().map(|s| s.to_string()).collect()
}

impl Default for VerbsConfig {
    fn default() -> Self { Self { known: default_verbs() } }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CommentSyntax {
    pub line: Option<String>,
    pub block: Option<(String, String)>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CommentsConfig {
    #[serde(default = "default_comments")]
    pub by_ext: BTreeMap<String, CommentSyntax>,
}

// implements REQ-008
fn default_comments() -> BTreeMap<String, CommentSyntax> {
    let line_slash = CommentSyntax { line: Some("//".into()), block: Some(("/*".into(), "*/".into())) };
    let line_hash = CommentSyntax { line: Some("#".into()), block: None };
    let mut m = BTreeMap::new();
    for ext in ["rs", "ts", "tsx", "js", "jsx", "go", "java", "c", "h", "cpp", "hpp", "cc"] {
        m.insert(ext.into(), line_slash.clone());
    }
    for ext in ["py", "sh", "rb"] {
        m.insert(ext.into(), line_hash.clone());
    }
    m.insert("md".into(), CommentSyntax { line: None, block: Some(("<!--".into(), "-->".into())) });
    m
}

impl Default for CommentsConfig {
    fn default() -> Self { Self { by_ext: default_comments() } }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct CheckConfig {
    /// Map of warning code -> "error" to promote. Anything else is a no-op.
    #[serde(default)]
    pub promote: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct TreeSitterConfig {
    #[serde(default)]
    pub enable: bool,
}

impl Config {
    pub fn load(path: &Path) -> Result<Self> {
        let bytes = std::fs::read_to_string(path)
            .map_err(|e| anyhow!("BAD_CONFIG: cannot read {}: {e}", path.display()))?;
        let cfg: Self = toml::from_str(&bytes)
            .map_err(|e| anyhow!("BAD_CONFIG: {}: {e}", path.display()))?;
        cfg.validate()?;
        Ok(cfg)
    }

    pub fn validate(&self) -> Result<()> {
        for prefix in self.ids.prefixes.keys() {
            if prefix != &prefix.to_uppercase() {
                return Err(anyhow!("BAD_CONFIG: id prefix '{prefix}' must be uppercase"));
            }
            if prefix.is_empty() {
                return Err(anyhow!("BAD_CONFIG: empty id prefix"));
            }
        }
        for v in self.check.promote.values() {
            if v != "error" {
                return Err(anyhow!("BAD_CONFIG: [check] promotion values must be \"error\""));
            }
        }
        Ok(())
    }

    // implements REQ-022
    pub fn load_or_default(path: &Path) -> Result<Self> {
        if path.exists() { Self::load(path) } else { Ok(Self::default()) }
    }

    /// Stable hash for invalidation. Hash the serialized TOML representation.
    pub fn hash(&self) -> String {
        let s = toml::to_string(self).expect("config should serialize");
        blake3::hash(s.as_bytes()).to_hex().to_string()
    }

    pub fn kind_for_prefix(&self, prefix: &str) -> Option<&str> {
        self.ids.prefixes.get(prefix).map(String::as_str)
    }
}
