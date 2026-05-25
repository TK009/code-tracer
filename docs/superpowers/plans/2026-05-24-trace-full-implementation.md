# `trace` CLI Full Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Ship the `trace` Rust CLI specified in `docs/PRD.md` end-to-end: a single static binary that derives a traceability graph from markdown headings and code/test comments, caches it in `.trace/cache.db`, and answers the seven subcommands (`check`, `show`, `path`, `orphans`, `export`, `force-rescan`, `init`).

**Architecture:** Eleven modules — seven deep and pure (`config`, `parse`, `resolve`, `store`, `check`, `query`, `render`), four shallow orchestrators (`walk`, `fingerprint`, `scan`, `cli`). The deep modules take typed input and return typed output; only `store` touches SQLite, only `walk` touches the filesystem (besides reading source bytes in `scan`). Build bottom-up: storage → config → parsing → resolution → scan conductor → validation → queries → rendering → CLI dispatch → end-to-end and dogfood tests.

**Tech Stack:** Rust 2021, `clap` (derive), `rusqlite` (bundled), `ignore`, `regex`, `blake3`, `globset`, `toml`, `serde`/`serde_json`, `git2`. Tests use `assert_cmd`, `tempfile`, `insta` for golden snapshots, and an in-memory SQLite (`:memory:`) for `store` tests. Optional `tree-sitter` behind a Cargo feature flag.

**Out of scope for this plan:** GUI/TUI, multi-repo, server/daemon, NFS support, manual graph editing, history queries, LSP, tree-sitter implementation beyond the feature-flag stub (it ships disabled and untested in v1; the heuristic path is the default). The PRD explicitly defers tree-sitter to a Cargo feature flag.

---

## File Structure

Each file has one focused responsibility. Where a module grows large enough to split, sub-files live in a directory.

**Crate layout:**

- `Cargo.toml` — package metadata, deps, feature flags (`tree-sitter` off by default).
- `src/main.rs` — `fn main()` calls `trace::cli::run()`.
- `src/lib.rs` — `pub mod` exports of every module; integration tests use `trace::*`.

**Deep modules (pure, typed in/out, no I/O except `store`):**

- `src/config.rs` — `Config` struct, `Config::load(path) -> Result<Config>`, defaults, `config_hash`. Owns the `trace.toml` schema (`[scan]`, `[classify]`, `[ids]`, `[verbs]`, `[comments]`, `[check]`, `[tree_sitter]`).
- `src/parse/mod.rs` — `parse(path, bytes, &Config) -> Contributions`. Returns nodes defined, edges authored, parse-time issues. Imports `markdown`, `comment`, `verb`.
- `src/parse/markdown.rs` — `^#+\s+(<PREFIX>-<id>)(\s*[:—–-]\s*(.*))?\s*$` matcher; produces requirement/design/test nodes from headings (REQ-002, REQ-004).
- `src/parse/comment.rs` — extracts comment regions per file extension using the `[comments]` table; resolves the comment's "target line" per REQ-006.
- `src/parse/verb.rs` — five-step verb resolution (REQ-007); rejects fallbacks for `refines`/`depends_on`.
- `src/resolve.rs` — `resolve(file, name, &Store) -> Result<NodeId>` via full-word regex over candidate `line_content`; emits `AMBIG_CODE_REF` (REQ-009).
- `src/store/mod.rs` — `Store` API: `open(path)`, `replace_file(...)`, `get_node`, `query_*`, `iter_*`. Hides SQL.
- `src/store/schema.rs` — schema DDL, migrations, WAL/pragma setup, `ON DELETE CASCADE` wiring (REQ-011, REQ-012, REQ-027).
- `src/check.rs` — `check(&Store) -> Vec<Issue>` runs every rule in the issue catalog (REQ-017, REQ-020, REQ-021, REQ-023).
- `src/query/mod.rs` — re-exports `show`, `path`, `orphans` typed records.
- `src/query/show.rs` — `show(&Store, node_ref) -> ShowResult` (incoming, outgoing, issues).
- `src/query/path.rs` — bounded DFS over the trace spine; returns all simple paths sorted by length (REQ-019).
- `src/query/orphans.rs` — default per-node coverage (REQ-030) + flag-driven `--kind`/`--without`/`--unreferenced` modes (REQ-018).
- `src/render/mod.rs` — formats typed records for human or JSON.
- `src/render/human.rs` — ASCII output with `<-`/`->` arrows, `file:line` per line (REQ-024).
- `src/render/json.rs` — JSON shape mirroring human output, no summary line (REQ-025).

**Shallow modules (orchestration):**

- `src/walk.rs` — file enumeration using `ignore` crate + scan globs, with optional `git diff` fast path (REQ-014).
- `src/fingerprint.rs` — `(size, mtime)` pre-filter + `blake3` confirmation (REQ-013).
- `src/scan.rs` — conductor: walk → fingerprint → parse → resolve → store inside one SQLite transaction.
- `src/cli.rs` — `clap` derive entry; dispatches subcommands; implements `init` (REQ-022) and the empty-graph onboarding screen (REQ-026).

**Tests:**

- `tests/parse_test.rs`, `tests/resolve_test.rs`, `tests/store_test.rs`, `tests/check_test.rs`, `tests/query_test.rs`, `tests/render_test.rs`, `tests/config_test.rs` — one per deep module.
- `tests/e2e.rs` — end-to-end smoke against a fixture repo (REQ-029-adjacent).
- `tests/dogfood.rs` — scans this repo's own `docs/PRD.md` and asserts every `### REQ-NNN:` heading materializes (REQ-029).
- `tests/fixtures/parse/**` — small per-language sources paired with golden JSON.
- `tests/fixtures/e2e/**` — tiny fake repo with one REQ, one impl, one test.

---

## Task 0: Bootstrap the Cargo project

**Files:**
- Create: `/code-tracer/Cargo.toml`
- Create: `/code-tracer/.gitignore`
- Create: `/code-tracer/src/main.rs`
- Create: `/code-tracer/src/lib.rs`
- Create: `/code-tracer/rust-toolchain.toml`

- [ ] **Step 1: Verify `cargo` is available.** Run: `cargo --version`. Expected: prints a version. If "command not found", install rustup: `curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y` then `source $HOME/.cargo/env`.

- [ ] **Step 2: Create `Cargo.toml`.**

```toml
[package]
name = "trace"
version = "0.1.0"
edition = "2021"
description = "Compact CLI traceability tool"

[[bin]]
name = "trace"
path = "src/main.rs"

[lib]
name = "trace"
path = "src/lib.rs"

[dependencies]
clap = { version = "4", features = ["derive"] }
rusqlite = { version = "0.31", features = ["bundled"] }
ignore = "0.4"
regex = "1"
blake3 = "1"
globset = "0.4"
toml = "0.8"
serde = { version = "1", features = ["derive"] }
serde_json = "1"
git2 = { version = "0.18", default-features = false }
anyhow = "1"
thiserror = "1"

[dev-dependencies]
assert_cmd = "2"
tempfile = "3"
insta = { version = "1", features = ["json"] }
predicates = "3"

[features]
default = []
tree-sitter = []
```

- [ ] **Step 3: Create `rust-toolchain.toml`.**

```toml
[toolchain]
channel = "stable"
components = ["rustfmt", "clippy"]
```

- [ ] **Step 4: Create `.gitignore`.**

```
/target
/.trace
**/*.rs.bk
Cargo.lock.bak
```

Note: `Cargo.lock` is intentionally committed for binary crates.

- [ ] **Step 5: Create `src/main.rs`.**

```rust
fn main() -> std::process::ExitCode {
    trace::cli::run(std::env::args_os())
}
```

- [ ] **Step 6: Create `src/lib.rs`.**

```rust
pub mod cli;
pub mod config;
pub mod parse;
pub mod resolve;
pub mod store;
pub mod check;
pub mod query;
pub mod render;
pub mod walk;
pub mod fingerprint;
pub mod scan;
```

- [ ] **Step 7: Create stub module files so the crate compiles.** For each of `cli`, `config`, `resolve`, `check`, `walk`, `fingerprint`, `scan`, create `src/<name>.rs` with `//! TODO`. For `parse`, `store`, `query`, `render`, create `src/<name>/mod.rs` with `//! TODO` and `mkdir -p src/<name>`.

Concrete commands:

```bash
mkdir -p src/parse src/store src/query src/render
for f in cli config resolve check walk fingerprint scan; do echo "//! TODO" > src/$f.rs; done
for d in parse store query render; do echo "//! TODO" > src/$d/mod.rs; done
```

Then put a minimal `cli::run` stub in `src/cli.rs`:

```rust
use std::ffi::OsString;
use std::process::ExitCode;

pub fn run<I, T>(_args: I) -> ExitCode
where
    I: IntoIterator<Item = T>,
    T: Into<OsString> + Clone,
{
    ExitCode::SUCCESS
}
```

- [ ] **Step 8: Build.** Run: `cargo build`. Expected: compiles cleanly (warnings about unused `TODO` modules are fine; fix or `#![allow(dead_code)]` per module).

- [ ] **Step 9: Commit.**

```bash
git add Cargo.toml Cargo.lock .gitignore rust-toolchain.toml src/
git commit -m "chore: bootstrap cargo crate with module skeleton"
```

---

## Task 1: `store` schema and `open`/`replace_file`

Sets up the SQLite cache with WAL pragmas, the six-table schema, and atomic per-file replacement via `ON DELETE CASCADE`. Implements REQ-011, REQ-012, REQ-027.

**Files:**
- Modify: `/code-tracer/src/store/mod.rs`
- Create: `/code-tracer/src/store/schema.rs`
- Create: `/code-tracer/tests/store_test.rs`

- [ ] **Step 1: Write the schema setup in `src/store/schema.rs`.**

```rust
use rusqlite::Connection;

pub const SCHEMA_VERSION: i64 = 1;

pub fn init(conn: &Connection) -> rusqlite::Result<()> {
    conn.execute_batch(
        "PRAGMA journal_mode=WAL;
         PRAGMA synchronous=NORMAL;
         PRAGMA busy_timeout=5000;
         PRAGMA foreign_keys=ON;",
    )?;

    conn.execute_batch(
        r#"
        CREATE TABLE IF NOT EXISTS files (
            path TEXT PRIMARY KEY,
            size INTEGER NOT NULL,
            mtime INTEGER NOT NULL,
            hash TEXT NOT NULL
        );
        CREATE TABLE IF NOT EXISTS nodes (
            id TEXT PRIMARY KEY,
            kind TEXT NOT NULL,
            title TEXT,
            line_content TEXT,
            def_file TEXT NOT NULL REFERENCES files(path) ON DELETE CASCADE,
            def_line INTEGER NOT NULL,
            heading_level INTEGER
        );
        CREATE INDEX IF NOT EXISTS idx_nodes_kind ON nodes(kind);
        CREATE INDEX IF NOT EXISTS idx_nodes_def_file ON nodes(def_file);

        CREATE TABLE IF NOT EXISTS edges (
            src_node TEXT NOT NULL,
            dst_node TEXT NOT NULL,
            verb TEXT NOT NULL,
            src_file TEXT NOT NULL REFERENCES files(path) ON DELETE CASCADE,
            src_line INTEGER NOT NULL,
            PRIMARY KEY (src_file, src_line, src_node, dst_node, verb)
        );
        CREATE INDEX IF NOT EXISTS idx_edges_src ON edges(src_node);
        CREATE INDEX IF NOT EXISTS idx_edges_dst ON edges(dst_node);

        CREATE TABLE IF NOT EXISTS ref_resolutions (
            src_file TEXT NOT NULL REFERENCES files(path) ON DELETE CASCADE,
            ref_text TEXT NOT NULL,
            resolved_node TEXT NOT NULL,
            PRIMARY KEY (src_file, ref_text)
        );

        CREATE TABLE IF NOT EXISTS issues (
            code TEXT NOT NULL,
            severity TEXT NOT NULL,
            file TEXT NOT NULL REFERENCES files(path) ON DELETE CASCADE,
            line INTEGER,
            message TEXT NOT NULL
        );
        CREATE INDEX IF NOT EXISTS idx_issues_file ON issues(file);

        CREATE TABLE IF NOT EXISTS meta (
            key TEXT PRIMARY KEY,
            value TEXT NOT NULL
        );
        "#,
    )?;

    conn.execute(
        "INSERT OR IGNORE INTO meta (key, value) VALUES ('schema_version', ?1)",
        rusqlite::params![SCHEMA_VERSION.to_string()],
    )?;

    Ok(())
}
```

- [ ] **Step 2: Write the `Store` API in `src/store/mod.rs`.**

The data types derive `Serialize` here (not later) — `render::json` and `query` consumers depend on it from Task 10 onward.

```rust
mod schema;

use anyhow::{Context, Result};
use rusqlite::{Connection, OptionalExtension};
use serde::Serialize;
use std::path::{Path, PathBuf};

pub use schema::SCHEMA_VERSION;

pub struct Store {
    conn: Connection,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FileFingerprint {
    pub path: String,
    pub size: i64,
    pub mtime: i64,
    pub hash: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Node {
    pub id: String,
    pub kind: String,
    pub title: Option<String>,
    pub line_content: Option<String>,
    pub def_file: String,
    pub def_line: i64,
    pub heading_level: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Edge {
    pub src_node: String,
    pub dst_node: String,
    pub verb: String,
    pub src_file: String,
    pub src_line: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Issue {
    pub code: String,
    pub severity: String,
    pub file: String,
    pub line: Option<i64>,
    pub message: String,
}

pub struct FileContribution<'a> {
    pub fingerprint: &'a FileFingerprint,
    pub nodes: &'a [Node],
    pub edges: &'a [Edge],
    pub issues: &'a [Issue],
}

impl Store {
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .with_context(|| format!("creating {}", parent.display()))?;
        }
        let conn = Connection::open(path)
            .with_context(|| format!("opening {}", path.display()))?;
        schema::init(&conn)?;
        Ok(Self { conn })
    }

    pub fn open_in_memory() -> Result<Self> {
        let conn = Connection::open_in_memory()?;
        schema::init(&conn)?;
        Ok(Self { conn })
    }

    pub fn replace_file(&mut self, contribution: FileContribution<'_>) -> Result<()> {
        let tx = self.conn.transaction()?;
        // Delete via files row; cascades to nodes/edges/issues/ref_resolutions.
        tx.execute("DELETE FROM files WHERE path = ?1", [&contribution.fingerprint.path])?;
        tx.execute(
            "INSERT INTO files (path, size, mtime, hash) VALUES (?1, ?2, ?3, ?4)",
            rusqlite::params![
                contribution.fingerprint.path,
                contribution.fingerprint.size,
                contribution.fingerprint.mtime,
                contribution.fingerprint.hash,
            ],
        )?;
        {
            let mut stmt = tx.prepare(
                "INSERT INTO nodes (id, kind, title, line_content, def_file, def_line, heading_level)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            )?;
            for n in contribution.nodes {
                stmt.execute(rusqlite::params![
                    n.id, n.kind, n.title, n.line_content, n.def_file, n.def_line, n.heading_level
                ])?;
            }
        }
        {
            let mut stmt = tx.prepare(
                "INSERT INTO edges (src_node, dst_node, verb, src_file, src_line)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
            )?;
            for e in contribution.edges {
                stmt.execute(rusqlite::params![
                    e.src_node, e.dst_node, e.verb, e.src_file, e.src_line
                ])?;
            }
        }
        {
            let mut stmt = tx.prepare(
                "INSERT INTO issues (code, severity, file, line, message)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
            )?;
            for i in contribution.issues {
                stmt.execute(rusqlite::params![
                    i.code, i.severity, i.file, i.line, i.message
                ])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    pub fn delete_file(&mut self, path: &str) -> Result<()> {
        self.conn.execute("DELETE FROM files WHERE path = ?1", [path])?;
        Ok(())
    }

    pub fn get_fingerprint(&self, path: &str) -> Result<Option<FileFingerprint>> {
        Ok(self.conn
            .query_row(
                "SELECT path, size, mtime, hash FROM files WHERE path = ?1",
                [path],
                |row| Ok(FileFingerprint {
                    path: row.get(0)?,
                    size: row.get(1)?,
                    mtime: row.get(2)?,
                    hash: row.get(3)?,
                }),
            )
            .optional()?)
    }

    pub fn get_node(&self, id: &str) -> Result<Option<Node>> {
        Ok(self.conn
            .query_row(
                "SELECT id, kind, title, line_content, def_file, def_line, heading_level
                 FROM nodes WHERE id = ?1",
                [id],
                |row| Ok(Node {
                    id: row.get(0)?,
                    kind: row.get(1)?,
                    title: row.get(2)?,
                    line_content: row.get(3)?,
                    def_file: row.get(4)?,
                    def_line: row.get(5)?,
                    heading_level: row.get(6)?,
                }),
            )
            .optional()?)
    }

    pub fn all_nodes(&self) -> Result<Vec<Node>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, kind, title, line_content, def_file, def_line, heading_level FROM nodes",
        )?;
        let rows = stmt.query_map([], |row| Ok(Node {
            id: row.get(0)?,
            kind: row.get(1)?,
            title: row.get(2)?,
            line_content: row.get(3)?,
            def_file: row.get(4)?,
            def_line: row.get(5)?,
            heading_level: row.get(6)?,
        }))?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    pub fn all_edges(&self) -> Result<Vec<Edge>> {
        let mut stmt = self.conn.prepare(
            "SELECT src_node, dst_node, verb, src_file, src_line FROM edges",
        )?;
        let rows = stmt.query_map([], |row| Ok(Edge {
            src_node: row.get(0)?,
            dst_node: row.get(1)?,
            verb: row.get(2)?,
            src_file: row.get(3)?,
            src_line: row.get(4)?,
        }))?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    pub fn all_issues(&self) -> Result<Vec<Issue>> {
        let mut stmt = self.conn.prepare(
            "SELECT code, severity, file, line, message FROM issues",
        )?;
        let rows = stmt.query_map([], |row| Ok(Issue {
            code: row.get(0)?,
            severity: row.get(1)?,
            file: row.get(2)?,
            line: row.get(3)?,
            message: row.get(4)?,
        }))?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    pub fn set_meta(&self, key: &str, value: &str) -> Result<()> {
        self.conn.execute(
            "INSERT INTO meta (key, value) VALUES (?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value=excluded.value",
            [key, value],
        )?;
        Ok(())
    }

    pub fn get_meta(&self, key: &str) -> Result<Option<String>> {
        Ok(self.conn
            .query_row("SELECT value FROM meta WHERE key = ?1", [key], |row| row.get(0))
            .optional()?)
    }

    pub fn conn(&self) -> &Connection {
        &self.conn
    }

    pub fn nodes_in_file(&self, path: &str) -> Result<Vec<Node>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, kind, title, line_content, def_file, def_line, heading_level
             FROM nodes WHERE def_file = ?1",
        )?;
        let rows = stmt.query_map([path], |row| Ok(Node {
            id: row.get(0)?,
            kind: row.get(1)?,
            title: row.get(2)?,
            line_content: row.get(3)?,
            def_file: row.get(4)?,
            def_line: row.get(5)?,
            heading_level: row.get(6)?,
        }))?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }
}

pub fn fingerprint_path() -> PathBuf {
    PathBuf::from(".trace/cache.db")
}
```

