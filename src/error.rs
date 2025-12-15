use actix_web::{HttpResponse, ResponseError, http::StatusCode};
use serde_json::{json, Value};
use thiserror::Error;

pub type Result<T> = std::result::Result<T, AppError>;

// Error message constants
const DATABASE_OPERATION_FAILED: &str = "Database operation failed";
const INVALID_TOKEN: &str = "Invalid token";
const INTERNAL_SERVER_ERROR: &str = "Internal server error";
const FILE_OPERATION_ACCESS_DENIED: &str = "File operation access denied";
const FILE_OR_DIRECTORY_NOT_FOUND: &str = "File or directory not found";
const FILE_OPERATION_FAILED: &str = "File operation failed";
const INVALID_MULTIPART_DATA: &str = "Invalid multipart data";
const SERIALIZATION_FAILED: &str = "Serialization failed";
const ARCHIVE_CREATION_FAILED: &str = "Archive creation failed";

#[derive(Error, Debug)]
pub enum AppError {
    #[error("Database error: {0}")]
    Database(#[from] sea_orm::DbErr),

    #[error("Validation error: {0}")]
    Validation(String),

    #[error("Authentication error: {0}")]
    Auth(String),

    #[error("Authorization error: {0}")]
    Authorization(String),

    #[error("Not found: {0}")]
    NotFound(String),

    #[error("Internal server error: {0}")]
    Internal(String),

    #[error("JWT error: {0}")]
    Jwt(#[from] jsonwebtoken::errors::Error),

    #[error("Password error: {0}")]
    Password(String),

    #[error("Bad request: {0}")]
    BadRequest(String),

    #[error("Forbidden: {0}")]
    Forbidden(String),

    #[error("SQLx database error: {0}")]
    Sqlx(#[from] sqlx::Error),

    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),

    #[error("Multipart error: {0}")]
    Multipart(#[from] actix_multipart::MultipartError),

    #[error("Serialization error: {0}")]
    Serialization(#[from] serde_json::Error),

    #[error("ZIP archive error: {0}")]
    #[allow(dead_code)]
    Zip(String),
}

impl ResponseError for AppError {
    fn error_response(&self) -> HttpResponse {
        let (status, error_message) = match self {
            Self::Database(e) => {
                tracing::error!("Database error: {}", e);
                (StatusCode::INTERNAL_SERVER_ERROR, DATABASE_OPERATION_FAILED.to_string())
            }
            Self::Validation(msg) | Self::Password(msg) | Self::BadRequest(msg) => {
                (StatusCode::BAD_REQUEST, msg.clone())
            }
            Self::Auth(msg) => (StatusCode::UNAUTHORIZED, msg.clone()),
            Self::Jwt(e) => {
                tracing::warn!("JWT validation failed: {:?}", e.kind());
                (StatusCode::UNAUTHORIZED, INVALID_TOKEN.to_string())
            }
            Self::Authorization(msg) | Self::Forbidden(msg) => (StatusCode::FORBIDDEN, msg.clone()),
            Self::NotFound(msg) => (StatusCode::NOT_FOUND, msg.clone()),
            Self::Internal(msg) => {
                tracing::error!("Internal error: {}", msg);
                (StatusCode::INTERNAL_SERVER_ERROR, INTERNAL_SERVER_ERROR.to_string())
            }
            Self::Sqlx(e) => {
                tracing::error!("SQLx database error: {}", e);
                (StatusCode::INTERNAL_SERVER_ERROR, DATABASE_OPERATION_FAILED.to_string())
            }
            Self::Io(e) => {
                let error_kind = e.kind();

                // Log detailed error information for debugging
                tracing::error!("IO error (kind: {:?}): {}", error_kind, e);

                match error_kind {
                    std::io::ErrorKind::PermissionDenied => {
                        (StatusCode::INTERNAL_SERVER_ERROR, FILE_OPERATION_ACCESS_DENIED.to_string())
                    }
                    std::io::ErrorKind::NotFound => {
                        (StatusCode::NOT_FOUND, FILE_OR_DIRECTORY_NOT_FOUND.to_string())
                    }
                    _ => (StatusCode::INTERNAL_SERVER_ERROR, FILE_OPERATION_FAILED.to_string()),
                }
            }
            Self::Multipart(e) => {
                tracing::error!("Multipart error: {}", e);
                (StatusCode::BAD_REQUEST, INVALID_MULTIPART_DATA.to_string())
            }
            Self::Serialization(e) => {
                tracing::error!("Serialization error: {}", e);
                (StatusCode::INTERNAL_SERVER_ERROR, SERIALIZATION_FAILED.to_string())
            }
            Self::Zip(msg) => {
                tracing::error!("ZIP archive error: {}", msg);
                (StatusCode::INTERNAL_SERVER_ERROR, ARCHIVE_CREATION_FAILED.to_string())
            }
        };

        HttpResponse::build(status).json(json!({
            "code": status.as_u16(),
            "msg": error_message,
            "data": Value::Null
        }))
    }

    fn status_code(&self) -> StatusCode {
        match self {
            Self::Validation(_) | Self::Password(_) | Self::BadRequest(_) | Self::Multipart(_) => {
                StatusCode::BAD_REQUEST
            }
            Self::Auth(_) | Self::Jwt(_) => StatusCode::UNAUTHORIZED,
            Self::Authorization(_) | Self::Forbidden(_) => StatusCode::FORBIDDEN,
            Self::NotFound(_) => StatusCode::NOT_FOUND,
            Self::Database(_)
            | Self::Internal(_)
            | Self::Sqlx(_)
            | Self::Io(_)
            | Self::Serialization(_)
            | Self::Zip(_) => StatusCode::INTERNAL_SERVER_ERROR,
        }
    }
}
