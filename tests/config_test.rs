use std::io::Write;
use tempfile::NamedTempFile;
use trace::config::Config;

fn write_cfg(s: &str) -> NamedTempFile {
    let mut f = NamedTempFile::new().unwrap();
    f.write_all(s.as_bytes()).unwrap();
    f
}

#[test]
fn empty_config_uses_defaults() {
    let f = write_cfg("");
    let cfg = Config::load(f.path()).unwrap();
    assert_eq!(cfg.kind_for_prefix("REQ"), Some("requirement"));
    assert_eq!(cfg.kind_for_prefix("DES"), Some("design"));
    assert_eq!(cfg.kind_for_prefix("TST"), Some("test"));
    assert!(!cfg.tree_sitter.enable);
}

#[test]
fn malformed_toml_is_bad_config() {
    let f = write_cfg("this is not = valid = toml");
    let err = Config::load(f.path()).unwrap_err();
    assert!(err.to_string().starts_with("BAD_CONFIG"), "{err}");
}

#[test]
fn lowercase_prefix_rejected() {
    let f = write_cfg("[ids.prefixes]\nreq = \"requirement\"\n");
    let err = Config::load(f.path()).unwrap_err();
    assert!(err.to_string().contains("uppercase"), "{err}");
}

#[test]
fn check_promote_rejects_non_error_values() {
    let f = write_cfg("[check.promote]\nORPHAN_CODE = \"warn\"\n");
    let err = Config::load(f.path()).unwrap_err();
    assert!(err.to_string().contains("BAD_CONFIG"), "{err}");
}

// verifies REQ-022
#[test]
fn load_or_default_returns_defaults_when_missing() {
    let cfg = Config::load_or_default(std::path::Path::new("/does/not/exist")).unwrap();
    assert_eq!(cfg.kind_for_prefix("REQ"), Some("requirement"));
}

#[test]
fn hash_changes_when_config_changes() {
    let a = Config::default();
    let mut b = Config::default();
    b.tree_sitter.enable = true;
    assert_ne!(a.hash(), b.hash());
}

// verifies REQ-003
#[test]
fn custom_prefix_overrides() {
    let f = write_cfg("[ids.prefixes]\nFR = \"feature_request\"\n");
    let cfg = Config::load(f.path()).unwrap();
    assert_eq!(cfg.kind_for_prefix("FR"), Some("feature_request"));
}

// verifies REQ-031
#[test]
fn hyphenated_tail_keeps_default_prefixes_and_changes_the_hash() {
    let f = write_cfg("[ids]\nhyphenated_tail = true\n");
    let cfg = Config::load(f.path()).unwrap();
    assert_eq!(cfg.kind_for_prefix("REQ"), Some("requirement"));
    assert_ne!(cfg.hash(), Config::default().hash(), "switching the id grammar must force a rescan");
}