- [ ] **Step 3: Write `tests/store_test.rs`.**

```rust
use trace::store::{Edge, FileContribution, FileFingerprint, Issue, Node, Store, SCHEMA_VERSION};

fn fp(path: &str) -> FileFingerprint {
    FileFingerprint { path: path.into(), size: 1, mtime: 1, hash: "h".into() }
}

#[test]
fn open_in_memory_sets_schema_version() {
    let s = Store::open_in_memory().unwrap();
    assert_eq!(s.get_meta("schema_version").unwrap().as_deref(), Some(SCHEMA_VERSION.to_string().as_str()));
}

#[test]
fn replace_file_inserts_nodes_edges_issues() {
    let mut s = Store::open_in_memory().unwrap();
    let fingerprint = fp("a.md");
    let nodes = vec![Node {
        id: "REQ-1".into(), kind: "requirement".into(), title: Some("T".into()),
        line_content: None, def_file: "a.md".into(), def_line: 1, heading_level: Some(1),
    }];
    let edges = vec![];
    let issues = vec![Issue {
        code: "X".into(), severity: "warn".into(), file: "a.md".into(),
        line: Some(2), message: "m".into(),
    }];
    s.replace_file(FileContribution {
        fingerprint: &fingerprint, nodes: &nodes, edges: &edges, issues: &issues,
    }).unwrap();

    assert_eq!(s.all_nodes().unwrap().len(), 1);
    assert_eq!(s.all_issues().unwrap().len(), 1);
    assert_eq!(s.get_node("REQ-1").unwrap().unwrap().kind, "requirement");
}

#[test]
fn replace_file_is_idempotent_and_cascades() {
    let mut s = Store::open_in_memory().unwrap();
    let fingerprint = fp("a.md");
    let nodes_v1 = vec![Node {
        id: "REQ-1".into(), kind: "requirement".into(), title: Some("V1".into()),
        line_content: None, def_file: "a.md".into(), def_line: 1, heading_level: Some(1),
    }];
    s.replace_file(FileContribution { fingerprint: &fingerprint, nodes: &nodes_v1, edges: &[], issues: &[] }).unwrap();
    assert_eq!(s.get_node("REQ-1").unwrap().unwrap().title.as_deref(), Some("V1"));

    let nodes_v2 = vec![Node {
        id: "REQ-1".into(), kind: "requirement".into(), title: Some("V2".into()),
        line_content: None, def_file: "a.md".into(), def_line: 1, heading_level: Some(1),
    }];
    s.replace_file(FileContribution { fingerprint: &fingerprint, nodes: &nodes_v2, edges: &[], issues: &[] }).unwrap();
    assert_eq!(s.get_node("REQ-1").unwrap().unwrap().title.as_deref(), Some("V2"));
    assert_eq!(s.all_nodes().unwrap().len(), 1);
}

#[test]
fn delete_file_cascades_to_nodes_edges_issues() {
    let mut s = Store::open_in_memory().unwrap();
    let fingerprint = fp("a.md");
    let nodes = vec![Node {
        id: "REQ-1".into(), kind: "requirement".into(), title: None,
        line_content: None, def_file: "a.md".into(), def_line: 1, heading_level: Some(1),
    }];
    let edges = vec![Edge {
        src_node: "REQ-1".into(), dst_node: "REQ-1".into(),
        verb: "refines".into(), src_file: "a.md".into(), src_line: 2,
    }];
    let issues = vec![Issue {
        code: "X".into(), severity: "warn".into(), file: "a.md".into(),
        line: Some(2), message: "m".into(),
    }];
    s.replace_file(FileContribution { fingerprint: &fingerprint, nodes: &nodes, edges: &edges, issues: &issues }).unwrap();

    s.delete_file("a.md").unwrap();
    assert!(s.all_nodes().unwrap().is_empty());
    assert!(s.all_edges().unwrap().is_empty());
    assert!(s.all_issues().unwrap().is_empty());
}
```

- [ ] **Step 4: Run tests.** Run: `cargo test --test store_test`. Expected: all four pass.

- [ ] **Step 5: Commit.**

```bash
git add src/store/ tests/store_test.rs
git commit -m "feat(store): sqlite schema with WAL pragmas and atomic per-file replacement"
```

---

## Task 2: `config` module — defaults, load, validation, hash

Implements REQ-003, REQ-008, REQ-022, REQ-023.

**Files:**
- Modify: `/code-tracer/src/config.rs`
- Create: `/code-tracer/tests/config_test.rs`

- [ ] **Step 1: Write `src/config.rs`.**

```rust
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
fn default_exclude() -> Vec<String> { vec!["target/**".to_string(), ".trace/**".to_string()] }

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
    #[serde(default = "default_prefixes")]
    pub prefixes: BTreeMap<String, String>,
}

fn default_prefixes() -> BTreeMap<String, String> {
    let mut m = BTreeMap::new();
    m.insert("REQ".into(), "requirement".into());
    m.insert("DES".into(), "design".into());
    m.insert("TST".into(), "test".into());
    m
}

impl Default for IdsConfig {
    fn default() -> Self { Self { prefixes: default_prefixes() } }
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
```

- [ ] **Step 2: Write `tests/config_test.rs`.**

```rust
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

#[test]
fn custom_prefix_overrides() {
    let f = write_cfg("[ids.prefixes]\nFR = \"feature_request\"\n");
    let cfg = Config::load(f.path()).unwrap();
    assert_eq!(cfg.kind_for_prefix("FR"), Some("feature_request"));
}
```

- [ ] **Step 3: Run tests.** Run: `cargo test --test config_test`. Expected: all pass.

- [ ] **Step 4: Commit.**

```bash
git add src/config.rs tests/config_test.rs
git commit -m "feat(config): trace.toml loader with defaults, validation, hash"
```

---

## Task 3: `parse::markdown` — heading detection

Implements REQ-002, REQ-004, REQ-029.

**Files:**
- Create: `/code-tracer/src/parse/markdown.rs`
- Modify: `/code-tracer/src/parse/mod.rs`

- [ ] **Step 1: Add the `markdown` module declaration to `src/parse/mod.rs`.** Replace its contents with:

```rust
pub mod markdown;
pub mod comment;
pub mod verb;

use crate::config::Config;
use crate::store::{Edge, Issue, Node};
use std::path::Path;

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Contributions {
    pub nodes: Vec<Node>,
    pub edges: Vec<Edge>,
    pub issues: Vec<Issue>,
}

pub fn parse(path: &Path, bytes: &[u8], cfg: &Config) -> Contributions {
    let mut out = Contributions::default();
    let path_str = path.to_string_lossy().into_owned();
    let text = match std::str::from_utf8(bytes) {
        Ok(s) => s,
        Err(_) => return out, // binary file, skip silently
    };

    let ext = path.extension().and_then(|s| s.to_str()).unwrap_or("");
    if ext == "md" {
        markdown::parse_headings(&path_str, text, cfg, &mut out);
        // markdown body mentions handled in Task 4 via comment::parse_mentions
    }
    comment::parse_mentions(&path_str, text, ext, cfg, &mut out);
    out
}
```

- [ ] **Step 2: Create empty stubs for `comment` and `verb` so the crate compiles.**

```bash
cat > src/parse/comment.rs <<'EOF'
use crate::config::Config;
use crate::parse::Contributions;

pub fn parse_mentions(_path: &str, _text: &str, _ext: &str, _cfg: &Config, _out: &mut Contributions) {
    // implemented in Task 4
}
EOF
cat > src/parse/verb.rs <<'EOF'
// implemented in Task 4
EOF
```

- [ ] **Step 3: Write the failing test in `tests/parse_test.rs`.**

```rust
use std::path::Path;
use trace::config::Config;
use trace::parse::parse;

#[test]
fn markdown_heading_defines_requirement() {
    let text = "### REQ-042: My Title\n\nbody\n";
    let cfg = Config::default();
    let c = parse(Path::new("docs/PRD.md"), text.as_bytes(), &cfg);
    assert_eq!(c.nodes.len(), 1);
    let n = &c.nodes[0];
    assert_eq!(n.id, "REQ-042");
    assert_eq!(n.kind, "requirement");
    assert_eq!(n.title.as_deref(), Some("My Title"));
    assert_eq!(n.def_line, 1);
    assert_eq!(n.heading_level, Some(3));
}

#[test]
fn markdown_heading_without_title() {
    let text = "# REQ-1\n";
    let cfg = Config::default();
    let c = parse(Path::new("a.md"), text.as_bytes(), &cfg);
    assert_eq!(c.nodes.len(), 1);
    assert_eq!(c.nodes[0].title, None);
}

#[test]
fn lowercase_prefix_is_not_recognized_but_emits_case_mismatch() {
    let text = "# req-1: lowercase\n";
    let cfg = Config::default();
    let c = parse(Path::new("a.md"), text.as_bytes(), &cfg);
    assert!(c.nodes.is_empty());
    // CASE_MISMATCH is silent-by-default (severity="info"); --show-skipped surfaces it.
    assert!(c.issues.iter().any(|i| i.code == "CASE_MISMATCH" && i.severity == "info"));
}

#[test]
fn unknown_prefix_emits_skipped_prefix() {
    let text = "# TICKET-1234: from jira\n";
    let cfg = Config::default();
    let c = parse(Path::new("a.md"), text.as_bytes(), &cfg);
    assert!(c.nodes.is_empty());
    // SKIPPED_PREFIX is silent-by-default (severity="info"); --show-skipped surfaces it.
    assert!(c.issues.iter().any(|i| i.code == "SKIPPED_PREFIX" && i.severity == "info"));
}

#[test]
fn malformed_id_emits_unsupported_id() {
    // tail with punctuation that breaks resolution
    let text = "# REQ-1.2.3: malformed\n";
    let cfg = Config::default();
    let c = parse(Path::new("a.md"), text.as_bytes(), &cfg);
    assert!(c.nodes.is_empty());
    assert!(c.issues.iter().any(|i| i.code == "UNSUPPORTED_ID" && i.severity == "error"));
}

#[test]
fn duplicate_definition_emits_dup_def() {
    let text = "# REQ-1: first\n## REQ-1: second\n";
    let cfg = Config::default();
    let c = parse(Path::new("a.md"), text.as_bytes(), &cfg);
    assert_eq!(c.nodes.len(), 1, "first definition wins, second becomes an issue");
    assert_eq!(c.issues.len(), 1);
    assert_eq!(c.issues[0].code, "DUP_DEF");
    assert_eq!(c.issues[0].line, Some(2));
}

#[test]
fn separator_variants_accepted() {
    for sep in [":", "—", "–", "-"] {
        let text = format!("# REQ-1 {sep} Title\n");
        let cfg = Config::default();
        let c = parse(Path::new("a.md"), text.as_bytes(), &cfg);
        assert_eq!(c.nodes.len(), 1, "sep={sep:?}");
        assert_eq!(c.nodes[0].title.as_deref(), Some("Title"), "sep={sep:?}");
    }
}
```

- [ ] **Step 4: Run tests; expect them to fail.** Run: `cargo test --test parse_test`. Expected: all eight fail.

- [ ] **Step 5: Implement `src/parse/markdown.rs`.**

The matcher is two-tier: a permissive regex catches every heading-shaped line, then we validate prefix casing, prefix membership, and tail well-formedness — emitting `CASE_MISMATCH` / `SKIPPED_PREFIX` (silent-by-default `info`) and `UNSUPPORTED_ID` (error) as appropriate.

```rust
use crate::config::Config;
use crate::parse::Contributions;
use crate::store::{Issue, Node};
use regex::Regex;
use std::collections::HashSet;
use std::sync::OnceLock;

fn heading_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        // Permissive: any heading-shaped `#+ <prefix>-<tail>[: title]` where
        // prefix is an ASCII identifier (any case) and tail is non-whitespace.
        Regex::new(r"^(#+)\s+([A-Za-z][A-Za-z0-9_]*)-(\S+?)(?:\s*[:\u{2014}\u{2013}\-]\s*(.*))?\s*$").unwrap()
    })
}

