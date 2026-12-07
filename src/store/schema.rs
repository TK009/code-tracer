use rusqlite::{Connection, OptionalExtension};

pub const SCHEMA_VERSION: i64 = 2;

// implements REQ-011
// implements REQ-027
pub fn init(conn: &Connection) -> rusqlite::Result<()> {
    conn.execute_batch(
        "PRAGMA journal_mode=WAL;
         PRAGMA synchronous=NORMAL;
         PRAGMA busy_timeout=5000;
         PRAGMA foreign_keys=ON;",
    )?;
    drop_if_other_version(conn)?;

    conn.execute_batch(
        r#"
        CREATE TABLE IF NOT EXISTS files (
            path TEXT PRIMARY KEY,
            size INTEGER NOT NULL,
            mtime INTEGER NOT NULL,
            hash TEXT NOT NULL
        );
        CREATE TABLE IF NOT EXISTS nodes (
            id TEXT NOT NULL,
            kind TEXT NOT NULL,
            title TEXT,
            line_content TEXT,
            def_file TEXT NOT NULL REFERENCES files(path) ON DELETE CASCADE,
            def_line INTEGER NOT NULL,
            heading_level INTEGER,
            PRIMARY KEY (id, def_file, def_line)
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

/// The cache is an index over the working tree, so a cache written by another
/// schema version is dropped and rebuilt by the next scan.
fn drop_if_other_version(conn: &Connection) -> rusqlite::Result<()> {
    let has_meta: bool = conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'meta')",
        [],
        |row| row.get(0),
    )?;
    if !has_meta {
        return Ok(());
    }
    let stored: Option<String> = conn
        .query_row(
            "SELECT value FROM meta WHERE key = 'schema_version'",
            [],
            |row| row.get(0),
        )
        .optional()?;
    if stored.as_deref() == Some(SCHEMA_VERSION.to_string().as_str()) {
        return Ok(());
    }
    conn.execute_batch(
        "DROP TABLE IF EXISTS issues;
         DROP TABLE IF EXISTS ref_resolutions;
         DROP TABLE IF EXISTS edges;
         DROP TABLE IF EXISTS nodes;
         DROP TABLE IF EXISTS files;
         DROP TABLE IF EXISTS meta;",
    )
}
