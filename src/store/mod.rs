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

    // implements REQ-012
    pub fn replace_file(&mut self, contribution: FileContribution<'_>) -> Result<()> {
        let tx = self.conn.transaction()?;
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
                 FROM nodes WHERE id = ?1 ORDER BY def_file, def_line LIMIT 1",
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