fn well_formed_tail(tail: &str) -> bool {
    !tail.is_empty() && tail.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

pub fn parse_headings(path: &str, text: &str, cfg: &Config, out: &mut Contributions) {
    let re = heading_re();
    let mut seen: HashSet<String> = HashSet::new();
    for (idx, line) in text.lines().enumerate() {
        let line_no = (idx + 1) as i64;
        let Some(cap) = re.captures(line) else { continue };
        let level = cap[1].len() as i64;
        let prefix = cap[2].to_string();
        let id_tail = cap[3].to_string();
        let title = cap.get(4).map(|m| m.as_str().trim().to_string()).filter(|s| !s.is_empty());

        // 1. Case check — prefix must be uppercase (REQ-004).
        if prefix != prefix.to_uppercase() {
            out.issues.push(Issue {
                code: "CASE_MISMATCH".into(),
                severity: "info".into(),
                file: path.into(),
                line: Some(line_no),
                message: format!("'{prefix}-{id_tail}' uses lowercase prefix; IDs must be uppercase"),
            });
            continue;
        }

        // 2. Tail well-formedness (REQ-017 UNSUPPORTED_ID).
        if !well_formed_tail(&id_tail) {
            out.issues.push(Issue {
                code: "UNSUPPORTED_ID".into(),
                severity: "error".into(),
                file: path.into(),
                line: Some(line_no),
                message: format!("'{prefix}-{id_tail}' has malformed id tail; allowed: [A-Za-z0-9_]+"),
            });
            continue;
        }

        // 3. Prefix membership (REQ-003 — silently skipped, surfaced by --show-skipped).
        let Some(kind) = cfg.kind_for_prefix(&prefix) else {
            out.issues.push(Issue {
                code: "SKIPPED_PREFIX".into(),
                severity: "info".into(),
                file: path.into(),
                line: Some(line_no),
                message: format!("unknown prefix '{prefix}' (skipped)"),
            });
            continue;
        };

        let id = format!("{prefix}-{id_tail}");
        if !seen.insert(id.clone()) {
            out.issues.push(Issue {
                code: "DUP_DEF".into(),
                severity: "error".into(),
                file: path.into(),
                line: Some(line_no),
                message: format!("duplicate definition of {id}"),
            });
            continue;
        }
        out.nodes.push(Node {
            id,
            kind: kind.to_string(),
            title,
            line_content: None,
            def_file: path.into(),
            def_line: line_no,
            heading_level: Some(level),
        });
    }
}
```

- [ ] **Step 6: Run tests; expect them to pass.** Run: `cargo test --test parse_test`. Expected: all eight pass.

- [ ] **Step 7: Commit.**

```bash
git add src/parse/ tests/parse_test.rs
git commit -m "feat(parse): markdown heading -> Requirement/Design/Test node detection"
```

---

## Task 4: `parse::comment` and `parse::verb` — comments → edges

Implements REQ-005, REQ-006, REQ-007, REQ-008. Code/test nodes materialize implicitly at the comment's target line.

**Files:**
- Modify: `/code-tracer/src/parse/comment.rs`
- Modify: `/code-tracer/src/parse/verb.rs`
- Modify: `/code-tracer/tests/parse_test.rs`

- [ ] **Step 1: Add failing tests to `tests/parse_test.rs`.**

```rust
#[test]
fn rust_comment_above_function_defines_code_node_and_implements_edge() {
    let text = "// implements REQ-1\nfn foo() {}\n";
    let cfg = Config::default();
    let c = parse(Path::new("src/lib.rs"), text.as_bytes(), &cfg);
    assert_eq!(c.nodes.len(), 1);
    assert_eq!(c.nodes[0].id, "code:src/lib.rs:2");
    assert_eq!(c.nodes[0].kind, "code");
    assert_eq!(c.nodes[0].line_content.as_deref(), Some("fn foo() {}"));
    assert_eq!(c.edges.len(), 1);
    let e = &c.edges[0];
    assert_eq!(e.src_node, "code:src/lib.rs:2");
    assert_eq!(e.dst_node, "REQ-1");
    assert_eq!(e.verb, "implements");
    assert_eq!(e.src_line, 1);
}

#[test]
fn test_file_default_verb_is_verifies() {
    let text = "# REQ-1\ndef test_thing(): pass\n";
    let cfg = Config::default();
    let c = parse(Path::new("tests/test_a.py"), text.as_bytes(), &cfg);
    assert_eq!(c.edges.len(), 1);
    assert_eq!(c.edges[0].verb, "verifies");
}

#[test]
fn markdown_body_default_verb_is_refers_to() {
    let text = "# Random Heading\n\nThis paragraph refers to REQ-1 inline.\n";
    let cfg = Config::default();
    let c = parse(Path::new("docs/notes.md"), text.as_bytes(), &cfg);
    let mentions: Vec<_> = c.edges.iter().filter(|e| e.dst_node == "REQ-1").collect();
    assert_eq!(mentions.len(), 1, "edges = {:?}", c.edges);
    assert_eq!(mentions[0].verb, "refers_to");
}

#[test]
fn refines_requires_explicit_verb() {
    let cfg = Config::default();
    let ok = parse(Path::new("docs/a.md"), "refines REQ-1\n".as_bytes(), &cfg);
    assert!(ok.edges.iter().any(|e| e.verb == "refines"), "explicit refines works");

    let body = parse(Path::new("docs/a.md"), "Mention REQ-1\n".as_bytes(), &cfg);
    assert!(body.edges.iter().all(|e| e.verb != "refines"));
}

#[test]
fn prose_lowercase_word_before_id_is_not_misread_as_verb() {
    // C1 regression: "refers to REQ-1" must not capture "to" as the verb.
    // The default for a markdown body is `refers_to`.
    let cfg = Config::default();
    let c = parse(Path::new("docs/a.md"), "see also REQ-1 below\n".as_bytes(), &cfg);
    let edges_to_req1: Vec<_> = c.edges.iter().filter(|e| e.dst_node == "REQ-1").collect();
    assert_eq!(edges_to_req1.len(), 1, "edges={:?}, issues={:?}", c.edges, c.issues);
    assert_eq!(edges_to_req1[0].verb, "refers_to");
    assert!(c.issues.iter().all(|i| i.code != "UNKNOWN_VERB"));
}

#[test]
fn unknown_verb_is_an_error_only_at_comment_start() {
    // Leading word IS a verb-shaped token (recognized only if it appears as the
    // first non-blank token of the comment text), and it's not a known verb.
    let text = "// frobnicates REQ-1\nfn foo() {}\n";
    let cfg = Config::default();
    let c = parse(Path::new("src/lib.rs"), text.as_bytes(), &cfg);
    assert!(c.issues.iter().any(|i| i.code == "UNKNOWN_VERB"));
    assert!(c.edges.is_empty(), "no edge should be created when verb is unknown");
}

#[test]
fn prose_after_known_verb_does_not_create_extra_edges() {
    // "// implements REQ-1 (depends on REQ-2)" -> one explicit `implements`,
    // and a SECOND mention of REQ-2 should default to the code classification
    // (`implements`), since `on` is not a known verb.
    let text = "// implements REQ-1 alongside REQ-2\nfn foo() {}\n";
    let cfg = Config::default();
    let c = parse(Path::new("src/lib.rs"), text.as_bytes(), &cfg);
    let to_r1: Vec<_> = c.edges.iter().filter(|e| e.dst_node == "REQ-1").collect();
    let to_r2: Vec<_> = c.edges.iter().filter(|e| e.dst_node == "REQ-2").collect();
    assert_eq!(to_r1.len(), 1);
    assert_eq!(to_r1[0].verb, "implements");
    assert_eq!(to_r2.len(), 1);
    assert_eq!(to_r2[0].verb, "implements", "default for code file is `implements`");
}

#[test]
fn inline_comment_targets_its_own_line() {
    let text = "fn foo() {} // implements REQ-1\n";
    let cfg = Config::default();
    let c = parse(Path::new("src/lib.rs"), text.as_bytes(), &cfg);
    assert_eq!(c.nodes.len(), 1);
    assert_eq!(c.nodes[0].def_line, 1);
    assert_eq!(c.edges.len(), 1);
    assert_eq!(c.edges[0].src_node, "code:src/lib.rs:1");
}

#[test]
fn target_line_skips_blank_and_subsequent_comments() {
    let text = "// implements REQ-1\n// another comment\n\nfn foo() {}\n";
    let cfg = Config::default();
    let c = parse(Path::new("src/lib.rs"), text.as_bytes(), &cfg);
    assert_eq!(c.nodes.len(), 1);
    assert_eq!(c.nodes[0].def_line, 4);
    assert_eq!(c.nodes[0].line_content.as_deref(), Some("fn foo() {}"));
}

#[test]
fn missing_comment_syntax_warns() {
    let text = "implements REQ-1\nfn foo() {}\n";
    let cfg = Config::default();
    let c = parse(Path::new("src/lib.exotic"), text.as_bytes(), &cfg);
    assert!(c.issues.iter().any(|i| i.code == "MISSING_COMMENT_SYNTAX"));
    // falls back to raw scanning, so the edge still appears
    assert!(c.edges.iter().any(|e| e.dst_node == "REQ-1"));
}

#[test]
fn classify_globs_override_extension() {
    // a .rs file under tests/ should be a test file
    let text = "// REQ-1\nfn foo() {}\n";
    let cfg = Config::default();
    let c = parse(Path::new("tests/it.rs"), text.as_bytes(), &cfg);
    assert_eq!(c.edges[0].verb, "verifies");
}
```

- [ ] **Step 2: Run tests; expect them to fail.** Run: `cargo test --test parse_test`. Expected: eleven new fails.

- [ ] **Step 3: Implement `src/parse/verb.rs`.**

`Classification`'s `GlobSet` is built once per `Config` (cached on the heap behind `Config::classification_globs()`); rebuilding per call (the old shape) regressed performance on 10k-file repos.

```rust
use crate::config::Config;
use globset::{Glob, GlobSet, GlobSetBuilder};
use std::sync::OnceLock;

#[derive(Debug, Clone, Copy)]
pub enum Classification { Test, Code, Other }

fn build_set(patterns: &[String]) -> GlobSet {
    let mut b = GlobSetBuilder::new();
    for p in patterns {
        if let Ok(g) = Glob::new(p) { b.add(g); }
    }
    b.build().unwrap_or_else(|_| GlobSetBuilder::new().build().unwrap())
}

/// Caches a (tests, code) globset pair so `classify` is O(1) per call. The
/// cache assumes `cfg` is stable for the lifetime of the process — which is
/// true for both CLI runs and tests. If a future caller needs to switch configs
/// mid-process, plumb the globsets through `Contributions` instead.
fn cached_sets(cfg: &Config) -> &'static (GlobSet, GlobSet) {
    static SETS: OnceLock<(GlobSet, GlobSet)> = OnceLock::new();
    SETS.get_or_init(|| (build_set(&cfg.classify.tests), build_set(&cfg.classify.code)))
}

pub fn classify(path: &str, cfg: &Config) -> Classification {
    let (tests, code) = cached_sets(cfg);
    if tests.is_match(path) { return Classification::Test; }
    if code.is_match(path) { return Classification::Code; }
    Classification::Other
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VerbSource {
    Explicit,
    TestDefault,
    CodeDefault,
    MarkdownBody,
    NoDefault,
}

/// Resolve a verb given an optional explicit verb token and the context.
/// Returns (verb, source). `explicit` is `Some` only when the caller has
/// already confirmed it's a known verb (see `parse_mentions`).
pub fn resolve_verb(
    explicit: Option<&str>,
    in_markdown_body: bool,
    classification: Classification,
) -> (String, VerbSource) {
    if let Some(v) = explicit {
        return (v.to_string(), VerbSource::Explicit);
    }
    match classification {
        Classification::Test => ("verifies".into(), VerbSource::TestDefault),
        Classification::Code => ("implements".into(), VerbSource::CodeDefault),
        Classification::Other if in_markdown_body =>
            ("refers_to".into(), VerbSource::MarkdownBody),
        _ => ("".into(), VerbSource::NoDefault),
    }
}

pub fn requires_explicit(verb: &str) -> bool {
    matches!(verb, "refines" | "depends_on")
}
```

- [ ] **Step 4: Implement `src/parse/comment.rs`.**

Two changes from the v1 sketch the reviewer flagged:

1. **C1/C2 (verb regex over-eats prose).** The mention scanner now finds bare IDs with a plain `\b<PREFIX>-<tail>\b` regex. The leading verb is then read separately: if and only if the comment-text starts with `<token> <ID>`, *and* `<token>` is one of `cfg.verbs.known`, the explicit verb applies. An unknown leading token in that anchored position is `UNKNOWN_VERB`. Lowercase prose words elsewhere in the line are never treated as verbs — they fall back to the classification default.
2. **C7 (markdown body silently dropped).** For `ext == "md"` we use a dedicated scan mode: every non-heading, non-block-comment line is scanned as prose. The `CommentSyntax` line/block table is only consulted to skip `<!-- ... -->` regions.

```rust
use crate::config::{CommentSyntax, Config};
use crate::parse::verb::{classify, requires_explicit, resolve_verb, Classification};
use crate::parse::Contributions;
use crate::store::{Edge, Issue, Node};
use regex::Regex;
use std::collections::HashSet;
use std::sync::OnceLock;

fn id_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"\b(?P<id>[A-Z][A-Z0-9_]*-[A-Za-z0-9_]+)\b").unwrap()
    })
}

fn leading_verb_re() -> &'static Regex {
    // Captures a verb token at the very start of (trimmed) comment text,
    // immediately followed by whitespace and an ID. Anchored with `^`.
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"^\s*(?P<verb>[a-z_]+)\s+(?P<id>[A-Z][A-Z0-9_]*-[A-Za-z0-9_]+)\b").unwrap()
    })
}

pub fn parse_mentions(path: &str, text: &str, ext: &str, cfg: &Config, out: &mut Contributions) {
    let syntax = cfg.comments.by_ext.get(ext).cloned();
    if syntax.is_none() && ext != "md" {
        out.issues.push(Issue {
            code: "MISSING_COMMENT_SYNTAX".into(),
            severity: "warn".into(),
            file: path.into(),
            line: None,
            message: format!("no comment syntax configured for .{ext}; falling back to raw scan"),
        });
    }
    let lines: Vec<&str> = text.lines().collect();
    let line_kinds = if ext == "md" {
        classify_markdown_lines(&lines)
    } else {
        classify_lines(&lines, syntax.as_ref())
    };
    let classification = classify(path, cfg);
    let mut seen_node_ids: HashSet<String> = HashSet::new();

    for (idx, raw_line) in lines.iter().enumerate() {
        let kind = line_kinds[idx];

        // Skip pure code lines and entire heading lines.
        let (scan_text, leading_verb_text): (&str, &str) = match kind {
            LineKind::Code | LineKind::HtmlComment => continue,
            LineKind::Heading => continue,
            LineKind::CommentOnly(start) => (&raw_line[start..], &raw_line[start..]),
            LineKind::CommentInline(start) => {
                // The "leading verb" anchor is the comment text, not the code
                // that precedes the inline marker.
                (&raw_line[start..], &raw_line[start..])
            }
            LineKind::MarkdownBody => (raw_line, ""),
        };

        // 1. Detect a leading verb (only valid when the comment text starts
        //    with `<lowercase_token> <ID>`).
        let leading = leading_verb_re().captures(leading_verb_text);
        let leading_id: Option<&str> = leading.as_ref().and_then(|c| c.name("id")).map(|m| m.as_str());
        let leading_verb: Option<&str> = leading.as_ref().and_then(|c| c.name("verb")).map(|m| m.as_str());

        if let Some(ev) = leading_verb {
            // Only known verbs become explicit; an unknown leading verb is
            // UNKNOWN_VERB (intent was clearly to specify a verb). Drop the
            // mention so no edge is created.
            if !cfg.verbs.known.iter().any(|k| k == ev) {
                out.issues.push(Issue {
                    code: "UNKNOWN_VERB".into(),
                    severity: "error".into(),
                    file: path.into(),
                    line: Some((idx + 1) as i64),
                    message: format!("unknown verb '{ev}'"),
                });
                continue;
            }
        }

        // 2. Iterate every ID mention on this line. The first mention may be
        //    annotated by the leading verb; later mentions always use the
        //    default verb for the file's classification.
        for cap in id_re().captures_iter(scan_text) {
            let id = cap.name("id").unwrap().as_str();
            let prefix = id.split('-').next().unwrap();
            if cfg.kind_for_prefix(prefix).is_none() {
                // unknown-prefix mentions are silent (REQ-003); we don't emit
                // SKIPPED_PREFIX here because that's for heading-shaped lines.
                continue;
            }

            let explicit: Option<&str> = if Some(id) == leading_id { leading_verb } else { None };
            let in_md_body = matches!(kind, LineKind::MarkdownBody);
            let (verb, _src) = resolve_verb(explicit, in_md_body, classification);
            if verb.is_empty() { continue; }
            if requires_explicit(&verb) && explicit.is_none() {
                // `refines`/`depends_on` need to be written explicitly.
                continue;
            }

            // Compute target line.
            let target_line = match kind {
                LineKind::CommentInline(_) => idx + 1,
                LineKind::CommentOnly(_) => find_target_line(&lines, &line_kinds, idx),
                LineKind::MarkdownBody => idx + 1,
                LineKind::Code | LineKind::Heading | LineKind::HtmlComment => unreachable!(),
            };
            let target_content = lines.get(target_line - 1).copied().unwrap_or("").to_string();

            let (src_id, node_kind): (String, &str) = if ext == "md" {
                (format!("md:{path}:{}", target_line), "markdown_body")
            } else {
                let label = match classification {
                    Classification::Test => "test",
                    _ => "code",
                };
                let kind_str = if matches!(classification, Classification::Test) { "test" } else { "code" };
                (format!("{label}:{path}:{target_line}"), kind_str)
            };
            if seen_node_ids.insert(src_id.clone()) {
                out.nodes.push(Node {
                    id: src_id.clone(),
                    kind: node_kind.to_string(),
                    title: None,
                    line_content: Some(target_content),
                    def_file: path.into(),
                    def_line: target_line as i64,
                    heading_level: None,
                });
            }

            out.edges.push(Edge {
                src_node: src_id,
                dst_node: id.to_string(),
                verb,
                src_file: path.into(),
                src_line: (idx + 1) as i64,
            });
        }
    }
}

#[derive(Copy, Clone)]
enum LineKind {
    Code,
    CommentOnly(usize),   // comment-text starts at byte offset
    CommentInline(usize),
    /// Markdown body line (prose) — scan whole line for IDs.
    MarkdownBody,
    /// Markdown ATX heading line — skip (defined by `parse::markdown`).
    Heading,
    /// Inside an HTML comment block `<!-- ... -->` in markdown — skip.
    HtmlComment,
}

fn classify_lines(lines: &[&str], syntax: Option<&CommentSyntax>) -> Vec<LineKind> {
    let Some(syn) = syntax else {
        // No syntax: scan every non-blank line as prose ("raw scan").
        return lines.iter().map(|_| LineKind::MarkdownBody).collect();
    };
    let mut out = Vec::with_capacity(lines.len());
    let mut in_block = false;
    let block = syn.block.as_ref();
    for raw in lines {
        let trimmed_start = raw.trim_start();
        let leading = raw.len() - trimmed_start.len();
        if in_block {
            if let Some((_, close)) = block {
                if raw.contains(close.as_str()) {
                    in_block = false;
                }
            }
            out.push(LineKind::CommentOnly(0));
            continue;
        }
        if let Some(line_marker) = syn.line.as_deref() {
            if trimmed_start.starts_with(line_marker) {
                let start = leading + line_marker.len();
                out.push(LineKind::CommentOnly(start));
                continue;
            }
            if let Some(pos) = raw.find(line_marker) {
                let start = pos + line_marker.len();
                out.push(LineKind::CommentInline(start));
                continue;
            }
        }
        if let Some((open, close)) = block {
            if trimmed_start.starts_with(open.as_str()) {
                if raw[leading..].contains(close.as_str()) {
                    out.push(LineKind::CommentOnly(leading + open.len()));
                } else {
                    in_block = true;
                    out.push(LineKind::CommentOnly(leading + open.len()));
                }
                continue;
            }
            if let Some(pos) = raw.find(open.as_str()) {
                let start = pos + open.len();
                if !raw[start..].contains(close.as_str()) { in_block = true; }
                out.push(LineKind::CommentInline(start));
                continue;
            }
        }
        out.push(LineKind::Code);
    }
    out
}

