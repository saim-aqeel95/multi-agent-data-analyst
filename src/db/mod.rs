//! Database access layer.
//!
//! The LLM never touches the database. All execution flows through this
//! trait, which enforces read-only, single-statement, row-limited queries.

pub mod safety;

use anyhow::{Context, Result};
use async_trait::async_trait;
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::sync::Mutex;

/// A query result in a transport-friendly shape.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QueryResult {
    pub columns: Vec<String>,
    pub rows: Vec<Vec<String>>,
}

#[async_trait]
pub trait Database: Send + Sync {
    /// DDL + column descriptions used to ground the SQL generator.
    async fn schema_context(&self) -> Result<String>;
    /// Execute a validated, read-only, single-statement query.
    async fn execute_readonly(&self, sql: &str, max_rows: usize) -> Result<QueryResult>;
}

// --------------------------------------------------------------- SQLite ---

pub struct SqliteDb {
    conn: Mutex<Connection>,
}

impl SqliteDb {
    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        let conn = Connection::open(path).context("failed to open sqlite db")?;
        // Belt and suspenders: connection itself refuses writes.
        conn.pragma_update(None, "query_only", "ON")?;
        Ok(Self {
            conn: Mutex::new(conn),
        })
    }

    /// Seed a demo database (sales by region/month) so the binary runs standalone.
    pub fn seed(path: impl AsRef<Path>) -> Result<Self> {
        {
            let conn = Connection::open(&path).context("failed to open sqlite db")?;
            conn.execute_batch(
                "CREATE TABLE IF NOT EXISTS sales (\
                 id INTEGER PRIMARY KEY, region TEXT NOT NULL, \
                 month TEXT NOT NULL, amount REAL NOT NULL);",
            )?;
            let mut insert = conn.prepare(
                "INSERT OR IGNORE INTO sales (id, region, month, amount) VALUES (?1,?2,?3,?4)",
            )?;
            let data = [
                (1, "North", "2026-01", 12000.0),
                (2, "North", "2026-02", 15000.0),
                (3, "North", "2026-03", 13500.0),
                (4, "South", "2026-01", 8000.0),
                (5, "South", "2026-02", 9500.0),
                (6, "South", "2026-03", 11000.0),
                (7, "East", "2026-01", 20000.0),
                (8, "East", "2026-02", 18000.0),
                (9, "East", "2026-03", 22000.0),
                (10, "West", "2026-01", 5000.0),
                (11, "West", "2026-02", 6000.0),
                (12, "West", "2026-03", 6500.0),
            ];
            for (id, region, month, amount) in data {
                insert.execute(rusqlite::params![id, region, month, amount])?;
            }
        }
        Self::open(path)
    }
}

#[async_trait]
impl Database for SqliteDb {
    async fn schema_context(&self) -> Result<String> {
        let conn = self.conn.lock().unwrap();
        let mut out = String::new();
        let mut stmt = conn.prepare("SELECT sql FROM sqlite_master WHERE type='table'")?;
        let mut rows = stmt.query([])?;
        while let Some(row) = rows.next()? {
            let ddl: String = row.get(0)?;
            out.push_str(&ddl);
            out.push_str(";\n");
        }
        Ok(out)
    }

    async fn execute_readonly(&self, sql: &str, max_rows: usize) -> Result<QueryResult> {
        let conn = self.conn.lock().unwrap();
        // Extra LIMIT guard at the driver level.
        let limited = format!(
            "SELECT * FROM ({}) LIMIT {}",
            sql.trim_end_matches(';'),
            max_rows
        );
        let mut stmt = conn.prepare(&limited).context("query preparation failed")?;
        let columns: Vec<String> = stmt.column_names().iter().map(|s| s.to_string()).collect();
        let ncols = columns.len();
        let mut rows = stmt.query([])?;
        let mut out_rows = Vec::new();
        while let Some(row) = rows.next()? {
            let mut r = Vec::with_capacity(ncols);
            for i in 0..ncols {
                let v: rusqlite::types::Value = row.get(i)?;
                r.push(match v {
                    rusqlite::types::Value::Null => "NULL".to_string(),
                    rusqlite::types::Value::Text(t) => t,
                    rusqlite::types::Value::Integer(i) => i.to_string(),
                    rusqlite::types::Value::Real(f) => {
                        if f.fract() == 0.0 {
                            format!("{f:.0}")
                        } else {
                            format!("{f:.2}")
                        }
                    }
                    other => format!("{other:?}"),
                });
            }
            out_rows.push(r);
        }
        Ok(QueryResult {
            columns,
            rows: out_rows,
        })
    }
}
