use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::FromRow;

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct File {
    pub id: u64,
    pub name: String,
    pub extension: Option<String>,
    pub size: u64,
    pub mime_type: Option<String>,
    #[sqlx(json)]
    pub data: FileData,
    pub hash_md5: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub deleted: u8,
    pub deleted_at: Option<DateTime<Utc>>,
    pub owner_id: u64,
    #[sqlx(json)]
    pub extra_info: Option<serde_json::Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileData {
    pub storage: String,
    pub root: String,
    pub md5: String,
    pub chunks: u32,
    pub chunk_map: Vec<ChunkInfo>,
    pub complete_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thumbnail_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hls_path: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChunkInfo {
    pub index: u32,
    pub uuid: String,
    pub size: u64,
}