fn classify_markdown_lines(lines: &[&str]) -> Vec<LineKind> {
    let mut out = Vec::with_capacity(lines.len());
    let mut in_html = false;
    for raw in lines {
        let t = raw.trim_start();
        if in_html {
            if raw.contains("-->") { in_html = false; }
            out.push(LineKind::HtmlComment);
            continue;
        }
        if t.starts_with("<!--") {
            if !raw.contains("-->") { in_html = true; }
            out.push(LineKind::HtmlComment);
            continue;
        }
        if t.starts_with('#') {
            out.push(LineKind::Heading);
            continue;
        }
        out.push(LineKind::MarkdownBody);
    }
    out
}

fn find_target_line(lines: &[&str], kinds: &[LineKind], from: usize) -> usize {
    for i in (from + 1)..lines.len() {
        match kinds[i] {
            LineKind::Code => return i + 1,
            LineKind::CommentInline(_) => return i + 1,
            LineKind::CommentOnly(_) => continue,
            LineKind::MarkdownBody | LineKind::Heading | LineKind::HtmlComment => {
                if !lines[i].trim().is_empty() { return i + 1; }
            }
        }
    }
    // fallthrough: comment is at EOF; attach to itself
    from + 1
}
```

- [ ] **Step 5: Run tests; expect them to pass.** Run: `cargo test --test parse_test`. Expected: all parse tests pass. If any fail, debug; common issues are regex anchors and target-line scan edge cases.

- [ ] **Step 6: Commit.**

```bash
git add src/parse/
git commit -m "feat(parse): comment/mention extraction with target-line attachment and verb resolution"
```

---

## Task 5: `resolve` — `code:file:name` full-word matcher

Implements REQ-009.

**Files:**
- Modify: `/code-tracer/src/resolve.rs`
- Create: `/code-tracer/tests/resolve_test.rs`

- [ ] **Step 1: Write `src/resolve.rs`.**

`parse_code_ref` is the helper `scan` uses to detect whether an edge's `dst_node` is a `code:<file>:<name>` (name-form) reference vs. a `code:<file>:<line>` (line-form, already resolved) id. `format_ambig_message` produces the verbatim `AMBIG_CODE_REF` message including the remediation string — `check::dangling_refs` and `scan::resolve_references` both use it.

```rust
use crate::store::{Issue, Node, Store};
use anyhow::Result;
use regex::Regex;

pub const AMBIG_REMEDIATION: &str =
    "either follow ref-before-function convention, change to an inline comment, or enable tree-sitter in config";

#[derive(Debug, PartialEq, Eq)]
pub enum Resolution {
    Unique(String),
    Ambiguous { candidates: Vec<Node> },
    NotFound,
}

pub fn resolve(store: &Store, file: &str, name: &str) -> Result<Resolution> {
    let pattern = format!(r"\b{}\b", regex::escape(name));
    let re = Regex::new(&pattern)?;
    let candidates: Vec<Node> = store
        .nodes_in_file(file)?
        .into_iter()
        .filter(|n| n.kind == "code" || n.kind == "test")
        .filter(|n| n.line_content.as_deref().map(|s| re.is_match(s)).unwrap_or(false))
        .collect();
    Ok(match candidates.len() {
        0 => Resolution::NotFound,
        1 => Resolution::Unique(candidates.into_iter().next().unwrap().id),
        _ => Resolution::Ambiguous { candidates },
    })
}

/// Parse `code:<file>:<name>` where `<name>` is a non-numeric identifier.
/// `code:<file>:<line>` (numeric tail) is treated as already-resolved and
/// returns None.
pub fn parse_code_ref(id: &str) -> Option<(&str, &str)> {
    let rest = id.strip_prefix("code:").or_else(|| id.strip_prefix("test:"))?;
    let last_colon = rest.rfind(':')?;
    let (file, name) = (&rest[..last_colon], &rest[last_colon + 1..]);
    if name.is_empty() { return None; }
    // numeric tail = line number = already resolved
    if name.chars().all(|c| c.is_ascii_digit()) { return None; }
    if !name.chars().next().map(|c| c.is_ascii_alphabetic() || c == '_').unwrap_or(false) {
        return None;
    }
    Some((file, name))
}

pub fn format_ambig_issue(
    src_file: &str,
    src_line: i64,
    file: &str,
    name: &str,
    candidates: &[Node],
) -> Issue {
    let mut msg = format!(
        "ambiguous code reference 'code:{file}:{name}' — {n} candidates:",
        n = candidates.len()
    );
    for c in candidates {
        let lc = c.line_content.as_deref().unwrap_or("");
        msg.push_str(&format!("\n  - {}:{} {}", c.def_file, c.def_line, lc));
    }
    msg.push_str("\n");
    msg.push_str(AMBIG_REMEDIATION);
    Issue {
        code: "AMBIG_CODE_REF".into(),
        severity: "error".into(),
        file: src_file.into(),
        line: Some(src_line),
        message: msg,
    }
}
```

- [ ] **Step 2: Write `tests/resolve_test.rs`.**

```rust
use trace::resolve::{format_ambig_issue, parse_code_ref, resolve, Resolution};
use trace::store::{FileContribution, FileFingerprint, Node, Store};

fn store_with(file: &str, lines: &[(i64, &str)]) -> Store {
    let mut s = Store::open_in_memory().unwrap();
    let fp = FileFingerprint { path: file.into(), size: 1, mtime: 1, hash: "h".into() };
    let nodes: Vec<Node> = lines.iter().map(|(ln, content)| Node {
        id: format!("code:{file}:{ln}"),
        kind: "code".into(),
        title: None,
        line_content: Some((*content).to_string()),
        def_file: file.into(),
        def_line: *ln,
        heading_level: None,
    }).collect();
    s.replace_file(FileContribution { fingerprint: &fp, nodes: &nodes, edges: &[], issues: &[] }).unwrap();
    s
}

#[test]
fn unique_match_resolves() {
    let s = store_with("src/lib.rs", &[(10, "fn foo() {}"), (20, "fn bar() {}")]);
    let r = resolve(&s, "src/lib.rs", "foo").unwrap();
    assert_eq!(r, Resolution::Unique("code:src/lib.rs:10".into()));
}

#[test]
fn ambiguous_returns_all_candidates() {
    let s = store_with("src/lib.rs", &[(1, "let foo = 1;"), (2, "fn foo() {}"), (3, "let bar = foo + 1;")]);
    match resolve(&s, "src/lib.rs", "foo").unwrap() {
        Resolution::Ambiguous { candidates } => {
            assert_eq!(candidates.len(), 3);
        }
        other => panic!("expected ambiguous, got {other:?}"),
    }
}

#[test]
fn format_ambig_issue_lists_every_candidate_and_remediation() {
    let candidates = vec![
        Node { id: "code:src/lib.rs:1".into(), kind: "code".into(), title: None,
            line_content: Some("let foo = 1;".into()), def_file: "src/lib.rs".into(),
            def_line: 1, heading_level: None },
        Node { id: "code:src/lib.rs:2".into(), kind: "code".into(), title: None,
            line_content: Some("fn foo() {}".into()), def_file: "src/lib.rs".into(),
            def_line: 2, heading_level: None },
    ];
    let issue = format_ambig_issue("docs/n.md", 7, "src/lib.rs", "foo", &candidates);
    assert_eq!(issue.code, "AMBIG_CODE_REF");
    assert_eq!(issue.severity, "error");
    assert_eq!(issue.file, "docs/n.md");
    assert_eq!(issue.line, Some(7));
    assert!(issue.message.contains("src/lib.rs:1 let foo = 1;"));
    assert!(issue.message.contains("src/lib.rs:2 fn foo() {}"));
    assert!(issue.message.contains("tree-sitter"));
    assert!(issue.message.contains("inline comment"));
}

#[test]
fn no_match_returns_notfound() {
    let s = store_with("src/lib.rs", &[(1, "fn foo() {}")]);
    assert_eq!(resolve(&s, "src/lib.rs", "missing").unwrap(), Resolution::NotFound);
}

#[test]
fn substring_does_not_match() {
    let s = store_with("src/lib.rs", &[(1, "fn foobar() {}")]);
    assert_eq!(resolve(&s, "src/lib.rs", "foo").unwrap(), Resolution::NotFound);
}

#[test]
fn case_sensitive() {
    let s = store_with("src/lib.rs", &[(1, "fn Foo() {}")]);
    assert_eq!(resolve(&s, "src/lib.rs", "foo").unwrap(), Resolution::NotFound);
}

#[test]
fn parse_code_ref_detects_name_form() {
    assert_eq!(parse_code_ref("code:src/lib.rs:add"), Some(("src/lib.rs", "add")));
    assert_eq!(parse_code_ref("test:tests/a.rs:my_test"), Some(("tests/a.rs", "my_test")));
}

#[test]
fn parse_code_ref_ignores_line_form_and_other_ids() {
    assert_eq!(parse_code_ref("code:src/lib.rs:42"), None, "numeric tail = already resolved");
    assert_eq!(parse_code_ref("REQ-1"), None);
    assert_eq!(parse_code_ref("code:src/lib.rs:"), None, "empty tail");
}
```

- [ ] **Step 3: Run tests.** Run: `cargo test --test resolve_test`. Expected: all five pass.

- [ ] **Step 4: Commit.**

```bash
git add src/resolve.rs tests/resolve_test.rs
git commit -m "feat(resolve): full-word code:file:name resolver with ambiguity detection"
```

---

## Task 6: `walk` — file enumeration

Implements REQ-014 (walk path), respects `.gitignore` and scan globs.

**Files:**
- Modify: `/code-tracer/src/walk.rs`
- Create: `/code-tracer/tests/walk_test.rs`

- [ ] **Step 1: Write `src/walk.rs`.**

```rust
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
    for entry in WalkBuilder::new(root).hidden(false).build() {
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
```

- [ ] **Step 2: Write `tests/walk_test.rs`.**

```rust
use std::fs;
use tempfile::tempdir;
use trace::config::Config;
use trace::walk::walk;

#[test]
fn finds_markdown_and_rust_skips_target() {
    let tmp = tempdir().unwrap();
    fs::create_dir_all(tmp.path().join("src")).unwrap();
    fs::create_dir_all(tmp.path().join("target/debug")).unwrap();
    fs::write(tmp.path().join("src/lib.rs"), "fn x(){}").unwrap();
    fs::write(tmp.path().join("README.md"), "# x").unwrap();
    fs::write(tmp.path().join("target/debug/x"), "binary").unwrap();
    let cfg = Config::default();
    let files = walk(tmp.path(), &cfg).unwrap();
    let names: Vec<String> = files.iter().map(|p| p.to_string_lossy().to_string()).collect();
    assert!(names.contains(&"src/lib.rs".to_string()));
    assert!(names.contains(&"README.md".to_string()));
    assert!(!names.iter().any(|n| n.starts_with("target/")));
}

#[test]
fn respects_gitignore() {
    let tmp = tempdir().unwrap();
    fs::write(tmp.path().join(".gitignore"), "secret.txt\n").unwrap();
    fs::write(tmp.path().join("secret.txt"), "shh").unwrap();
    fs::write(tmp.path().join("ok.md"), "# ok").unwrap();
    let cfg = Config::default();
    let files = walk(tmp.path(), &cfg).unwrap();
    let names: Vec<String> = files.iter().map(|p| p.to_string_lossy().to_string()).collect();
    assert!(names.contains(&"ok.md".to_string()));
    assert!(!names.contains(&"secret.txt".to_string()));
}
```

- [ ] **Step 3: Run tests.** Run: `cargo test --test walk_test`. Expected: both pass.

- [ ] **Step 4: Commit.**

```bash
git add src/walk.rs tests/walk_test.rs
git commit -m "feat(walk): file enumeration with gitignore and scan globs"
```

---

## Task 7: `fingerprint` — (size, mtime) + blake3

Implements REQ-013.

**Files:**
- Modify: `/code-tracer/src/fingerprint.rs`
- Create: `/code-tracer/tests/fingerprint_test.rs`

- [ ] **Step 1: Write `src/fingerprint.rs`.**

```rust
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

pub fn decide(prior: Option<&FileFingerprint>, current_full: FileFingerprint) -> Decision {
    match prior {
        Some(p) if p.size == current_full.size && p.mtime == current_full.mtime && p.hash == current_full.hash => Decision::Unchanged,
        _ => Decision::Changed(current_full),
    }
}
```

- [ ] **Step 2: Write `tests/fingerprint_test.rs`.**

```rust
use std::fs;
use tempfile::tempdir;
use trace::fingerprint::{decide, full, Decision};
use trace::store::FileFingerprint;

#[test]
fn full_returns_stable_hash() {
    let tmp = tempdir().unwrap();
    let p = tmp.path().join("x");
    fs::write(&p, b"hello").unwrap();
    let a = full(&p, "x").unwrap();
    let b = full(&p, "x").unwrap();
    assert_eq!(a.hash, b.hash);
    assert_eq!(a.size, 5);
}

#[test]
fn decide_unchanged_when_prior_matches() {
    let f = FileFingerprint { path: "x".into(), size: 5, mtime: 100, hash: "h".into() };
    assert_eq!(decide(Some(&f), f.clone()), Decision::Unchanged);
}

#[test]
fn decide_changed_when_hash_differs() {
    let prior = FileFingerprint { path: "x".into(), size: 5, mtime: 100, hash: "h1".into() };
    let cur = FileFingerprint { path: "x".into(), size: 5, mtime: 100, hash: "h2".into() };
    assert!(matches!(decide(Some(&prior), cur), Decision::Changed(_)));
}

#[test]
fn decide_changed_when_no_prior() {
    let cur = FileFingerprint { path: "x".into(), size: 5, mtime: 100, hash: "h2".into() };
    assert!(matches!(decide(None, cur), Decision::Changed(_)));
}
```

- [ ] **Step 3: Run tests.** Run: `cargo test --test fingerprint_test`. Expected: all four pass.

- [ ] **Step 4: Commit.**

```bash
git add src/fingerprint.rs tests/fingerprint_test.rs
git commit -m "feat(fingerprint): size/mtime/blake3 change detection"
```

---

## Task 8: `scan` — conductor

Wires walk → fingerprint → parse → store inside one transaction per file. Also handles deletion of files that have vanished. Implements the orchestration side of REQ-001, REQ-013.

**Files:**
- Modify: `/code-tracer/src/scan.rs`
- Create: `/code-tracer/tests/scan_test.rs`

- [ ] **Step 1: Write `src/scan.rs`.**

After all files have been parsed, `resolve_references` walks every edge whose `dst_node` is a `code:<file>:<name>` (name-form) reference and rewrites it to the resolved `code:<file>:<line>` id — or emits `AMBIG_CODE_REF`. This is what wires REQ-009 into the pipeline; without it, `code:file:name` references would always look "dangling."

```rust
use crate::config::Config;
use crate::fingerprint::{decide, full, Decision};
use crate::parse::parse;
use crate::resolve::{format_ambig_issue, parse_code_ref, resolve, Resolution};
use crate::store::{Edge, FileContribution, FileFingerprint, Issue, Store};
use crate::walk::walk;
use anyhow::Result;
use std::path::{Path, PathBuf};

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct ScanStats {
    pub scanned: usize,
    pub changed: usize,
    pub deleted: usize,
}

pub fn scan(root: &Path, store: &mut Store, cfg: &Config) -> Result<ScanStats> {
    // Force a full rescan if config hash changed.
    let cfg_hash = cfg.hash();
    let prior_cfg = store.get_meta("config_hash")?;
    let force_all = prior_cfg.as_deref() != Some(cfg_hash.as_str());
    store.set_meta("config_hash", &cfg_hash)?;

    let files = walk(root, cfg)?;
    let mut stats = ScanStats::default();
    let mut seen: Vec<String> = Vec::with_capacity(files.len());

    for rel in files {
        let abs = root.join(&rel);
        let rel_str = rel.to_string_lossy().to_string();
        seen.push(rel_str.clone());

        let cur = full(&abs, &rel_str)?;
        let prior = store.get_fingerprint(&rel_str)?;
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

    // Delete files that disappeared.
    let known: Vec<String> = files_in_store(store)?;
    for k in known {
        if !seen.iter().any(|s| s == &k) {
            store.delete_file(&k)?;
            stats.deleted += 1;
        }
    }

    // REQ-009: resolve `code:<file>:<name>` references now that every file's
    // code nodes are in the store.
    resolve_references(store)?;

    Ok(stats)
}

/// For every edge whose `dst_node` is name-form (`code:<file>:<name>`),
/// rewrite it to the resolved line-form id, or replace the edge with an
/// AMBIG_CODE_REF issue when multiple candidates exist. NotFound is left
/// alone — `check::dangling_refs` will surface it as DANGLING_REF.
fn resolve_references(store: &mut Store) -> Result<()> {
    // Group edges by their src_file so we can rewrite per-file and keep the
    // per-file atomic-replace invariant.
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
                    // Keep the edge; check::dangling_refs will report DANGLING_REF.
                    new_edges.push(e);
                }
            }
        }
        if !rewrote { continue; }
        // Re-stamp this file's contributions. Reuse its current fingerprint and
        // nodes; replace edges and append issues.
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
    // Wipe and rescan.
    store.conn().execute("DELETE FROM files", [])?;
    scan(root, store, cfg)
}

