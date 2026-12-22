use axum::{Json, extract::State, http::StatusCode};
use serde::{Deserialize, Serialize};
use time::{OffsetDateTime, format_description::well_known::Rfc3339};
use utoipa::ToSchema;

use crate::auth::CurrentUser;
use crate::models::http_error::{ApiErrorBody, ApiErrorResponse};
use crate::state::AppState;

#[derive(Deserialize, ToSchema)]
pub struct CreateProjectRequest {
    pub name: String,
    pub description: Option<String>,
    pub tags: Option<Vec<String>>,
}

#[derive(Serialize, ToSchema)]
pub struct CreateProjectResponse {
    pub id: String,
    pub folder_path: String,
}

#[utoipa::path(
    post,
    path = "/api/projects",
    request_body = CreateProjectRequest,
    responses(
        (status = 201, description = "Project created", body = CreateProjectResponse),
        (status = 409, description = "Project with same name or path already exists", body = ApiErrorBody),
        (status = 503, description = "Failure to connect to the database", body = ApiErrorBody),
    )
)]
pub async fn create_project(
    State(state): State<AppState>,
    user: CurrentUser,
    Json(body): Json<CreateProjectRequest>,
) -> Result<(StatusCode, Json<CreateProjectResponse>), ApiErrorResponse> {
    let name = body.name.trim();
    if name.is_empty() {
        return Err(ApiErrorResponse::new(
            StatusCode::BAD_REQUEST,
            "empty_name",
            "Project name cannot be empty",
        ));
    }

    let description = body.description.unwrap_or_default();
    let tags = body
        .tags
        .unwrap_or_default()
        .iter()
        .map(|t| lima_domain::models::tag::normalize_tag_name(t))
        .collect::<Option<Vec<String>>>()
        .ok_or_else(|| {
            ApiErrorResponse::new(
                StatusCode::BAD_REQUEST,
                "invalid_tag_name",
                "Tag names must be 1 to 64 characters",
            )
        })?;
    let now = now();
    let folder_path = slugify_string(name);
    // Names like ".." or "-" slugify to nothing, which would map the project to the library root.
    if !lima_domain::config::is_folder_name(&folder_path) {
        return Err(ApiErrorResponse::new(
            StatusCode::BAD_REQUEST,
            "invalid_name",
            "Project name needs at least one letter or number",
        ));
    }

    match lima_db::queries::projects_create::create_project(
        state.db.pool(),
        &state.paths,
        name,
        &folder_path,
        &description,
        None,
        &tags,
        Some(&user.id),
        &now,
    )
    .await
    {
        Ok(created) => {
            tracing::info!(
                "Project created with id {} & path: {}",
                created.id,
                created.folder_path
            );
            Ok((
                StatusCode::CREATED,
                Json(CreateProjectResponse {
                    id: created.id,
                    folder_path: created.folder_path,
                }),
            ))
        }
        Err(e) => {
            let msg = e.to_string();
            tracing::warn!("Failed to create project: {}", msg);
            if msg.contains("UNIQUE") || msg.contains("unique") {
                Err(ApiErrorResponse::new(
                    StatusCode::CONFLICT,
                    "existing_project",
                    "Project with same name or path already exists",
                )
                .with_cause(&msg))
            } else {
                Err(ApiErrorResponse::new(
                    StatusCode::SERVICE_UNAVAILABLE,
                    "db_failure",
                    "Failed to create project",
                )
                .with_cause(&msg))
            }
        }
    }
}

fn now() -> String {
    OffsetDateTime::now_utc().format(&Rfc3339).unwrap()
}

pub(crate) fn slugify_string(input: &str) -> String {
    let out = input
        .trim()
        .to_lowercase()
        .replace(" ", "-")
        .replace("/", "-")
        .replace("\0", "-")
        .replace(".", "-")
        .replace("..", "-");

    out.trim_matches('-').to_string()
}
