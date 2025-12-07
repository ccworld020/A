use sea_orm::DatabaseConnection;
use sqlx::MySqlPool;
use crate::config::Config;
use crate::jwt::JwtService;
use crate::services::chunk_manager::ChunkManager;

#[derive(Clone)]
pub struct AppState {
    pub db: DatabaseConnection,
    pub sqlx_pool: MySqlPool,
    pub jwt_service: JwtService,
    pub config: Config,
    pub chunk_manager: ChunkManager,
}