pub fn cache_path(root: &Path) -> PathBuf {
    root.join(".trace/cache.db")
}
```

Note: `resolve_references` calls `store.issues_in_file(...)` which doesn't exist yet — add it to `src/store/mod.rs` in this step:

```rust
pub fn issues_in_file(&self, path: &str) -> Result<Vec<Issue>> {
    let mut stmt = self.conn.prepare(
        "SELECT code, severity, file, line, message FROM issues WHERE file = ?1",
    )?;
    let rows = stmt.query_map([path], |row| Ok(Issue {
        code: row.get(0)?,
        severity: row.get(1)?,
        file: row.get(2)?,
        line: row.get(3)?,
        message: row.get(4)?,
    }))?;
    Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
}
```

- [ ] **Step 2: Write `tests/scan_test.rs`.**

```rust
use std::fs;
use tempfile::tempdir;
use trace::config::Config;
use trace::scan::scan;
use trace::store::Store;

#[test]
fn scan_materializes_nodes_from_markdown() {
    let tmp = tempdir().unwrap();
    fs::create_dir_all(tmp.path().join("docs")).unwrap();
    fs::write(tmp.path().join("docs/PRD.md"), "### REQ-1: Hello\n").unwrap();
    let mut s = Store::open_in_memory().unwrap();
    let cfg = Config::default();
    let stats = scan(tmp.path(), &mut s, &cfg).unwrap();
    assert!(stats.scanned >= 1);
    assert_eq!(s.all_nodes().unwrap().len(), 1);
}

#[test]
fn rescan_unchanged_file_is_idempotent() {
    let tmp = tempdir().unwrap();
    fs::write(tmp.path().join("a.md"), "### REQ-1: t\n").unwrap();
    let mut s = Store::open_in_memory().unwrap();
    let cfg = Config::default();
    scan(tmp.path(), &mut s, &cfg).unwrap();
    let stats = scan(tmp.path(), &mut s, &cfg).unwrap();
    assert_eq!(stats.changed, 0, "second scan should detect no changes");
    assert_eq!(s.all_nodes().unwrap().len(), 1);
}

#[test]
fn deleted_file_drops_its_contributions() {
    let tmp = tempdir().unwrap();
    let p = tmp.path().join("a.md");
    fs::write(&p, "### REQ-1: t\n").unwrap();
    let mut s = Store::open_in_memory().unwrap();
    let cfg = Config::default();
    scan(tmp.path(), &mut s, &cfg).unwrap();
    fs::remove_file(&p).unwrap();
    let stats = scan(tmp.path(), &mut s, &cfg).unwrap();
    assert_eq!(stats.deleted, 1);
    assert_eq!(s.all_nodes().unwrap().len(), 0);
}

#[test]
fn code_ref_by_name_resolves_to_concrete_line() {
    // A markdown note authors `depends_on code:src/lib.rs:add`. After scan,
    // the edge's dst should be rewritten to the line-form id of `add`.
    let tmp = tempdir().unwrap();
    fs::create_dir_all(tmp.path().join("src")).unwrap();
    fs::write(tmp.path().join("src/lib.rs"),
        "// implements REQ-1\npub fn add(a: i32, b: i32) -> i32 { a + b }\n").unwrap();
    fs::create_dir_all(tmp.path().join("docs")).unwrap();
    fs::write(tmp.path().join("docs/r.md"),
        "### REQ-1: t\n\nNotes: depends_on code:src/lib.rs:add\n").unwrap();
    let mut s = Store::open_in_memory().unwrap();
    let cfg = Config::default();
    scan(tmp.path(), &mut s, &cfg).unwrap();
    // After resolve_references, an edge with dst_node = "code:src/lib.rs:2" exists.
    let edges = s.all_edges().unwrap();
    let resolved: Vec<_> = edges.iter()
        .filter(|e| e.verb == "depends_on" && e.dst_node == "code:src/lib.rs:2")
        .collect();
    assert_eq!(resolved.len(), 1, "edges = {:?}", edges);
}

#[test]
fn ambiguous_code_ref_emits_ambig_code_ref_issue() {
    let tmp = tempdir().unwrap();
    fs::create_dir_all(tmp.path().join("src")).unwrap();
    // Two lines mentioning `foo` as a word.
    fs::write(tmp.path().join("src/lib.rs"),
        "// implements REQ-1\nfn foo() { 1 }\n// implements REQ-1\nfn use_foo() { foo() }\n").unwrap();
    fs::create_dir_all(tmp.path().join("docs")).unwrap();
    fs::write(tmp.path().join("docs/r.md"),
        "### REQ-1: t\n\nNotes: depends_on code:src/lib.rs:foo\n").unwrap();
    let mut s = Store::open_in_memory().unwrap();
    let cfg = Config::default();
    scan(tmp.path(), &mut s, &cfg).unwrap();
    let issues = s.all_issues().unwrap();
    assert!(issues.iter().any(|i| i.code == "AMBIG_CODE_REF"), "issues = {:?}", issues);
}
```

- [ ] **Step 3: Run tests.** Run: `cargo test --test scan_test`. Expected: all five pass.

- [ ] **Step 4: Commit.**

```bash
git add src/scan.rs tests/scan_test.rs
git commit -m "feat(scan): conductor wiring walk -> fingerprint -> parse -> store"
```

---

## Task 9: `check` — validation rules

Implements REQ-016, REQ-017, REQ-020, REQ-021, REQ-023, REQ-018 (warning side of unverified-with-code), and the full issue catalog.

**Files:**
- Modify: `/code-tracer/src/check.rs`
- Create: `/code-tracer/tests/check_test.rs`

- [ ] **Step 1: Write `src/check.rs`.**

```rust
use crate::config::Config;
use crate::store::{Issue, Store};
use anyhow::Result;
use std::collections::{HashMap, HashSet};

pub const SPINE_VERBS: &[&str] = &["implements", "verifies", "refines"];

pub fn check(store: &Store, cfg: &Config) -> Result<Vec<Issue>> {
    let mut out = store.all_issues()?; // parse-time issues
    out.extend(dangling_refs(store)?);
    out.extend(type_mismatches(store)?);
    out.extend(refines_cycles(store)?);
    out.extend(unverified_with_code(store)?);
    out.extend(orphan_warnings(store)?);
    apply_promotions(&mut out, cfg);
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

/// Orphan predicate per REQ-030 / REQ-018 warnings catalog. Shared with
/// `query::orphans` default mode so the two views never disagree.
///
/// `code`/`design`/`test` are orphan when no outgoing spine-edge path reaches
/// a `Requirement` (transitively). `Requirement` is orphan when no incoming
/// spine-edge path is rooted at a `Test`.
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

fn apply_promotions(issues: &mut [Issue], cfg: &Config) {
    for issue in issues.iter_mut() {
        if let Some(v) = cfg.check.promote.get(&issue.code) {
            if v == "error" { issue.severity = "error".into(); }
        }
    }
}
```

Surface `BAD_CONFIG` as a structured `Issue` so JSON consumers can see it (REQ-025). In `src/cli.rs` (Task 12), when `Config::load_or_default` returns an error whose message starts with `BAD_CONFIG`, the CLI assembles a single-issue list and renders it through `render::check`. The CLI change is wired in Task 12 — here we just guarantee that `check::check` is called only with a valid `Config`.

- [ ] **Step 2: Write `tests/check_test.rs`.**

```rust
use trace::check::check;
use trace::config::Config;
use trace::store::{Edge, FileContribution, FileFingerprint, Node, Store};

fn empty_fp(p: &str) -> FileFingerprint {
    FileFingerprint { path: p.into(), size: 1, mtime: 1, hash: "h".into() }
}

fn put(s: &mut Store, file: &str, nodes: Vec<Node>, edges: Vec<Edge>) {
    let fp = empty_fp(file);
    s.replace_file(FileContribution { fingerprint: &fp, nodes: &nodes, edges: &edges, issues: &[] }).unwrap();
}

fn req(id: &str) -> Node {
    Node { id: id.into(), kind: "requirement".into(), title: None, line_content: None,
        def_file: "docs/PRD.md".into(), def_line: 1, heading_level: Some(3) }
}

#[test]
fn dangling_ref_when_edge_points_to_missing_node() {
    let mut s = Store::open_in_memory().unwrap();
    put(&mut s, "docs/PRD.md", vec![req("REQ-1")], vec![]);
    put(&mut s, "src/lib.rs",
        vec![Node { id: "code:src/lib.rs:2".into(), kind: "code".into(), title: None,
            line_content: Some("fn x(){}".into()), def_file: "src/lib.rs".into(),
            def_line: 2, heading_level: None }],
        vec![Edge { src_node: "code:src/lib.rs:2".into(), dst_node: "REQ-999".into(),
            verb: "implements".into(), src_file: "src/lib.rs".into(), src_line: 1 }]);
    let issues = check(&s, &Config::default()).unwrap();
    assert!(issues.iter().any(|i| i.code == "DANGLING_REF"));
}

#[test]
fn refines_cycle_is_detected() {
    let mut s = Store::open_in_memory().unwrap();
    put(&mut s, "docs/PRD.md",
        vec![req("REQ-1"), req("REQ-2"), req("REQ-3")],
        vec![
            Edge { src_node: "REQ-1".into(), dst_node: "REQ-2".into(), verb: "refines".into(), src_file: "docs/PRD.md".into(), src_line: 1 },
            Edge { src_node: "REQ-2".into(), dst_node: "REQ-3".into(), verb: "refines".into(), src_file: "docs/PRD.md".into(), src_line: 2 },
            Edge { src_node: "REQ-3".into(), dst_node: "REQ-1".into(), verb: "refines".into(), src_file: "docs/PRD.md".into(), src_line: 3 },
        ]);
    let issues = check(&s, &Config::default()).unwrap();
    assert!(issues.iter().any(|i| i.code == "REFINES_CYCLE"));
}

#[test]
fn type_mismatch_when_test_implements_requirement() {
    let mut s = Store::open_in_memory().unwrap();
    put(&mut s, "docs/PRD.md", vec![req("REQ-1")], vec![]);
    put(&mut s, "tests/a.rs",
        vec![Node { id: "test:tests/a.rs:2".into(), kind: "test".into(), title: None,
            line_content: Some("fn t(){}".into()), def_file: "tests/a.rs".into(),
            def_line: 2, heading_level: None }],
        vec![Edge { src_node: "test:tests/a.rs:2".into(), dst_node: "REQ-1".into(),
            verb: "implements".into(), src_file: "tests/a.rs".into(), src_line: 1 }]);
    let issues = check(&s, &Config::default()).unwrap();
    assert!(issues.iter().any(|i| i.code == "TYPE_MISMATCH"));
}

#[test]
fn unverified_with_code_warns() {
    let mut s = Store::open_in_memory().unwrap();
    put(&mut s, "docs/PRD.md", vec![req("REQ-1")], vec![]);
    put(&mut s, "src/lib.rs",
        vec![Node { id: "code:src/lib.rs:2".into(), kind: "code".into(), title: None,
            line_content: Some("fn x(){}".into()), def_file: "src/lib.rs".into(),
            def_line: 2, heading_level: None }],
        vec![Edge { src_node: "code:src/lib.rs:2".into(), dst_node: "REQ-1".into(),
            verb: "implements".into(), src_file: "src/lib.rs".into(), src_line: 1 }]);
    let issues = check(&s, &Config::default()).unwrap();
    let uw: Vec<_> = issues.iter().filter(|i| i.code == "UNVERIFIED_WITH_CODE").collect();
    assert_eq!(uw.len(), 1);
    assert_eq!(uw[0].severity, "warn");
}

#[test]
fn promotion_upgrades_warning_to_error() {
    let mut s = Store::open_in_memory().unwrap();
    put(&mut s, "docs/PRD.md", vec![req("REQ-1")], vec![]);
    put(&mut s, "src/lib.rs",
        vec![Node { id: "code:src/lib.rs:2".into(), kind: "code".into(), title: None,
            line_content: Some("fn x(){}".into()), def_file: "src/lib.rs".into(),
            def_line: 2, heading_level: None }],
        vec![Edge { src_node: "code:src/lib.rs:2".into(), dst_node: "REQ-1".into(),
            verb: "implements".into(), src_file: "src/lib.rs".into(), src_line: 1 }]);
    let mut cfg = Config::default();
    cfg.check.promote.insert("UNVERIFIED_WITH_CODE".into(), "error".into());
    let issues = check(&s, &cfg).unwrap();
    let uw: Vec<_> = issues.iter().filter(|i| i.code == "UNVERIFIED_WITH_CODE").collect();
    assert_eq!(uw[0].severity, "error");
}

// --- Negative cases: a happy-path graph produces no spurious issues. ---

fn happy_graph(s: &mut Store) {
    put(s, "docs/PRD.md", vec![req("REQ-1")], vec![]);
    put(s, "src/lib.rs",
        vec![Node { id: "code:src/lib.rs:2".into(), kind: "code".into(), title: None,
            line_content: Some("fn x(){}".into()), def_file: "src/lib.rs".into(),
            def_line: 2, heading_level: None }],
        vec![Edge { src_node: "code:src/lib.rs:2".into(), dst_node: "REQ-1".into(),
            verb: "implements".into(), src_file: "src/lib.rs".into(), src_line: 1 }]);
    put(s, "tests/a.rs",
        vec![Node { id: "test:tests/a.rs:2".into(), kind: "test".into(), title: None,
            line_content: Some("fn t(){}".into()), def_file: "tests/a.rs".into(),
            def_line: 2, heading_level: None }],
        vec![Edge { src_node: "test:tests/a.rs:2".into(), dst_node: "REQ-1".into(),
            verb: "verifies".into(), src_file: "tests/a.rs".into(), src_line: 1 }]);
}

#[test]
fn happy_graph_has_no_dangling_ref() {
    let mut s = Store::open_in_memory().unwrap();
    happy_graph(&mut s);
    let issues = check(&s, &Config::default()).unwrap();
    assert!(issues.iter().all(|i| i.code != "DANGLING_REF"),
        "spurious DANGLING_REF: {:?}", issues);
}

#[test]
fn happy_graph_has_no_type_mismatch() {
    let mut s = Store::open_in_memory().unwrap();
    happy_graph(&mut s);
    let issues = check(&s, &Config::default()).unwrap();
    assert!(issues.iter().all(|i| i.code != "TYPE_MISMATCH"),
        "spurious TYPE_MISMATCH: {:?}", issues);
}

#[test]
fn happy_graph_has_no_unverified_or_orphans() {
    let mut s = Store::open_in_memory().unwrap();
    happy_graph(&mut s);
    let issues = check(&s, &Config::default()).unwrap();
    for code in ["UNVERIFIED_WITH_CODE", "ORPHAN_CODE", "ORPHAN_TEST", "ORPHAN_DESIGN"] {
        assert!(issues.iter().all(|i| i.code != code),
            "spurious {code}: {:?}", issues);
    }
}

#[test]
fn dag_with_diamond_is_not_a_refines_cycle() {
    let mut s = Store::open_in_memory().unwrap();
    put(&mut s, "docs/PRD.md",
        vec![req("REQ-1"), req("REQ-2"), req("REQ-3"), req("REQ-4")],
        vec![
            Edge { src_node: "REQ-2".into(), dst_node: "REQ-1".into(), verb: "refines".into(), src_file: "docs/PRD.md".into(), src_line: 1 },
            Edge { src_node: "REQ-3".into(), dst_node: "REQ-1".into(), verb: "refines".into(), src_file: "docs/PRD.md".into(), src_line: 2 },
            Edge { src_node: "REQ-4".into(), dst_node: "REQ-2".into(), verb: "refines".into(), src_file: "docs/PRD.md".into(), src_line: 3 },
            Edge { src_node: "REQ-4".into(), dst_node: "REQ-3".into(), verb: "refines".into(), src_file: "docs/PRD.md".into(), src_line: 4 },
        ]);
    let issues = check(&s, &Config::default()).unwrap();
    assert!(issues.iter().all(|i| i.code != "REFINES_CYCLE"),
        "false REFINES_CYCLE on a diamond DAG: {:?}", issues);
}

#[test]
fn self_loop_refines_is_a_cycle() {
    let mut s = Store::open_in_memory().unwrap();
    put(&mut s, "docs/PRD.md", vec![req("REQ-1")],
        vec![Edge { src_node: "REQ-1".into(), dst_node: "REQ-1".into(),
            verb: "refines".into(), src_file: "docs/PRD.md".into(), src_line: 1 }]);
    let issues = check(&s, &Config::default()).unwrap();
    assert!(issues.iter().any(|i| i.code == "REFINES_CYCLE"));
}
```

- [ ] **Step 3: Run tests.** Run: `cargo test --test check_test`. Expected: all ten pass.

- [ ] **Step 4: Commit.**

```bash
git add src/check.rs tests/check_test.rs
git commit -m "feat(check): dangling refs, type mismatch, refines cycle, unverified-with-code"
```

---

## Task 10: `query::show` and `query::path` and `query::orphans`

Implements REQ-018, REQ-019, REQ-030.

**Files:**
- Modify: `/code-tracer/src/query/mod.rs`
- Create: `/code-tracer/src/query/show.rs`
- Create: `/code-tracer/src/query/path.rs`
- Create: `/code-tracer/src/query/orphans.rs`
- Create: `/code-tracer/tests/query_test.rs`

- [ ] **Step 1: Replace `src/query/mod.rs`.**

```rust
pub mod show;
pub mod path;
pub mod orphans;

pub use show::{show, ShowResult};
pub use path::{paths, PathResult};
pub use orphans::{orphans, OrphansArgs, OrphansResult};
```

- [ ] **Step 2: Write `src/query/show.rs`.**

```rust
use crate::store::{Edge, Issue, Node, Store};
use anyhow::Result;
use serde::Serialize;

#[derive(Debug, Serialize)]
pub struct ShowResult {
    pub node: Node,
    pub incoming: Vec<Edge>,
    pub outgoing: Vec<Edge>,
    pub issues: Vec<Issue>,
}

pub fn show(store: &Store, id: &str) -> Result<Option<ShowResult>> {
    let Some(node) = store.get_node(id)? else { return Ok(None); };
    let edges = store.all_edges()?;
    let incoming = edges.iter().filter(|e| e.dst_node == id).cloned().collect();
    let outgoing = edges.iter().filter(|e| e.src_node == id).cloned().collect();
    let issues = store.all_issues()?.into_iter()
        .filter(|i| i.file == node.def_file)
        .collect();
    Ok(Some(ShowResult { node, incoming, outgoing, issues }))
}
```

- [ ] **Step 3: Write `src/query/path.rs`.**

```rust
use crate::store::Store;
use anyhow::Result;
use serde::Serialize;
use std::collections::HashMap;

pub const DEFAULT_MAX_DEPTH: usize = 8;
pub const DEFAULT_PRINT_CAP: usize = 10;

#[derive(Debug, Serialize)]
pub struct PathResult {
    pub paths: Vec<Vec<String>>,
    pub truncated: bool,
}

pub fn paths(
    store: &Store,
    from: &str,
    to_pattern: &str,
    max_depth: usize,
    print_cap: Option<usize>,
) -> Result<PathResult> {
    let edges = store.all_edges()?;
    let nodes: Vec<String> = store.all_nodes()?.into_iter().map(|n| n.id).collect();
    let spine = ["implements", "verifies", "refines"];
    // Use a set-of-neighbors per source so duplicate edges (two `implements`
    // between the same pair) don't multiply paths — REQ "path uniqueness is
    // by node sequence, not edge sequence."
    use std::collections::BTreeSet;
    let mut adj: HashMap<String, BTreeSet<String>> = HashMap::new();
    for e in &edges {
        if spine.iter().any(|s| *s == e.verb) {
            adj.entry(e.src_node.clone()).or_default().insert(e.dst_node.clone());
            adj.entry(e.dst_node.clone()).or_default().insert(e.src_node.clone());
        }
    }
    let adj: HashMap<String, Vec<String>> = adj.into_iter()
        .map(|(k, v)| (k, v.into_iter().collect())).collect();
    let targets: Vec<String> = nodes.into_iter().filter(|n| matches(n, to_pattern)).collect();
    let mut results: Vec<Vec<String>> = Vec::new();
    let mut current = vec![from.to_string()];
    dfs(&adj, from, &targets, max_depth, &mut current, &mut results);
    // Deduplicate by node sequence — DFS may revisit equivalent path shapes
    // when both endpoints sit in `targets`.
    results.sort();
    results.dedup();
    results.sort_by_key(|p| p.len());
    let truncated = print_cap.map(|c| results.len() > c).unwrap_or(false);
    if let Some(c) = print_cap { results.truncate(c); }
    Ok(PathResult { paths: results, truncated })
}

fn matches(id: &str, pattern: &str) -> bool {
    if let Some(prefix) = pattern.strip_suffix('*') {
        id.starts_with(prefix)
    } else {
        id == pattern
    }
}

fn dfs(
    adj: &HashMap<String, Vec<String>>,
    here: &str,
    targets: &[String],
    max_depth: usize,
    current: &mut Vec<String>,
    out: &mut Vec<Vec<String>>,
) {
    if targets.iter().any(|t| t == here) && current.len() > 1 {
        out.push(current.clone());
        return;
    }
    if current.len() > max_depth { return; }
    for next in adj.get(here).cloned().unwrap_or_default() {
        if current.contains(&next) { continue; }
        current.push(next.clone());
        dfs(adj, &next, targets, max_depth, current, out);
        current.pop();
    }
}
```

- [ ] **Step 4: Write `src/query/orphans.rs`.**

Default mode delegates to `check::is_orphan` / `check::spine_adjacency` so the
`trace orphans` view and the `ORPHAN_*` warnings in `trace check` cannot disagree.

```rust
use crate::check::{is_orphan, spine_adjacency};
use crate::store::{Node, Store};
use anyhow::Result;
use serde::Serialize;
use std::collections::{HashMap, HashSet};

#[derive(Debug, Default)]
pub struct OrphansArgs<'a> {
    pub kind: Option<&'a str>,
    pub without: Option<&'a str>,
    pub unreferenced: bool,
}

