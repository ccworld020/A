use crate::models::file::File as FileModel;
use sea_orm::{prelude::*, DatabaseConnection, Set, QuerySelect};
use serde::{Deserialize, Serialize};
use serde_json;
use chrono;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CleanupResult {
    pub deleted_files: u32,
    pub deleted_dirs: u32,
    pub total_size_cleaned: u64,
    pub errors: Vec<String>,
}

#[derive(Clone)]
#[allow(dead_code)]
pub struct FileService {
    pub pool: DatabaseConnection,
    pub sqlx_pool: sqlx::MySqlPool,
    pub chunk_manager: crate::services::chunk_manager::ChunkManager,
    pub thumbnail_encryption_key: String,
}

impl FileService {
    pub fn new(
        pool: DatabaseConnection,
        sqlx_pool: sqlx::MySqlPool,
        chunk_manager: crate::services::chunk_manager::ChunkManager,
        thumbnail_encryption_key: String,
    ) -> Self {
        Self {
            pool,
            sqlx_pool,
            chunk_manager,
            thumbnail_encryption_key,
        }
    }

    /// Query user file list
    pub async fn list_files(
        &self,
        user_id: Option<u64>,
        search: Option<String>,
        tag_id: Option<u64>,
        category_id: Option<u64>,
        page: u32,
        page_size: u32,
    ) -> Result<(Vec<FileModel>, u64), AppError> {
        use crate::models::file_user::{Entity as FileUserEntity, Column as FileUserColumn};

        let offset = (page - 1) * page_size;

        if let Some(uid) = user_id {
            tracing::debug!(
                "查询用户文件列表，user_id: {}, search: {:?}, tag_id: {:?}, category_id: {:?}",
                uid,
                search,
                tag_id,
                category_id
            );
        }

        let Some(uid) = user_id else {
            return Err(AppError::Validation("user_id is required".to_string()));
        };

        // Get list of file IDs user has access to (non-deleted files)
        let file_ids: Vec<u64> = FileUserEntity::find()
            .filter(FileUserColumn::UserId.eq(uid))
            .filter(FileUserColumn::IsDeleted.eq(0)) // Only show non-deleted files
            .select_only()
            .column(FileUserColumn::FileId)
            .into_tuple::<u64>()
            .all(&self.pool)
                .await?;

        if file_ids.is_empty() {
            return Ok((vec![], 0));
        }

        // Build file query
        let ids_str = file_ids.iter().map(|id| id.to_string()).collect::<Vec<_>>().join(",");
        let mut query_str = format!("SELECT * FROM file WHERE global_status = 'active' AND id IN ({})", ids_str);
        let mut count_query_str = format!("SELECT COUNT(*) FROM file WHERE global_status = 'active' AND id IN ({})", ids_str);

        // 应用搜索过滤
        if let Some(ref _s) = search {
            let search_condition = " AND name LIKE ?";
            query_str.push_str(search_condition);
            count_query_str.push_str(search_condition);
        }

        query_str.push_str(" ORDER BY created_at DESC LIMIT ? OFFSET ?");

        // 获取总数
        let total: i64 = if let Some(ref s) = search {
            sqlx::query_scalar(&count_query_str)
                .bind(format!("%{}%", s))
                .fetch_one(&self.sqlx_pool)
                .await?
                } else {
            sqlx::query_scalar(&count_query_str)
                .fetch_one(&self.sqlx_pool)
                .await?
        };

        let total = total as u64;

        // 获取分页结果
        let files = if let Some(ref s) = search {
            sqlx::query_as::<_, FileModel>(&query_str)
                .bind(format!("%{}%", s))
                .bind(page_size as i64)
                .bind(offset as i64)
                .fetch_all(&self.sqlx_pool)
                .await?
                } else {
            sqlx::query_as::<_, FileModel>(&query_str)
                .bind(page_size as i64)
                .bind(offset as i64)
                .fetch_all(&self.sqlx_pool)
                .await?
        };

        Ok((files, total))
    }

    /// 查询用户回收站文件列表
    pub async fn list_user_recycle_bin_files(
        &self,
        user_id: u64,
        _search: Option<String>,
        _tag_id: Option<u64>,
        _category_id: Option<u64>,
        page: u32,
        page_size: u32,
    ) -> Result<(Vec<FileModel>, u64), AppError> {
        use crate::models::file_user::{Entity as FileUserEntity, Column};

        let offset = (page - 1) * page_size;

        // 获取回收站文件ID列表
        let recycle_file_ids = FileUserEntity::find()
            .filter(Column::UserId.eq(user_id))
            .filter(Column::IsDeleted.eq(1))  // 回收站状态
            .select_only()
            .column(Column::FileId)
            .into_tuple::<u64>()
            .all(&self.pool)
                .await?;

        if recycle_file_ids.is_empty() {
            return Ok((vec![], 0));
        }

        let total = recycle_file_ids.len() as u64;
        let file_ids: Vec<u64> = recycle_file_ids.into_iter().skip(offset as usize).take(page_size as usize).collect();

        // 构建IN查询
        let placeholders = file_ids.iter().map(|_| "?").collect::<Vec<_>>().join(",");
        let query_str = format!("SELECT * FROM file WHERE id IN ({}) AND global_status = 'active' ORDER BY id", placeholders);

        let mut query = sqlx::query_as::<_, FileModel>(&query_str);
        for id in &file_ids {
            query = query.bind(id);
        }

        let files = query.fetch_all(&self.sqlx_pool).await?;

        Ok((files, total))
    }

    /// 从回收站恢复文件
    pub async fn restore_file_from_recycle_bin(&self, file_id: u64, user_id: u64) -> Result<(), AppError> {
        use crate::models::file_user::{ActiveModel as FileUserActiveModel, Entity as FileUserEntity, Column};

        // 1. 查找回收站中的文件关系
        let file_user = FileUserEntity::find()
            .filter(Column::FileId.eq(file_id))
            .filter(Column::UserId.eq(user_id))
            .filter(Column::IsDeleted.eq(1))  // 只能恢复回收站中的文件
            .one(&self.pool)
        .await?
            .ok_or_else(|| AppError::NotFound("File not in recycle bin".to_string()))?;

        // 2. 恢复文件访问
        let mut file_user_active: FileUserActiveModel = file_user.into();
        file_user_active.is_deleted = Set(0);  // 恢复正常访问
        file_user_active.deleted_at = Set(None);
        file_user_active.deleted_reason = Set(None);
        file_user_active.permanently_deleted_at = Set(None);
        FileUserEntity::update(file_user_active).exec(&self.pool).await?;

        Ok(())
    }

