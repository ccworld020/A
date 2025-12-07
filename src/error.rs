use actix_web::{http::StatusCode, HttpResponse, ResponseError};
use serde_json::json;
use thiserror::Error;

pub type Result<T> = std::result::Result<T, AppError>;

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
}

impl ResponseError for AppError {
    fn error_response(&self) -> HttpResponse {
        let (status, error_message) = match self {
            Self::Database(e) => {
                tracing::error!("Database error: {}", e);
                (StatusCode::INTERNAL_SERVER_ERROR, "Database operation failed".to_string())
            }
            Self::Validation(msg) | Self::Password(msg) | Self::BadRequest(msg) => {
                (StatusCode::BAD_REQUEST, msg.clone())
            }
            Self::Auth(msg) => (StatusCode::UNAUTHORIZED, msg.clone()),
            Self::Jwt(e) => {
                tracing::error!("JWT error: {}", e);
                (StatusCode::UNAUTHORIZED, "Invalid token".to_string())
            }
            Self::Authorization(msg) | Self::Forbidden(msg) => {
                (StatusCode::FORBIDDEN, msg.clone())
            }
            Self::NotFound(msg) => (StatusCode::NOT_FOUND, msg.clone()),
            Self::Internal(msg) => {
                tracing::error!("Internal error: {}", msg);
                (StatusCode::INTERNAL_SERVER_ERROR, "Internal server error".to_string())
            }
            Self::Sqlx(e) => {
                tracing::error!("SQLx database error: {}", e);
                (StatusCode::INTERNAL_SERVER_ERROR, "Database operation failed".to_string())
            }
            Self::Io(e) => {
                let os_error = e.raw_os_error().unwrap_or(-1);
                let error_kind = e.kind();
                
                // 如果是权限错误，提供更明确的错误信息
                if error_kind == std::io::ErrorKind::PermissionDenied {
                    tracing::error!("IO permission error (OS error {}): {}", os_error, e);
                    (StatusCode::INTERNAL_SERVER_ERROR, format!(
                        "文件操作权限不足 (错误代码: {})。请检查：1) 程序是否有写入权限 2) 目录是否被占用 3) 是否需要管理员权限",
                        os_error
                    ))
                } else {
                    tracing::error!("IO error (OS error {}): {}", os_error, e);
                    (StatusCode::INTERNAL_SERVER_ERROR, format!("IO操作失败: {}", e))
                }
            }
            Self::Multipart(e) => {
                tracing::error!("Multipart error: {}", e);
                (StatusCode::BAD_REQUEST, "Invalid multipart data".to_string())
            }
            Self::Serialization(e) => {
                tracing::error!("Serialization error: {}", e);
                (StatusCode::INTERNAL_SERVER_ERROR, "Serialization failed".to_string())
            }
        };

        HttpResponse::build(status).json(json!({
            "code": status.as_u16(),
            "msg": error_message,
            "data": serde_json::Value::Null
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
            | Self::Serialization(_) => StatusCode::INTERNAL_SERVER_ERROR,
        }
    }
}