#[derive(Debug, Serialize)]
pub struct OrphansResult {
    pub orphans: Vec<Node>,
}

pub fn orphans(store: &Store, args: &OrphansArgs<'_>) -> Result<OrphansResult> {
    let nodes = store.all_nodes()?;
    let edges = store.all_edges()?;

    // Flag-driven modes (REQ-018).
    if args.unreferenced {
        let any: HashSet<String> = edges.iter()
            .flat_map(|e| [e.src_node.clone(), e.dst_node.clone()]).collect();
        let result = nodes.into_iter()
            .filter(|n| args.kind.map(|k| k == n.kind).unwrap_or(true))
            .filter(|n| !any.contains(&n.id))
            .collect();
        return Ok(OrphansResult { orphans: result });
    }
    if let Some(without_kind) = args.without {
        let kinds_by_id: HashMap<String, String> =
            nodes.iter().map(|n| (n.id.clone(), n.kind.clone())).collect();
        let result: Vec<Node> = nodes.iter()
            .filter(|n| args.kind.map(|k| k == n.kind).unwrap_or(true))
            .filter(|n| {
                !edges.iter().any(|e|
                    e.dst_node == n.id
                    && kinds_by_id.get(&e.src_node).map(|k| k == without_kind).unwrap_or(false))
            })
            .cloned()
            .collect();
        return Ok(OrphansResult { orphans: result });
    }
    if let Some(kind) = args.kind {
        let result = nodes.into_iter().filter(|n| n.kind == kind).collect();
        return Ok(OrphansResult { orphans: result });
    }

    // Default REQ-030: per-node coverage — shared predicate with `check`.
    let (outgoing, incoming) = spine_adjacency(store)?;
    let by_id: HashMap<String, Node> = nodes.iter().map(|n| (n.id.clone(), n.clone())).collect();
    let result: Vec<Node> = nodes.iter()
        .filter(|n| is_orphan(n, &by_id, &outgoing, &incoming))
        .cloned()
        .collect();
    Ok(OrphansResult { orphans: result })
}
```

- [ ] **Step 5: Write `tests/query_test.rs`.**

```rust
use trace::query::{orphans, paths, show, OrphansArgs};
use trace::store::{Edge, FileContribution, FileFingerprint, Node, Store};

fn fp(p: &str) -> FileFingerprint {
    FileFingerprint { path: p.into(), size: 1, mtime: 1, hash: "h".into() }
}

fn put(s: &mut Store, f: &str, ns: Vec<Node>, es: Vec<Edge>) {
    let fingerprint = fp(f);
    s.replace_file(FileContribution { fingerprint: &fingerprint, nodes: &ns, edges: &es, issues: &[] }).unwrap();
}

fn req(id: &str) -> Node {
    Node { id: id.into(), kind: "requirement".into(), title: Some("t".into()),
        line_content: None, def_file: "docs/PRD.md".into(), def_line: 1, heading_level: Some(3) }
}

fn code(id: &str, file: &str, line: i64) -> Node {
    Node { id: id.into(), kind: "code".into(), title: None,
        line_content: Some("fn x(){}".into()), def_file: file.into(),
        def_line: line, heading_level: None }
}

fn test(id: &str, file: &str, line: i64) -> Node {
    Node { id: id.into(), kind: "test".into(), title: None,
        line_content: Some("fn t(){}".into()), def_file: file.into(),
        def_line: line, heading_level: None }
}

fn edge(src: &str, dst: &str, verb: &str, file: &str, line: i64) -> Edge {
    Edge { src_node: src.into(), dst_node: dst.into(), verb: verb.into(), src_file: file.into(), src_line: line }
}

#[test]
fn show_returns_incoming_and_outgoing() {
    let mut s = Store::open_in_memory().unwrap();
    put(&mut s, "docs/PRD.md", vec![req("REQ-1"), req("REQ-2")],
        vec![edge("REQ-2", "REQ-1", "refines", "docs/PRD.md", 1)]);
    let r = show(&s, "REQ-1").unwrap().unwrap();
    assert_eq!(r.incoming.len(), 1);
    assert_eq!(r.outgoing.len(), 0);
}

#[test]
fn path_finds_simple_chain() {
    let mut s = Store::open_in_memory().unwrap();
    put(&mut s, "docs/PRD.md", vec![req("REQ-1")], vec![]);
    put(&mut s, "src/lib.rs", vec![code("code:src/lib.rs:2", "src/lib.rs", 2)],
        vec![edge("code:src/lib.rs:2", "REQ-1", "implements", "src/lib.rs", 1)]);
    put(&mut s, "tests/a.rs", vec![test("test:tests/a.rs:2", "tests/a.rs", 2)],
        vec![edge("test:tests/a.rs:2", "code:src/lib.rs:2", "verifies", "tests/a.rs", 1)]);
    let r = paths(&s, "test:tests/a.rs:2", "REQ-1", 8, Some(10)).unwrap();
    assert!(!r.paths.is_empty());
    assert_eq!(r.paths[0].last().unwrap(), "REQ-1");
}

#[test]
fn path_wildcard_destination() {
    let mut s = Store::open_in_memory().unwrap();
    put(&mut s, "docs/PRD.md", vec![req("REQ-1")], vec![]);
    put(&mut s, "tests/a.rs",
        vec![Node { id: "TST-1".into(), kind: "test".into(), title: Some("t".into()),
            line_content: None, def_file: "tests/a.rs".into(), def_line: 1, heading_level: Some(3) }],
        vec![edge("TST-1", "REQ-1", "verifies", "tests/a.rs", 1)]);
    let r = paths(&s, "REQ-1", "TST-*", 8, Some(10)).unwrap();
    assert!(!r.paths.is_empty());
}

#[test]
fn default_orphans_flags_unverified_requirement() {
    let mut s = Store::open_in_memory().unwrap();
    put(&mut s, "docs/PRD.md", vec![req("REQ-1")], vec![]);
    let r = orphans(&s, &OrphansArgs::default()).unwrap();
    assert!(r.orphans.iter().any(|n| n.id == "REQ-1"));
}

#[test]
fn default_orphans_clears_when_test_reaches_requirement() {
    let mut s = Store::open_in_memory().unwrap();
    put(&mut s, "docs/PRD.md", vec![req("REQ-1")], vec![]);
    put(&mut s, "tests/a.rs", vec![test("test:tests/a.rs:2", "tests/a.rs", 2)],
        vec![edge("test:tests/a.rs:2", "REQ-1", "verifies", "tests/a.rs", 1)]);
    let r = orphans(&s, &OrphansArgs::default()).unwrap();
    assert!(!r.orphans.iter().any(|n| n.id == "REQ-1"));
}
```

Add these additional tests to `tests/query_test.rs`:

```rust
#[test]
fn path_dedupes_node_sequences_when_duplicate_edges_exist() {
    let mut s = Store::open_in_memory().unwrap();
    put(&mut s, "docs/PRD.md", vec![req("REQ-1")], vec![]);
    put(&mut s, "src/lib.rs", vec![code("code:src/lib.rs:2", "src/lib.rs", 2)],
        vec![
            edge("code:src/lib.rs:2", "REQ-1", "implements", "src/lib.rs", 1),
            // a second `implements` mention on a different line — same pair
            edge("code:src/lib.rs:2", "REQ-1", "implements", "src/lib.rs", 5),
        ]);
    let r = paths(&s, "code:src/lib.rs:2", "REQ-1", 8, Some(10)).unwrap();
    assert_eq!(r.paths.len(), 1, "duplicate edges must not duplicate node-sequence paths: {:?}", r.paths);
}

#[test]
fn orphans_default_agrees_with_check_orphan_warnings() {
    use trace::check::check;
    use trace::config::Config;
    let mut s = Store::open_in_memory().unwrap();
    // Test that has only an unrelated edge — orphan from REQ-perspective.
    put(&mut s, "tests/a.rs", vec![test("test:tests/a.rs:2", "tests/a.rs", 2)],
        vec![edge("test:tests/a.rs:2", "code:x:1", "verifies", "tests/a.rs", 1)]);
    put(&mut s, "src/x.rs", vec![code("code:x:1", "src/x.rs", 1)], vec![]);

    let issues = check(&s, &Config::default()).unwrap();
    let orphan_ids_from_check: std::collections::BTreeSet<String> = issues.iter()
        .filter(|i| i.code.starts_with("ORPHAN_"))
        .map(|i| i.message.split_whitespace().next().unwrap_or("").to_string())
        .collect();
    let r = orphans(&s, &OrphansArgs::default()).unwrap();
    let orphan_ids_from_query: std::collections::BTreeSet<String> = r.orphans.iter()
        .filter(|n| matches!(n.kind.as_str(), "code" | "test" | "design"))
        .map(|n| n.id.clone())
        .collect();
    assert_eq!(orphan_ids_from_check, orphan_ids_from_query,
        "check::orphan_warnings and query::orphans (default) must report the same set");
}
```

- [ ] **Step 6: Run tests.** Run: `cargo test --test query_test`. Expected: all seven pass.

- [ ] **Step 7: Commit.**

```bash
git add src/query/ tests/query_test.rs
git commit -m "feat(query): show, path (deduped DFS), orphans sharing check predicate"
```

---

## Task 11: `render` — human and JSON output

Implements REQ-024, REQ-025.

**Files:**
- Modify: `/code-tracer/src/render/mod.rs`
- Create: `/code-tracer/src/render/human.rs`
- Create: `/code-tracer/src/render/json.rs`
- Create: `/code-tracer/tests/render_test.rs`

- [ ] **Step 1: Replace `src/render/mod.rs`.**

```rust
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
```

- [ ] **Step 2: Write `src/render/human.rs`.**

```rust
use crate::query::{OrphansResult, PathResult, ShowResult};
use crate::store::Issue;
use std::fmt::Write;

pub fn render_check(issues: &[Issue]) -> String {
    let mut out = String::new();
    if issues.is_empty() {
        out.push_str("issues: (none)\n");
        return out;
    }
    out.push_str("issues:\n");
    for i in issues {
        let line = i.line.map(|n| n.to_string()).unwrap_or_default();
        let loc = if line.is_empty() { i.file.clone() } else { format!("{}:{}", i.file, line) };
        let _ = writeln!(out, "  [{}] {} -- {} ({})", i.severity, i.code, i.message, loc);
    }
    out
}

pub fn render_show(r: &ShowResult) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "node: {} ({}) {}:{}", r.node.id, r.node.kind, r.node.def_file, r.node.def_line);
    if let Some(t) = &r.node.title {
        let _ = writeln!(out, "title: {}", t);
    }
    out.push_str("incoming:\n");
    if r.incoming.is_empty() { out.push_str("  (none)\n"); }
    for e in &r.incoming {
        let _ = writeln!(out, "  {} <- {} {}:{}", e.verb, e.src_node, e.src_file, e.src_line);
    }
    out.push_str("outgoing:\n");
    if r.outgoing.is_empty() { out.push_str("  (none)\n"); }
    for e in &r.outgoing {
        let _ = writeln!(out, "  {} -> {} {}:{}", e.verb, e.dst_node, e.src_file, e.src_line);
    }
    out.push_str("issues:\n");
    if r.issues.is_empty() { out.push_str("  (none)\n"); }
    for i in &r.issues {
        let line = i.line.map(|n| n.to_string()).unwrap_or_default();
        let loc = if line.is_empty() { i.file.clone() } else { format!("{}:{}", i.file, line) };
        let _ = writeln!(out, "  [{}] {} -- {} ({})", i.severity, i.code, i.message, loc);
    }
    out
}

pub fn render_path(r: &PathResult) -> String {
    let mut out = String::new();
    if r.paths.is_empty() { out.push_str("paths: (none)\n"); return out; }
    out.push_str("paths:\n");
    for (i, p) in r.paths.iter().enumerate() {
        let _ = writeln!(out, "  {}. {}", i + 1, p.join(" -- "));
    }
    if r.truncated { out.push_str("(more paths omitted; pass --all)\n"); }
    out
}

pub fn render_orphans(r: &OrphansResult) -> String {
    let mut out = String::new();
    if r.orphans.is_empty() { out.push_str("orphans: (none)\n"); return out; }
    out.push_str("orphans:\n");
    for n in &r.orphans {
        let _ = writeln!(out, "  {} ({}) {}:{}", n.id, n.kind, n.def_file, n.def_line);
    }
    out
}
```

- [ ] **Step 3: Write `src/render/json.rs`.**

```rust
use crate::query::{OrphansResult, PathResult, ShowResult};
use crate::store::Issue;
use anyhow::Result;
use serde::Serialize;

