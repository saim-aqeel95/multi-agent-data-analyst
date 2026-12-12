//! The five specialist agents. Each is a thin, testable function around an
//! `Llm` call with a tightly-scoped system prompt. The orchestrator wires
//! them together.

use crate::db::safety;
use crate::db::Database;
use crate::llm::{extract_json, extract_sql, Llm};
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

// ------------------------------------------------------------- shared types

/// Structured task specification produced by Agent 1 and refined by Agent 2.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TaskSpec {
    pub intent: String,
    pub tables: Vec<String>,
    pub metrics: Vec<String>,
    pub time_range: String,
    pub group_by: Vec<String>,
    pub output: OutputSpec,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OutputSpec {
    pub short_answer: bool,
    pub detailed_pdf: bool,
}

/// A multiple-choice clarifying question from Agent 2.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClarifyingQuestion {
    pub question: String,
    pub options: Vec<String>,
}

/// Final analysis produced by Agent 5.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Analysis {
    pub short_answer: String,
    pub detailed_narrative: String,
    pub sql: String,
    pub result_table: crate::db::QueryResult,
}

// --------------------------------------------------------- Agent 1: Spec ---

pub const SPEC_SYSTEM: &str =
    "You are the spec agent. Convert the user's request into a strict JSON spec. \
     Reply with ONLY a ```json block containing keys: intent, tables, metrics, \
     time_range, group_by, output{short_answer,detailed_pdf}.";

pub async fn refine_spec(llm: &dyn Llm, user_prompt: &str) -> Result<TaskSpec> {
    let raw = llm.complete(SPEC_SYSTEM, user_prompt).await?;
    let json = extract_json(&raw);
    serde_json::from_str(&json).context("spec agent returned invalid JSON")
}

// -------------------------------------------------- Agent 2: Clarifier -----

pub const CLARIFY_SYSTEM: &str =
    "You are the clarify agent. Given a task spec, decide if anything is ambiguous \
     (missing time range, unclear metric definition, wrong table guess, vague filters). \
     If clear, reply with []. Otherwise reply with ONLY a ```json array of at most 3 \
     objects {question, options:[3-4 strings]}.";

pub async fn detect_ambiguity(
    llm: &dyn Llm,
    user_prompt: &str,
    spec: &TaskSpec,
) -> Result<Vec<ClarifyingQuestion>> {
    let raw = llm
        .complete(
            CLARIFY_SYSTEM,
            &format!(
                "USER PROMPT:\n{user_prompt}\n\nSPEC:\n{}",
                serde_json::to_string_pretty(spec)?
            ),
        )
        .await?;
    let json = extract_json(&raw);
    serde_json::from_str(&json).context("clarify agent returned invalid JSON")
}

// -------------------------------------------------- Agent 3: SQL Generator -

pub const SQL_SYSTEM: &str =
    "You are the SQL agent. Given a database schema and a task spec, produce ONE \
     read-only SELECT statement (CTEs allowed). Never write. Reply with ONLY a \
     ```sql block. No explanation.";

pub async fn generate_sql(llm: &dyn Llm, schema: &str, spec: &TaskSpec) -> Result<String> {
    let raw = llm
        .complete(
            SQL_SYSTEM,
            &format!(
                "SCHEMA:\n{schema}\n\nSPEC:\n{}",
                serde_json::to_string_pretty(spec)?
            ),
        )
        .await?;
    Ok(extract_sql(&raw))
}

// -------------------------------------- Agent 4: Optimizer / Safety Guard ---

/// Validate, then execute. Returns the result table.
pub async fn guard_and_execute(
    db: &dyn Database,
    sql: &str,
    max_rows: usize,
) -> Result<crate::db::QueryResult> {
    let report = safety::validate(sql)?;
    tracing_unavailable(&report);
    db.execute_readonly(sql, max_rows).await
}

fn tracing_unavailable(report: &safety::SqlSafetyReport) {
    eprintln!(
        "[guard] validated statement type={} tables={:?}",
        report.statement_type, report.tables_referenced
    );
}

// -------------------------------------------------- Agent 5: Insights ------

pub const INSIGHT_SYSTEM: &str =
    "You are the insight agent. Given the user's question, the SQL, and the query \
     results, write (a) one short chat-form answer, then (b) a detailed analysis \
     with observations, anomalies, and recommendations.";

pub async fn generate_insights(
    llm: &dyn Llm,
    spec: &TaskSpec,
    sql: &str,
    result: &crate::db::QueryResult,
) -> Result<Analysis> {
    let mut table_text = String::new();
    table_text.push_str(&result.columns.join("\t"));
    table_text.push('\n');
    for row in &result.rows {
        table_text.push_str(&row.join("\t"));
        table_text.push('\n');
    }
    let narrative = llm
        .complete(
            INSIGHT_SYSTEM,
            &format!(
                "QUESTION: {}\nSQL: {sql}\nRESULTS:\n{table_text}\n\nWrite the detailed analysis.",
                spec.intent
            ),
        )
        .await?;
    // Simple split: first line = short answer, rest = detail.
    let (short, detail) = match narrative.find('\n') {
        Some(i) => (
            narrative[..i].trim().to_string(),
            narrative[i + 1..].trim().to_string(),
        ),
        None => (narrative.clone(), String::new()),
    };
    Ok(Analysis {
        detailed_narrative: if detail.is_empty() {
            short.clone()
        } else {
            detail
        },
        short_answer: short,
        sql: sql.to_string(),
        result_table: result.clone(),
    })
}