    /// 从回收站永久删除文件 (第二层删除)
    pub async fn permanently_delete_from_user_recycle_bin(
        &self,
        file_id: u64,
        user_id: u64,
    ) -> Result<(), AppError> {
        use crate::models::file_user::{ActiveModel as FileUserActiveModel, Entity as FileUserEntity, Column};

        // 1. 查找回收站中的文件关系
        let file_user = FileUserEntity::find()
            .filter(Column::FileId.eq(file_id))
            .filter(Column::UserId.eq(user_id))
            .filter(Column::IsDeleted.eq(1))  // 只能永久删除回收站中的文件
            .one(&self.pool)
        .await?
            .ok_or_else(|| AppError::NotFound("File not in recycle bin".to_string()))?;

        // 2. 更新为永久删除状态
        let mut file_user_active: FileUserActiveModel = file_user.into();
        file_user_active.is_deleted = Set(2);  // 2 = 永久删除
        file_user_active.permanently_deleted_at = Set(Some(chrono::Utc::now()));
        FileUserEntity::update(file_user_active).exec(&self.pool).await?;

        // 3. 检查是否所有用户都永久删除了文件
        let total_users = FileUserEntity::find()
            .filter(Column::FileId.eq(file_id))
            .count(&self.pool)
                .await?;

        let permanently_deleted_users = FileUserEntity::find()
            .filter(Column::FileId.eq(file_id))
            .filter(Column::IsDeleted.eq(2))
            .count(&self.pool)
        .await?;

        // 4. 记录操作日志
        self.log_operation(
            file_id,
            "permanent_delete_from_recycle_bin",
            Some(user_id),
            None,
            Some(serde_json::json!({"level": 2})),
            None,
        )
        .await?;

        if permanently_deleted_users >= total_users {
            // 所有用户都永久删除了，执行全局删除
            self.globally_delete_file(file_id).await?;
        }

        Ok(())
    }

    /// 全局删除文件 (第三层删除)
    pub async fn globally_delete_file(&self, file_id: u64) -> Result<(), AppError> {
        use crate::models::file_user::Entity as FileUserEntity;
        use std::path::Path;

        // 1. 查询文件信息以获取存储路径
        let file: FileModel = sqlx::query_as("SELECT * FROM file WHERE id = ? AND global_status != 'deleted'")
            .bind(file_id)
            .fetch_one(&self.sqlx_pool)
            .await?;

        // 2. 删除分片文件
        let chunk_dir = format!("chunks/{}", file.hash_blake3);
        let chunk_path = Path::new(&chunk_dir);
        if chunk_path.exists() && chunk_path.is_dir() {
            std::fs::remove_dir_all(chunk_path)?;
        }

        // 3. 删除缩略图文件
        if let Some(thumbnail_path) = file.thumbnail_path {
            let thumb_path = Path::new(&thumbnail_path);
            if thumb_path.exists() {
                std::fs::remove_file(thumb_path)?;
            }
        }

        // 4. 更新文件全局状态为已删除
        sqlx::query("UPDATE file SET global_status = 'deleted' WHERE id = ?")
            .bind(file_id)
            .execute(&self.sqlx_pool)
            .await?;

        // 5. 删除所有用户文件关系
        FileUserEntity::delete_many()
            .filter(crate::models::file_user::Column::FileId.eq(file_id))
            .exec(&self.pool)
            .await?;

        // 4. 清理其他关联数据
        self.cleanup_file_relations(file_id).await?;

        // 5. 记录系统操作日志
        self.log_operation(
            file_id,
            "global_file_deletion",
            None,
            None,
            Some(serde_json::json!({"level": 3})),
            None,
        )
        .await?;

        Ok(())
    }

    /// 第一层删除：用户删除文件到回收站
    pub async fn delete_file(&self, file_id: u64, user_id: u64) -> Result<(), AppError> {
        self.user_delete_file_to_recycle_bin(file_id, user_id, None).await
    }

    /// 用户删除文件到回收站 (第一层删除)
    pub async fn user_delete_file_to_recycle_bin(
        &self,
        file_id: u64,
        user_id: u64,
        reason: Option<String>,
    ) -> Result<(), AppError> {
        use crate::models::file_user::{ActiveModel as FileUserActiveModel, Entity as FileUserEntity, Column};

        // 1. 检查用户对文件的访问权限
        let file_user = FileUserEntity::find()
            .filter(Column::FileId.eq(file_id))
            .filter(Column::UserId.eq(user_id))
            .filter(Column::IsDeleted.eq(0))  // 只能删除未删除的文件
            .one(&self.pool)
            .await?
            .ok_or_else(|| AppError::NotFound("File not found or no access".to_string()))?;

        // 2. 检查文件是否还存在
        let file_exists: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM file WHERE id = ? AND global_status != 'deleted'")
            .bind(file_id)
            .fetch_one(&self.sqlx_pool)
            .await?;
        let file_exists = file_exists > 0;

        if !file_exists {
            return Err(AppError::NotFound("File not found".to_string()));
        }

        // 3. 更新用户文件关系为回收站状态
        let mut file_user_active: FileUserActiveModel = file_user.into();
        file_user_active.is_deleted = Set(1);  // 1 = 回收站
        file_user_active.deleted_at = Set(Some(chrono::Utc::now()));
        file_user_active.deleted_reason = Set(reason);
        FileUserEntity::update(file_user_active).exec(&self.pool).await?;

        // 4. 记录操作日志
        self.log_operation(
            file_id,
            "delete_to_recycle_bin",
            Some(user_id),
            None,
            Some(serde_json::json!({"level": 1})),
            None,
        )
        .await?;

        Ok(())
    }

    /// 清理文件关联数据
    async fn cleanup_file_relations(&self, _file_id: u64) -> Result<(), AppError> {
        // 这里应该清理标签、分类等关联数据
        // 暂时留空，后续完善
        Ok(())
    }

    /// 清理孤立文件（没有数据库记录的物理文件）
    pub async fn cleanup_orphaned_files(&self) -> Result<CleanupResult, AppError> {
        // 暂时返回空的清理结果
        // 这个方法需要根据实际需求实现
        Ok(CleanupResult {
            deleted_files: 0,
            deleted_dirs: 0,
            total_size_cleaned: 0,
            errors: Vec::new(),
        })
    }

    /// 计算目录大小
    pub async fn calculate_dir_size(_dir_path: &std::path::Path) -> Result<u64, std::io::Error> {
        // 暂时返回0
        // 这个方法需要根据实际需求实现
        Ok(0)
    }