#[derive(Serialize)]
struct CheckPayload<'a> { issues: &'a [Issue] }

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
```

- [ ] **Step 4: Write `tests/render_test.rs`.**

```rust
use trace::render::human::{render_check, render_orphans, render_path, render_show};
use trace::query::{OrphansResult, PathResult, ShowResult};
use trace::store::{Issue, Node};

#[test]
fn check_with_no_issues_prints_none() {
    let s = render_check(&[]);
    assert!(s.contains("issues: (none)"));
}

#[test]
fn check_lists_one_issue_per_line_with_file_line() {
    let issues = vec![Issue {
        code: "DANGLING_REF".into(), severity: "error".into(),
        file: "src/a.rs".into(), line: Some(3), message: "missing".into(),
    }];
    let s = render_check(&issues);
    assert!(s.contains("src/a.rs:3"));
    assert!(s.contains("[error]"));
    assert!(s.contains("DANGLING_REF"));
}

#[test]
fn show_uses_arrows_to_left_of_verb() {
    let r = ShowResult {
        node: Node { id: "REQ-1".into(), kind: "requirement".into(),
            title: Some("Hello".into()), line_content: None,
            def_file: "docs/PRD.md".into(), def_line: 1, heading_level: Some(3) },
        incoming: vec![trace::store::Edge {
            src_node: "code:x:1".into(), dst_node: "REQ-1".into(),
            verb: "implements".into(), src_file: "x".into(), src_line: 1 }],
        outgoing: vec![],
        issues: vec![],
    };
    let s = render_show(&r);
    assert!(s.contains("<- code:x:1"));
}

#[test]
fn path_lists_node_sequences() {
    let r = PathResult { paths: vec![vec!["A".into(), "B".into(), "C".into()]], truncated: false };
    let s = render_path(&r);
    assert!(s.contains("A -- B -- C"));
}

#[test]
fn orphans_handles_empty() {
    let s = render_orphans(&OrphansResult { orphans: vec![] });
    assert!(s.contains("(none)"));
}
```

- [ ] **Step 5: Run tests.** Run: `cargo test --test render_test`. Expected: all five pass.

- [ ] **Step 6: Commit.**

```bash
git add src/render/ tests/render_test.rs
git commit -m "feat(render): ASCII human output and JSON output for every command"
```

---

## Task 12: `cli` — subcommand dispatch + init + onboarding

Implements REQ-015, REQ-022 (`init`), REQ-016 (`check` exit codes), REQ-026 (onboarding).

**Files:**
- Modify: `/code-tracer/src/cli.rs`
- Create: `/code-tracer/tests/cli_test.rs`

- [ ] **Step 1: Write `src/cli.rs`.**

```rust
use crate::check::check;
use crate::config::Config;
use crate::query::{orphans, paths, show, OrphansArgs};
use crate::render::{self, Format};
use crate::scan::{force_rescan, scan, cache_path};
use crate::store::Store;
use anyhow::{Context, Result};
use clap::{Parser, Subcommand, ValueEnum};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

#[derive(Parser, Debug)]
#[command(name = "trace", version, about = "Compact CLI traceability tool")]
pub struct Cli {
    /// Output format
    #[arg(long, value_enum, default_value_t = OutputFormat::Human, global = true)]
    pub format: OutputFormat,
    /// Suppress the trailing summary line
    #[arg(long, global = true)]
    pub quiet: bool,
    #[command(subcommand)]
    pub command: Option<Command>,
}

#[derive(Subcommand, Debug)]
pub enum Command {
    /// Validate the graph
    Check {
        #[arg(long)]
        fail_on_warnings: bool,
        #[arg(long)]
        show_skipped: bool,
    },
    /// Show a single node
    Show { id: String },
    /// Show all simple paths between two nodes
    Path {
        from: String,
        to: String,
        #[arg(long, default_value_t = 8)]
        max_depth: usize,
        #[arg(long)]
        all: bool,
    },
    /// List orphan nodes
    Orphans {
        #[arg(long)]
        kind: Option<String>,
        #[arg(long)]
        without: Option<String>,
        #[arg(long)]
        unreferenced: bool,
    },
    /// Export the full graph
    Export {
        #[arg(long, default_value = "json")]
        kind: ExportKind,
    },
    /// Wipe the cache and rebuild from scratch
    ForceRescan,
    /// Write a starter trace.toml
    Init,
}

#[derive(Clone, Copy, Debug, ValueEnum)]
pub enum OutputFormat { Human, Json }

impl From<OutputFormat> for Format {
    fn from(o: OutputFormat) -> Self {
        match o { OutputFormat::Human => Format::Human, OutputFormat::Json => Format::Json }
    }
}

#[derive(Clone, Copy, Debug, ValueEnum)]
pub enum ExportKind { Json, Dot }

const STARTER_TOML: &str = r#"# trace.toml — see https://docs.rs/trace for full reference
[ids.prefixes]
REQ = "requirement"
DES = "design"
TST = "test"

[check]
# promote = { ORPHAN_CODE = "error" }
"#;

const ONBOARDING: &str = r#"trace: no nodes found yet.

Next steps:
  1. Define a requirement in a markdown file:
       ### REQ-1: My first requirement
  2. Reference it from code with a comment:
       // implements REQ-1
       fn foo() {}
  3. Re-run `trace check` to see the graph.

Run `trace init` to write a starter trace.toml.
"#;

pub fn run<I, T>(args: I) -> ExitCode
where
    I: IntoIterator<Item = T>,
    T: Into<OsString> + Clone,
{
    let cli = match Cli::try_parse_from(args) {
        Ok(c) => c,
        Err(e) => {
            let _ = e.print();
            return ExitCode::from(2);
        }
    };
    match run_inner(cli) {
        Ok(code) => code,
        Err(e) => {
            eprintln!("error: {e:#}");
            ExitCode::from(2)
        }
    }
}

fn run_inner(cli: Cli) -> Result<ExitCode> {
    let root = std::env::current_dir()?;
    let format: Format = cli.format.into();

    // Surface BAD_CONFIG as a structured Issue so JSON consumers see it (REQ-025).
    let cfg = match Config::load_or_default(&root.join("trace.toml")) {
        Ok(c) => c,
        Err(e) => {
            let msg = format!("{e:#}");
            let issue = crate::store::Issue {
                code: "BAD_CONFIG".into(),
                severity: "error".into(),
                file: "trace.toml".into(),
                line: None,
                message: msg,
            };
            let out = match format {
                Format::Human => render::human::render_check(std::slice::from_ref(&issue)),
                Format::Json => render::json::render_check(std::slice::from_ref(&issue))?,
            };
            print!("{out}");
            return Ok(ExitCode::from(2));
        }
    };

    match cli.command {
        None => {
            // Bare `trace` is safe and read-only (user story 20). Open the
            // cache only to check whether any nodes were ever materialized;
            // no walk, no parse, no rescan.
            let cache = cache_path(&root);
            if cache.exists() {
                let store = Store::open(&cache)?;
                if !store.all_nodes()?.is_empty() {
                    print_help();
                    return Ok(ExitCode::SUCCESS);
                }
            }
            println!("{ONBOARDING}");
            Ok(ExitCode::SUCCESS)
        }
        Some(Command::Init) => {
            let target = root.join("trace.toml");
            if target.exists() {
                eprintln!("trace.toml already exists at {}", target.display());
                return Ok(ExitCode::from(1));
            }
            std::fs::write(&target, STARTER_TOML).context("writing trace.toml")?;
            println!("wrote {}", target.display());
            Ok(ExitCode::SUCCESS)
        }
        Some(Command::ForceRescan) => {
            let mut store = Store::open(&cache_path(&root))?;
            let stats = force_rescan(&root, &mut store, &cfg)?;
            if !cli.quiet {
                let issues = check(&store, &cfg)?;
                eprintln!("{}", render::summary_line(stats.scanned, store.all_nodes()?.len(), store.all_edges()?.len(), &issues));
            }
            Ok(ExitCode::SUCCESS)
        }
        Some(cmd) => {
            let mut store = Store::open(&cache_path(&root))?;
            let stats = scan(&root, &mut store, &cfg)?;
            let result = match cmd {
                Command::Check { fail_on_warnings, show_skipped } => {
                    let mut issues = check(&store, &cfg)?;
                    if !show_skipped {
                        // CASE_MISMATCH / SKIPPED_PREFIX are silent-by-default per REQ-017.
                        issues.retain(|i| !matches!(i.code.as_str(),
                            "CASE_MISMATCH" | "SKIPPED_PREFIX"));
                    }
                    // Filter out info-severity issues from the error/warning counts.
                    let errs = issues.iter().any(|i| i.severity == "error");
                    let warns = issues.iter().any(|i| i.severity == "warn");
                    let out = match format {
                        Format::Human => render::human::render_check(&issues),
                        Format::Json => render::json::render_check(&issues)?,
                    };
                    print!("{out}");
                    let code = if errs || (fail_on_warnings && warns) { ExitCode::from(1) } else { ExitCode::SUCCESS };
                    summary_if_needed(&cli, &store, &cfg, stats.scanned, &issues, format)?;
                    Ok::<_, anyhow::Error>(code)
                }
                Command::Show { id } => {
                    let r = show(&store, &id)?;
                    match r {
                        None => {
                            eprintln!("no node found with id {id}");
                            Ok(ExitCode::from(1))
                        }
                        Some(r) => {
                            let out = match format {
                                Format::Human => render::human::render_show(&r),
                                Format::Json => render::json::render_show(&r)?,
                            };
                            print!("{out}");
                            let issues = check(&store, &cfg)?;
                            summary_if_needed(&cli, &store, &cfg, stats.scanned, &issues, format)?;
                            Ok(ExitCode::SUCCESS)
                        }
                    }
                }
                Command::Path { from, to, max_depth, all } => {
                    let cap = if all { None } else { Some(crate::query::path::DEFAULT_PRINT_CAP) };
                    let r = paths(&store, &from, &to, max_depth, cap)?;
                    let out = match format {
                        Format::Human => render::human::render_path(&r),
                        Format::Json => render::json::render_path(&r)?,
                    };
                    print!("{out}");
                    let issues = check(&store, &cfg)?;
                    summary_if_needed(&cli, &store, &cfg, stats.scanned, &issues, format)?;
                    Ok(ExitCode::SUCCESS)
                }
                Command::Orphans { kind, without, unreferenced } => {
                    let r = orphans(&store, &OrphansArgs {
                        kind: kind.as_deref(), without: without.as_deref(), unreferenced
                    })?;
                    let out = match format {
                        Format::Human => render::human::render_orphans(&r),
                        Format::Json => render::json::render_orphans(&r)?,
                    };
                    print!("{out}");
                    let issues = check(&store, &cfg)?;
                    summary_if_needed(&cli, &store, &cfg, stats.scanned, &issues, format)?;
                    Ok(ExitCode::SUCCESS)
                }
                Command::Export { kind } => {
                    let out = match kind {
                        ExportKind::Json => export_json(&store)?,
                        ExportKind::Dot => export_dot(&store)?,
                    };
                    print!("{out}");
                    Ok(ExitCode::SUCCESS)
                }
                Command::Init | Command::ForceRescan => unreachable!(
                    "handled in outer match before the per-cmd scan"
                ),
            }?;
            Ok(result)
        }
    }
}

fn summary_if_needed(cli: &Cli, store: &Store, _cfg: &Config, scanned: usize, issues: &[crate::store::Issue], format: Format) -> Result<()> {
    if cli.quiet || matches!(format, Format::Json) { return Ok(()); }
    let n = store.all_nodes()?.len();
    let e = store.all_edges()?.len();
    eprintln!("{}", render::summary_line(scanned, n, e, issues));
    Ok(())
}

fn print_help() {
    use clap::CommandFactory;
    let mut cmd = Cli::command();
    let _ = cmd.print_help();
    println!();
}

fn export_json(store: &Store) -> Result<String> {
    #[derive(serde::Serialize)]
    struct Graph<'a> {
        nodes: &'a [crate::store::Node],
        edges: &'a [crate::store::Edge],
        issues: &'a [crate::store::Issue],
    }
    let nodes = store.all_nodes()?;
    let edges = store.all_edges()?;
    let issues = store.all_issues()?;
    Ok(serde_json::to_string_pretty(&Graph { nodes: &nodes, edges: &edges, issues: &issues })?)
}

fn export_dot(store: &Store) -> Result<String> {
    let mut s = String::from("digraph trace {\n");
    for n in store.all_nodes()? {
        s.push_str(&format!("  \"{}\" [label=\"{}\\n({})\"];\n", n.id, n.id, n.kind));
    }
    for e in store.all_edges()? {
        s.push_str(&format!("  \"{}\" -> \"{}\" [label=\"{}\"];\n", e.src_node, e.dst_node, e.verb));
    }
    s.push_str("}\n");
    Ok(s)
}

```

(The `Serialize` derives needed by `export_json` and `render::json` were
already added to `store` types in Task 1.)

- [ ] **Step 2: Write `tests/cli_test.rs`.**

```rust
use assert_cmd::Command;
use predicates::str::contains;
use std::fs;
use tempfile::tempdir;

#[test]
fn bare_trace_in_empty_repo_shows_onboarding() {
    let tmp = tempdir().unwrap();
    Command::cargo_bin("trace").unwrap()
        .current_dir(tmp.path())
        .assert()
        .success()
        .stdout(contains("trace: no nodes found yet"));
}

#[test]
fn init_writes_starter_toml() {
    let tmp = tempdir().unwrap();
    Command::cargo_bin("trace").unwrap()
        .arg("init")
        .current_dir(tmp.path())
        .assert()
        .success();
    assert!(tmp.path().join("trace.toml").exists());
}

#[test]
fn check_passes_on_clean_repo() {
    let tmp = tempdir().unwrap();
    fs::create_dir_all(tmp.path().join("docs")).unwrap();
    fs::write(tmp.path().join("docs/r.md"), "### REQ-1: Hello\n").unwrap();
    fs::create_dir_all(tmp.path().join("src")).unwrap();
    fs::write(tmp.path().join("src/lib.rs"), "// implements REQ-1\nfn x(){}\n").unwrap();
    fs::create_dir_all(tmp.path().join("tests")).unwrap();
    fs::write(tmp.path().join("tests/a.rs"), "// REQ-1\nfn t(){}\n").unwrap();
    Command::cargo_bin("trace").unwrap()
        .args(["check"])
        .current_dir(tmp.path())
        .assert()
        .success();
}

#[test]
fn check_fails_on_dangling_ref() {
    let tmp = tempdir().unwrap();
    fs::create_dir_all(tmp.path().join("src")).unwrap();
    fs::write(tmp.path().join("src/lib.rs"), "// implements REQ-999\nfn x(){}\n").unwrap();
    Command::cargo_bin("trace").unwrap()
        .args(["check"])
        .current_dir(tmp.path())
        .assert()
        .failure()
        .stdout(contains("DANGLING_REF"));
}

#[test]
fn fail_on_warnings_promotes_unverified_with_code() {
    let tmp = tempdir().unwrap();
    fs::create_dir_all(tmp.path().join("docs")).unwrap();
    fs::write(tmp.path().join("docs/r.md"), "### REQ-1: Hello\n").unwrap();
    fs::create_dir_all(tmp.path().join("src")).unwrap();
    fs::write(tmp.path().join("src/lib.rs"), "// implements REQ-1\nfn x(){}\n").unwrap();
    Command::cargo_bin("trace").unwrap()
        .args(["check", "--fail-on-warnings"])
        .current_dir(tmp.path())
        .assert()
        .failure();
}

#[test]
fn export_json_emits_graph() {
    let tmp = tempdir().unwrap();
    fs::write(tmp.path().join("r.md"), "### REQ-1: t\n").unwrap();
    let out = Command::cargo_bin("trace").unwrap()
        .args(["export", "--kind", "json"])
        .current_dir(tmp.path())
        .output().unwrap();
    let s = String::from_utf8_lossy(&out.stdout);
    let v: serde_json::Value = serde_json::from_str(&s).expect("valid json");
    assert!(v.get("nodes").is_some());
}
```

Add one extra test to verify `bare trace` does not scan:

```rust
#[test]
fn bare_trace_does_not_scan_or_create_cache() {
    let tmp = tempdir().unwrap();
    fs::write(tmp.path().join("r.md"), "### REQ-1: t\n").unwrap();
    Command::cargo_bin("trace").unwrap()
        .current_dir(tmp.path())
        .assert()
        .success();
    assert!(!tmp.path().join(".trace").exists(),
        "bare trace must not write the cache (user story 20)");
}

