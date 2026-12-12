//! SQL safety validation.
//!
//! The LLM's SQL is untrusted input. This module guarantees, by parsing,
//! that only safe statements ever reach the database:
//!   * exactly one statement,
//!   * SELECT / WITH ... SELECT only (read-only),
//!   * no forbidden keywords (INSERT/UPDATE/DELETE/DROP/ATTACH/PRAGMA ...),
//!   * row limit enforced at the driver level too.

use anyhow::{bail, Result};
use sqlparser::ast::{SetExpr, Statement, TableFactor};
use sqlparser::dialect::GenericDialect;
use sqlparser::parser::Parser;

/// Hard blocklist applied to the raw text as a first cheap pass.
const FORBIDDEN: [&str; 14] = [
    "insert", "update", "delete", "drop", "alter", "create", "truncate", "attach", "detach",
    "pragma", "vacuum", "replace", "merge", "grant",
];

#[derive(Debug, Clone)]
pub struct SqlSafetyReport {
    pub statement_type: String,
    pub tables_referenced: Vec<String>,
}

/// Validate a single SQL statement. Returns a report on success.
pub fn validate(sql: &str) -> Result<SqlSafetyReport> {
    let lower = sql.to_lowercase();
    for word in FORBIDDEN {
        // crude but effective against keyword abuse; the AST pass below is authoritative
        if lower.contains(word) {
            bail!("forbidden keyword in SQL: {word}");
        }
    }

    let dialect = GenericDialect {};
    let statements =
        Parser::parse_sql(&dialect, sql).map_err(|e| anyhow::anyhow!("SQL parse error: {e}"))?;
    if statements.len() != 1 {
        bail!(
            "exactly one SQL statement is allowed, got {}",
            statements.len()
        );
    }

    let stmt = &statements[0];
    match stmt {
        Statement::Query(q) => {
            let mut tables = Vec::new();
            collect_tables(&q.body, &mut tables);
            Ok(SqlSafetyReport {
                statement_type: "SELECT".to_string(),
                tables_referenced: tables,
            })
        }
        other => bail!("only SELECT statements are allowed, got: {other}"),
    }
}

fn collect_tables(set_expr: &SetExpr, out: &mut Vec<String>) {
    match set_expr {
        SetExpr::Select(s) => {
            for t in &s.from {
                collect_table_factor(&t.relation, out);
                for j in &t.joins {
                    collect_table_factor(&j.relation, out);
                }
            }
        }
        SetExpr::SetOperation { left, right, .. } => {
            collect_tables(left, out);
            collect_tables(right, out);
        }
        SetExpr::Query(q) => collect_tables(&q.body, out),
        _ => {}
    }
}

fn collect_table_factor(tf: &TableFactor, out: &mut Vec<String>) {
    match tf {
        TableFactor::Table { name, .. } => out.push(name.to_string()),
        TableFactor::Derived { subquery, .. } => collect_tables(&subquery.body, out),
        TableFactor::NestedJoin {
            table_with_joins, ..
        } => {
            collect_table_factor(&table_with_joins.relation, out);
            for j in &table_with_joins.joins {
                collect_table_factor(&j.relation, out);
            }
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_simple_select() {
        let r = validate("SELECT region, SUM(amount) FROM sales GROUP BY region").unwrap();
        assert_eq!(r.statement_type, "SELECT");
        assert_eq!(r.tables_referenced, vec!["sales"]);
    }

    #[test]
    fn rejects_write() {
        assert!(validate("DELETE FROM sales").is_err());
        assert!(validate("DROP TABLE sales").is_err());
    }

    #[test]
    fn rejects_multi_statement() {
        assert!(validate("SELECT 1; SELECT 2").is_err());
    }

    #[test]
    fn accepts_cte() {
        assert!(validate("WITH t AS (SELECT * FROM sales) SELECT * FROM t").is_ok());
    }
}
