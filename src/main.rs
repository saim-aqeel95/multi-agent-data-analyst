//! AI Data Analyst — multi-agent API using OpenAI and seeded SQLite.
//!
//! Uses OpenAiClient with OpenAI or OpenAI-compatible endpoints.

mod agents;
mod api;
mod db;
mod llm;
mod orchestrator;
mod report;

use anyhow::{Context, Result};
use api::{AgentPipeline, ApiDoc, AppState};
use async_trait::async_trait;
use axum::{
    routing::{get, post},
    Router,
};
use dashmap::DashMap;
use dotenvy::dotenv;
use std::sync::Arc;
use tokio::net::TcpListener;
use tower_http::{
    cors::{Any, CorsLayer},
    trace::TraceLayer,
};
use tracing::info;
use tracing_subscriber::{fmt, prelude::__tracing_subscriber_SubscriberExt, EnvFilter};
use tracing_subscriber::util::SubscriberInitExt; // Add this line
use utoipa::OpenApi;
use utoipa_swagger_ui::SwaggerUi;
use uuid::Uuid;

use orchestrator::{Orchestrator, StepOutput};

const REPORT_PATH: &str = "/mnt/agents/output/ai-data-analyst/report.pdf";

pub struct OpenAiAgentPipeline {
    llm: llm::OpenAiClient,
    database: db::SqliteDb,
}

impl OpenAiAgentPipeline {
    pub fn new(llm: llm::OpenAiClient, database: db::SqliteDb) -> Self {
        Self { llm, database }
    }
}

#[async_trait]
impl AgentPipeline for OpenAiAgentPipeline {
    async fn execute(&self, prompt: &str, session_id: Uuid) -> anyhow::Result<serde_json::Value> {
        let orchestrator = Orchestrator::new(&self.llm, &self.database);
        let (_state, mut output) = orchestrator.start(prompt).await?;

        loop {
            match output {
                StepOutput::Questions(questions) => {
                    let answers: Vec<String> = questions
                        .iter()
                        .map(|question| question.options.first().cloned().unwrap_or_default())
                        .collect();

                    let (_, next) = orchestrator.resume(_state.clone(), &answers).await?;
                    output = next;
                }

                StepOutput::Analysis(analysis) => {
                    return Ok(serde_json::json!({
                        "session_id": session_id,
                        "short_answer": analysis.short_answer,
                        "detailed_narrative": analysis.detailed_narrative,
                        "sql": analysis.sql,
                        "rows": analysis.result_table.rows,
                    }));
                }

                StepOutput::Error(error) => {
                    anyhow::bail!("Agent pipeline failed: {error}");
                }
            }
        }
    }
}

#[tokio::main]
async fn main() -> Result<()> {
    dotenv().ok();

    // Update the tracing subscriber setup
    tracing_subscriber::registry()
        .with(EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()))
        .init(); // Ensure this line is correct

    let api_key = std::env::var("OPENAI_API_KEY")
        .context("OPENAI_API_KEY must be set in .env or environment")?;

    if api_key.trim().is_empty() {
        anyhow::bail!("OPENAI_API_KEY must not be empty");
    }

    let base_url = std::env::var("OPENAI_BASE_URL")
        .unwrap_or_else(|_| "https://api.openai.com/v1".to_string());

    let model = std::env::var("OPENAI_MODEL").unwrap_or_else(|_| "gpt-4o-mini".to_string());

    let llm = llm::OpenAiClient::new(&base_url, &api_key, &model)?;
    let database = db::SqliteDb::seed("/tmp/demo_sales.db")?;
    let pipeline = Arc::new(OpenAiAgentPipeline::new(llm, database));

    let state = AppState {
        tasks: Arc::new(DashMap::new()),
        pipeline,
    };

    let cors = CorsLayer::new()
        .allow_origin(Any)
        .allow_methods(Any)
        .allow_headers(Any);

    let app = Router::new()
        .route("/api/v1/prompt", post(api::submit_prompt))
        .route("/api/v1/status/{task_id}", get(api::get_status))
        .merge(SwaggerUi::new("/swagger-ui").url("/api-docs/openapi.json", ApiDoc::openapi()))
        .layer(TraceLayer::new_for_http())
        .layer(cors)
        .with_state(state);

    let listener = TcpListener::bind("0.0.0.0:3000")
        .await
        .context("failed to bind TCP listener")?;

    info!("API listening on http://localhost:3000");
    info!("Swagger UI: http://localhost:3000/swagger-ui");

    axum::serve(listener, app)
        .await
        .context("Axum server failed")?;

    Ok(())
}

/// Analysis struct definition
#[derive(serde::Serialize, serde::Deserialize)]
struct Analysis {
    short_answer: String,
    detailed_narrative: String,
    sql: String,
    result_table: String,
    insights: Option<String>, // Add this line if insights is intended to be part of the struct
}
