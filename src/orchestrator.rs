//! Central orchestrator: a resumable state machine.
//!
//! States map 1:1 to the conversation flow. When clarification is needed,
//! the machine pauses and yields control; `resume` folds the user's answer
//! back in. In a web service you'd persist `FlowState` and resume on the
//! next HTTP request — same design.

use crate::agents::{self, Analysis, ClarifyingQuestion, TaskSpec};
use crate::db::Database;
use crate::llm::Llm;
use anyhow::Result;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum FlowState {
    /// Waiting for the user prompt.
    Idle,
    /// Spec produced; check for ambiguity.
    Clarifying {
        user_prompt: String,
        spec: TaskSpec,
        questions: Vec<ClarifyingQuestion>,
        asked: usize,
    },
    SqlGeneration {
        user_prompt: String,
        spec: TaskSpec,
    },
    Insights {
        user_prompt: String,
        spec: TaskSpec,
        sql: String,
        result: crate::db::QueryResult,
    },
    Done {
        analysis: Analysis,
    },
    Failed {
        reason: String,
    },
}

/// Outcome of one orchestrator step.
pub enum StepOutput {
    /// Present these questions to the user, then call `resume(answer)`.
    Questions(Vec<ClarifyingQuestion>),
    /// Terminal: analysis complete.
    Analysis(Analysis),
    /// Terminal: unrecoverable failure.
    Error(String),
}

pub struct Orchestrator<'a> {
    llm: &'a dyn Llm,
    db: &'a dyn Database,
    max_rows: usize,
    max_sql_attempts: usize,
}

impl<'a> Orchestrator<'a> {
    pub fn new(llm: &'a dyn Llm, db: &'a dyn Database) -> Self {
        Self {
            llm,
            db,
            max_rows: 1000,
            max_sql_attempts: 3,
        }
    }

    /// Entry point: user submits their business question.
    pub async fn start(&self, user_prompt: &str) -> Result<(FlowState, StepOutput)> {
        let spec = agents::refine_spec(self.llm, user_prompt).await?;
        let questions = agents::detect_ambiguity(self.llm, user_prompt, &spec).await?;
        if questions.is_empty() {
            self.to_sql(user_prompt, spec).await
        } else {
            let state = FlowState::Clarifying {
                user_prompt: user_prompt.to_string(),
                spec,
                questions: questions.clone(),
                asked: 0,
            };
            Ok((state, StepOutput::Questions(questions)))
        }
    }

    /// Resume after the user answers clarifying questions.
    /// `answers` are the user's choices, one per question, in order.
    pub async fn resume(
        &self,
        state: FlowState,
        answers: &[String],
    ) -> Result<(FlowState, StepOutput)> {
        match state {
            FlowState::Clarifying {
                user_prompt,
                mut spec,
                questions,
                asked,
            } => {
                // Fold answers into the spec and continue.
                for (i, ans) in answers.iter().enumerate() {
                    spec.intent = format!(
                        "{} [clarified: {} => {}]",
                        spec.intent,
                        questions[asked + i].question,
                        ans
                    );
                }
                self.to_sql(&user_prompt, spec).await
            }
            other => Ok((other.clone(), StepOutput::Error("nothing to resume".into()))),
        }
    }

    async fn to_sql(&self, user_prompt: &str, spec: TaskSpec) -> Result<(FlowState, StepOutput)> {
        let schema = self.db.schema_context().await?;
        let mut last_err = String::new();
        for attempt in 0..self.max_sql_attempts {
            let sql = match agents::generate_sql(self.llm, &schema, &spec).await {
                Ok(s) => s,
                Err(e) => {
                    last_err = e.to_string();
                    continue;
                }
            };
            match agents::guard_and_execute(self.db, &sql, self.max_rows).await {
                Ok(result) => {
                    let (analysis, out) = self
                        .to_insights(user_prompt, spec.clone(), sql.clone(), result)
                        .await?;
                    return Ok((
                        FlowState::Done {
                            analysis: analysis.clone(),
                        },
                        out,
                    ));
                }
                Err(e) => {
                    last_err = format!("attempt {attempt}: {e}");
                    eprintln!("[orchestrator] SQL attempt {attempt} failed: {e}");
                    // loop retries with error context implicitly via logs;
                    // a real LLM call would append `last_err` to the prompt.
                }
            }
        }
        Ok((
            FlowState::Failed {
                reason: last_err.clone(),
            },
            StepOutput::Error(format!(
                "SQL generation/execution failed after {} attempts: {last_err}",
                self.max_sql_attempts
            )),
        ))
    }

    async fn to_insights(
        &self,
        user_prompt: &str,
        spec: TaskSpec,
        sql: String,
        result: crate::db::QueryResult,
    ) -> Result<(Analysis, StepOutput)> {
        let analysis = agents::generate_insights(self.llm, &spec, &sql, &result).await?;
        let state_result = (analysis.clone(), StepOutput::Analysis(analysis));
        let _ = user_prompt;
        Ok(state_result)
    }
}
