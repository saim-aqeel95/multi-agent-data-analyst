//! LLM provider abstraction.
//!
//! Swap `MockLlm` for `OpenAiClient` (or any OpenAI-compatible endpoint:
//! OpenAI, Anthropic via proxy, vLLM, Ollama) by changing one line in `main.rs`.

use anyhow::{Context, Result};
use async_trait::async_trait;
use serde::{Deserialize, Serialize};

#[async_trait]
pub trait Llm: Send + Sync {
    /// Single-shot completion. `system` sets behavior, `user` carries the task.
    async fn complete(&self, system: &str, user: &str) -> Result<String>;
}

// ---------------------------------------------------------------- OpenAI --

pub struct OpenAiClient {
    client: reqwest::Client,
    base_url: String,
    api_key: String,
    model: String,
}

impl OpenAiClient {
    pub fn new(base_url: &str, api_key: &str, model: &str) -> Self {
        Self {
            client: reqwest::Client::new(),
            base_url: base_url.trim_end_matches('/').to_string(),
            api_key: api_key.to_string(),
            model: model.to_string(),
        }
    }
}

#[derive(Serialize)]
struct ChatRequest<'a> {
    model: &'a str,
    messages: Vec<Message<'a>>,
    temperature: f32,
}

#[derive(Serialize)]
struct Message<'a> {
    role: &'a str,
    content: &'a str,
}

#[derive(Deserialize)]
struct ChatResponse {
    choices: Vec<Choice>,
}

#[derive(Deserialize)]
struct Choice {
    message: Msg,
}

#[derive(Deserialize)]
struct Msg {
    content: String,
}

#[async_trait]
impl Llm for OpenAiClient {
    async fn complete(&self, system: &str, user: &str) -> Result<String> {
        let req = ChatRequest {
            model: &self.model,
            messages: vec![
                Message { role: "system", content: system },
                Message { role: "user", content: user },
            ],
            temperature: 0.1,
        };
        let resp: ChatResponse = self
            .client
            .post(format!("{}/chat/completions", self.base_url))
            .bearer_auth(&self.api_key)
            .json(&req)
            .send()
            .await
            .context("LLM request failed")?
            .error_for_status()
            .context("LLM returned error status")?
            .json()
            .await
            .context("failed to parse LLM response")?;
        Ok(resp.choices.into_iter().next().map(|c| c.message.content).unwrap_or_default())
    }
}

// ----------------------------------------------------------------- Mock ---

/// Deterministic, offline LLM for tests and demos.
pub struct MockLlm;

#[async_trait]
impl Llm for MockLlm {
    async fn complete(&self, system: &str, user: &str) -> Result<String> {
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        if system.starts_with("You are the clarify agent") {
            Ok("[]".to_string()) // no ambiguity
        } else if system.starts_with("You are the spec agent") {
            Ok(serde_json::json!({
                "intent": user,
                "tables": ["sales"],
                "metrics": ["total_revenue"],
                "time_range": "all time",
                "group_by": ["region"],
                "output": { "short_answer": true, "detailed_pdf": true }
            })
            .to_string())
        } else if system.contains("clarify") {
            Ok("[]".to_string()) // no ambiguity
        } else if system.starts_with("You are the insight agent") {
            Ok("Revenue is concentrated in a small number of regions; the top region drives the majority of the total. Investigate underperforming regions for growth opportunities.".to_string())
        } else if system.contains("SQL") {
            Ok("SELECT region, SUM(amount) AS total_revenue FROM sales GROUP BY region ORDER BY total_revenue DESC".to_string())
        } else {
            Ok(String::new())
        }
    }
}

/// Extract the first ```sql fenced block (or the whole trimmed string) from an LLM reply.
pub fn extract_sql(text: &str) -> String {
    let marker = "```sql";
    if let Some(start) = text.find(marker) {
        let rest = &text[start + marker.len()..];
        if let Some(end) = rest.find("```") {
            return rest[..end].trim().to_string();
        }
    }
    text.trim().trim_start_matches("```").trim().to_string()
}

/// Extract the first ```json fenced block (or the whole trimmed string).
pub fn extract_json(text: &str) -> String {
    let marker = "```json";
    if let Some(start) = text.find(marker) {
        let rest = &text[start + marker.len()..];
        if let Some(end) = rest.find("```") {
            return rest[..end].trim().to_string();
        }
    }
    text.trim().to_string()
}
