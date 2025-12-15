use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::FromRow;

#[derive(Clone, Debug, PartialEq, FromRow, Serialize, Deserialize)]
pub struct Model {
    pub id: u64,
    /// 上传ID（UUID）
    pub upload_id: String,
    /// 分片索引
    pub chunk_index: u32,
    /// 分片UUID文件名
    pub uuid_filename: String,
    /// 分片文件完整路径
    pub file_path: String,
    /// 分片大小（字节）
    pub size: u64,
    /// 文件Blake3哈希值
    pub hash_blake3: String,
    /// 创建时间
    pub created_at: DateTime<Utc>,
}
