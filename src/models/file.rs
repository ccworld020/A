use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::FromRow;

// Note: PreviewStatus and FileStatus are stored as strings in database
// to maintain compatibility with SQLx. Valid values:
// PreviewStatus: "Pending", "Processing", "Completed", "Failed"
// FileStatus: "Uploading", "Processing", "Completed", "Failed", "Corrupted"

#[derive(Debug, Clone, Serialize, Deserialize, FromRow)]
pub struct File {
    pub id: u64,
    pub name: String,
    pub original_name: Option<String>,
    pub extension: Option<String>,
    pub size: u64,
    pub mime_type: Option<String>,
    pub hash_blake3: String,
    pub hash_md5: Option<String>,
    pub chunk_count: u32,
    pub chunk_size: u32,
    pub chunk_order: serde_json::Value,
    pub thumbnail_path: Option<String>,
    pub hls_path: Option<String>,
    pub hls_status: String,
    pub preview_status: String,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub duration: Option<u32>,
    pub pages: Option<u32>,
    pub encoding: Option<String>,
    pub compression: Option<String>,
    pub quality: Option<u32>,
    pub is_public: bool,
    pub share_token: Option<String>,
    pub share_expires: Option<DateTime<Utc>>,
    pub download_count: u64,
    pub view_count: u64,
    pub version: u32,
    pub parent_version_id: Option<u64>,
    pub status: String,
    pub deleted: u8,
    pub deleted_at: Option<DateTime<Utc>>,
    pub expires_at: Option<DateTime<Utc>>,
    pub folder_id: Option<u64>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub accessed_at: Option<DateTime<Utc>>,
    #[sqlx(json)]
    pub extra_info: Option<serde_json::Value>,
}

impl File {
    /// Compatibility with legacy code: get file data structure
    pub fn data(&self) -> FileData {
        FileData {
            storage: "chunked".to_string(),
            root: format!("chunks/{}", self.hash_blake3),
            blake3: self.hash_blake3.clone(),
            chunks: self.chunk_count,
            chunk_map: Vec::new(), // 动态生成分片映射
            complete_path: None, // 分片存储，无完整路径
            thumbnail_path: self.thumbnail_path.clone(),
            width: self.width,
            height: self.height,
            hls_path: self.hls_path.clone(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileData {
    pub storage: String,
    pub root: String,
    pub blake3: String,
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
