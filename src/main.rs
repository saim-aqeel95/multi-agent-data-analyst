//! AI Data Analyst — multi-agent demo (offline MockLlm + seeded SQLite).
//!
//! Swap `MockLlm` for `OpenAiClient::new("https://api.openai.com/v1", key, "gpt-4o-mini")`
//! (or any OpenAI-compatible endpoint: Ollama http://localhost:11434/v1, vLLM, ...).

// OpenAiClient is provided ready-to-use but the demo runs offline on MockLlm.
#![allow(dead_code)]

mod agents;
mod db;
mod llm;
mod orchestrator;
mod report;

use orchestrator::{Orchestrator, StepOutput};

const REPORT_PATH: &str = "/mnt/agents/output/ai-data-analyst/sample_report.pdf";

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let database = db::SqliteDb::seed("/tmp/demo_sales.db")?;
    let llm = llm::MockLlm;
    let orch = Orchestrator::new(&llm, &database);

    let prompt = "What is our revenue by region?";
    println!("USER: {prompt}\n");

    let (state, mut output) = orch.start(prompt).await?;

    // Drive the state machine. `Questions` pauses for user input (in a web
    // service: render the MCQs, persist `FlowState`, resume on next request).
    let analysis = loop {
        match output {
            StepOutput::Questions(qs) => {
                let mut answers = Vec::new();
                for q in &qs {
                    println!("QUESTION: {}", q.question);
                    for (i, opt) in q.options.iter().enumerate() {
                        println!("  {}) {opt}", i + 1);
                    }
                    answers.push(q.options[0].clone()); // demo: pick first option
                }
                let (_, next) = orch.resume(state.clone(), &answers).await?;
                output = next;
            }
            StepOutput::Analysis(a) => break a,
            StepOutput::Error(e) => {
                eprintln!("FAILED: {e}");
                return Ok(());
            }
        }
    };

    println!("\nSHORT ANSWER: {}", analysis.short_answer);
    println!("\nSQL: {}", analysis.sql);
    println!("\nROWS RETURNED: {}", analysis.result_table.rows.len());
    report::write_report(&analysis, REPORT_PATH)?;
    println!("\nPDF report written to {REPORT_PATH}");
    Ok(())
}
