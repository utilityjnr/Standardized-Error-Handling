use axum::{http::StatusCode, response::{IntoResponse, Response}, Json};
use serde_json::json;
use thiserror::Error;

#[derive(Error, Debug)]
pub enum StellarInsightsError {
    #[error("Vault with ID {0} not found")]
    NotFound(i32),

    #[error("Unauthorized access to vault")]
    Unauthorized,

    #[error("Internal server error")]
    Internal(String),
}

impl IntoResponse for StellarInsightsError {
    fn into_response(self) -> Response {
        let (status, code, message) = match &self {
            Self::NotFound(id) => (
                StatusCode::NOT_FOUND,
                "VAULT_NOT_FOUND",
                format!("Vault with ID {id} not found"),
            ),
            Self::Unauthorized => (
                StatusCode::UNAUTHORIZED,
                "UNAUTHORIZED",
                self.to_string(),
            ),
            Self::Internal(_) => (
                StatusCode::INTERNAL_SERVER_ERROR,
                "INTERNAL_ERROR",
                self.to_string(),
            ),
        };

        (status, Json(json!({ "error": code, "message": message }))).into_response()
    }
}
