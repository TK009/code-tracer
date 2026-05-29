use rusqlite::Connection;

pub const SCHEMA_VERSION: i64 = 1;

// implements REQ-011
// implements REQ-027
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
