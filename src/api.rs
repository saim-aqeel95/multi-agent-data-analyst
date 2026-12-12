use anyhow::Result as AnyhowResult;
use async_trait::async_trait;
use axum::{
    extract::{Path, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    Json,
};
use dashmap::DashMap;
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use thiserror::Error;
use tracing::{instrument, warn};
use utoipa::{OpenApi, ToSchema};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum TaskStatus {
    Processing,
    Completed,
    Failed,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
pub struct AgentResult {
    pub task_id: Uuid,
    pub status: TaskStatus,
    pub result: Option<serde_json::Value>,
    pub error: Option<String>,
}

impl AgentResult {
    fn processing(task_id: Uuid) -> Self {
        Self {
            task_id,
            status: TaskStatus::Processing,
            result: None,
            error: None,
        }
    }
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct PromptRequest {
    pub prompt: String,
    pub session_id: Option<Uuid>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct PromptAcceptedResponse {
    pub task_id: Uuid,
    pub status: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ApiErrorResponse {
    pub error: String,
}

#[derive(Debug, Error)]
pub enum ApiError {
    #[error("prompt must not be empty")]
    EmptyPrompt,

    #[error("prompt exceeds the 4096 character limit")]
    PromptTooLong,

    #[error("session_id must be a UUID v4")]
    InvalidSessionId,

    #[error("task {0} was not found")]
    TaskNotFound(Uuid),

    #[error("invalid JSON request: {0}")]
    InvalidJson(String),
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let status = match &self {
            ApiError::TaskNotFound(_) => StatusCode::NOT_FOUND,
            ApiError::InvalidJson(_) => StatusCode::BAD_REQUEST,
            _ => StatusCode::UNPROCESSABLE_ENTITY,
        };

        let body = ApiErrorResponse {
            error: self.to_string(),
        };

        (status, Json(body)).into_response()
    }
}

#[async_trait]
pub trait AgentPipeline: Send + Sync {
    async fn execute(&self, prompt: &str, session_id: Uuid) -> AnyhowResult<serde_json::Value>;
}

#[derive(Clone)]
pub struct AppState {
    pub tasks: Arc<DashMap<Uuid, AgentResult>>,
    pub pipeline: Arc<dyn AgentPipeline>,
}

fn validate_request(request: &PromptRequest) -> Result<(), ApiError> {
    let prompt = request.prompt.trim();

    if prompt.is_empty() {
        return Err(ApiError::EmptyPrompt);
    }

    if prompt.chars().count() > 4096 {
        return Err(ApiError::PromptTooLong);
    }

    if let Some(session_id) = request.session_id {
        if session_id.get_version_num() != 4 {
            return Err(ApiError::InvalidSessionId);
        }
    }

    Ok(())
}

#[utoipa::path(
    post,
    path = "/api/v1/prompt",
    request_body = PromptRequest,
    responses(
        (status = 202, description = "Prompt accepted", body = PromptAcceptedResponse),
        (status = 400, description = "Invalid JSON"),
        (status = 422, description = "Invalid prompt or session ID")
    ),
    tag = "Prompts"
)]
#[instrument(skip(state, request), fields(prompt_chars = request.prompt.chars().count()))]
pub async fn submit_prompt(
    State(state): State<AppState>,
    Json(request): Json<PromptRequest>,
) -> Result<(StatusCode, Json<PromptAcceptedResponse>), ApiError> {
    validate_request(&request)?;

    let task_id = Uuid::new_v4();
    let session_id = request.session_id.unwrap_or_else(Uuid::new_v4);

    state
        .tasks
        .insert(task_id, AgentResult::processing(task_id));

    let tasks = Arc::clone(&state.tasks);
    let pipeline = Arc::clone(&state.pipeline);
    let prompt = request.prompt.trim().to_string();

    tokio::spawn(async move {
        match pipeline.execute(&prompt, session_id).await {
            Ok(result) => {
                tasks.insert(
                    task_id,
                    AgentResult {
                        task_id,
                        status: TaskStatus::Completed,
                        result: Some(result),
                        error: None,
                    },
                );
            }
            Err(error) => {
                warn!(task_id = %task_id, error = %error, "agent pipeline failed");

                tasks.insert(
                    task_id,
                    AgentResult {
                        task_id,
                        status: TaskStatus::Failed,
                        result: None,
                        error: Some(error.to_string()),
                    },
                );
            }
        }
    });

    Ok((
        StatusCode::ACCEPTED,
        Json(PromptAcceptedResponse {
            task_id,
            status: "processing".to_string(),
        }),
    ))
}

#[utoipa::path(
    get,
    path = "/api/v1/status/{task_id}",
    params(
        ("task_id" = Uuid, Path, description = "Task identifier")
    ),
    responses(
        (status = 200, description = "Task status", body = AgentResult),
        (status = 404, description = "Task not found")
    ),
    tag = "Tasks"
)]
#[instrument(skip(state))]
pub async fn get_status(
    State(state): State<AppState>,
    Path(task_id): Path<Uuid>,
) -> Result<Json<AgentResult>, ApiError> {
    state
        .tasks
        .get(&task_id)
        .map(|entry| Json(entry.value().clone()))
        .ok_or(ApiError::TaskNotFound(task_id))
}

#[derive(OpenApi)]
#[openapi(
    paths(submit_prompt, get_status),
    components(schemas(
        PromptRequest,
        PromptAcceptedResponse,
        AgentResult,
        TaskStatus,
        ApiErrorResponse
    )),
    tags(
        (name = "Prompts", description = "Asynchronous prompt processing"),
        (name = "Tasks", description = "Task status polling")
    )
)]
pub struct ApiDoc;
