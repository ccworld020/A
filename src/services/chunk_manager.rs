use crate::error::AppError;
use dashmap::DashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::RwLock;
use tokio::time::interval;
use uuid::Uuid;

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct ChunkUploadState {
    pub file_name: String,
    pub file_size: u64,
    pub total_chunks: u32,
    pub hash_blake3: String,
    pub mime_type: String,
    pub owner_id: u64,
    pub extra_info: Option<serde_json::Value>,
    pub uploaded_chunks: Arc<RwLock<std::collections::BTreeSet<u32>>>,
    pub chunk_map: Arc<RwLock<Vec<ChunkMapEntry>>>,
}

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct ChunkMapEntry {
    pub index: u32,
    pub uuid: String,
    pub size: u64,
}

/// 高并发分片管理器
/// 使用 `DashMap` 实现线程安全的并发访问
/// 支持自动清理超时的上传任务，防止内存泄漏
#[derive(Clone)]
pub struct ChunkManager {
    uploads: Arc<DashMap<String, ChunkUploadState>>,
    /// 上传任务创建时间，用于清理超时任务
    upload_times: Arc<DashMap<String, Instant>>,
}

#[allow(dead_code)]
impl ChunkManager {
    pub fn new() -> Self {
        let manager = Self {
            uploads: Arc::new(DashMap::new()),
            upload_times: Arc::new(DashMap::new()),
        };

        // 启动后台清理任务，每5分钟清理一次超时的上传任务（超过1小时未完成）
        let uploads = manager.uploads.clone();
        let upload_times = manager.upload_times.clone();
        tokio::spawn(async move {
            let mut interval = interval(Duration::from_secs(300)); // 每5分钟检查一次
            loop {
                interval.tick().await;
                let now = Instant::now();
                let timeout = Duration::from_secs(3600); // 1小时超时

                // 收集需要清理的上传ID
                let mut timeout_upload_ids = Vec::new();
                upload_times.retain(|upload_id, created_at| {
                    if now.duration_since(*created_at) > timeout {
                        tracing::warn!("Found timeout upload task: {}", upload_id);
                        timeout_upload_ids.push(upload_id.clone());
                        false
                    } else {
                        true
                    }
                });

                // 清理超时的上传任务
                for upload_id in timeout_upload_ids {
                    uploads.remove(&upload_id);
                    // 注意：实际的文件清理将在FileService中进行
                    tracing::info!("Removed timeout upload task from memory: {}", upload_id);
                }
            }
        });

        manager
    }

    /// 初始化上传
    #[allow(clippy::too_many_arguments)]
    pub fn init_upload(
        &self,
        upload_id: String,
        file_name: String,
        file_size: u64,
        total_chunks: u32,
        hash_blake3: String,
        mime_type: String,
        owner_id: u64,
        extra_info: Option<serde_json::Value>,
    ) {
        let state = ChunkUploadState {
            file_name,
            file_size,
            total_chunks,
            hash_blake3,
            mime_type,
            owner_id,
            extra_info,
            uploaded_chunks: Arc::new(RwLock::new(std::collections::BTreeSet::new())),
            chunk_map: Arc::new(RwLock::new(Vec::new())),
        };
        self.uploads.insert(upload_id.clone(), state);
        // 记录创建时间，用于超时清理
        self.upload_times.insert(upload_id, Instant::now());
    }

    /// 记录已上传的分片
    pub async fn record_chunk(
        &self,
        upload_id: &str,
        chunk_index: u32,
        uuid_filename: String,
        size: u64,
    ) -> Result<(), AppError> {
        let state = self
            .uploads
            .get(upload_id)
            .ok_or_else(|| AppError::NotFound("Upload not found".to_string()))?;

        // 记录已上传的分片索引
        state.uploaded_chunks.write().await.insert(chunk_index);

        // 添加到 chunk_map
        let entry = ChunkMapEntry {
            index: chunk_index,
            uuid: uuid_filename,
            size,
        };
        state.chunk_map.write().await.push(entry);

        Ok(())
    }

    /// 获取上传状态
    pub fn get_upload_state(&self, upload_id: &str) -> Option<ChunkUploadState> {
        self.uploads
            .get(upload_id)
            .map(|entry| entry.value().clone())
    }

    /// 获取已上传的分片索引列表
    pub async fn get_uploaded_chunks(&self, upload_id: &str) -> Result<Vec<u32>, AppError> {
        let state = self
            .uploads
            .get(upload_id)
            .ok_or_else(|| AppError::NotFound("Upload not found".to_string()))?;
        let chunks = state.uploaded_chunks.read().await;
        Ok(chunks.iter().copied().collect())
    }

    /// 获取排序后的 `chunk_map`
    pub async fn get_sorted_chunk_map(
        &self,
        upload_id: &str,
    ) -> Result<Vec<ChunkMapEntry>, AppError> {
        let state = self
            .uploads
            .get(upload_id)
            .ok_or_else(|| AppError::NotFound("Upload not found".to_string()))?;
        let mut chunk_map = state.chunk_map.read().await.clone();
        chunk_map.sort_by_key(|entry| entry.index);
        Ok(chunk_map)
    }

    /// 检查是否所有分片都已上传
    pub async fn is_complete(&self, upload_id: &str) -> Result<bool, AppError> {
        let state = self
            .uploads
            .get(upload_id)
            .ok_or_else(|| AppError::NotFound("Upload not found".to_string()))?;

        let uploaded_len = state.uploaded_chunks.read().await.len();
        #[allow(clippy::cast_possible_truncation)]
        let uploaded = uploaded_len as u32;
        Ok(uploaded == state.total_chunks)
    }

    /// 删除上传状态
    pub fn remove_upload(&self, upload_id: &str) {
        self.uploads.remove(upload_id);
        self.upload_times.remove(upload_id);
    }

    /// 获取超时的上传ID列表（用于外部清理）
    pub fn get_timeout_upload_ids(&self, timeout_duration: Duration) -> Vec<String> {
        let now = Instant::now();
        let mut timeout_ids = Vec::new();

        self.upload_times.iter().for_each(|entry| {
            let (upload_id, created_at) = entry.pair();
            if now.duration_since(*created_at) > timeout_duration {
                timeout_ids.push(upload_id.clone());
            }
        });

        timeout_ids
    }

    /// 获取上传状态（用于外部访问）
    pub fn get_upload(&self, upload_id: &str) -> Option<dashmap::mapref::one::Ref<'_, String, ChunkUploadState>> {
        self.uploads.get(upload_id)
    }

    /// 插入上传状态（用于外部访问）
    pub fn insert_upload(&self, upload_id: String, state: ChunkUploadState) {
        self.uploads.insert(upload_id, state);
    }

    /// 生成新的 `upload_id`
    pub fn generate_upload_id() -> String {
        Uuid::new_v4().to_string()
    }
}

impl Default for ChunkManager {
    fn default() -> Self {
        Self::new()
    }
}
