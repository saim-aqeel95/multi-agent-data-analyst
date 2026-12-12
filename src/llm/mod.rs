//! LLM provider abstraction.
//!
//! Uses OpenAiClient with OpenAI or OpenAI-compatible endpoints
//! such as Azure OpenAI, Ollama, vLLM, or local proxies.

use anyhow::{Context, Result};
use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use std::env;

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
    pub fn new(base_url: &str, api_key: &str, model: &str) -> Result<Self> {
        dotenvy::dotenv().ok();

        let api_key = if api_key.trim().is_empty() {
            env::var("OPENAI_API_KEY").context("OPENAI_API_KEY is missing")?
        } else {
            api_key.to_string()
        };

        if api_key.trim().is_empty() {
            anyhow::bail!("OPENAI_API_KEY must not be empty");
        }

        Ok(Self {
            client: reqwest::Client::new(),
            base_url: base_url.trim_end_matches('/').to_string(),
            api_key,
            model: model.to_string(),
        })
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
                Message {
                    role: "system",
                    content: system,
                },
                Message {
                    role: "user",
                    content: user,
                },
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
        Ok(resp
            .choices
            .into_iter()
            .next()
            .map(|c| c.message.content)
            .unwrap_or_default())
    }
}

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
