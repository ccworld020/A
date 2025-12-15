pub mod acl;
pub mod admin;
pub mod audit;
pub mod auth;
pub mod category_tag;
pub mod cleanup;
pub mod file;
pub mod folder;
pub mod stats;
pub mod user;
pub mod version;

/// Common handler utilities
pub mod common {
    use crate::{
        error::Result, middleware::auth::get_authenticated_user, services::FileService,
        state::AppState,
    };
    use actix_web::{HttpRequest, web};

    /// Get authenticated user ID from request
    pub fn get_user_id(req: &HttpRequest) -> Result<u64> {
        Ok(get_authenticated_user(req)?.0.id)
    }

    /// Create a FileService instance with common configuration
    pub fn create_file_service(state: &web::Data<AppState>) -> FileService {
        FileService::new(
            state.db.clone(),
            state.sqlx_pool.clone(),
            state.chunk_manager.clone(),
            state.config.thumbnail_encryption_key().to_string(),
        )
    }
}