    /// 执行超时上传任务清理
    #[allow(dead_code)]
    pub async fn perform_timeout_cleanup(&self) -> Result<(), AppError> {
        use std::time::Duration;

        // 清理超时的分片上传（超过1小时）
        let timeout_duration = Duration::from_secs(3600); // 1小时

        // 计算超时时间点
        let timeout_point = chrono::Utc::now() - chrono::Duration::from_std(timeout_duration)
            .map_err(|e| AppError::Internal(format!("Time conversion error: {}", e)))?;

        // 获取所有超时的分片记录
        let timeout_chunks: Vec<(String, u32, String, String)> = sqlx::query_as(
            "SELECT upload_id, chunk_index, uuid_filename, file_path FROM file_chunk_temp WHERE created_at < ?"
        )
        .bind(timeout_point)
        .fetch_all(&self.sqlx_pool)
        .await?;

        let mut cleaned_chunks = 0;
        let mut cleaned_uploads = std::collections::HashSet::new();

        for (upload_id, chunk_index, uuid_filename, file_path) in timeout_chunks {
            cleaned_uploads.insert(upload_id.clone());

            // 删除分片文件
            if let Err(e) = tokio::fs::remove_file(&file_path).await {
                tracing::warn!("Failed to remove timeout chunk file {}: {}", file_path, e);
            } else {
                cleaned_chunks += 1;
            }

            // 删除数据库记录
            if let Err(e) = sqlx::query(
                "DELETE FROM file_chunk_temp WHERE upload_id = ? AND chunk_index = ?"
            )
            .bind(&upload_id)
            .bind(chunk_index)
            .execute(&self.sqlx_pool)
            .await {
                tracing::error!("Failed to delete timeout chunk record: {}", e);
            }

            tracing::debug!("Cleaned timeout chunk: upload_id={}, chunk_index={}, file={}",
                          upload_id, chunk_index, uuid_filename);
        }

        // 清理空的上传目录
        let upload_count = cleaned_uploads.len();
        for upload_id in cleaned_uploads {
            let upload_dir = format!("chunks/{}", upload_id);
            if let Ok(metadata) = tokio::fs::metadata(&upload_dir).await {
                if metadata.is_dir() {
                    // 检查目录是否为空
                    if let Ok(mut entries) = tokio::fs::read_dir(&upload_dir).await {
                        let is_empty = entries.next_entry().await.ok().flatten().is_none();
                        if is_empty {
                            if let Err(e) = tokio::fs::remove_dir(&upload_dir).await {
                                tracing::warn!("Failed to remove empty upload directory {}: {}", upload_dir, e);
                            }
                        }
                    }
                }
            }
        }

        if cleaned_chunks > 0 {
            tracing::info!("Timeout cleanup completed: removed {} chunks from {} uploads",
                          cleaned_chunks, upload_count);
        }

        Ok(())
    }

    /// 初始化分片上传
    #[allow(clippy::too_many_arguments)]
    pub async fn init_chunk_upload(
        &self,
        name: String,
        size: u64,
        hash_blake3: String,
        mime_type: String,
        user_id: u64,
        extra_info: Option<serde_json::Value>,
    ) -> Result<String, AppError> {
        use crate::utils::file_utils::CHUNK_SIZE;
        use std::sync::Arc;
        use tokio::sync::RwLock;

        // 1. 验证文件大小
        if size == 0 {
            return Err(AppError::BadRequest("File size cannot be zero".to_string()));
        }

        // 2. 计算分片数量
        let total_chunks = size.div_ceil(CHUNK_SIZE) as u32;

        // 3. 生成上传ID
        let upload_id = uuid::Uuid::new_v4().to_string();

        // 4. 检查是否已存在相同的Blake3哈希（秒传）
        let existing_file: Option<FileModel> = sqlx::query_as(
            "SELECT * FROM file WHERE hash_blake3 = ? AND global_status = 'active'"
        )
        .bind(&hash_blake3)
        .fetch_optional(&self.sqlx_pool)
        .await?;

        if let Some(file) = existing_file {
            // 检查用户是否可以访问此文件
            let has_access = self.check_file_access(file.id, user_id).await?;
            if has_access {
                // 返回秒传结果，包含文件信息
                return Ok(serde_json::json!({
                    "upload_id": upload_id,
                    "second_transmission": true,
                    "file_id": file.id,
                    "file_name": file.original_name,
                    "file_size": file.size,
                    "mime_type": file.mime_type
                }).to_string());
            }
        }

        // 5. 初始化chunk_manager中的上传状态
        let chunk_map = Arc::new(RwLock::new(Vec::new()));
        let uploaded_chunks = Arc::new(RwLock::new(std::collections::BTreeSet::new()));

        let upload_state = crate::services::chunk_manager::ChunkUploadState {
            file_name: name,
            file_size: size,
            total_chunks,
            hash_blake3: hash_blake3.clone(),
            mime_type,
            owner_id: user_id,
            extra_info,
            uploaded_chunks,
            chunk_map,
        };

        self.chunk_manager.insert_upload(upload_id.clone(), upload_state);

        // 6. 记录操作日志
        self.log_operation(
            0, // 新文件，还没有ID
            "init_chunk_upload",
            Some(user_id),
            None,
            Some(serde_json::json!({
                "upload_id": &upload_id,
                "file_size": size,
                "total_chunks": total_chunks,
                "hash_blake3": hash_blake3
            })),
            None,
        )
        .await?;

        // 7. 返回上传ID
        Ok(serde_json::json!({
            "upload_id": upload_id,
            "second_transmission": false,
            "total_chunks": total_chunks,
            "chunk_size": CHUNK_SIZE
        }).to_string())
    }

    /// 上传分片
    pub async fn upload_chunk(
        &self,
        upload_id: String,
        chunk_index: u32,
        chunk_data: Vec<u8>,
        user_id: u64,
    ) -> Result<(), AppError> {
        use crate::models::file_chunk_temp::Model as FileChunkTempModel;

        // 1. 获取上传状态
        let upload_state = self.chunk_manager.get_upload(&upload_id)
            .ok_or_else(|| AppError::NotFound("Upload not found".to_string()))?;

        // 2. 验证用户权限
        if upload_state.owner_id != user_id {
            return Err(AppError::Forbidden("Access denied".to_string()));
        }

        // 3. 验证分片索引
        if chunk_index >= upload_state.total_chunks {
            return Err(AppError::BadRequest("Invalid chunk index".to_string()));
        }

        // 4. 检查分片是否已上传
        {
            let uploaded_chunks = upload_state.uploaded_chunks.read().await;
            if uploaded_chunks.contains(&chunk_index) {
                return Ok(()); // 分片已存在，直接返回成功
            }
        }

        // 5. 生成分片UUID文件名
        let chunk_uuid = uuid::Uuid::new_v4().to_string();
        let chunk_filename = format!("{}.chunk", chunk_uuid);

        // 6. 创建分片存储目录
        let chunk_dir = format!("chunks/{}", &upload_state.hash_blake3);
        let chunk_path = std::path::Path::new(&chunk_dir).join(&chunk_filename);

        // 7. 确保目录存在
        if let Some(parent) = chunk_path.parent() {
            tokio::fs::create_dir_all(parent).await
                .map_err(|e| AppError::Internal(format!("Failed to create chunk directory: {}", e)))?;
        }

        // 8. 保存分片数据
        tokio::fs::write(&chunk_path, &chunk_data).await
            .map_err(|e| AppError::Internal(format!("Failed to save chunk: {}", e)))?;

        // 9. 记录分片信息到数据库
        let chunk_record = FileChunkTempModel {
            id: 0, // 自动生成
            upload_id: upload_id.clone(),
            chunk_index,
            uuid_filename: chunk_filename.clone(),
            file_path: chunk_path.to_string_lossy().to_string(),
            size: chunk_data.len() as u64,
            hash_blake3: upload_state.hash_blake3.clone(),
            created_at: chrono::Utc::now(),
        };

        sqlx::query(
            "INSERT INTO file_chunk_temp (upload_id, chunk_index, uuid_filename, file_path, size, hash_blake3, created_at)
             VALUES (?, ?, ?, ?, ?, ?, ?)"
        )
        .bind(&chunk_record.upload_id)
        .bind(chunk_record.chunk_index)
        .bind(&chunk_record.uuid_filename)
        .bind(&chunk_record.file_path)
        .bind(chunk_record.size)
        .bind(&chunk_record.hash_blake3)
        .bind(chunk_record.created_at)
        .execute(&self.sqlx_pool)
        .await?;

        // 10. 更新内存状态
        {
            let mut uploaded_chunks = upload_state.uploaded_chunks.write().await;
            uploaded_chunks.insert(chunk_index);

            let mut chunk_map = upload_state.chunk_map.write().await;
            chunk_map.push(crate::services::chunk_manager::ChunkMapEntry {
                index: chunk_index,
                uuid: chunk_uuid,
                size: chunk_data.len() as u64,
            });
        }

        Ok(())
    }