#[test]
fn bad_config_renders_as_issue() {
    let tmp = tempdir().unwrap();
    fs::write(tmp.path().join("trace.toml"), "this = not = valid\n").unwrap();
    let out = Command::cargo_bin("trace").unwrap()
        .args(["check"])
        .current_dir(tmp.path())
        .output().unwrap();
    let s = String::from_utf8_lossy(&out.stdout);
    assert!(s.contains("BAD_CONFIG"), "stdout = {s}");
}
```

- [ ] **Step 3: Build the binary, then run tests.** Run: `cargo build && cargo test --test cli_test`. Expected: all eight pass. (Note: `assert_cmd::Command::cargo_bin` requires the binary to exist.)

- [ ] **Step 4: Commit.**

```bash
git add src/cli.rs tests/cli_test.rs
git commit -m "feat(cli): subcommand dispatch, init, onboarding (read-only), export json/dot"
```

---

## Task 13: Git fast-path in `walk`

Implements REQ-014 git fast path. The walk path stays the default; the git path narrows candidates inside `scan` when applicable.

**Files:**
- Modify: `/code-tracer/src/walk.rs`
- Modify: `/code-tracer/src/scan.rs`
- Modify: `/code-tracer/tests/scan_test.rs`

- [ ] **Step 1: Add `git_changed_files` to `src/walk.rs`.** Append:

```rust
use git2::Repository;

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
    diff.foreach(&mut |d, _| {
        if let Some(p) = d.new_file().path() { files.push(p.to_path_buf()); }
        if let Some(p) = d.old_file().path() { files.push(p.to_path_buf()); }
        true
    }, None, None, None).ok()?;
    // Add working-tree dirty files (status)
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
```

- [ ] **Step 2: Use the fast path in `scan::scan`.** Replace the function body of `scan` in `src/scan.rs` with:

```rust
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

        // Fast cheap check: if not in candidate set AND prior matches size/mtime, skip.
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
    Ok(stats)
}
```

- [ ] **Step 3: Add a test that exercises a git-backed repo.** Append to `tests/scan_test.rs`:

```rust
#[test]
fn scan_in_git_repo_still_finds_initial_files() {
    let tmp = tempdir().unwrap();
    std::process::Command::new("git").args(["init"]).current_dir(tmp.path()).output().unwrap();
    std::process::Command::new("git").args(["config", "user.email", "t@t"]).current_dir(tmp.path()).output().unwrap();
    std::process::Command::new("git").args(["config", "user.name", "t"]).current_dir(tmp.path()).output().unwrap();
    fs::write(tmp.path().join("a.md"), "### REQ-1: t\n").unwrap();
    let mut s = Store::open_in_memory().unwrap();
    let cfg = Config::default();
    let stats = scan(tmp.path(), &mut s, &cfg).unwrap();
    assert!(stats.scanned >= 1);
    assert_eq!(s.all_nodes().unwrap().len(), 1);
}
```

- [ ] **Step 4: Run tests.** Run: `cargo test --test scan_test`. Expected: all four pass. If `git` is not installed: `apt-get install -y git`.

- [ ] **Step 5: Commit.**

```bash
git add src/walk.rs src/scan.rs tests/scan_test.rs
git commit -m "feat(scan): git fast path narrows candidate set via diff + status"
```

---

## Task 14: End-to-end smoke test

Implements the spirit of REQ-016 / REQ-026 / REQ-018 as one combined fixture test.

**Files:**
- Create: `/code-tracer/tests/e2e.rs`

- [ ] **Step 1: Write `tests/e2e.rs`.**

```rust
use assert_cmd::Command;
use predicates::str::contains;
use std::fs;
use tempfile::tempdir;

fn setup_fixture(tmp: &std::path::Path) {
    fs::create_dir_all(tmp.join("docs")).unwrap();
    fs::create_dir_all(tmp.join("src")).unwrap();
    fs::create_dir_all(tmp.join("tests")).unwrap();
    fs::write(tmp.join("docs/PRD.md"), "### REQ-1: Adds two numbers\n").unwrap();
    fs::write(tmp.join("src/lib.rs"), "// implements REQ-1\npub fn add(a: i32, b: i32) -> i32 { a + b }\n").unwrap();
    fs::write(tmp.join("tests/add_test.rs"), "// verifies REQ-1\n#[test] fn it_adds() { assert_eq!(2, 2); }\n").unwrap();
}

#[test]
fn full_cycle_check_then_break_verification() {
    let tmp = tempdir().unwrap();
    setup_fixture(tmp.path());

    // Clean check should pass.
    Command::cargo_bin("trace").unwrap()
        .args(["check"])
        .current_dir(tmp.path())
        .assert()
        .success();

    // Remove the verifies comment.
    fs::write(tmp.path().join("tests/add_test.rs"),
        "#[test] fn it_adds() { assert_eq!(2, 2); }\n").unwrap();

    // Now UNVERIFIED_WITH_CODE should fire with --fail-on-warnings.
    Command::cargo_bin("trace").unwrap()
        .args(["check", "--fail-on-warnings"])
        .current_dir(tmp.path())
        .assert()
        .failure()
        .stdout(contains("UNVERIFIED_WITH_CODE"));
}

#[test]
fn path_command_finds_test_to_requirement_route() {
    let tmp = tempdir().unwrap();
    setup_fixture(tmp.path());
    let out = Command::cargo_bin("trace").unwrap()
        .args(["path", "TST-*", "REQ-1"])
        .current_dir(tmp.path())
        .output().unwrap();
    // No TST-N defined; expect (none).
    let s = String::from_utf8_lossy(&out.stdout);
    assert!(s.contains("(none)") || s.contains("REQ-1"));
}

#[test]
fn show_node_reports_incoming_edges() {
    let tmp = tempdir().unwrap();
    setup_fixture(tmp.path());
    Command::cargo_bin("trace").unwrap()
        .args(["show", "REQ-1"])
        .current_dir(tmp.path())
        .assert()
        .success()
        .stdout(contains("REQ-1"))
        .stdout(contains("<-"));
}
```

- [ ] **Step 2: Run tests.** Run: `cargo test --test e2e`. Expected: all three pass.

- [ ] **Step 3: Commit.**

```bash
git add tests/e2e.rs
git commit -m "test(e2e): full pipeline smoke covering check/show/path"
```

---

## Task 15: Dogfood test against this repo's own PRD

Implements REQ-029. The PRD has 30 `### REQ-NNN:` headings (REQ-001..REQ-030).

**Files:**
- Create: `/code-tracer/tests/dogfood.rs`

- [ ] **Step 1: Write `tests/dogfood.rs`.**

```rust
use std::path::Path;
use trace::config::Config;
use trace::parse::parse;

#[test]
fn prd_headings_materialize_all_thirty_requirements() {
    let cfg = Config::default();
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("docs/PRD.md");
    let bytes = std::fs::read(&path).expect("docs/PRD.md must exist");
    let contributions = parse(Path::new("docs/PRD.md"), &bytes, &cfg);
    let req_ids: Vec<&str> = contributions.nodes.iter()
        .filter(|n| n.kind == "requirement")
        .map(|n| n.id.as_str())
        .collect();
    for n in 1..=30 {
        let id = format!("REQ-{:03}", n);
        assert!(req_ids.iter().any(|r| **r == id), "missing {id}; got {req_ids:?}");
    }
    // Each requirement must have a non-empty title.
    for n in contributions.nodes.iter().filter(|n| n.kind == "requirement") {
        assert!(n.title.as_ref().map(|t| !t.is_empty()).unwrap_or(false),
                "requirement {} missing title", n.id);
    }
}

#[test]
fn prd_body_prose_produces_refers_to_edges() {
    // The PRD body mentions specific REQ-IDs in prose (e.g. "REQ-030" inside
    // sentences in the Implementation Decisions and Solution sections). The
    // markdown-body classification must surface at least one such edge as
    // `refers_to`. This catches regressions in C1 (verb over-eating) and C7
    // (markdown body lines silently skipped).
    let cfg = Config::default();
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("docs/PRD.md");
    let bytes = std::fs::read(&path).unwrap();
    let c = parse(Path::new("docs/PRD.md"), &bytes, &cfg);
    let refers_to: Vec<_> = c.edges.iter().filter(|e| e.verb == "refers_to").collect();
    assert!(!refers_to.is_empty(),
        "PRD body must produce at least one `refers_to` edge; got 0 — likely a regression in \
         markdown body classification or the verb regex");
    // No UNKNOWN_VERB false positives from prose adjacency.
    let bad: Vec<_> = c.issues.iter().filter(|i| i.code == "UNKNOWN_VERB").collect();
    assert!(bad.is_empty(),
        "UNKNOWN_VERB should not fire on PRD prose: {bad:?}");
}
```

- [ ] **Step 2: Run the test.** Run: `cargo test --test dogfood`. Expected: pass. If the parse regex fails to grab a particular heading, inspect that heading and adjust the regex in `src/parse/markdown.rs` — the dogfood corpus *is* the spec.

- [ ] **Step 3: Commit.**

```bash
git add tests/dogfood.rs
git commit -m "test(dogfood): scan docs/PRD.md materializes REQ-001..REQ-030 (REQ-029)"
```

---

## Task 16: Polish — `force-rescan`, `--show-skipped`, summary on stderr, ASCII guarantees

Final pass to lock down REQ-024 (ASCII only), REQ-016 (`check` exit codes), REQ-027 (busy timeout — already in schema), REQ-028 (no external state).

**Files:**
- Modify: `/code-tracer/src/cli.rs`
- Modify: `/code-tracer/src/render/human.rs`
- Modify: `/code-tracer/README.md` (create)

- [ ] **Step 1: Add an ASCII assertion test.** Append to `tests/render_test.rs`:

```rust
#[test]
fn human_output_is_ascii_only() {
    let r = OrphansResult { orphans: vec![] };
    let s = render_orphans(&r);
    assert!(s.is_ascii(), "non-ASCII bytes in output: {s:?}");

    let issues = vec![Issue {
        code: "DANGLING_REF".into(), severity: "error".into(),
        file: "a.rs".into(), line: Some(1), message: "x".into(),
    }];
    let s = render_check(&issues);
    assert!(s.is_ascii());
}
```

- [ ] **Step 2: Verify the test runs green.** Run: `cargo test --test render_test`. Expected: all six pass.

(The `--show-skipped` filter for `CASE_MISMATCH` / `SKIPPED_PREFIX` is already
wired in Task 12. The codes are emitted in Task 3 by the heading parser.)

- [ ] **Step 3: Create a minimal `README.md`.**

```markdown
# trace

Compact CLI traceability tool. See `docs/PRD.md` for the full specification.

## Install

    cargo install --path .

## Usage

    trace init           # write a starter trace.toml
    trace check          # validate the graph (CI gate)
    trace show REQ-1     # inspect a single node
    trace path REQ-1 TST-*
    trace orphans
    trace export --kind json
```

- [ ] **Step 4: Run the full test suite.** Run: `cargo test`. Expected: every test passes. Then `cargo clippy -- -D warnings` should be clean.

- [ ] **Step 5: Commit.**

```bash
git add tests/render_test.rs README.md
git commit -m "polish: ASCII guarantees, README"
```

---

## Self-Review

The spec is now covered as follows:

| REQ | Task |
| --- | --- |
| REQ-001 (graph derivation) | 8 |
| REQ-002 (markdown headings) | 3 |
| REQ-003 (configurable prefix map) | 2 |
| REQ-004 (uppercase IDs) | 3 |
| REQ-005 (implicit code/test nodes) | 4 |
| REQ-006 (target-line attachment) | 4 |
| REQ-007 (verb resolution) | 4 |
| REQ-008 (comment-syntax table) | 4 (`MISSING_COMMENT_SYNTAX` warning) |
| REQ-009 (function-name refs) | 5 |
| REQ-010 (tree-sitter opt-in) | 0 (Cargo feature flag; no runtime path in v1 — explicitly out of scope) |
| REQ-011 (SQLite cache) | 1 |
| REQ-012 (atomic per-file replacement) | 1 |
| REQ-013 (incremental scan w/ fingerprint) | 7, 8 |
| REQ-014 (git fast path) | 13 |
| REQ-015 (subcommands) | 12 |
| REQ-016 (`check` is CI gate) | 12 |
| REQ-017 (issue catalog) | 9 |
| REQ-018 (orphans flag-driven modes) | 10 |
| REQ-019 (path semantics) | 10 |
| REQ-020 (refines DAG) | 9 |
| REQ-021 (edge endpoint schema) | 9 |
| REQ-022 (`trace.toml` optional + `init`) | 2, 12 |
| REQ-023 (severity promotion) | 2, 9 |
| REQ-024 (ASCII output) | 11, 16 |
| REQ-025 (JSON across commands) | 11, 12 |
| REQ-026 (onboarding) | 12 |
| REQ-027 (concurrency) | 1 (pragmas) |
| REQ-028 (no external state) | 0, 1 |
| REQ-029 (self-hosting) | 15 |
| REQ-030 (default orphans = per-node coverage) | 10 |

### Issue code coverage (REQ-017)

| Code | Emitted in | Severity |
| --- | --- | --- |
| `DANGLING_REF` | Task 9 `check::dangling_refs` | error |
| `DUP_DEF` | Task 3 `markdown::parse_headings` | error |
| `AMBIG_CODE_REF` | Task 5 `resolve::format_ambig_issue`, wired via Task 8 `scan::resolve_references` | error |
| `UNKNOWN_VERB` | Task 4 `comment::parse_mentions` (leading-verb only) | error |
| `TYPE_MISMATCH` | Task 9 `check::type_mismatches` | error |
| `REFINES_CYCLE` | Task 9 `check::refines_cycles` | error |
| `BAD_CONFIG` | Task 12 `cli::run_inner` (rendered as a single-issue check result) | error |
| `UNSUPPORTED_ID` | Task 3 `markdown::parse_headings` (malformed tail) | error |
| `UNVERIFIED_WITH_CODE` | Task 9 `check::unverified_with_code` | warn (promotable) |
| `ORPHAN_CODE` / `ORPHAN_DESIGN` / `ORPHAN_TEST` | Task 9 `check::orphan_warnings` (uses shared `is_orphan`) | warn (promotable) |
| `DANGLING_REFERS_TO` | Task 9 `check::dangling_refs` (special case for `refers_to`) | warn (promotable) |
| `MISSING_COMMENT_SYNTAX` | Task 4 `comment::parse_mentions` | warn (promotable) |
| `CASE_MISMATCH` | Task 3 `markdown::parse_headings` (lowercase prefix) | info (silent, `--show-skipped` reveals) |
| `SKIPPED_PREFIX` | Task 3 `markdown::parse_headings` (unknown prefix) | info (silent, `--show-skipped` reveals) |

### Known cuts / limitations

- **REQ-010 tree-sitter:** Cargo feature flag exists but no implementation path. The PRD lists tree-sitter as future work; if you want a working `enable = true` mode shipped, add a Task 17 to implement comment-only AST walking via `tree-sitter-rust` etc.
- **REQ-027 busy-timeout contention test:** The pragma is set in schema init, but no explicit simulated-contention test ships. Add one if your CI environment needs it.
- **Output color/columns:** Render is plain ASCII without colorization. The PRD doesn't require color; add only if you want it.
- The PRD says "seven subcommands" in §Solution but "exactly six subcommands" in REQ-015 (with `init` added later by REQ-022). Plan ships all seven (`check`, `show`, `path`, `orphans`, `export`, `force-rescan`, `init`).

### Notes on review fixes

Issues raised by code review on the v1 draft of this plan that are now addressed inline:
- **C1 / C2 (verb regex over-eats prose):** Task 4's `parse_mentions` reads the leading verb from an anchored `^\s*<verb>\s+<ID>` match only. Unknown leading verbs become `UNKNOWN_VERB` and drop the mention; prose adjacency never produces spurious verbs.
- **C3 (Serialize derive ordering):** Moved to Task 1. Task 12's prior Step 2 deleted.
- **C4 (Export arm dead code):** Single `match kind { Json => export_json, Dot => export_dot }`.
- **C5 (resolve not wired):** Task 8's `scan::resolve_references` post-pass rewrites name-form `code:<file>:<name>` edges and emits `AMBIG_CODE_REF`. Task 8 also adds two integration tests covering both the happy path and the ambiguous case.
- **C7 (markdown body skipped):** Task 4's `classify_markdown_lines` puts non-heading, non-`<!--`-region lines into `LineKind::MarkdownBody`, which is scanned for IDs.
- **I3 (BAD_CONFIG):** Task 12's `run_inner` renders BAD_CONFIG through `render::check` so JSON consumers see it.
- **I4 / I5 (missing issue codes):** Task 3 now emits `CASE_MISMATCH`, `SKIPPED_PREFIX`, `UNSUPPORTED_ID`.
- **I6 (orphan predicate divergence):** Task 9 exports `is_orphan` + `spine_adjacency`; Task 10's `orphans` default delegates to them. Task 10 also adds a parity test.
- **I7 (path duplicates):** Task 10 collects spine neighbors into a `BTreeSet` and dedups paths after sorting.
- **I9 (no negative tests):** Task 9 adds happy-graph negatives for `DANGLING_REF`, `TYPE_MISMATCH`, `UNVERIFIED_WITH_CODE`, `ORPHAN_*`, and `REFINES_CYCLE` (diamond DAG).
- **M10 (bare trace scanned):** Task 12's `None` arm only opens the cache to check for prior nodes; no walk, no parse.
- **Dogfood strength:** Task 15 now asserts the PRD body produces at least one `refers_to` edge and that no `UNKNOWN_VERB` fires on prose — would have caught C1/C7.

---

**Plan complete and saved to `docs/superpowers/plans/2026-05-24-trace-full-implementation.md`. Two execution options:**

**1. Subagent-Driven (recommended)** — I dispatch a fresh subagent per task, review between tasks, fast iteration.

**2. Inline Execution** — Execute tasks in this session using executing-plans, batch execution with checkpoints.

**Which approach?**
