use axum::{Json, http::StatusCode, response::IntoResponse, response::Response};
use lima_domain::disk::DiskFull;
use serde::Serialize;
use utoipa::ToSchema;

#[derive(Debug, Serialize, ToSchema)]
pub struct ApiErrorBody {
    pub error: ApiError,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct ApiError {
    pub code: String,
    pub message: String,
    pub details: Option<serde_json::Value>,
    pub request_id: Option<String>,
}

#[derive(Debug)]
pub struct ApiErrorResponse {
    pub status: StatusCode,
    pub code: &'static str,
    pub message: &'static str,
    pub details: Option<serde_json::Value>,
}

impl ApiErrorResponse {
    pub fn new(status: StatusCode, code: &'static str, message: &'static str) -> Self {
        Self {
            status,
            code,
            message,
            details: None,
        }
    }

    pub fn with_cause(self, cause: &str) -> Self {
        let details = serde_json::json!({ "cause": cause });
        self.with_details(details)
    }

    pub fn with_details(mut self, details: serde_json::Value) -> Self {
        self.details = Some(details);
        self
    }
}

pub const DISK_FULL_MESSAGE: &str =
    "Not enough disk space on the server. Ask an admin to free some space.";

/// A write that would leave too little space free on its disk.
impl From<DiskFull> for ApiErrorResponse {
    fn from(e: DiskFull) -> Self {
        tracing::warn!("Refused a write: {e}. LIMA_MIN_FREE_BYTES sets how much is kept free");
        Self::new(
            StatusCode::INSUFFICIENT_STORAGE,
            "insufficient_storage",
            DISK_FULL_MESSAGE,
        )
        .with_details(serde_json::json!({
            "needed_bytes": e.needed,
            "available_bytes": e.available,
        }))
    }
}

impl ApiErrorResponse {
    /// `e` as a 507 when the disk is full or a `DiskGuard` refused the write, else `None`.
    pub fn disk_full(e: &std::io::Error) -> Option<Self> {
        if e.kind() != std::io::ErrorKind::StorageFull {
            return None;
        }
        let refused = e.get_ref().and_then(|e| e.downcast_ref::<DiskFull>());
        Some(match refused {
            Some(refused) => (*refused).into(),
            None => Self::new(
                StatusCode::INSUFFICIENT_STORAGE,
                "insufficient_storage",
                DISK_FULL_MESSAGE,
            ),
        })
    }
}

impl IntoResponse for ApiErrorResponse {
    fn into_response(self) -> Response {
        let body = ApiErrorBody {
            error: ApiError {
                code: self.code.to_string(),
                message: self.message.to_string(),
                details: self.details,
                request_id: None,
            },
        };

        (self.status, Json(body)).into_response()
    }
}