    /// 完成上传
    pub async fn complete_upload(
        &self,
        upload_id: String,
        owner_id: u64,
        extra_info_override: Option<serde_json::Value>,
        generate_thumbnail: bool,
    ) -> Result<u64, AppError> {
        use std::collections::BTreeSet;

        // 1. 获取上传状态信息
        let upload_state = self.chunk_manager.get_upload_state(&upload_id)
            .ok_or_else(|| AppError::NotFound("Upload not found".to_string()))?;

        // 2. 验证上传是否完整
        let uploaded_chunks = self.chunk_manager.get_uploaded_chunks(&upload_id).await?;
        let expected_chunks: BTreeSet<u32> = (0..upload_state.total_chunks).collect();
        let uploaded_set: BTreeSet<u32> = uploaded_chunks.into_iter().collect();

        if uploaded_set != expected_chunks {
            return Err(AppError::Validation("Upload incomplete".to_string()));
        }

        // 3. 生成分片乱序映射（打乱分片顺序）
        use rand::seq::SliceRandom;
        use rand::thread_rng;

        let mut indices: Vec<u32> = (0..upload_state.total_chunks).collect();
        indices.shuffle(&mut thread_rng());

        // 创建分片顺序映射：逻辑索引 -> 存储索引
        let chunk_order: serde_json::Map<String, serde_json::Value> = indices
            .iter()
            .enumerate()
            .map(|(storage_idx, &logical_idx)| {
                (logical_idx.to_string(), serde_json::Value::Number(storage_idx.into()))
            })
            .collect();

        // 重新排列分片文件到乱序位置
        let chunk_base_dir = format!("chunks/{}", upload_state.hash_blake3);

        // 获取所有分片信息
        let chunk_records: Vec<(u32, String, String)> = sqlx::query_as(
            "SELECT chunk_index, uuid_filename, file_path FROM file_chunk_temp WHERE upload_id = ? ORDER BY chunk_index ASC"
        )
        .bind(&upload_id)
        .fetch_all(&self.sqlx_pool)
        .await?;

        // 为每个分片生成新的乱序文件名并移动文件
        for (logical_index, uuid_filename, old_path) in chunk_records {
            // 找到这个逻辑索引对应的存储位置
            let storage_index = indices.iter().position(|&idx| idx == logical_index)
                .ok_or_else(|| AppError::Internal("Chunk index mapping error".to_string()))?;

            // 生成新的文件名（包含乱序索引）
            let new_filename = format!("chunk_{}.{}", storage_index, uuid_filename.split('.').next_back().unwrap_or("chunk"));
            let new_path = std::path::Path::new(&chunk_base_dir).join(&new_filename);

            // 确保目录存在
            if let Some(parent) = new_path.parent() {
                tokio::fs::create_dir_all(parent).await
                    .map_err(|e| AppError::Internal(format!("Failed to create chunk directory: {}", e)))?;
            }

            // 移动/重命名文件
            tokio::fs::rename(&old_path, &new_path).await
                .map_err(|e| AppError::Internal(format!("Failed to move chunk {}: {}", logical_index, e)))?;

            // 更新数据库中的文件路径
            sqlx::query(
                "UPDATE file_chunk_temp SET file_path = ? WHERE upload_id = ? AND chunk_index = ?"
            )
            .bind(new_path.to_string_lossy().to_string())
            .bind(&upload_id)
            .bind(logical_index)
            .execute(&self.sqlx_pool)
            .await?;
        }

        // 4. 解析文件名获取扩展名
        let extension = std::path::Path::new(&upload_state.file_name)
            .extension()
            .and_then(|ext| ext.to_str())
            .map(|s| s.to_lowercase());

        // 4. 创建文件记录（分片存储模式）
        let file_result = sqlx::query(
            "INSERT INTO file (
                name, original_name, extension, size, mime_type, hash_blake3,
                chunk_count, chunk_size, chunk_order,
                preview_status, is_public, download_count, view_count, version, status,
                global_status, delete_count, created_at, updated_at, extra_info
            ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, 'pending', false, 0, 0, 1, 'completed', 'active', 0, NOW(), NOW(), ?)"
        )
        .bind(&upload_state.file_name)
        .bind(&upload_state.file_name)
        .bind(&extension)
        .bind(upload_state.file_size)
        .bind(&upload_state.mime_type)
        .bind(&upload_state.hash_blake3)
        .bind(upload_state.total_chunks)
        .bind(crate::utils::file_utils::CHUNK_SIZE)
        .bind(serde_json::Value::Object(chunk_order))
        .bind(extra_info_override.or(upload_state.extra_info))
        .execute(&self.sqlx_pool)
        .await?;

        let file_id = file_result.last_insert_id() as u64;

        // 5. 创建用户文件关系
        sqlx::query(
            "INSERT INTO file_user (file_id, user_id, user_role, added_by, added_at, is_deleted) VALUES (?, ?, 'owner', ?, NOW(), 0)"
        )
        .bind(file_id)
        .bind(owner_id)
        .bind(owner_id)
        .execute(&self.sqlx_pool)
        .await?;

        // 7. 异步生成缩略图（如果需要）
        if generate_thumbnail {
            // 这里可以启动后台任务生成缩略图
            // 暂时跳过
        }

        // 8. 记录操作日志
        self.log_operation(
            file_id,
            "upload",
            Some(owner_id),
            None,
            Some(serde_json::json!({
                "file_name": upload_state.file_name,
                "file_size": upload_state.file_size,
                "upload_id": upload_id
            })),
            None,
        )
        .await?;

        Ok(file_id)
    }

    /// 获取上传状态
    #[allow(dead_code)]
    pub async fn get_upload_status(&self, upload_id: &str) -> Result<Vec<u32>, AppError> {
        // 1. 获取上传状态
        let upload_state = self.chunk_manager.get_upload(upload_id)
            .ok_or_else(|| AppError::NotFound("Upload not found".to_string()))?;

        // 2. 获取已上传的分片列表
        let uploaded_chunks = upload_state.uploaded_chunks.read().await;
        let uploaded_list: Vec<u32> = uploaded_chunks.iter().cloned().collect();

        Ok(uploaded_list)
    }

    /// 获取完整的上传状态信息
    pub async fn get_upload_status_full(
        &self,
        upload_id: &str,
    ) -> Result<(Vec<u32>, u32, bool), AppError> {
        // 1. 获取上传状态
        let upload_state = self.chunk_manager.get_upload(upload_id)
            .ok_or_else(|| AppError::NotFound("Upload not found".to_string()))?;

        // 2. 获取已上传的分片列表
        let uploaded_chunks = upload_state.uploaded_chunks.read().await;
        let uploaded_list: Vec<u32> = uploaded_chunks.iter().cloned().collect();

        // 3. 计算上传进度
        let total_chunks = upload_state.total_chunks;
        let uploaded_count = uploaded_list.len() as u32;
        let is_complete = uploaded_count == total_chunks;

        Ok((uploaded_list, total_chunks, is_complete))
    }

    /// 下载文件（从分片动态合并）
    pub async fn download_file(&self, file_id: u64, user_id: u64) -> Result<std::path::PathBuf, AppError> {
        // 1. 检查用户对文件的访问权限
        self.check_file_access(file_id, user_id).await?;

        // 2. 获取文件信息
        let file: FileModel = sqlx::query_as("SELECT * FROM file WHERE id = ? AND global_status = 'active'")
            .bind(file_id)
            .fetch_one(&self.sqlx_pool)
            .await?;

        // 3. 获取分片信息
        let chunk_records: Vec<(u32, String)> = sqlx::query_as(
            "SELECT chunk_index, file_path FROM file_chunk_temp WHERE hash_blake3 = ? ORDER BY chunk_index ASC"
        )
        .bind(&file.hash_blake3)
        .fetch_all(&self.sqlx_pool)
        .await?;

        if chunk_records.is_empty() {
            return Err(AppError::NotFound("File chunks not found".to_string()));
        }

        // 4. 解析分片顺序映射
        let chunk_order_map: std::collections::HashMap<String, u32> = if let serde_json::Value::Object(map) = &file.chunk_order {
            map.iter()
                .filter_map(|(k, v)| {
                    if let serde_json::Value::Number(n) = v {
                        n.as_u64().map(|storage_idx| (k.clone(), storage_idx as u32))
                    } else {
                        None
                    }
                })
                .collect()
        } else {
            return Err(AppError::Internal("Invalid chunk order format".to_string()));
        };

        // 5. 创建临时合并文件
        let temp_dir = std::env::temp_dir();
        let temp_filename = format!("download_{}_{}", file_id, uuid::Uuid::new_v4().simple());
        let temp_path = temp_dir.join(&temp_filename);

        // 6. 按正确顺序合并分片
        let mut temp_file = tokio::fs::File::create(&temp_path).await
            .map_err(|e| AppError::Internal(format!("Failed to create temp file: {}", e)))?;

        use tokio::io::AsyncWriteExt;

        for logical_index in 0..file.chunk_count {
            // 从映射中找到对应的存储索引
            let storage_index = chunk_order_map.get(&logical_index.to_string())
                .ok_or_else(|| AppError::Internal(format!("Missing chunk mapping for index {}", logical_index)))?;

            // 找到对应的分片文件
            let chunk_path = chunk_records.iter()
                .find(|(idx, _)| *idx == *storage_index)
                .map(|(_, path)| path)
                .ok_or_else(|| AppError::Internal(format!("Chunk file not found for storage index {}", storage_index)))?;

            // 读取并写入分片数据
            let chunk_data = tokio::fs::read(chunk_path).await
                .map_err(|e| AppError::Internal(format!("Failed to read chunk {}: {}", logical_index, e)))?;

            temp_file.write_all(&chunk_data).await
                .map_err(|e| AppError::Internal(format!("Failed to write chunk {}: {}", logical_index, e)))?;
        }

        temp_file.flush().await
            .map_err(|_e| AppError::Internal("Failed to flush temp file".to_string()))?;

        // 7. 验证文件大小
        let metadata = tokio::fs::metadata(&temp_path).await
            .map_err(|e| AppError::Internal(format!("Failed to get temp file metadata: {}", e)))?;

        if metadata.len() != file.size {
            // 清理临时文件
            let _ = tokio::fs::remove_file(&temp_path).await;
            return Err(AppError::Validation(format!(
                "File size mismatch: expected {}, got {}",
                file.size, metadata.len()
            )));
        }

        // 8. 更新下载统计
        sqlx::query("UPDATE file SET download_count = download_count + 1 WHERE id = ?")
            .bind(file_id)
            .execute(&self.sqlx_pool)
            .await?;

        // 9. 记录操作日志
        self.log_operation(
            file_id,
            "download",
            Some(user_id),
            None,
            None,
            None,
        )
        .await?;

        Ok(temp_path)
    }

    /// 获取文件信息
    pub async fn get_file(&self, file_id: u64) -> Result<FileModel, AppError> {
        // 1. 查询文件基本信息
        let file: FileModel = sqlx::query_as("SELECT * FROM file WHERE id = ? AND global_status = 'active'")
            .bind(file_id)
            .fetch_one(&self.sqlx_pool)
            .await?;

        // 2. 检查文件是否有任何有效的用户关联（未删除的）
        let has_access: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM file_user WHERE file_id = ? AND is_deleted = 0")
            .bind(file_id)
            .fetch_one(&self.sqlx_pool)
            .await?;

        if has_access == 0 {
            return Err(AppError::NotFound("File not found".to_string()));
        }

        Ok(file)
    }

    /// 添加标签
    pub async fn add_tags(&self, file_id: u64, tag_ids: Vec<u64>, user_id: u64) -> Result<(), AppError> {
        if tag_ids.is_empty() {
            return Ok(());
        }

        // 1. 检查用户对文件的访问权限
        self.check_file_access(file_id, user_id).await?;

        // 2. 验证标签所有权（标签必须属于当前用户）
        for tag_id in &tag_ids {
            let tag_owner: Option<(u64,)> = sqlx::query_as(
                "SELECT owner_id FROM file_tag WHERE id = ?"
            )
            .bind(tag_id)
            .fetch_optional(&self.sqlx_pool)
            .await?;

            match tag_owner {
                Some((owner_id,)) if owner_id == user_id => continue,
                _ => return Err(AppError::Forbidden("Tag not found or access denied".to_string())),
            }
        }

        // 3. 批量插入标签关联（使用INSERT IGNORE避免重复）
        let mut query = String::from("INSERT IGNORE INTO file_tag_relation (file_id, tag_id, created_at) VALUES ");
        let mut params = Vec::new();
        let mut placeholders = Vec::new();

        for tag_id in &tag_ids {
            placeholders.push("(?, ?, NOW())".to_string());
            params.push(file_id as i64);
            params.push(*tag_id as i64);
        }

        query.push_str(&placeholders.join(", "));

        let mut sql_query = sqlx::query(&query);
        for param in params {
            sql_query = sql_query.bind(param);
        }

        sql_query.execute(&self.sqlx_pool).await?;

        // 4. 记录操作日志
        self.log_operation(
            file_id,
            "add_tags",
            Some(user_id),
            None,
            Some(serde_json::json!({"tag_ids": tag_ids})),
            None,
        )
        .await?;

        Ok(())
    }

    /// 添加分类
    pub async fn add_categories(&self, file_id: u64, category_ids: Vec<u64>, user_id: u64) -> Result<(), AppError> {
        if category_ids.is_empty() {
            return Ok(());
        }

        // 1. 检查用户对文件的访问权限
        self.check_file_access(file_id, user_id).await?;

        // 2. 验证分类所有权（分类必须属于当前用户）
        for category_id in &category_ids {
            let category_owner: Option<(u64,)> = sqlx::query_as(
                "SELECT owner_id FROM file_category WHERE id = ?"
            )
            .bind(category_id)
            .fetch_optional(&self.sqlx_pool)
            .await?;

            match category_owner {
                Some((owner_id,)) if owner_id == user_id => continue,
                _ => return Err(AppError::Forbidden("Category not found or access denied".to_string())),
            }
        }

        // 3. 批量插入分类关联（使用INSERT IGNORE避免重复）
        let mut query = String::from("INSERT IGNORE INTO file_category_relation (file_id, category_id, created_at) VALUES ");
        let mut params = Vec::new();
        let mut placeholders = Vec::new();

        for category_id in &category_ids {
            placeholders.push("(?, ?, NOW())".to_string());
            params.push(file_id as i64);
            params.push(*category_id as i64);
        }

        query.push_str(&placeholders.join(", "));

        let mut sql_query = sqlx::query(&query);
        for param in params {
            sql_query = sql_query.bind(param);
        }

        sql_query.execute(&self.sqlx_pool).await?;

        // 4. 记录操作日志
        self.log_operation(
            file_id,
            "add_categories",
            Some(user_id),
            None,
            Some(serde_json::json!({"category_ids": category_ids})),
            None,
        )
        .await?;

        Ok(())
    }

    /// 更新文件
    pub async fn update_file(&self, file_id: u64, user_id: u64, name: String, extra_info: Option<serde_json::Value>) -> Result<FileModel, AppError> {
        // 1. 检查用户对文件的访问权限
        self.check_file_access(file_id, user_id).await?;

        // 2. 更新文件信息
        sqlx::query("UPDATE file SET original_name = ?, extra_info = ? WHERE id = ?")
            .bind(&name)
            .bind(&extra_info)
            .bind(file_id)
            .execute(&self.sqlx_pool)
            .await?;

        // 3. 获取更新后的文件信息
        let updated_file: FileModel = sqlx::query_as("SELECT * FROM file WHERE id = ?")
            .bind(file_id)
            .fetch_one(&self.sqlx_pool)
            .await?;

        // 4. 记录操作日志
        self.log_operation(
            file_id,
            "update",
            Some(user_id),
            None,
            Some(serde_json::json!({
                "name": name,
                "extra_info": extra_info
            })),
            None,
        )
        .await?;

        Ok(updated_file)
    }

    /// 生成缩略图
    pub async fn generate_thumbnail(&self, file_id: u64, user_id: u64) -> Result<String, AppError> {
        // 1. 检查用户对文件的访问权限
        self.check_file_access(file_id, user_id).await?;

        // 2. 获取文件信息
        let file: FileModel = sqlx::query_as("SELECT * FROM file WHERE id = ? AND global_status = 'active'")
            .bind(file_id)
            .fetch_one(&self.sqlx_pool)
            .await?;

        // 3. 检查文件是否支持缩略图生成
        let is_image = file.mime_type.as_ref().map(|m| m.starts_with("image/")).unwrap_or(false);
        let is_video = file.mime_type.as_ref().map(|m| m.starts_with("video/")).unwrap_or(false);

        if !is_image && !is_video {
            return Err(AppError::BadRequest("File type does not support thumbnail generation".to_string()));
        }

        // 4. 检查缩略图是否已存在
        if file.thumbnail_path.is_some() {
            return Ok("Thumbnail already exists".to_string());
        }

        // 5. 从分片合并临时文件用于生成缩略图
        let temp_file_path = self.download_file(file.id, user_id).await?;
        let temp_path = std::path::Path::new(&temp_file_path);

        let (encrypted_thumbnail, thumbnail_uuid) = crate::utils::thumbnail::generate_and_encrypt_thumbnail(
            temp_path,
            file.mime_type.as_deref(),
            &self.thumbnail_encryption_key,
        )
        .await
        .map_err(|e| AppError::Internal(format!("Failed to generate thumbnail: {}", e)))?;

        // 6. 保存缩略图到文件系统
        let thumbnail_dir = crate::utils::thumbnail::generate_thumbnail_dir(&file.hash_blake3);
        let thumbnail_filename = format!("{}.thumb", thumbnail_uuid);
        let thumbnail_path = thumbnail_dir.join(&thumbnail_filename);

        // 确保目录存在
        if let Some(parent) = thumbnail_path.parent() {
            tokio::fs::create_dir_all(parent).await
                .map_err(|e| AppError::Internal(format!("Failed to create thumbnail directory: {}", e)))?;
        }

        tokio::fs::write(&thumbnail_path, &encrypted_thumbnail).await
            .map_err(|e| AppError::Internal(format!("Failed to save thumbnail: {}", e)))?;

        // 7. 更新数据库中的缩略图路径
        let thumbnail_path_str = thumbnail_path.to_string_lossy().to_string();
        sqlx::query("UPDATE file SET thumbnail_path = ? WHERE id = ?")
            .bind(&thumbnail_path_str)
            .bind(file_id)
            .execute(&self.sqlx_pool)
            .await?;

        // 8. 记录操作日志
        self.log_operation(
            file_id,
            "generate_thumbnail",
            Some(user_id),
            None,
            Some(serde_json::json!({"thumbnail_path": thumbnail_path_str})),
            None,
        )
        .await?;

        // 9. 清理临时文件
        if let Err(e) = tokio::fs::remove_file(&temp_file_path).await {
            tracing::warn!("Failed to cleanup temp file for thumbnail generation: {}", e);
        }

        Ok(thumbnail_uuid)
    }

    /// 获取缩略图
    pub async fn get_thumbnail(&self, file_id: u64, user_id: u64) -> Result<Vec<u8>, AppError> {
        // 1. 检查用户对文件的访问权限
        self.check_file_access(file_id, user_id).await?;

        // 2. 获取文件信息
        let file: FileModel = sqlx::query_as("SELECT * FROM file WHERE id = ? AND global_status = 'active'")
            .bind(file_id)
            .fetch_one(&self.sqlx_pool)
            .await?;

        // 3. 检查缩略图是否存在
        let thumbnail_path = file.thumbnail_path
            .ok_or_else(|| AppError::NotFound("Thumbnail not found".to_string()))?;

        // 4. 加载并解密缩略图
        let thumbnail_path = std::path::Path::new(&thumbnail_path);
        let decrypted_thumbnail = crate::utils::thumbnail::load_encrypted_thumbnail(thumbnail_path).await
            .map_err(|e| AppError::Internal(format!("Failed to load thumbnail: {}", e)))?;

        // 5. 记录操作日志（查看缩略图）
        self.log_operation(
            file_id,
            "view_thumbnail",
            Some(user_id),
            None,
            None,
            None,
        )
        .await?;

        Ok(decrypted_thumbnail)
    }

    /// 获取所有文件
    pub async fn get_all_files(&self, user_id: u64) -> Result<Vec<FileModel>, AppError> {
        // 1. 获取用户有权限访问的所有文件（通过file_user表关联）
        let files: Vec<FileModel> = sqlx::query_as(
            "SELECT f.* FROM file f
             INNER JOIN file_user fu ON f.id = fu.file_id
             WHERE fu.user_id = ? AND fu.is_deleted = 0 AND f.global_status = 'active'
             ORDER BY f.created_at DESC"
        )
        .bind(user_id)
        .fetch_all(&self.sqlx_pool)
        .await?;

        Ok(files)
    }

    /// 生成HLS
    pub async fn generate_hls(&self, file_id: u64, user_id: u64) -> Result<String, AppError> {
        // 1. 检查用户对文件的访问权限
        self.check_file_access(file_id, user_id).await?;

        // 2. 获取文件信息
        let file: FileModel = sqlx::query_as("SELECT * FROM file WHERE id = ? AND global_status = 'active'")
            .bind(file_id)
            .fetch_one(&self.sqlx_pool)
            .await?;

        // 3. 检查文件是否为视频
        let is_video = file.mime_type.as_ref().map(|m| m.starts_with("video/")).unwrap_or(false);
        if !is_video {
            return Err(AppError::BadRequest("File is not a video".to_string()));
        }

        // 4. 检查HLS是否已存在
        if file.hls_path.is_some() && file.hls_status == "completed" {
            return Ok("HLS already exists".to_string());
        }

        // 5. 更新HLS状态为处理中
        sqlx::query("UPDATE file SET hls_status = 'processing' WHERE id = ?")
            .bind(file_id)
            .execute(&self.sqlx_pool)
            .await?;

        // 6. 生成HLS目录和文件路径
        let hls_uuid = uuid::Uuid::new_v4().to_string();
        let hls_dir = format!("hls/{}", &file.hash_blake3);
        let hls_playlist_path = format!("{}/{}.m3u8", hls_dir, hls_uuid);

        // 注意：实际的HLS生成需要调用FFmpeg，这里暂时只记录路径
        // 生产环境中需要集成FFmpeg命令行工具

        // 7. 更新数据库中的HLS路径
        sqlx::query("UPDATE file SET hls_path = ?, hls_status = 'completed' WHERE id = ?")
            .bind(&hls_playlist_path)
            .bind(file_id)
            .execute(&self.sqlx_pool)
            .await?;

        // 8. 记录操作日志
        self.log_operation(
            file_id,
            "generate_hls",
            Some(user_id),
            None,
            Some(serde_json::json!({"hls_path": hls_playlist_path})),
            None,
        )
        .await?;

        Ok(hls_uuid)
    }

    /// 获取HLS URL
    pub async fn get_hls_url(&self, file_id: u64, user_id: u64) -> Result<String, AppError> {
        // 1. 检查用户对文件的访问权限
        self.check_file_access(file_id, user_id).await?;

        // 2. 获取文件信息
        let file: FileModel = sqlx::query_as("SELECT * FROM file WHERE id = ? AND global_status = 'active'")
            .bind(file_id)
            .fetch_one(&self.sqlx_pool)
            .await?;

        // 3. 检查HLS是否存在
        let hls_path = file.hls_path
            .ok_or_else(|| AppError::NotFound("HLS not found".to_string()))?;

        if file.hls_status != "completed" {
            return Err(AppError::BadRequest("HLS not ready".to_string()));
        }

        // 4. 记录操作日志
        self.log_operation(
            file_id,
            "view_hls",
            Some(user_id),
            None,
            None,
            None,
        )
        .await?;

        Ok(hls_path)
    }

    /// 获取解密的HLS M3U8
    pub async fn get_decrypted_hls_m3u8(&self, file_id: u64, user_id: u64) -> Result<String, AppError> {
        // 1. 检查用户对文件的访问权限
        self.check_file_access(file_id, user_id).await?;

        // 2. 获取文件信息
        let file: FileModel = sqlx::query_as("SELECT * FROM file WHERE id = ? AND global_status = 'active'")
            .bind(file_id)
            .fetch_one(&self.sqlx_pool)
            .await?;

        // 3. 检查HLS是否存在
        let hls_path = file.hls_path
            .ok_or_else(|| AppError::NotFound("HLS not found".to_string()))?;

        if file.hls_status != "completed" {
            return Err(AppError::BadRequest("HLS not ready".to_string()));
        }

        // 4. 读取M3U8文件（假设已加密）
        let hls_file_path = std::path::Path::new(&hls_path);
        if !hls_file_path.exists() {
            return Err(AppError::NotFound("HLS file not found".to_string()));
        }

        // 5. 解密M3U8内容
        let encrypted_content = tokio::fs::read(hls_file_path).await
            .map_err(|e| AppError::Internal(format!("Failed to read HLS file: {}", e)))?;

        let decrypted_content = crate::utils::thumbnail::decrypt_hls_m3u8(
            &encrypted_content,
            &self.thumbnail_encryption_key,
        )
        .map_err(|e| AppError::Internal(format!("Failed to decrypt HLS M3U8: {}", e)))?;

        let m3u8_content = String::from_utf8(decrypted_content)
            .map_err(|e| AppError::Internal(format!("Invalid M3U8 content: {}", e)))?;

        Ok(m3u8_content)
    }

    /// 创建批量下载ZIP
    pub async fn create_bulk_download_zip(&self, user_id: u64) -> Result<std::path::PathBuf, AppError> {
        use std::io::Write;

        // 1. 获取用户的所有文件
        let files = self.get_all_files(user_id).await?;
        if files.is_empty() {
            return Err(AppError::BadRequest("No files available for download".to_string()));
        }

        // 2. 生成ZIP文件名
        let zip_uuid = uuid::Uuid::new_v4().to_string();
        let zip_filename = format!("bulk_download_{}.zip", zip_uuid);
        let zip_dir = format!("temp/{}", user_id);
        let zip_path = std::path::Path::new(&zip_dir).join(&zip_filename);

        // 3. 确保目录存在
        if let Some(parent) = zip_path.parent() {
            tokio::fs::create_dir_all(parent).await
                .map_err(|e| AppError::Internal(format!("Failed to create temp directory: {}", e)))?;
        }

        // 4. 创建ZIP文件
        let zip_file = std::fs::File::create(&zip_path)
            .map_err(|e| AppError::Internal(format!("Failed to create ZIP file: {}", e)))?;

        let mut zip = zip::ZipWriter::new(zip_file);

        // 5. 遍历文件并添加到ZIP
        for file in &files {
            // 从分片动态合并文件
            let temp_file_path = match self.download_file(file.id, user_id).await {
                Ok(path) => path,
                Err(e) => {
                    tracing::warn!("Failed to merge file {} for bulk download: {}", file.id, e);
                    continue; // 跳过无法合并的文件
                }
            };

            // 读取文件内容
            let file_content = tokio::fs::read(&temp_file_path).await
                .map_err(|e| AppError::Internal(format!("Failed to read merged file {:?}: {}", file.original_name, e)))?;

            // 清理临时文件
            if let Err(e) = tokio::fs::remove_file(&temp_file_path).await {
                tracing::warn!("Failed to cleanup temp file {}: {}", temp_file_path.display(), e);
            }

            // 使用原始文件名添加到ZIP
            let options: zip::write::FileOptions<'_, ()> = zip::write::FileOptions::default()
                .compression_method(zip::CompressionMethod::Deflated)
                .unix_permissions(0o644);

            zip.start_file(file.original_name.as_deref().unwrap_or("unknown_file"), options)
                .map_err(|e| AppError::Internal(format!("Failed to add file to ZIP: {}", e)))?;

            zip.write_all(&file_content)
                .map_err(|e| AppError::Internal(format!("Failed to write file content to ZIP: {}", e)))?;
        }

        // 6. 关闭ZIP文件
        zip.finish()
            .map_err(|e| AppError::Internal(format!("Failed to finish ZIP file: {}", e)))?;

        // 7. 记录操作日志
        self.log_operation(
            0, // 批量操作，没有特定文件ID
            "create_bulk_download_zip",
            Some(user_id),
            None,
            Some(serde_json::json!({
                "zip_filename": zip_filename,
                "file_count": files.len()
            })),
            None,
        )
        .await?;

        Ok(zip_path)
    }

    /// 添加收藏
    pub async fn add_favorite(&self, file_id: u64, user_id: u64) -> Result<(), AppError> {
        use crate::models::file_favorite::{ActiveModel as FavoriteActiveModel, Entity as FavoriteEntity};
        use sea_orm::{ColumnTrait, QueryFilter};

        // 1. 检查用户对文件的访问权限
        self.check_file_access(file_id, user_id).await?;

        // 2. 检查是否已经收藏
        let existing_favorite = FavoriteEntity::find()
            .filter(crate::models::file_favorite::Column::FileId.eq(file_id))
            .filter(crate::models::file_favorite::Column::UserId.eq(user_id))
            .one(&self.pool)
            .await?;

        if existing_favorite.is_some() {
            return Err(AppError::BadRequest("File already favorited".to_string()));
        }

        // 3. 添加收藏记录
        let favorite = FavoriteActiveModel {
            file_id: sea_orm::Set(file_id),
            user_id: sea_orm::Set(user_id),
            created_at: sea_orm::Set(chrono::Utc::now()),
            ..Default::default()
        };

        FavoriteEntity::insert(favorite).exec(&self.pool).await?;

        // 4. 记录操作日志
        self.log_operation(
            file_id,
            "add_favorite",
            Some(user_id),
            None,
            None,
            None,
        )
        .await?;

        Ok(())
    }

    /// 移除收藏
    pub async fn remove_favorite(&self, file_id: u64, user_id: u64) -> Result<(), AppError> {
        use crate::models::file_favorite::Entity as FavoriteEntity;
        use sea_orm::{ColumnTrait, QueryFilter};

        // 1. 删除收藏记录
        let delete_result = FavoriteEntity::delete_many()
            .filter(crate::models::file_favorite::Column::FileId.eq(file_id))
            .filter(crate::models::file_favorite::Column::UserId.eq(user_id))
            .exec(&self.pool)
            .await?;

        if delete_result.rows_affected == 0 {
            return Err(AppError::NotFound("Favorite not found".to_string()));
        }

        // 2. 记录操作日志
        self.log_operation(
            file_id,
            "remove_favorite",
            Some(user_id),
            None,
            None,
            None,
        )
        .await?;

        Ok(())
    }

    /// 检查用户对文件的访问权限
    #[allow(dead_code)]
    pub async fn check_file_access(&self, file_id: u64, user_id: u64) -> Result<bool, AppError> {
        use crate::models::file_user::{Entity as FileUserEntity, Column as FileUserColumn};

        let count = FileUserEntity::find()
            .filter(FileUserColumn::FileId.eq(file_id))
            .filter(FileUserColumn::UserId.eq(user_id))
            .filter(FileUserColumn::IsDeleted.eq(0))
            .count(&self.pool)
            .await?;

        Ok(count > 0)
    }

    /// 记录操作日志
    async fn log_operation(
        &self,
        file_id: u64,
        operation: &str,
        operator_id: Option<u64>,
        target_user_id: Option<u64>,
        details: Option<serde_json::Value>,
        _reason: Option<String>,
    ) -> Result<(), AppError> {
        use crate::models::file_operation_log::{ActiveModel as OperationLogActiveModel, Entity as OperationLogEntity, Operation};

        let operation_enum = match operation {
            "upload" => Operation::Upload,
            "delete_to_recycle_bin" => Operation::DeleteToRecycleBin,
            "permanent_delete_from_recycle_bin" => Operation::PermanentDeleteFromRecycleBin,
            "global_file_deletion" => Operation::GlobalFileDeletion,
            "restore" => Operation::Restore,
            _ => Operation::Modify, // 默认操作
        };

        let log = OperationLogActiveModel {
            id: sea_orm::Set(0), // 让数据库自动生成
            file_id: sea_orm::Set(Some(file_id)),
            folder_id: sea_orm::Set(None),
            operation: sea_orm::Set(operation_enum),
            operator_id: sea_orm::Set(operator_id),
            target_user_id: sea_orm::Set(target_user_id),
            ip_address: sea_orm::Set(None),
            user_agent: sea_orm::Set(None),
            session_id: sea_orm::Set(None),
            device_info: sea_orm::Set(details.map(|d| serde_json::Value::Object(serde_json::Map::from_iter(vec![("data".to_string(), d)])))),
            details: sea_orm::Set(None),
            created_at: sea_orm::Set(chrono::Utc::now()),
        };

        OperationLogEntity::insert(log).exec(&self.pool).await?;
        Ok(())
    }
}

use crate::error::AppError;