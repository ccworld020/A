use crate::error::AppError;
use crate::models::{File as FileModel, FileData, ChunkInfo};
use crate::services::chunk_manager::ChunkManager;
use crate::utils::file_utils::{
    calculate_md5_stream, ensure_dir_exists, extract_extension, generate_chunk_path,
    generate_root_path, generate_uuid_filename, guess_mime_type,
};
use sqlx::MySqlPool;
use std::path::PathBuf;
use tokio::fs::{File, OpenOptions};
use tokio::io::{AsyncReadExt, AsyncWriteExt, BufWriter};
use uuid::Uuid;

pub struct FileService {
    pool: MySqlPool,
    chunk_manager: ChunkManager,
    thumbnail_encryption_key: String,
}

impl FileService {
    #[allow(clippy::missing_const_for_fn)]
    pub fn new(pool: MySqlPool, chunk_manager: ChunkManager, thumbnail_encryption_key: String) -> Self {
        Self {
            pool,
            chunk_manager,
            thumbnail_encryption_key,
        }
    }

    /// 初始化分片上传
    pub async fn init_chunk_upload(
        &self,
        name: String,
        size: u64,
        chunks: u32,
        hash_md5: String,
        owner_id: u64,
        extra_info: Option<serde_json::Value>,
    ) -> Result<String, AppError> {
        // 检查 MD5 秒传
        if let Some(existing_file) = self.find_file_by_md5(&hash_md5).await? {
            // 如果文件已存在，更新 extra_info（即使没有提供 extra_info，也要确保当前用户在上传者列表中）
            let info_to_update = extra_info.unwrap_or_else(|| serde_json::json!({}));
            tracing::debug!("秒传文件 {}，更新 extra_info，owner_id: {}", existing_file.id, owner_id);
            self.update_file_extra_info(existing_file.id, owner_id, info_to_update).await?;
            tracing::debug!("秒传文件 {} 的 extra_info 更新完成", existing_file.id);
            return Ok(format!("existing:{}", existing_file.id));
        }

        // 生成 upload_id
        let upload_id = ChunkManager::generate_upload_id();

        // 初始化上传状态
        self.chunk_manager.init_upload(
            upload_id.clone(),
            name,
            size,
            chunks,
            hash_md5,
            owner_id,
            extra_info,
        );

        // 记录到临时表（初始化记录，后续分片会更新）
        // 注意：这里只是初始化，实际分片记录会在 upload_chunk 时插入

        Ok(upload_id)
    }

    /// 上传单个分片
    pub async fn upload_chunk(
        &self,
        upload_id: String,
        chunk_index: u32,
        chunk_data: Vec<u8>,
        owner_id: u64,
    ) -> Result<(), AppError> {
        // 获取上传状态
        let state = self
            .chunk_manager
            .get_upload_state(&upload_id)
            .ok_or_else(|| AppError::NotFound("Upload not found".to_string()))?;

        // 验证所有者
        if state.owner_id != owner_id {
            return Err(AppError::Forbidden("Not authorized".to_string()));
        }

        // 生成 UUID 文件名
        let uuid_filename = generate_uuid_filename();
        let chunk_path = generate_chunk_path(&state.hash_md5, &uuid_filename);

        // 确保目录存在（chunk_path是文件路径，会创建父目录）
        ensure_dir_exists(&chunk_path).await.map_err(|e| {
            tracing::error!(
                "Failed to create directory for chunk upload: path={}, error={}, kind={:?}, os_error={}",
                chunk_path.display(),
                e,
                e.kind(),
                e.raw_os_error().unwrap_or(-1)
            );
            AppError::Io(e)
        })?;

        // 检查路径是否已经存在且是目录（这种情况不应该发生，但如果发生了需要处理）
        if let Ok(metadata) = tokio::fs::metadata(&chunk_path).await {
            if metadata.is_dir() {
                tracing::error!(
                    "Path exists but is a directory, not a file: {}. This should not happen. Attempting to remove directory.",
                    chunk_path.display()
                );
                // 尝试删除这个错误的目录
                if let Err(rm_err) = tokio::fs::remove_dir(&chunk_path).await {
                    tracing::error!(
                        "Failed to remove incorrect directory: {}, error: {}",
                        chunk_path.display(),
                        rm_err
                    );
                    return Err(AppError::Io(std::io::Error::new(
                        std::io::ErrorKind::AlreadyExists,
                        format!(
                            "Path exists as directory but should be file: {}",
                            chunk_path.display()
                        ),
                    )));
                }
            }
        }

        // 写入分片文件
        let mut file = File::create(&chunk_path).await.map_err(|e| {
            let os_error = e.raw_os_error().unwrap_or(-1);
            tracing::error!(
                "Failed to create chunk file: path={}, error={}, kind={:?}, os_error={}",
                chunk_path.display(),
                e,
                e.kind(),
                os_error
            );
            // 如果是权限错误，提供更详细的错误信息
            if e.kind() == std::io::ErrorKind::PermissionDenied {
                tracing::error!(
                    "权限错误: 无法创建文件 '{}'。请检查：\n\
                    1. 程序是否有写入权限\n\
                    2. 文件是否被其他程序占用\n\
                    3. 是否需要以管理员权限运行\n\
                    4. 父目录的权限设置\n\
                    操作系统错误代码: {}",
                    chunk_path.display(),
                    os_error
                );
            }
            AppError::Io(e)
        })?;
        
        file.write_all(&chunk_data).await.map_err(|e| {
            let os_error = e.raw_os_error().unwrap_or(-1);
            tracing::error!(
                "Failed to write chunk data: path={}, size={}, error={}, kind={:?}, os_error={}",
                chunk_path.display(),
                chunk_data.len(),
                e,
                e.kind(),
                os_error
            );
            AppError::Io(e)
        })?;
        
        file.sync_all().await.map_err(|e| {
            let os_error = e.raw_os_error().unwrap_or(-1);
            tracing::error!(
                "Failed to sync chunk file: path={}, error={}, kind={:?}, os_error={}",
                chunk_path.display(),
                e,
                e.kind(),
                os_error
            );
            AppError::Io(e)
        })?;

        let chunk_size = chunk_data.len() as u64;

        // 记录到 chunk_manager
        self.chunk_manager
            .record_chunk(&upload_id, chunk_index, uuid_filename.clone(), chunk_size)
            .await?;

        // 记录到临时表
        // 如果数据库操作失败，需要清理已写入的分片文件
        let file_path_str = chunk_path.to_string_lossy().to_string();
        let db_result = sqlx::query(
            r"
            INSERT INTO file_chunk_temp (upload_id, chunk_index, uuid_filename, file_path, size, hash_md5, created_at)
            VALUES (?, ?, ?, ?, ?, ?, NOW())
            ON DUPLICATE KEY UPDATE 
                uuid_filename = VALUES(uuid_filename),
                file_path = VALUES(file_path),
                size = VALUES(size)
            ",
        )
        .bind(&upload_id)
        .bind(chunk_index)
        .bind(&uuid_filename)
        .bind(&file_path_str)
        .bind(chunk_size)
        .bind(&state.hash_md5)
        .execute(&self.pool)
        .await;

        // 如果数据库操作失败，清理已写入的分片文件
        if let Err(e) = db_result {
            // 尝试删除已写入的分片文件
            if let Err(cleanup_err) = tokio::fs::remove_file(&chunk_path).await {
                tracing::warn!(
                    "Failed to cleanup chunk file after database error: {} (original error: {})",
                    cleanup_err,
                    e
                );
            }
            // 从 chunk_manager 中移除已记录的分片信息
            // 注意：这里我们无法完全回滚 chunk_manager 的状态，但至少清理了文件
            return Err(AppError::Sqlx(e));
        }

        Ok(())
    }

    /// 完成上传（验证分片完整性，不合并保存完整文件）
    #[allow(clippy::too_many_lines)]
    pub async fn complete_upload(
        &self,
        upload_id: String,
        owner_id: u64,
        extra_info_override: Option<serde_json::Value>,
        generate_thumbnail: bool,
    ) -> Result<u64, AppError> {
        // 检查是否是秒传（existing:file_id 格式）
        if let Some(file_id_str) = upload_id.strip_prefix("existing:") {
            if let Ok(file_id) = file_id_str.parse::<u64>() {
                // 验证文件存在且用户有权限
                let file = self.get_file(file_id).await?;
                
                // 更新 extra_info（如果提供）
                if let Some(ref info) = extra_info_override {
                    self.update_file_extra_info(file_id, owner_id, info.clone()).await?;
                } else {
                    // 即使没有提供 extra_info，也要确保当前用户在上传者列表中
                    // 检查当前用户是否已经在 uploaders 中
                    let needs_update = if let Some(ref extra_info) = file.extra_info {
                        if let Some(uploaders) = extra_info.get("uploaders") {
                            if let Some(uploaders_array) = uploaders.as_array() {
                                !uploaders_array.iter().any(|v| {
                                    v.as_object()
                                        .and_then(|o| o.get("user_id"))
                                        .and_then(|id| id.as_u64())
                                        == Some(owner_id)
                                })
                            } else {
                                true
                            }
                        } else {
                            true
                        }
                    } else {
                        true
                    };
                    
                    if needs_update {
                        // 创建一个空的 extra_info 来添加上传者
                        let empty_info = serde_json::json!({});
                        self.update_file_extra_info(file_id, owner_id, empty_info).await?;
                    }
                }
                
                return Ok(file_id);
            }
        }
        
        // 获取上传状态
        let state = self
            .chunk_manager
            .get_upload_state(&upload_id)
            .ok_or_else(|| AppError::NotFound("Upload not found".to_string()))?;

        // 验证所有者
        if state.owner_id != owner_id {
            return Err(AppError::Forbidden("Not authorized".to_string()));
        }

        // 检查是否所有分片都已上传
        if !self.chunk_manager.is_complete(&upload_id).await? {
            return Err(AppError::BadRequest(
                "Not all chunks uploaded".to_string(),
            ));
        }

        // 获取排序后的 chunk_map
        let chunk_map = self
            .chunk_manager
            .get_sorted_chunk_map(&upload_id)
            .await?;

        // 生成路径
        let root_path = generate_root_path(&state.hash_md5);
        let root_path_buf = PathBuf::from(&root_path);

        // 验证所有分片文件是否存在
        for chunk_entry in &chunk_map {
            let chunk_path = root_path_buf.join(&chunk_entry.uuid);
            if tokio::fs::metadata(&chunk_path).await.is_err() {
                return Err(AppError::BadRequest(format!(
                    "Chunk {} not found on disk",
                    chunk_entry.index
                )));
            }
        }

        // 临时合并验证 MD5（验证后立即删除）
        let temp_complete_path = root_path_buf.join(format!("temp_verify_{}", Uuid::new_v4()));
        
        // 按顺序合并分片到临时文件
        let mut temp_file = BufWriter::new(
            OpenOptions::new()
                .create(true)
                .write(true)
                .truncate(true)
                .open(&temp_complete_path)
                .await?,
        );

        for chunk_entry in &chunk_map {
            let chunk_path = root_path_buf.join(&chunk_entry.uuid);
            let mut chunk_file = File::open(&chunk_path).await?;
            let mut buffer = vec![0u8; 8192];

            loop {
                let n = chunk_file.read(&mut buffer).await?;
                if n == 0 {
                    break;
                }
                temp_file.write_all(&buffer[..n]).await?;
            }
        }

        temp_file.flush().await?;
        drop(temp_file);

        // 计算临时文件的 MD5 并验证
        let mut temp_file = File::open(&temp_complete_path).await?;
        let final_md5 = calculate_md5_stream(&mut temp_file).await?;
        drop(temp_file);

        // 验证 MD5
        if final_md5 != state.hash_md5 {
            // 删除临时文件
            tokio::fs::remove_file(&temp_complete_path).await.ok();
            return Err(AppError::BadRequest("MD5 mismatch".to_string()));
        }

        // 准备文件数据（不包含 complete_path）
        let extension = extract_extension(&state.file_name);
        let mime_type = guess_mime_type(&state.file_name);

        // 提取图片/视频尺寸（如果是图片或视频，在删除临时文件之前）
        use crate::utils::thumbnail::extract_media_dimensions;
        let dimensions = extract_media_dimensions(&temp_complete_path, mime_type.as_deref()).await?;
        let (width, height) = dimensions.map(|(w, h)| (Some(w), Some(h))).unwrap_or((None, None));

        // 生成缩略图（如果需要且文件是图片或视频）
        let thumbnail_path = if generate_thumbnail {
            let is_image = mime_type.as_ref().map(|m| m.starts_with("image/")).unwrap_or(false);
            let is_video = mime_type.as_ref().map(|m| m.starts_with("video/")).unwrap_or(false);
            
            if is_image || is_video {
                // 生成缩略图
                use crate::utils::thumbnail::{
                    generate_and_encrypt_thumbnail, generate_thumbnail_dir, save_encrypted_thumbnail,
                };
                
                match generate_and_encrypt_thumbnail(
                    &temp_complete_path,
                    mime_type.as_deref(),
                    &self.thumbnail_encryption_key,
                )
                .await
                {
                    Ok((encrypted_data, thumbnail_uuid)) => {
                        // 保存加密的缩略图
                        let thumbnail_dir = generate_thumbnail_dir(&state.hash_md5);
                        match save_encrypted_thumbnail(&thumbnail_dir, &thumbnail_uuid, &encrypted_data).await {
                            Ok(path) => {
                                // 将缩略图路径转换为字符串（相对于项目根目录）
                                Some(path.to_string_lossy().to_string())
                            }
                            Err(e) => {
                                tracing::warn!("Failed to save thumbnail for file {}: {}", state.file_name, e);
                                None
                            }
                        }
                    }
                    Err(e) => {
                        tracing::warn!("Failed to generate thumbnail for file {}: {}", state.file_name, e);
                        None
                    }
                }
            } else {
                None
            }
        } else {
            None
        };

        // 验证通过后删除临时文件
        tokio::fs::remove_file(&temp_complete_path).await.ok();

        let file_data = FileData {
            storage: "local".to_string(),
            root: root_path.clone(),
            md5: state.hash_md5.clone(),
            chunks: state.total_chunks,
            chunk_map: chunk_map
                .iter()
                .map(|e| ChunkInfo {
                    index: e.index,
                    uuid: e.uuid.clone(),
                    size: e.size,
                })
                .collect(),
            complete_path: None, // 不保存完整文件路径
            hls_path: None, // HLS 路径初始为空
            thumbnail_path,
            width,
            height,
        };

        // 确定要保存的 extra_info：优先使用 complete_upload 时提供的覆盖值，否则使用初始化时的值
        let mut final_extra_info = extra_info_override.or(state.extra_info.clone());
        
        // 从 extra_info 中提取 Album 和 Subject（如果存在）
        let album = final_extra_info.as_ref()
            .and_then(|info| info.get("album"))
            .and_then(|v| v.as_str())
            .map(|s| s.to_string());
        let subject = final_extra_info.as_ref()
            .and_then(|info| info.get("subject"))
            .and_then(|v| v.as_str())
            .map(|s| s.to_string());
        
        // 构建上传者对象，user_id 放在最前面，然后是 album 和 subject
        // 确保 album 和 subject 键始终存在，即使值为空字符串
        let mut uploader_obj = serde_json::Map::new();
        uploader_obj.insert("user_id".to_string(), serde_json::json!(owner_id));
        uploader_obj.insert("album".to_string(), serde_json::json!(album.unwrap_or_default()));
        uploader_obj.insert("subject".to_string(), serde_json::json!(subject.unwrap_or_default()));
        let uploader_obj = serde_json::Value::Object(uploader_obj);
        
        // 添加上传者信息到 extra_info
        if let Some(ref mut info) = final_extra_info {
            // 如果 extra_info 已经存在，添加或更新 uploaders 字段
            if let Some(obj) = info.as_object_mut() {
                // 移除顶层的 album 和 subject（如果存在），因为它们已经在上传者对象中
                obj.remove("album");
                obj.remove("subject");
                
                // 如果 uploaders 字段已存在，检查是否已包含当前 owner_id
                if let Some(existing_uploaders) = obj.get("uploaders") {
                    if let Some(uploaders_array) = existing_uploaders.as_array() {
                        // 检查是否已存在该用户的上传记录
                        let existing_index = uploaders_array.iter().position(|v| {
                            v.as_object()
                                .and_then(|o| o.get("user_id"))
                                .and_then(|id| id.as_u64())
                                == Some(owner_id)
                        });
                        
                        if let Some(index) = existing_index {
                            // 如果已存在，更新该记录
                            // 如果新值不为空，使用新值；否则保留原值；如果原值也不存在，使用空字符串
                            let mut updated_uploader = uploader_obj.clone();
                            if let Some(existing_uploader) = uploaders_array.get(index).and_then(|v| v.as_object()) {
                                if let Some(updated_obj) = updated_uploader.as_object_mut() {
                                    // 处理 album：如果新值为空字符串，且原值存在，则保留原值
                                    let new_album = uploader_obj.get("album").and_then(|v| v.as_str()).unwrap_or("");
                                    if new_album.is_empty() {
                                        if let Some(existing_album) = existing_uploader.get("album").and_then(|v| v.as_str()) {
                                            updated_obj.insert("album".to_string(), serde_json::json!(existing_album));
                                        } else {
                                            // 确保 album 键存在
                                            updated_obj.insert("album".to_string(), serde_json::json!(""));
                                        }
                                    }
                                    // 如果新值不为空，使用新值（已经在 uploader_obj 中）
                                    
                                    // 处理 subject：如果新值为空字符串，且原值存在，则保留原值
                                    let new_subject = uploader_obj.get("subject").and_then(|v| v.as_str()).unwrap_or("");
                                    if new_subject.is_empty() {
                                        if let Some(existing_subject) = existing_uploader.get("subject").and_then(|v| v.as_str()) {
                                            updated_obj.insert("subject".to_string(), serde_json::json!(existing_subject));
                                        } else {
                                            // 确保 subject 键存在
                                            updated_obj.insert("subject".to_string(), serde_json::json!(""));
                                        }
                                    }
                                    // 如果新值不为空，使用新值（已经在 uploader_obj 中）
                                }
                            }
                            let mut new_uploaders = uploaders_array.clone();
                            new_uploaders[index] = updated_uploader;
                            obj.insert("uploaders".to_string(), serde_json::Value::Array(new_uploaders));
                        } else {
                            // 如果不存在，添加新记录
                            let mut new_uploaders = uploaders_array.clone();
                            new_uploaders.push(uploader_obj);
                            obj.insert("uploaders".to_string(), serde_json::Value::Array(new_uploaders));
                        }
                    } else {
                        // 如果 uploaders 不是数组，则替换为新的数组
                        obj.insert("uploaders".to_string(), serde_json::json!([uploader_obj]));
                    }
                } else {
                    // 如果 uploaders 字段不存在，则添加
                    obj.insert("uploaders".to_string(), serde_json::json!([uploader_obj]));
                }
            } else {
                // 如果 extra_info 不是对象，则创建新对象
                final_extra_info = Some(serde_json::json!({
                    "uploaders": [uploader_obj]
                }));
            }
        } else {
            // 如果 extra_info 不存在，则创建新对象
            final_extra_info = Some(serde_json::json!({
                "uploaders": [uploader_obj]
            }));
        }
        
        // 记录 extra_info 用于调试
        if let Some(ref info) = final_extra_info {
            tracing::debug!("Saving extra_info to database: {}", serde_json::to_string(info).unwrap_or_else(|_| "serialization failed".to_string()));
        } else {
            tracing::debug!("No extra_info to save (will be NULL)");
        }

        // 插入文件记录
        // 如果数据库操作失败，需要清理所有分片文件
        // 将 extra_info 序列化为 JSON 字符串，如果序列化失败则返回 None（将插入 NULL）
        let extra_info_json: Option<String> = final_extra_info.as_ref().and_then(|v| {
            match serde_json::to_string(v) {
                Ok(json_str) => {
                    tracing::debug!("Serialized extra_info successfully: {}", json_str);
                    Some(json_str)
                }
                Err(e) => {
                    tracing::warn!("Failed to serialize extra_info: {}, will insert NULL", e);
                    None
                }
            }
        });
        
        let file_id_result = sqlx::query(
            r"
            INSERT INTO file (name, extension, size, mime_type, data, hash_md5, owner_id, extra_info, deleted, created_at, updated_at)
            VALUES (?, ?, ?, ?, ?, ?, ?, ?, 1, NOW(), NOW())
            ",
        )
        .bind(&state.file_name)
        .bind(&extension)
        .bind(state.file_size)
        .bind(&mime_type)
        .bind(serde_json::to_string(&file_data)?)
        .bind(&state.hash_md5)
        .bind(owner_id)
        .bind(extra_info_json.as_deref())
        .execute(&self.pool)
        .await;

        let file_id = match file_id_result {
            Ok(result) => result.last_insert_id(),
            Err(e) => {
                // 数据库操作失败，删除所有分片文件
                for chunk_entry in &chunk_map {
                    let chunk_path = root_path_buf.join(&chunk_entry.uuid);
                    if let Err(cleanup_err) = tokio::fs::remove_file(&chunk_path).await {
                        tracing::warn!(
                            "Failed to cleanup chunk file {} after database error: {} (original error: {})",
                            chunk_entry.uuid,
                            cleanup_err,
                            e
                        );
                    }
                }

                return Err(AppError::Sqlx(e));
            }
        };

        // 记录操作日志
        // 如果日志记录失败，文件已经保存到数据库，这是可接受的（日志失败不应该导致整个操作失败）
        if let Err(e) = self.log_operation(
            file_id,
            "upload",
            Some(owner_id),
            None,
            None,
            Some(serde_json::json!({
                "upload_id": upload_id,
                "chunks": state.total_chunks,
                "size": state.file_size
            })),
        )
        .await
        {
            tracing::warn!("Failed to log upload operation for file_id {}: {}", file_id, e);
        }

        // 清理临时数据
        self.chunk_manager.remove_upload(&upload_id);
        sqlx::query("DELETE FROM file_chunk_temp WHERE upload_id = ?")
            .bind(&upload_id)
            .execute(&self.pool)
            .await
            .ok();

        Ok(file_id)
    }

    /// 获取上传状态
    pub async fn get_upload_status(&self, upload_id: &str) -> Result<Vec<u32>, AppError> {
        self.chunk_manager
            .get_uploaded_chunks(upload_id)
            .await
    }

    /// 获取完整的上传状态信息
    pub async fn get_upload_status_full(&self, upload_id: &str) -> Result<(Vec<u32>, u32, bool), AppError> {
        let uploaded_chunks = self.get_upload_status(upload_id).await?;
        let state = self.chunk_manager
            .get_upload_state(upload_id)
            .ok_or_else(|| AppError::NotFound("Upload not found".to_string()))?;
        #[allow(clippy::cast_possible_truncation)]
        let is_complete = uploaded_chunks.len() as u32 == state.total_chunks;
        Ok((uploaded_chunks, state.total_chunks, is_complete))
    }


    /// 下载文件（动态合并分片）
    pub async fn download_file(&self, file_id: u64, user_id: u64) -> Result<PathBuf, AppError> {
        // 查询文件
        let file: FileModel = sqlx::query_as(
            r"
            SELECT id, name, extension, size, mime_type, data, hash_md5, 
                   created_at, updated_at, deleted, deleted_at, owner_id, 
                   COALESCE(extra_info, CAST('{}' AS JSON)) as extra_info
            FROM file 
            WHERE id = ? AND deleted = 1
            ",
        )
        .bind(file_id)
        .fetch_optional(&self.pool)
        .await?
        .ok_or_else(|| AppError::NotFound("File not found".to_string()))?;

        // 检查权限：用户必须是文件所有者或在 uploaders 列表中
        if !Self::check_file_access(&file, user_id) {
            return Err(AppError::Forbidden("No permission".to_string()));
        }

        // 记录下载日志
        self.log_operation(
            file_id,
            "download",
            Some(user_id),
            None,
            None,
            None,
        )
        .await?;

        // 如果存在完整文件，优先返回（向后兼容）
        if let Some(complete_path) = &file.data.complete_path {
            let path = PathBuf::from(complete_path);
            if tokio::fs::metadata(&path).await.is_ok() {
                return Ok(path);
            }
        }

        // 动态合并分片文件
        let root_path = PathBuf::from(&file.data.root);
        
        // 先确保根目录存在
        tracing::debug!("Ensuring root directory exists for download: {}", root_path.display());
        ensure_dir_exists(&root_path).await.map_err(|e| {
            tracing::error!(
                "Failed to create root directory for download '{}': {} (kind: {:?}, os_error: {})",
                root_path.display(),
                e,
                e.kind(),
                e.raw_os_error().unwrap_or(-1)
            );
            AppError::Io(std::io::Error::new(
                e.kind(),
                format!(
                    "无法创建根目录 '{}': {} (错误代码: {})",
                    root_path.display(),
                    e,
                    e.raw_os_error().unwrap_or(-1)
                ),
            ))
        })?;
        
        let temp_complete_path = root_path.join(format!("temp_download_{}", Uuid::new_v4()));

        // 确保临时文件的父目录存在（实际上就是 root_path，但为了安全再次检查）
        tracing::debug!("Ensuring parent directory exists for temp file: {}", temp_complete_path.display());
        ensure_dir_exists(&temp_complete_path).await.map_err(|e| {
            tracing::error!(
                "Failed to create parent directory for temp file '{}': {} (kind: {:?}, os_error: {})",
                temp_complete_path.display(),
                e,
                e.kind(),
                e.raw_os_error().unwrap_or(-1)
            );
            AppError::Io(std::io::Error::new(
                e.kind(),
                format!(
                    "无法创建临时文件的父目录 '{}': {} (错误代码: {})",
                    temp_complete_path.display(),
                    e,
                    e.raw_os_error().unwrap_or(-1)
                ),
            ))
        })?;

        // 检查临时文件路径是否已经存在且是目录（不应该发生，但如果发生了需要处理）
        if let Ok(metadata) = tokio::fs::metadata(&temp_complete_path).await {
            if metadata.is_dir() {
                tracing::error!(
                    "Temp download path exists but is a directory: {}. Attempting to remove.",
                    temp_complete_path.display()
                );
                if let Err(rm_err) = tokio::fs::remove_dir(&temp_complete_path).await {
                    tracing::error!(
                        "Failed to remove incorrect directory: {}, error: {}",
                        temp_complete_path.display(),
                        rm_err
                    );
                    return Err(AppError::Io(std::io::Error::new(
                        std::io::ErrorKind::AlreadyExists,
                        format!(
                            "Path exists as directory but should be file: {}",
                            temp_complete_path.display()
                        ),
                    )));
                }
            }
        }

        // 按顺序合并分片
        let mut complete_file = BufWriter::new(
            OpenOptions::new()
                .create(true)
                .write(true)
                .truncate(true)
                .open(&temp_complete_path)
                .await
                .map_err(|e| {
                    let os_error = e.raw_os_error().unwrap_or(-1);
                    tracing::error!(
                        "Failed to create temp download file: path={}, error={}, kind={:?}, os_error={}",
                        temp_complete_path.display(),
                        e,
                        e.kind(),
                        os_error
                    );
                    if e.kind() == std::io::ErrorKind::PermissionDenied {
                        tracing::error!(
                            "权限错误: 无法创建临时下载文件 '{}'。请检查：\n\
                            1. 程序是否有写入权限\n\
                            2. 文件是否被其他程序占用\n\
                            3. 是否需要以管理员权限运行\n\
                            4. 父目录的权限设置\n\
                            操作系统错误代码: {}",
                            temp_complete_path.display(),
                            os_error
                        );
                    }
                    AppError::Io(e)
                })?,
        );

        for chunk_info in &file.data.chunk_map {
            let chunk_path = root_path.join(&chunk_info.uuid);
            
            // 检查分片文件是否存在
            if tokio::fs::metadata(&chunk_path).await.is_err() {
                // 清理已创建的临时文件
                tokio::fs::remove_file(&temp_complete_path).await.ok();
                return Err(AppError::NotFound(format!(
                    "Chunk file {} not found on disk",
                    chunk_info.uuid
                )));
            }

            let mut chunk_file = File::open(&chunk_path).await.map_err(|e| {
                let os_error = e.raw_os_error().unwrap_or(-1);
                tracing::error!(
                    "Failed to open chunk file for reading: path={}, error={}, kind={:?}, os_error={}",
                    chunk_path.display(),
                    e,
                    e.kind(),
                    os_error
                );
                if e.kind() == std::io::ErrorKind::PermissionDenied {
                    tracing::error!(
                        "权限错误: 无法读取分片文件 '{}'。请检查：\n\
                        1. 程序是否有读取权限\n\
                        2. 文件是否被其他程序占用\n\
                        3. 是否需要以管理员权限运行\n\
                        操作系统错误代码: {}",
                        chunk_path.display(),
                        os_error
                    );
                }
                AppError::Io(e)
            })?;
            let mut buffer = vec![0u8; 8192];

            loop {
                let n = chunk_file.read(&mut buffer).await?;
                if n == 0 {
                    break;
                }
                complete_file.write_all(&buffer[..n]).await?;
            }
        }

        complete_file.flush().await?;
        drop(complete_file);

        // 返回临时合并文件的路径
        // 注意：调用者需要在使用完后清理这个临时文件
        Ok(temp_complete_path)
    }

    /// 查找文件列表
    #[allow(clippy::too_many_lines, clippy::cognitive_complexity)]
    pub async fn list_files(
        &self,
        owner_id: Option<u64>,
        search: Option<String>,
        tag_id: Option<u64>,
        category_id: Option<u64>,
        page: u32,
        page_size: u32,
    ) -> Result<(Vec<FileModel>, u64), AppError> {
        let offset = (page - 1) * page_size;
        
        if let Some(oid) = owner_id {
            tracing::debug!("查询文件列表，owner_id: {}, search: {:?}, tag_id: {:?}, category_id: {:?}", oid, search, tag_id, category_id);
        }
        
        // 根据参数组合构建查询
        // 由于sqlx的类型系统限制，需要为不同的参数组合编写不同的查询
        
        // 构建基础查询
        let (files, total) = match (owner_id, search, tag_id, category_id) {
            // 情况1: 所有参数都有
            (Some(oid), Some(ref s), Some(tid), Some(cid)) => {
                let search_pattern = format!("%{s}%");
                let user_id_json = serde_json::json!(oid).to_string();
                let files_query = sqlx::query_as::<_, FileModel>(
                    r"
                    SELECT DISTINCT f.id, f.name, f.extension, f.size, f.mime_type, f.data, f.hash_md5, 
                           f.created_at, f.updated_at, f.deleted, f.deleted_at, f.owner_id, 
                           COALESCE(f.extra_info, CAST('{}' AS JSON)) as extra_info
                    FROM file f
                    INNER JOIN file_tag_relation ftr ON f.id = ftr.file_id
                    INNER JOIN file_category_relation fcr ON f.id = fcr.file_id
                    WHERE f.deleted = 1 
                      AND (f.owner_id = ? OR JSON_CONTAINS(
                        JSON_EXTRACT(COALESCE(f.extra_info, CAST('{}' AS JSON)), '$.uploaders[*].user_id'),
                        CAST(? AS JSON)
                      ))
                      AND (f.name LIKE ? OR f.extension LIKE ? 
                           OR CAST(JSON_EXTRACT(COALESCE(f.extra_info, CAST('{}' AS JSON)), '$.uploaders[*].album') AS CHAR) LIKE ?
                           OR CAST(JSON_EXTRACT(COALESCE(f.extra_info, CAST('{}' AS JSON)), '$.uploaders[*].subject') AS CHAR) LIKE ?)
                      AND ftr.tag_id = ? AND fcr.category_id = ?
                    ORDER BY f.created_at DESC
                    LIMIT ? OFFSET ?
                    ",
                )
                .bind(oid)
                .bind(&user_id_json)
                .bind(&search_pattern)
                .bind(&search_pattern)
                .bind(&search_pattern)
                .bind(&search_pattern)
                .bind(tid)
                .bind(cid)
                .bind(i64::from(page_size))
                .bind(i64::from(offset))
                .fetch_all(&self.pool)
                .await?;
                
                let total_query = sqlx::query_scalar::<_, i64>(
                    r"
                    SELECT COUNT(DISTINCT f.id)
                    FROM file f
                    INNER JOIN file_tag_relation ftr ON f.id = ftr.file_id
                    INNER JOIN file_category_relation fcr ON f.id = fcr.file_id
                    WHERE f.deleted = 1 
                      AND (f.owner_id = ? OR JSON_CONTAINS(
                        JSON_EXTRACT(COALESCE(f.extra_info, CAST('{}' AS JSON)), '$.uploaders[*].user_id'),
                        CAST(? AS JSON)
                      ))
                      AND (f.name LIKE ? OR f.extension LIKE ? 
                           OR CAST(JSON_EXTRACT(COALESCE(f.extra_info, CAST('{}' AS JSON)), '$.uploaders[*].album') AS CHAR) LIKE ?
                           OR CAST(JSON_EXTRACT(COALESCE(f.extra_info, CAST('{}' AS JSON)), '$.uploaders[*].subject') AS CHAR) LIKE ?)
                      AND ftr.tag_id = ? AND fcr.category_id = ?
                    ",
                )
                .bind(oid)
                .bind(&user_id_json)
                .bind(&search_pattern)
                .bind(&search_pattern)
                .bind(&search_pattern)
                .bind(&search_pattern)
                .bind(tid)
                .bind(cid)
                .fetch_one(&self.pool)
                .await?;
                
                #[allow(clippy::cast_sign_loss)]
                let total = total_query.max(0) as u64;
                (files_query, total)
            }
            // 情况2: owner_id + search + tag_id
            (Some(oid), Some(ref s), Some(tid), None) => {
                let search_pattern = format!("%{s}%");
                let user_id_json = serde_json::json!(oid).to_string();
                let files_query = sqlx::query_as::<_, FileModel>(
                    r"
                    SELECT DISTINCT f.id, f.name, f.extension, f.size, f.mime_type, f.data, f.hash_md5, 
                           f.created_at, f.updated_at, f.deleted, f.deleted_at, f.owner_id, 
                           COALESCE(f.extra_info, CAST('{}' AS JSON)) as extra_info
                    FROM file f
                    INNER JOIN file_tag_relation ftr ON f.id = ftr.file_id
                    WHERE f.deleted = 1 
                      AND (f.owner_id = ? OR JSON_CONTAINS(
                        JSON_EXTRACT(COALESCE(f.extra_info, CAST('{}' AS JSON)), '$.uploaders[*].user_id'),
                        CAST(? AS JSON)
                      ))
                      AND (f.name LIKE ? OR f.extension LIKE ? 
                           OR CAST(JSON_EXTRACT(COALESCE(f.extra_info, CAST('{}' AS JSON)), '$.uploaders[*].album') AS CHAR) LIKE ?
                           OR CAST(JSON_EXTRACT(COALESCE(f.extra_info, CAST('{}' AS JSON)), '$.uploaders[*].subject') AS CHAR) LIKE ?)
                      AND ftr.tag_id = ?
                    ORDER BY f.created_at DESC
                    LIMIT ? OFFSET ?
                    ",
                )
                .bind(oid)
                .bind(&user_id_json)
                .bind(&search_pattern)
                .bind(&search_pattern)
                .bind(&search_pattern)
                .bind(&search_pattern)
                .bind(tid)
                .bind(i64::from(page_size))
                .bind(i64::from(offset))
                .fetch_all(&self.pool)
                .await?;
                
                let total_query = sqlx::query_scalar::<_, i64>(
                    r"
                    SELECT COUNT(DISTINCT f.id)
                    FROM file f
                    INNER JOIN file_tag_relation ftr ON f.id = ftr.file_id
                    WHERE f.deleted = 1 
                      AND (f.owner_id = ? OR JSON_CONTAINS(
                        JSON_EXTRACT(COALESCE(f.extra_info, CAST('{}' AS JSON)), '$.uploaders[*].user_id'),
                        CAST(? AS JSON)
                      ))
                      AND (f.name LIKE ? OR f.extension LIKE ? 
                           OR CAST(JSON_EXTRACT(COALESCE(f.extra_info, CAST('{}' AS JSON)), '$.uploaders[*].album') AS CHAR) LIKE ?
                           OR CAST(JSON_EXTRACT(COALESCE(f.extra_info, CAST('{}' AS JSON)), '$.uploaders[*].subject') AS CHAR) LIKE ?)
                      AND ftr.tag_id = ?
                    ",
                )
                .bind(oid)
                .bind(&user_id_json)
                .bind(&search_pattern)
                .bind(&search_pattern)
                .bind(&search_pattern)
                .bind(&search_pattern)
                .bind(tid)
                .fetch_one(&self.pool)
                .await?;
                
                #[allow(clippy::cast_sign_loss)]
                let total = total_query.max(0) as u64;
                (files_query, total)
            }
            // 情况3: owner_id + search + category_id
            (Some(oid), Some(ref s), None, Some(cid)) => {
                let search_pattern = format!("%{s}%");
                let user_id_json = serde_json::json!(oid).to_string();
                let files_query = sqlx::query_as::<_, FileModel>(
                    r"
                    SELECT DISTINCT f.id, f.name, f.extension, f.size, f.mime_type, f.data, f.hash_md5, 
                           f.created_at, f.updated_at, f.deleted, f.deleted_at, f.owner_id, 
                           COALESCE(f.extra_info, CAST('{}' AS JSON)) as extra_info
                    FROM file f
                    INNER JOIN file_category_relation fcr ON f.id = fcr.file_id
                    WHERE f.deleted = 1 
                      AND (f.owner_id = ? OR JSON_CONTAINS(
                        JSON_EXTRACT(COALESCE(f.extra_info, CAST('{}' AS JSON)), '$.uploaders[*].user_id'),
                        CAST(? AS JSON)
                      ))
                      AND (f.name LIKE ? OR f.extension LIKE ? 
                           OR CAST(JSON_EXTRACT(COALESCE(f.extra_info, CAST('{}' AS JSON)), '$.uploaders[*].album') AS CHAR) LIKE ?
                           OR CAST(JSON_EXTRACT(COALESCE(f.extra_info, CAST('{}' AS JSON)), '$.uploaders[*].subject') AS CHAR) LIKE ?)
                      AND fcr.category_id = ?
                    ORDER BY f.created_at DESC
                    LIMIT ? OFFSET ?
                    ",
                )
                .bind(oid)
                .bind(&user_id_json)
                .bind(&search_pattern)
                .bind(&search_pattern)
                .bind(&search_pattern)
                .bind(&search_pattern)
                .bind(cid)
                .bind(i64::from(page_size))
                .bind(i64::from(offset))
                .fetch_all(&self.pool)
                .await?;
                
                let total_query = sqlx::query_scalar::<_, i64>(
                    r"
                    SELECT COUNT(DISTINCT f.id)
                    FROM file f
                    INNER JOIN file_category_relation fcr ON f.id = fcr.file_id
                    WHERE f.deleted = 1 
                      AND (f.owner_id = ? OR JSON_CONTAINS(
                        JSON_EXTRACT(COALESCE(f.extra_info, CAST('{}' AS JSON)), '$.uploaders[*].user_id'),
                        CAST(? AS JSON)
                      ))
                      AND (f.name LIKE ? OR f.extension LIKE ? 
                           OR CAST(JSON_EXTRACT(COALESCE(f.extra_info, CAST('{}' AS JSON)), '$.uploaders[*].album') AS CHAR) LIKE ?
                           OR CAST(JSON_EXTRACT(COALESCE(f.extra_info, CAST('{}' AS JSON)), '$.uploaders[*].subject') AS CHAR) LIKE ?)
                      AND fcr.category_id = ?
                    ",
                )
                .bind(oid)
                .bind(&user_id_json)
                .bind(&search_pattern)
                .bind(&search_pattern)
                .bind(&search_pattern)
                .bind(&search_pattern)
                .bind(cid)
                .fetch_one(&self.pool)
                .await?;
                
                #[allow(clippy::cast_sign_loss)]
                let total = total_query.max(0) as u64;
                (files_query, total)
            }
            // 情况4: owner_id + tag_id + category_id
            (Some(oid), None, Some(tid), Some(cid)) => {
                let user_id_json = serde_json::json!(oid).to_string();
                let files_query = sqlx::query_as::<_, FileModel>(
                    r"
                    SELECT DISTINCT f.id, f.name, f.extension, f.size, f.mime_type, f.data, f.hash_md5, 
                           f.created_at, f.updated_at, f.deleted, f.deleted_at, f.owner_id, 
                           COALESCE(f.extra_info, CAST('{}' AS JSON)) as extra_info
                    FROM file f
                    INNER JOIN file_tag_relation ftr ON f.id = ftr.file_id
                    INNER JOIN file_category_relation fcr ON f.id = fcr.file_id
                    WHERE f.deleted = 1 
                      AND (f.owner_id = ? OR JSON_CONTAINS(
                        JSON_EXTRACT(COALESCE(f.extra_info, CAST('{}' AS JSON)), '$.uploaders[*].user_id'),
                        CAST(? AS JSON)
                      ))
                      AND ftr.tag_id = ? AND fcr.category_id = ?
                    ORDER BY f.created_at DESC
                    LIMIT ? OFFSET ?
                    ",
                )
                .bind(oid)
                .bind(&user_id_json)
                .bind(tid)
                .bind(cid)
                .bind(i64::from(page_size))
                .bind(i64::from(offset))
                .fetch_all(&self.pool)
                .await?;
                
                let total_query = sqlx::query_scalar::<_, i64>(
                    r"
                    SELECT COUNT(DISTINCT f.id)
                    FROM file f
                    INNER JOIN file_tag_relation ftr ON f.id = ftr.file_id
                    INNER JOIN file_category_relation fcr ON f.id = fcr.file_id
                    WHERE f.deleted = 1 
                      AND (f.owner_id = ? OR JSON_CONTAINS(
                        JSON_EXTRACT(COALESCE(f.extra_info, CAST('{}' AS JSON)), '$.uploaders[*].user_id'),
                        CAST(? AS JSON)
                      ))
                      AND ftr.tag_id = ? AND fcr.category_id = ?
                    ",
                )
                .bind(oid)
                .bind(&user_id_json)
                .bind(tid)
                .bind(cid)
                .fetch_one(&self.pool)
                .await?;
                
                #[allow(clippy::cast_sign_loss)]
                let total = total_query.max(0) as u64;
                (files_query, total)
            }
            // 情况5: owner_id + search
            (Some(oid), Some(ref s), None, None) => {
                let search_pattern = format!("%{s}%");
                let user_id_json = serde_json::json!(oid).to_string();
                let files_query = sqlx::query_as::<_, FileModel>(
                    r"
                    SELECT f.id, f.name, f.extension, f.size, f.mime_type, f.data, f.hash_md5, 
                           f.created_at, f.updated_at, f.deleted, f.deleted_at, f.owner_id, 
                           COALESCE(f.extra_info, CAST('{}' AS JSON)) as extra_info
                    FROM file f
                    WHERE f.deleted = 1 
                      AND (f.owner_id = ? OR JSON_CONTAINS(
                        JSON_EXTRACT(COALESCE(f.extra_info, CAST('{}' AS JSON)), '$.uploaders[*].user_id'),
                        CAST(? AS JSON)
                      ))
                      AND (f.name LIKE ? OR f.extension LIKE ? 
                           OR CAST(JSON_EXTRACT(COALESCE(f.extra_info, CAST('{}' AS JSON)), '$.uploaders[*].album') AS CHAR) LIKE ?
                           OR CAST(JSON_EXTRACT(COALESCE(f.extra_info, CAST('{}' AS JSON)), '$.uploaders[*].subject') AS CHAR) LIKE ?)
                    ORDER BY f.created_at DESC
                    LIMIT ? OFFSET ?
                    ",
                )
                .bind(oid)
                .bind(&user_id_json)
                .bind(&search_pattern)
                .bind(&search_pattern)
                .bind(&search_pattern)
                .bind(&search_pattern)
                .bind(i64::from(page_size))
                .bind(i64::from(offset))
                .fetch_all(&self.pool)
                .await?;
                
                let total_query = sqlx::query_scalar::<_, i64>(
                    r"
                    SELECT COUNT(*) FROM file f
                    WHERE f.deleted = 1 
                      AND (f.owner_id = ? OR JSON_CONTAINS(
                        JSON_EXTRACT(COALESCE(f.extra_info, CAST('{}' AS JSON)), '$.uploaders[*].user_id'),
                        CAST(? AS JSON)
                      ))
                      AND (f.name LIKE ? OR f.extension LIKE ? 
                           OR CAST(JSON_EXTRACT(COALESCE(f.extra_info, CAST('{}' AS JSON)), '$.uploaders[*].album') AS CHAR) LIKE ?
                           OR CAST(JSON_EXTRACT(COALESCE(f.extra_info, CAST('{}' AS JSON)), '$.uploaders[*].subject') AS CHAR) LIKE ?)
                    ",
                )
                .bind(oid)
                .bind(&user_id_json)
                .bind(&search_pattern)
                .bind(&search_pattern)
                .bind(&search_pattern)
                .bind(&search_pattern)
                .fetch_one(&self.pool)
                .await?;
                
                #[allow(clippy::cast_sign_loss)]
                let total = total_query.max(0) as u64;
                (files_query, total)
            }
            // 情况6: owner_id + tag_id
            (Some(oid), None, Some(tid), None) => {
                let user_id_json = serde_json::json!(oid).to_string();
                let files_query = sqlx::query_as::<_, FileModel>(
                    r"
                    SELECT DISTINCT f.id, f.name, f.extension, f.size, f.mime_type, f.data, f.hash_md5, 
                           f.created_at, f.updated_at, f.deleted, f.deleted_at, f.owner_id, 
                           COALESCE(f.extra_info, CAST('{}' AS JSON)) as extra_info
                    FROM file f
                    INNER JOIN file_tag_relation ftr ON f.id = ftr.file_id
                    WHERE f.deleted = 1 
                      AND (f.owner_id = ? OR JSON_CONTAINS(
                        JSON_EXTRACT(COALESCE(f.extra_info, CAST('{}' AS JSON)), '$.uploaders[*].user_id'),
                        CAST(? AS JSON)
                      ))
                      AND ftr.tag_id = ?
                    ORDER BY f.created_at DESC
                    LIMIT ? OFFSET ?
                    ",
                )
                .bind(oid)
                .bind(&user_id_json)
                .bind(tid)
                .bind(i64::from(page_size))
                .bind(i64::from(offset))
                .fetch_all(&self.pool)
                .await?;
                
                let total_query = sqlx::query_scalar::<_, i64>(
                    r"
                    SELECT COUNT(DISTINCT f.id)
                    FROM file f
                    INNER JOIN file_tag_relation ftr ON f.id = ftr.file_id
                    WHERE f.deleted = 1 
                      AND (f.owner_id = ? OR JSON_CONTAINS(
                        JSON_EXTRACT(COALESCE(f.extra_info, CAST('{}' AS JSON)), '$.uploaders[*].user_id'),
                        CAST(? AS JSON)
                      ))
                      AND ftr.tag_id = ?
                    ",
                )
                .bind(oid)
                .bind(&user_id_json)
                .bind(tid)
                .fetch_one(&self.pool)
                .await?;
                
                #[allow(clippy::cast_sign_loss)]
                let total = total_query.max(0) as u64;
                (files_query, total)
            }
            // 情况7: owner_id + category_id
            (Some(oid), None, None, Some(cid)) => {
                let user_id_json = serde_json::json!(oid).to_string();
                let files_query = sqlx::query_as::<_, FileModel>(
                    r"
                    SELECT DISTINCT f.id, f.name, f.extension, f.size, f.mime_type, f.data, f.hash_md5, 
                           f.created_at, f.updated_at, f.deleted, f.deleted_at, f.owner_id, 
                           COALESCE(f.extra_info, CAST('{}' AS JSON)) as extra_info
                    FROM file f
                    INNER JOIN file_category_relation fcr ON f.id = fcr.file_id
                    WHERE f.deleted = 1 
                      AND (f.owner_id = ? OR JSON_CONTAINS(
                        JSON_EXTRACT(COALESCE(f.extra_info, CAST('{}' AS JSON)), '$.uploaders[*].user_id'),
                        CAST(? AS JSON)
                      ))
                      AND fcr.category_id = ?
                    ORDER BY f.created_at DESC
                    LIMIT ? OFFSET ?
                    ",
                )
                .bind(oid)
                .bind(&user_id_json)
                .bind(cid)
                .bind(i64::from(page_size))
                .bind(i64::from(offset))
                .fetch_all(&self.pool)
                .await?;
                
                let total_query = sqlx::query_scalar::<_, i64>(
                    r"
                    SELECT COUNT(DISTINCT f.id)
                    FROM file f
                    INNER JOIN file_category_relation fcr ON f.id = fcr.file_id
                    WHERE f.deleted = 1 
                      AND (f.owner_id = ? OR JSON_CONTAINS(
                        JSON_EXTRACT(COALESCE(f.extra_info, CAST('{}' AS JSON)), '$.uploaders[*].user_id'),
                        CAST(? AS JSON)
                      ))
                      AND fcr.category_id = ?
                    ",
                )
                .bind(oid)
                .bind(&user_id_json)
                .bind(cid)
                .fetch_one(&self.pool)
                .await?;
                
                #[allow(clippy::cast_sign_loss)]
                let total = total_query.max(0) as u64;
                (files_query, total)
            }
            // 情况8: owner_id only
            (Some(oid), None, None, None) => {
                let user_id_json = serde_json::json!(oid).to_string();
                let files_query = sqlx::query_as::<_, FileModel>(
                    r"
                    SELECT f.id, f.name, f.extension, f.size, f.mime_type, f.data, f.hash_md5, 
                           f.created_at, f.updated_at, f.deleted, f.deleted_at, f.owner_id, 
                           COALESCE(f.extra_info, CAST('{}' AS JSON)) as extra_info
                    FROM file f
                    WHERE f.deleted = 1 
                      AND (f.owner_id = ? OR JSON_CONTAINS(
                        JSON_EXTRACT(COALESCE(f.extra_info, CAST('{}' AS JSON)), '$.uploaders[*].user_id'),
                        CAST(? AS JSON)
                      ))
                    ORDER BY f.created_at DESC
                    LIMIT ? OFFSET ?
                    ",
                )
                .bind(oid)
                .bind(&user_id_json)
                .bind(i64::from(page_size))
                .bind(i64::from(offset))
                .fetch_all(&self.pool)
                .await?;
                
                let total_query = sqlx::query_scalar::<_, i64>(
                    r"
                    SELECT COUNT(*) FROM file f
                    WHERE f.deleted = 1 
                      AND (f.owner_id = ? OR JSON_CONTAINS(
                        JSON_EXTRACT(COALESCE(f.extra_info, CAST('{}' AS JSON)), '$.uploaders[*].user_id'),
                        CAST(? AS JSON)
                      ))
                    ",
                )
                .bind(oid)
                .bind(&user_id_json)
                .fetch_one(&self.pool)
                .await?;
                
                #[allow(clippy::cast_sign_loss)]
                let total = total_query.max(0) as u64;
                (files_query, total)
            }
            // 情况9: search + tag_id + category_id
            (None, Some(ref s), Some(tid), Some(cid)) => {
                let search_pattern = format!("%{s}%");
                let files_query = sqlx::query_as::<_, FileModel>(
                    r"
                    SELECT DISTINCT f.id, f.name, f.extension, f.size, f.mime_type, f.data, f.hash_md5, 
                           f.created_at, f.updated_at, f.deleted, f.deleted_at, f.owner_id, 
                           COALESCE(f.extra_info, CAST('{}' AS JSON)) as extra_info
                    FROM file f
                    INNER JOIN file_tag_relation ftr ON f.id = ftr.file_id
                    INNER JOIN file_category_relation fcr ON f.id = fcr.file_id
                    WHERE f.deleted = 1 
                      AND (f.name LIKE ? OR f.extension LIKE ? 
                           OR CAST(JSON_EXTRACT(COALESCE(f.extra_info, CAST('{}' AS JSON)), '$.uploaders[*].album') AS CHAR) LIKE ?
                           OR CAST(JSON_EXTRACT(COALESCE(f.extra_info, CAST('{}' AS JSON)), '$.uploaders[*].subject') AS CHAR) LIKE ?)
                      AND ftr.tag_id = ? AND fcr.category_id = ?
                    ORDER BY f.created_at DESC
                    LIMIT ? OFFSET ?
                    ",
                )
                .bind(&search_pattern)
                .bind(&search_pattern)
                .bind(&search_pattern)
                .bind(&search_pattern)
                .bind(tid)
                .bind(cid)
                .bind(i64::from(page_size))
                .bind(i64::from(offset))
                .fetch_all(&self.pool)
                .await?;
                
                let total_query = sqlx::query_scalar::<_, i64>(
                    r"
                    SELECT COUNT(DISTINCT f.id)
                    FROM file f
                    INNER JOIN file_tag_relation ftr ON f.id = ftr.file_id
                    INNER JOIN file_category_relation fcr ON f.id = fcr.file_id
                    WHERE f.deleted = 1 
                      AND (f.name LIKE ? OR f.extension LIKE ? 
                           OR CAST(JSON_EXTRACT(COALESCE(f.extra_info, CAST('{}' AS JSON)), '$.uploaders[*].album') AS CHAR) LIKE ?
                           OR CAST(JSON_EXTRACT(COALESCE(f.extra_info, CAST('{}' AS JSON)), '$.uploaders[*].subject') AS CHAR) LIKE ?)
                      AND ftr.tag_id = ? AND fcr.category_id = ?
                    ",
                )
                .bind(&search_pattern)
                .bind(&search_pattern)
                .bind(&search_pattern)
                .bind(&search_pattern)
                .bind(tid)
                .bind(cid)
                .fetch_one(&self.pool)
                .await?;
                
                #[allow(clippy::cast_sign_loss)]
                let total = total_query.max(0) as u64;
                (files_query, total)
            }
            // 情况10: search + tag_id
            (None, Some(ref s), Some(tid), None) => {
                let search_pattern = format!("%{s}%");
                let files_query = sqlx::query_as::<_, FileModel>(
                    r"
                    SELECT DISTINCT f.id, f.name, f.extension, f.size, f.mime_type, f.data, f.hash_md5, 
                           f.created_at, f.updated_at, f.deleted, f.deleted_at, f.owner_id, 
                           COALESCE(f.extra_info, CAST('{}' AS JSON)) as extra_info
                    FROM file f
                    INNER JOIN file_tag_relation ftr ON f.id = ftr.file_id
                    WHERE f.deleted = 1 
                      AND (f.name LIKE ? OR f.extension LIKE ? 
                           OR CAST(JSON_EXTRACT(COALESCE(f.extra_info, CAST('{}' AS JSON)), '$.uploaders[*].album') AS CHAR) LIKE ?
                           OR CAST(JSON_EXTRACT(COALESCE(f.extra_info, CAST('{}' AS JSON)), '$.uploaders[*].subject') AS CHAR) LIKE ?)
                      AND ftr.tag_id = ?
                    ORDER BY f.created_at DESC
                    LIMIT ? OFFSET ?
                    ",
                )
                .bind(&search_pattern)
                .bind(&search_pattern)
                .bind(&search_pattern)
                .bind(&search_pattern)
                .bind(tid)
                .bind(i64::from(page_size))
                .bind(i64::from(offset))
                .fetch_all(&self.pool)
                .await?;
                
                let total_query = sqlx::query_scalar::<_, i64>(
                    r"
                    SELECT COUNT(DISTINCT f.id)
                    FROM file f
                    INNER JOIN file_tag_relation ftr ON f.id = ftr.file_id
                    WHERE f.deleted = 1 
                      AND (f.name LIKE ? OR f.extension LIKE ? 
                           OR CAST(JSON_EXTRACT(COALESCE(f.extra_info, CAST('{}' AS JSON)), '$.uploaders[*].album') AS CHAR) LIKE ?
                           OR CAST(JSON_EXTRACT(COALESCE(f.extra_info, CAST('{}' AS JSON)), '$.uploaders[*].subject') AS CHAR) LIKE ?)
                      AND ftr.tag_id = ?
                    ",
                )
                .bind(&search_pattern)
                .bind(&search_pattern)
                .bind(&search_pattern)
                .bind(&search_pattern)
                .bind(tid)
                .fetch_one(&self.pool)
                .await?;
                
                #[allow(clippy::cast_sign_loss)]
                let total = total_query.max(0) as u64;
                (files_query, total)
            }
            // 情况11: search + category_id
            (None, Some(ref s), None, Some(cid)) => {
                let search_pattern = format!("%{s}%");
                let files_query = sqlx::query_as::<_, FileModel>(
                    r"
                    SELECT DISTINCT f.id, f.name, f.extension, f.size, f.mime_type, f.data, f.hash_md5, 
                           f.created_at, f.updated_at, f.deleted, f.deleted_at, f.owner_id, 
                           COALESCE(f.extra_info, CAST('{}' AS JSON)) as extra_info
                    FROM file f
                    INNER JOIN file_category_relation fcr ON f.id = fcr.file_id
                    WHERE f.deleted = 1 
                      AND (f.name LIKE ? OR f.extension LIKE ? 
                           OR CAST(JSON_EXTRACT(COALESCE(f.extra_info, CAST('{}' AS JSON)), '$.uploaders[*].album') AS CHAR) LIKE ?
                           OR CAST(JSON_EXTRACT(COALESCE(f.extra_info, CAST('{}' AS JSON)), '$.uploaders[*].subject') AS CHAR) LIKE ?)
                      AND fcr.category_id = ?
                    ORDER BY f.created_at DESC
                    LIMIT ? OFFSET ?
                    ",
                )
                .bind(&search_pattern)
                .bind(&search_pattern)
                .bind(&search_pattern)
                .bind(&search_pattern)
                .bind(cid)
                .bind(i64::from(page_size))
                .bind(i64::from(offset))
                .fetch_all(&self.pool)
                .await?;
                
                let total_query = sqlx::query_scalar::<_, i64>(
                    r"
                    SELECT COUNT(DISTINCT f.id)
                    FROM file f
                    INNER JOIN file_category_relation fcr ON f.id = fcr.file_id
                    WHERE f.deleted = 1 
                      AND (f.name LIKE ? OR f.extension LIKE ? 
                           OR CAST(JSON_EXTRACT(COALESCE(f.extra_info, CAST('{}' AS JSON)), '$.uploaders[*].album') AS CHAR) LIKE ?
                           OR CAST(JSON_EXTRACT(COALESCE(f.extra_info, CAST('{}' AS JSON)), '$.uploaders[*].subject') AS CHAR) LIKE ?)
                      AND fcr.category_id = ?
                    ",
                )
                .bind(&search_pattern)
                .bind(&search_pattern)
                .bind(&search_pattern)
                .bind(&search_pattern)
                .bind(cid)
                .fetch_one(&self.pool)
                .await?;
                
                #[allow(clippy::cast_sign_loss)]
                let total = total_query.max(0) as u64;
                (files_query, total)
            }
            // 情况12: search only
            (None, Some(ref s), None, None) => {
                let search_pattern = format!("%{s}%");
                let files_query = sqlx::query_as::<_, FileModel>(
                    r"
                    SELECT f.id, f.name, f.extension, f.size, f.mime_type, f.data, f.hash_md5, 
                           f.created_at, f.updated_at, f.deleted, f.deleted_at, f.owner_id, 
                           COALESCE(f.extra_info, JSON_OBJECT()) as extra_info
                    FROM file f
                    WHERE f.deleted = 1 AND (f.name LIKE ? OR f.extension LIKE ? 
                           OR CAST(JSON_EXTRACT(COALESCE(f.extra_info, CAST('{}' AS JSON)), '$.uploaders[*].album') AS CHAR) LIKE ?
                           OR CAST(JSON_EXTRACT(COALESCE(f.extra_info, CAST('{}' AS JSON)), '$.uploaders[*].subject') AS CHAR) LIKE ?)
                    ORDER BY f.created_at DESC
                    LIMIT ? OFFSET ?
                    ",
                )
                .bind(&search_pattern)
                .bind(&search_pattern)
                .bind(&search_pattern)
                .bind(&search_pattern)
                .bind(i64::from(page_size))
                .bind(i64::from(offset))
                .fetch_all(&self.pool)
                .await?;
                
                let total_query = sqlx::query_scalar::<_, i64>(
                    r"
                    SELECT COUNT(*) FROM file f
                    WHERE f.deleted = 1 AND (f.name LIKE ? OR f.extension LIKE ? 
                           OR CAST(JSON_EXTRACT(COALESCE(f.extra_info, CAST('{}' AS JSON)), '$.uploaders[*].album') AS CHAR) LIKE ?
                           OR CAST(JSON_EXTRACT(COALESCE(f.extra_info, CAST('{}' AS JSON)), '$.uploaders[*].subject') AS CHAR) LIKE ?)
                    ",
                )
                .bind(&search_pattern)
                .bind(&search_pattern)
                .bind(&search_pattern)
                .bind(&search_pattern)
                .fetch_one(&self.pool)
                .await?;
                
                #[allow(clippy::cast_sign_loss)]
                let total = total_query.max(0) as u64;
                (files_query, total)
            }
            // 情况13: tag_id + category_id
            (None, None, Some(tid), Some(cid)) => {
                let files_query = sqlx::query_as::<_, FileModel>(
                    r"
                    SELECT DISTINCT f.id, f.name, f.extension, f.size, f.mime_type, f.data, f.hash_md5, 
                           f.created_at, f.updated_at, f.deleted, f.deleted_at, f.owner_id, 
                           COALESCE(f.extra_info, CAST('{}' AS JSON)) as extra_info
                    FROM file f
                    INNER JOIN file_tag_relation ftr ON f.id = ftr.file_id
                    INNER JOIN file_category_relation fcr ON f.id = fcr.file_id
                    WHERE f.deleted = 1 
                      AND ftr.tag_id = ? AND fcr.category_id = ?
                    ORDER BY f.created_at DESC
                    LIMIT ? OFFSET ?
                    ",
                )
                .bind(tid)
                .bind(cid)
                .bind(i64::from(page_size))
                .bind(i64::from(offset))
                .fetch_all(&self.pool)
                .await?;
                
                let total_query = sqlx::query_scalar::<_, i64>(
                    r"
                    SELECT COUNT(DISTINCT f.id)
                    FROM file f
                    INNER JOIN file_tag_relation ftr ON f.id = ftr.file_id
                    INNER JOIN file_category_relation fcr ON f.id = fcr.file_id
                    WHERE f.deleted = 1 
                      AND ftr.tag_id = ? AND fcr.category_id = ?
                    ",
                )
                .bind(tid)
                .bind(cid)
                .fetch_one(&self.pool)
                .await?;
                
                #[allow(clippy::cast_sign_loss)]
                let total = total_query.max(0) as u64;
                (files_query, total)
            }
            // 情况14: tag_id only
            (None, None, Some(tid), None) => {
                let files_query = sqlx::query_as::<_, FileModel>(
                    r"
                    SELECT DISTINCT f.id, f.name, f.extension, f.size, f.mime_type, f.data, f.hash_md5, 
                           f.created_at, f.updated_at, f.deleted, f.deleted_at, f.owner_id, 
                           COALESCE(f.extra_info, CAST('{}' AS JSON)) as extra_info
                    FROM file f
                    INNER JOIN file_tag_relation ftr ON f.id = ftr.file_id
                    WHERE f.deleted = 1 AND ftr.tag_id = ?
                    ORDER BY f.created_at DESC
                    LIMIT ? OFFSET ?
                    ",
                )
                .bind(tid)
                .bind(i64::from(page_size))
                .bind(i64::from(offset))
                .fetch_all(&self.pool)
                .await?;
                
                let total_query = sqlx::query_scalar::<_, i64>(
                    r"
                    SELECT COUNT(DISTINCT f.id)
                    FROM file f
                    INNER JOIN file_tag_relation ftr ON f.id = ftr.file_id
                    WHERE f.deleted = 1 AND ftr.tag_id = ?
                    ",
                )
                .bind(tid)
                .fetch_one(&self.pool)
                .await?;
                
                #[allow(clippy::cast_sign_loss)]
                let total = total_query.max(0) as u64;
                (files_query, total)
            }
            // 情况15: category_id only
            (None, None, None, Some(cid)) => {
                let files_query = sqlx::query_as::<_, FileModel>(
                    r"
                    SELECT DISTINCT f.id, f.name, f.extension, f.size, f.mime_type, f.data, f.hash_md5, 
                           f.created_at, f.updated_at, f.deleted, f.deleted_at, f.owner_id, 
                           COALESCE(f.extra_info, CAST('{}' AS JSON)) as extra_info
                    FROM file f
                    INNER JOIN file_category_relation fcr ON f.id = fcr.file_id
                    WHERE f.deleted = 1 AND fcr.category_id = ?
                    ORDER BY f.created_at DESC
                    LIMIT ? OFFSET ?
                    ",
                )
                .bind(cid)
                .bind(i64::from(page_size))
                .bind(i64::from(offset))
                .fetch_all(&self.pool)
                .await?;
                
                let total_query = sqlx::query_scalar::<_, i64>(
                    r"
                    SELECT COUNT(DISTINCT f.id)
                    FROM file f
                    INNER JOIN file_category_relation fcr ON f.id = fcr.file_id
                    WHERE f.deleted = 1 AND fcr.category_id = ?
                    ",
                )
                .bind(cid)
                .fetch_one(&self.pool)
                .await?;
                
                #[allow(clippy::cast_sign_loss)]
                let total = total_query.max(0) as u64;
                (files_query, total)
            }
            // 情况16: 无任何过滤条件
            (None, None, None, None) => {
                let files_query = sqlx::query_as::<_, FileModel>(
                    r"
                    SELECT f.id, f.name, f.extension, f.size, f.mime_type, f.data, f.hash_md5, 
                           f.created_at, f.updated_at, f.deleted, f.deleted_at, f.owner_id, 
                           COALESCE(f.extra_info, JSON_OBJECT()) as extra_info
                    FROM file f
                    WHERE f.deleted = 1
                    ORDER BY f.created_at DESC
                    LIMIT ? OFFSET ?
                    ",
                )
                .bind(i64::from(page_size))
                .bind(i64::from(offset))
                .fetch_all(&self.pool)
                .await?;
                
                let total_query = sqlx::query_scalar::<_, i64>(
                    r"
                    SELECT COUNT(*) FROM file WHERE deleted = 1
                    ",
                )
                .fetch_one(&self.pool)
                .await?;
                
                #[allow(clippy::cast_sign_loss)]
                let total = total_query.max(0) as u64;
                (files_query, total)
            }
        };

        if let Some(oid) = owner_id {
            tracing::debug!("文件列表查询完成，owner_id: {}，返回 {} 个文件，总计: {}", oid, files.len(), total);
        }
        
        // 过滤：只返回用户在uploaders中deleted=1或不存在deleted键的文件（排除deleted=2和deleted=0）
        let filtered_files: Vec<FileModel> = if let Some(oid) = owner_id {
            files.into_iter().filter(|file| {
                // 如果是owner，且不在uploaders中，则显示
                if file.owner_id == oid {
                    if let Some(ref extra_info) = file.extra_info {
                        if let Some(uploaders) = extra_info.get("uploaders") {
                            if let Some(uploaders_array) = uploaders.as_array() {
                                // 检查用户在uploaders中的deleted状态
                                for uploader in uploaders_array {
                                    if let Some(uploader_obj) = uploader.as_object() {
                                        if let Some(uid) = uploader_obj.get("user_id").and_then(|v| v.as_u64()) {
                                            if uid == oid {
                                                // 获取deleted值（可能是数字1、2、0或不存在）
                                                let deleted_value = uploader_obj.get("deleted")
                                                    .and_then(|d| d.as_u64());
                                                // 只有deleted=1或不存在时才显示（排除deleted=2和deleted=0）
                                                return deleted_value.is_none() || deleted_value == Some(1);
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                    // owner不在uploaders中，显示
                    return true;
                }
                
                // 如果不是owner，检查是否在uploaders中且deleted=1或不存在
                if let Some(ref extra_info) = file.extra_info {
                    if let Some(uploaders) = extra_info.get("uploaders") {
                        if let Some(uploaders_array) = uploaders.as_array() {
                            for uploader in uploaders_array {
                                if let Some(uploader_obj) = uploader.as_object() {
                                    if let Some(uid) = uploader_obj.get("user_id").and_then(|v| v.as_u64()) {
                                        if uid == oid {
                                            // 获取deleted值（可能是数字1、2、0或不存在）
                                            let deleted_value = uploader_obj.get("deleted")
                                                .and_then(|d| d.as_u64());
                                            // 只有deleted=1或不存在时才显示（排除deleted=2和deleted=0）
                                            return deleted_value.is_none() || deleted_value == Some(1);
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
                false
            }).collect()
        } else {
            files
        };
        
        #[allow(clippy::cast_sign_loss)]
        let filtered_total = filtered_files.len() as u64;
        
        Ok((filtered_files, filtered_total))
    }

    /// 查询用户回收站文件列表（deleted=1，但用户在uploaders中deleted=2）
    pub async fn list_user_recycle_bin_files(
        &self,
        user_id: u64,
        search: Option<String>,
        tag_id: Option<u64>,
        category_id: Option<u64>,
        page: u32,
        page_size: u32,
    ) -> Result<(Vec<FileModel>, u64), AppError> {
        let offset = (page - 1) * page_size;
        let user_id_json = serde_json::json!(user_id).to_string();
        
        // 直接查询数据库，查找 deleted=1 且用户在 uploaders 中 deleted=2 的文件
        // 使用 JSON 查询来过滤
        let (files, total) = match (search, tag_id, category_id) {
            (Some(ref s), Some(tid), Some(cid)) => {
                let search_pattern = format!("%{s}%");
                // 查询 deleted=1 的文件，然后在应用层过滤 uploaders 中 deleted=2 的记录
                let files_query = sqlx::query_as::<_, FileModel>(
                    r"
                    SELECT DISTINCT f.id, f.name, f.extension, f.size, f.mime_type, f.data, f.hash_md5, 
                           f.created_at, f.updated_at, f.deleted, f.deleted_at, f.owner_id, 
                           COALESCE(f.extra_info, CAST('{}' AS JSON)) as extra_info
                    FROM file f
                    INNER JOIN file_tag_relation ftr ON f.id = ftr.file_id
                    INNER JOIN file_category_relation fcr ON f.id = fcr.file_id
                    WHERE f.deleted = 1 
                      AND (f.owner_id = ? OR JSON_CONTAINS(
                        JSON_EXTRACT(COALESCE(f.extra_info, CAST('{}' AS JSON)), '$.uploaders[*].user_id'),
                        CAST(? AS JSON)
                      ))
                      AND (f.name LIKE ? OR f.extension LIKE ? 
                           OR CAST(JSON_EXTRACT(COALESCE(f.extra_info, CAST('{}' AS JSON)), '$.uploaders[*].album') AS CHAR) LIKE ?
                           OR CAST(JSON_EXTRACT(COALESCE(f.extra_info, CAST('{}' AS JSON)), '$.uploaders[*].subject') AS CHAR) LIKE ?)
                      AND ftr.tag_id = ? AND fcr.category_id = ?
                    ORDER BY f.updated_at DESC
                    LIMIT ? OFFSET ?
                    ",
                )
                .bind(user_id)
                .bind(&user_id_json)
                .bind(&search_pattern)
                .bind(&search_pattern)
                .bind(&search_pattern)
                .bind(&search_pattern)
                .bind(tid)
                .bind(cid)
                .bind(i64::from(page_size * 10)) // 查询更多，因为需要过滤
                .bind(i64::from(offset))
                .fetch_all(&self.pool)
                .await?;
                
                // 过滤：只返回用户在uploaders中deleted=2的文件
                let filtered_files: Vec<FileModel> = files_query.into_iter().filter(|file| {
                    if let Some(ref extra_info) = file.extra_info {
                        if let Some(uploaders) = extra_info.get("uploaders") {
                            if let Some(uploaders_array) = uploaders.as_array() {
                                for uploader in uploaders_array {
                                    if let Some(uploader_obj) = uploader.as_object() {
                                        if let Some(uid) = uploader_obj.get("user_id").and_then(|v| v.as_u64()) {
                                            if uid == user_id {
                                                // 检查deleted是否为2
                                                return uploader_obj.get("deleted")
                                                    .and_then(|d| d.as_u64())
                                                    == Some(2);
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                    false
                }).collect();
                
                // 分页
                let offset_usize = offset as usize;
                let paginated_files = if offset_usize < filtered_files.len() {
                    let end = (offset_usize + page_size as usize).min(filtered_files.len());
                    filtered_files[offset_usize..end].to_vec()
                } else {
                    Vec::new()
                };
                
                // 计算总数需要查询所有符合条件的文件
                let all_files_query = sqlx::query_as::<_, FileModel>(
                    r"
                    SELECT DISTINCT f.id, f.name, f.extension, f.size, f.mime_type, f.data, f.hash_md5, 
                           f.created_at, f.updated_at, f.deleted, f.deleted_at, f.owner_id, 
                           COALESCE(f.extra_info, CAST('{}' AS JSON)) as extra_info
                    FROM file f
                    INNER JOIN file_tag_relation ftr ON f.id = ftr.file_id
                    INNER JOIN file_category_relation fcr ON f.id = fcr.file_id
                    WHERE f.deleted = 1 
                      AND (f.owner_id = ? OR JSON_CONTAINS(
                        JSON_EXTRACT(COALESCE(f.extra_info, CAST('{}' AS JSON)), '$.uploaders[*].user_id'),
                        CAST(? AS JSON)
                      ))
                      AND (f.name LIKE ? OR f.extension LIKE ? 
                           OR CAST(JSON_EXTRACT(COALESCE(f.extra_info, CAST('{}' AS JSON)), '$.uploaders[*].album') AS CHAR) LIKE ?
                           OR CAST(JSON_EXTRACT(COALESCE(f.extra_info, CAST('{}' AS JSON)), '$.uploaders[*].subject') AS CHAR) LIKE ?)
                      AND ftr.tag_id = ? AND fcr.category_id = ?
                    ",
                )
                .bind(user_id)
                .bind(&user_id_json)
                .bind(&search_pattern)
                .bind(&search_pattern)
                .bind(&search_pattern)
                .bind(&search_pattern)
                .bind(tid)
                .bind(cid)
                .fetch_all(&self.pool)
                .await?;
                
                let total_filtered: Vec<FileModel> = all_files_query.into_iter().filter(|file| {
                    if let Some(ref extra_info) = file.extra_info {
                        if let Some(uploaders) = extra_info.get("uploaders") {
                            if let Some(uploaders_array) = uploaders.as_array() {
                                for uploader in uploaders_array {
                                    if let Some(uploader_obj) = uploader.as_object() {
                                        if let Some(uid) = uploader_obj.get("user_id").and_then(|v| v.as_u64()) {
                                            if uid == user_id {
                                                return uploader_obj.get("deleted")
                                                    .and_then(|d| d.as_u64())
                                                    == Some(2);
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                    false
                }).collect();
                
                #[allow(clippy::cast_sign_loss)]
                let total = total_filtered.len() as u64;
                (paginated_files, total)
            }
            (Some(ref s), Some(tid), None) => {
                let search_pattern = format!("%{s}%");
                let files_query = sqlx::query_as::<_, FileModel>(
                    r"
                    SELECT DISTINCT f.id, f.name, f.extension, f.size, f.mime_type, f.data, f.hash_md5, 
                           f.created_at, f.updated_at, f.deleted, f.deleted_at, f.owner_id, 
                           COALESCE(f.extra_info, CAST('{}' AS JSON)) as extra_info
                    FROM file f
                    INNER JOIN file_tag_relation ftr ON f.id = ftr.file_id
                    WHERE f.deleted = 1 
                      AND (f.owner_id = ? OR JSON_CONTAINS(
                        JSON_EXTRACT(COALESCE(f.extra_info, CAST('{}' AS JSON)), '$.uploaders[*].user_id'),
                        CAST(? AS JSON)
                      ))
                      AND (f.name LIKE ? OR f.extension LIKE ? 
                           OR CAST(JSON_EXTRACT(COALESCE(f.extra_info, CAST('{}' AS JSON)), '$.uploaders[*].album') AS CHAR) LIKE ?
                           OR CAST(JSON_EXTRACT(COALESCE(f.extra_info, CAST('{}' AS JSON)), '$.uploaders[*].subject') AS CHAR) LIKE ?)
                      AND ftr.tag_id = ?
                    ORDER BY f.updated_at DESC
                    LIMIT ? OFFSET ?
                    ",
                )
                .bind(user_id)
                .bind(&user_id_json)
                .bind(&search_pattern)
                .bind(&search_pattern)
                .bind(&search_pattern)
                .bind(&search_pattern)
                .bind(tid)
                .bind(i64::from(page_size * 10))
                .bind(i64::from(offset))
                .fetch_all(&self.pool)
                .await?;
                
                let filtered_files: Vec<FileModel> = files_query.into_iter().filter(|file| {
                    if let Some(ref extra_info) = file.extra_info {
                        if let Some(uploaders) = extra_info.get("uploaders") {
                            if let Some(uploaders_array) = uploaders.as_array() {
                                for uploader in uploaders_array {
                                    if let Some(uploader_obj) = uploader.as_object() {
                                        if let Some(uid) = uploader_obj.get("user_id").and_then(|v| v.as_u64()) {
                                            if uid == user_id {
                                                return uploader_obj.get("deleted")
                                                    .and_then(|d| d.as_u64())
                                                    == Some(2);
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                    false
                }).collect();
                
                let offset_usize = offset as usize;
                let paginated_files = if offset_usize < filtered_files.len() {
                    let end = (offset_usize + page_size as usize).min(filtered_files.len());
                    filtered_files[offset_usize..end].to_vec()
                } else {
                    Vec::new()
                };
                
                let all_files_query = sqlx::query_as::<_, FileModel>(
                    r"
                    SELECT DISTINCT f.id, f.name, f.extension, f.size, f.mime_type, f.data, f.hash_md5, 
                           f.created_at, f.updated_at, f.deleted, f.deleted_at, f.owner_id, 
                           COALESCE(f.extra_info, CAST('{}' AS JSON)) as extra_info
                    FROM file f
                    INNER JOIN file_tag_relation ftr ON f.id = ftr.file_id
                    WHERE f.deleted = 1 
                      AND (f.owner_id = ? OR JSON_CONTAINS(
                        JSON_EXTRACT(COALESCE(f.extra_info, CAST('{}' AS JSON)), '$.uploaders[*].user_id'),
                        CAST(? AS JSON)
                      ))
                      AND (f.name LIKE ? OR f.extension LIKE ? 
                           OR CAST(JSON_EXTRACT(COALESCE(f.extra_info, CAST('{}' AS JSON)), '$.uploaders[*].album') AS CHAR) LIKE ?
                           OR CAST(JSON_EXTRACT(COALESCE(f.extra_info, CAST('{}' AS JSON)), '$.uploaders[*].subject') AS CHAR) LIKE ?)
                      AND ftr.tag_id = ?
                    ",
                )
                .bind(user_id)
                .bind(&user_id_json)
                .bind(&search_pattern)
                .bind(&search_pattern)
                .bind(&search_pattern)
                .bind(&search_pattern)
                .bind(tid)
                .fetch_all(&self.pool)
                .await?;
                
                let total_filtered: Vec<FileModel> = all_files_query.into_iter().filter(|file| {
                    if let Some(ref extra_info) = file.extra_info {
                        if let Some(uploaders) = extra_info.get("uploaders") {
                            if let Some(uploaders_array) = uploaders.as_array() {
                                for uploader in uploaders_array {
                                    if let Some(uploader_obj) = uploader.as_object() {
                                        if let Some(uid) = uploader_obj.get("user_id").and_then(|v| v.as_u64()) {
                                            if uid == user_id {
                                                return uploader_obj.get("deleted")
                                                    .and_then(|d| d.as_u64())
                                                    == Some(2);
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                    false
                }).collect();
                
                #[allow(clippy::cast_sign_loss)]
                let total = total_filtered.len() as u64;
                (paginated_files, total)
            }
            (Some(ref s), None, Some(cid)) => {
                let search_pattern = format!("%{s}%");
                let files_query = sqlx::query_as::<_, FileModel>(
                    r"
                    SELECT DISTINCT f.id, f.name, f.extension, f.size, f.mime_type, f.data, f.hash_md5, 
                           f.created_at, f.updated_at, f.deleted, f.deleted_at, f.owner_id, 
                           COALESCE(f.extra_info, CAST('{}' AS JSON)) as extra_info
                    FROM file f
                    INNER JOIN file_category_relation fcr ON f.id = fcr.file_id
                    WHERE f.deleted = 1 
                      AND (f.owner_id = ? OR JSON_CONTAINS(
                        JSON_EXTRACT(COALESCE(f.extra_info, CAST('{}' AS JSON)), '$.uploaders[*].user_id'),
                        CAST(? AS JSON)
                      ))
                      AND (f.name LIKE ? OR f.extension LIKE ? 
                           OR CAST(JSON_EXTRACT(COALESCE(f.extra_info, CAST('{}' AS JSON)), '$.uploaders[*].album') AS CHAR) LIKE ?
                           OR CAST(JSON_EXTRACT(COALESCE(f.extra_info, CAST('{}' AS JSON)), '$.uploaders[*].subject') AS CHAR) LIKE ?)
                      AND fcr.category_id = ?
                    ORDER BY f.updated_at DESC
                    LIMIT ? OFFSET ?
                    ",
                )
                .bind(user_id)
                .bind(&user_id_json)
                .bind(&search_pattern)
                .bind(&search_pattern)
                .bind(&search_pattern)
                .bind(&search_pattern)
                .bind(cid)
                .bind(i64::from(page_size * 10))
                .bind(i64::from(offset))
                .fetch_all(&self.pool)
                .await?;
                
                let filtered_files: Vec<FileModel> = files_query.into_iter().filter(|file| {
                    if let Some(ref extra_info) = file.extra_info {
                        if let Some(uploaders) = extra_info.get("uploaders") {
                            if let Some(uploaders_array) = uploaders.as_array() {
                                for uploader in uploaders_array {
                                    if let Some(uploader_obj) = uploader.as_object() {
                                        if let Some(uid) = uploader_obj.get("user_id").and_then(|v| v.as_u64()) {
                                            if uid == user_id {
                                                return uploader_obj.get("deleted")
                                                    .and_then(|d| d.as_u64())
                                                    == Some(2);
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                    false
                }).collect();
                
                let offset_usize = offset as usize;
                let paginated_files = if offset_usize < filtered_files.len() {
                    let end = (offset_usize + page_size as usize).min(filtered_files.len());
                    filtered_files[offset_usize..end].to_vec()
                } else {
                    Vec::new()
                };
                
                let all_files_query = sqlx::query_as::<_, FileModel>(
                    r"
                    SELECT DISTINCT f.id, f.name, f.extension, f.size, f.mime_type, f.data, f.hash_md5, 
                           f.created_at, f.updated_at, f.deleted, f.deleted_at, f.owner_id, 
                           COALESCE(f.extra_info, CAST('{}' AS JSON)) as extra_info
                    FROM file f
                    INNER JOIN file_category_relation fcr ON f.id = fcr.file_id
                    WHERE f.deleted = 1 
                      AND (f.owner_id = ? OR JSON_CONTAINS(
                        JSON_EXTRACT(COALESCE(f.extra_info, CAST('{}' AS JSON)), '$.uploaders[*].user_id'),
                        CAST(? AS JSON)
                      ))
                      AND (f.name LIKE ? OR f.extension LIKE ? 
                           OR CAST(JSON_EXTRACT(COALESCE(f.extra_info, CAST('{}' AS JSON)), '$.uploaders[*].album') AS CHAR) LIKE ?
                           OR CAST(JSON_EXTRACT(COALESCE(f.extra_info, CAST('{}' AS JSON)), '$.uploaders[*].subject') AS CHAR) LIKE ?)
                      AND fcr.category_id = ?
                    ",
                )
                .bind(user_id)
                .bind(&user_id_json)
                .bind(&search_pattern)
                .bind(&search_pattern)
                .bind(&search_pattern)
                .bind(&search_pattern)
                .bind(cid)
                .fetch_all(&self.pool)
                .await?;
                
                let total_filtered: Vec<FileModel> = all_files_query.into_iter().filter(|file| {
                    if let Some(ref extra_info) = file.extra_info {
                        if let Some(uploaders) = extra_info.get("uploaders") {
                            if let Some(uploaders_array) = uploaders.as_array() {
                                for uploader in uploaders_array {
                                    if let Some(uploader_obj) = uploader.as_object() {
                                        if let Some(uid) = uploader_obj.get("user_id").and_then(|v| v.as_u64()) {
                                            if uid == user_id {
                                                return uploader_obj.get("deleted")
                                                    .and_then(|d| d.as_u64())
                                                    == Some(2);
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                    false
                }).collect();
                
                #[allow(clippy::cast_sign_loss)]
                let total = total_filtered.len() as u64;
                (paginated_files, total)
            }
            (Some(ref s), None, None) => {
                let search_pattern = format!("%{s}%");
                let files_query = sqlx::query_as::<_, FileModel>(
                    r"
                    SELECT f.id, f.name, f.extension, f.size, f.mime_type, f.data, f.hash_md5, 
                           f.created_at, f.updated_at, f.deleted, f.deleted_at, f.owner_id, 
                           COALESCE(f.extra_info, CAST('{}' AS JSON)) as extra_info
                    FROM file f
                    WHERE f.deleted = 1 
                      AND (f.owner_id = ? OR JSON_CONTAINS(
                        JSON_EXTRACT(COALESCE(f.extra_info, CAST('{}' AS JSON)), '$.uploaders[*].user_id'),
                        CAST(? AS JSON)
                      ))
                      AND (f.name LIKE ? OR f.extension LIKE ? 
                           OR CAST(JSON_EXTRACT(COALESCE(f.extra_info, CAST('{}' AS JSON)), '$.uploaders[*].album') AS CHAR) LIKE ?
                           OR CAST(JSON_EXTRACT(COALESCE(f.extra_info, CAST('{}' AS JSON)), '$.uploaders[*].subject') AS CHAR) LIKE ?)
                    ORDER BY f.updated_at DESC
                    LIMIT ? OFFSET ?
                    ",
                )
                .bind(user_id)
                .bind(&user_id_json)
                .bind(&search_pattern)
                .bind(&search_pattern)
                .bind(&search_pattern)
                .bind(&search_pattern)
                .bind(i64::from(page_size * 10))
                .bind(i64::from(offset))
                .fetch_all(&self.pool)
                .await?;
                
                let filtered_files: Vec<FileModel> = files_query.into_iter().filter(|file| {
                    if let Some(ref extra_info) = file.extra_info {
                        if let Some(uploaders) = extra_info.get("uploaders") {
                            if let Some(uploaders_array) = uploaders.as_array() {
                                for uploader in uploaders_array {
                                    if let Some(uploader_obj) = uploader.as_object() {
                                        if let Some(uid) = uploader_obj.get("user_id").and_then(|v| v.as_u64()) {
                                            if uid == user_id {
                                                return uploader_obj.get("deleted")
                                                    .and_then(|d| d.as_u64())
                                                    == Some(2);
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                    false
                }).collect();
                
                let offset_usize = offset as usize;
                let paginated_files = if offset_usize < filtered_files.len() {
                    let end = (offset_usize + page_size as usize).min(filtered_files.len());
                    filtered_files[offset_usize..end].to_vec()
                } else {
                    Vec::new()
                };
                
                let all_files_query = sqlx::query_as::<_, FileModel>(
                    r"
                    SELECT f.id, f.name, f.extension, f.size, f.mime_type, f.data, f.hash_md5, 
                           f.created_at, f.updated_at, f.deleted, f.deleted_at, f.owner_id, 
                           COALESCE(f.extra_info, CAST('{}' AS JSON)) as extra_info
                    FROM file f
                    WHERE f.deleted = 1 
                      AND (f.owner_id = ? OR JSON_CONTAINS(
                        JSON_EXTRACT(COALESCE(f.extra_info, CAST('{}' AS JSON)), '$.uploaders[*].user_id'),
                        CAST(? AS JSON)
                      ))
                      AND (f.name LIKE ? OR f.extension LIKE ? 
                           OR CAST(JSON_EXTRACT(COALESCE(f.extra_info, CAST('{}' AS JSON)), '$.uploaders[*].album') AS CHAR) LIKE ?
                           OR CAST(JSON_EXTRACT(COALESCE(f.extra_info, CAST('{}' AS JSON)), '$.uploaders[*].subject') AS CHAR) LIKE ?)
                    ",
                )
                .bind(user_id)
                .bind(&user_id_json)
                .bind(&search_pattern)
                .bind(&search_pattern)
                .bind(&search_pattern)
                .bind(&search_pattern)
                .fetch_all(&self.pool)
                .await?;
                
                let total_filtered: Vec<FileModel> = all_files_query.into_iter().filter(|file| {
                    if let Some(ref extra_info) = file.extra_info {
                        if let Some(uploaders) = extra_info.get("uploaders") {
                            if let Some(uploaders_array) = uploaders.as_array() {
                                for uploader in uploaders_array {
                                    if let Some(uploader_obj) = uploader.as_object() {
                                        if let Some(uid) = uploader_obj.get("user_id").and_then(|v| v.as_u64()) {
                                            if uid == user_id {
                                                return uploader_obj.get("deleted")
                                                    .and_then(|d| d.as_u64())
                                                    == Some(2);
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                    false
                }).collect();
                
                #[allow(clippy::cast_sign_loss)]
                let total = total_filtered.len() as u64;
                (paginated_files, total)
            }
            (None, Some(tid), Some(cid)) => {
                let files_query = sqlx::query_as::<_, FileModel>(
                    r"
                    SELECT DISTINCT f.id, f.name, f.extension, f.size, f.mime_type, f.data, f.hash_md5, 
                           f.created_at, f.updated_at, f.deleted, f.deleted_at, f.owner_id, 
                           COALESCE(f.extra_info, CAST('{}' AS JSON)) as extra_info
                    FROM file f
                    INNER JOIN file_tag_relation ftr ON f.id = ftr.file_id
                    INNER JOIN file_category_relation fcr ON f.id = fcr.file_id
                    WHERE f.deleted = 1 
                      AND (f.owner_id = ? OR JSON_CONTAINS(
                        JSON_EXTRACT(COALESCE(f.extra_info, CAST('{}' AS JSON)), '$.uploaders[*].user_id'),
                        CAST(? AS JSON)
                      ))
                      AND ftr.tag_id = ? AND fcr.category_id = ?
                    ORDER BY f.updated_at DESC
                    LIMIT ? OFFSET ?
                    ",
                )
                .bind(user_id)
                .bind(&user_id_json)
                .bind(tid)
                .bind(cid)
                .bind(i64::from(page_size * 10))
                .bind(i64::from(offset))
                .fetch_all(&self.pool)
                .await?;
                
                let filtered_files: Vec<FileModel> = files_query.into_iter().filter(|file| {
                    if let Some(ref extra_info) = file.extra_info {
                        if let Some(uploaders) = extra_info.get("uploaders") {
                            if let Some(uploaders_array) = uploaders.as_array() {
                                for uploader in uploaders_array {
                                    if let Some(uploader_obj) = uploader.as_object() {
                                        if let Some(uid) = uploader_obj.get("user_id").and_then(|v| v.as_u64()) {
                                            if uid == user_id {
                                                return uploader_obj.get("deleted")
                                                    .and_then(|d| d.as_u64())
                                                    == Some(2);
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                    false
                }).collect();
                
                let offset_usize = offset as usize;
                let paginated_files = if offset_usize < filtered_files.len() {
                    let end = (offset_usize + page_size as usize).min(filtered_files.len());
                    filtered_files[offset_usize..end].to_vec()
                } else {
                    Vec::new()
                };
                
                let all_files_query = sqlx::query_as::<_, FileModel>(
                    r"
                    SELECT DISTINCT f.id, f.name, f.extension, f.size, f.mime_type, f.data, f.hash_md5, 
                           f.created_at, f.updated_at, f.deleted, f.deleted_at, f.owner_id, 
                           COALESCE(f.extra_info, CAST('{}' AS JSON)) as extra_info
                    FROM file f
                    INNER JOIN file_tag_relation ftr ON f.id = ftr.file_id
                    INNER JOIN file_category_relation fcr ON f.id = fcr.file_id
                    WHERE f.deleted = 1 
                      AND (f.owner_id = ? OR JSON_CONTAINS(
                        JSON_EXTRACT(COALESCE(f.extra_info, CAST('{}' AS JSON)), '$.uploaders[*].user_id'),
                        CAST(? AS JSON)
                      ))
                      AND ftr.tag_id = ? AND fcr.category_id = ?
                    ",
                )
                .bind(user_id)
                .bind(&user_id_json)
                .bind(tid)
                .bind(cid)
                .fetch_all(&self.pool)
                .await?;
                
                let total_filtered: Vec<FileModel> = all_files_query.into_iter().filter(|file| {
                    if let Some(ref extra_info) = file.extra_info {
                        if let Some(uploaders) = extra_info.get("uploaders") {
                            if let Some(uploaders_array) = uploaders.as_array() {
                                for uploader in uploaders_array {
                                    if let Some(uploader_obj) = uploader.as_object() {
                                        if let Some(uid) = uploader_obj.get("user_id").and_then(|v| v.as_u64()) {
                                            if uid == user_id {
                                                return uploader_obj.get("deleted")
                                                    .and_then(|d| d.as_u64())
                                                    == Some(2);
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                    false
                }).collect();
                
                #[allow(clippy::cast_sign_loss)]
                let total = total_filtered.len() as u64;
                (paginated_files, total)
            }
            (None, Some(tid), None) => {
                let files_query = sqlx::query_as::<_, FileModel>(
                    r"
                    SELECT DISTINCT f.id, f.name, f.extension, f.size, f.mime_type, f.data, f.hash_md5, 
                           f.created_at, f.updated_at, f.deleted, f.deleted_at, f.owner_id, 
                           COALESCE(f.extra_info, CAST('{}' AS JSON)) as extra_info
                    FROM file f
                    INNER JOIN file_tag_relation ftr ON f.id = ftr.file_id
                    WHERE f.deleted = 1 
                      AND (f.owner_id = ? OR JSON_CONTAINS(
                        JSON_EXTRACT(COALESCE(f.extra_info, CAST('{}' AS JSON)), '$.uploaders[*].user_id'),
                        CAST(? AS JSON)
                      ))
                      AND ftr.tag_id = ?
                    ORDER BY f.updated_at DESC
                    LIMIT ? OFFSET ?
                    ",
                )
                .bind(user_id)
                .bind(&user_id_json)
                .bind(tid)
                .bind(i64::from(page_size * 10))
                .bind(i64::from(offset))
                .fetch_all(&self.pool)
                .await?;
                
                let filtered_files: Vec<FileModel> = files_query.into_iter().filter(|file| {
                    if let Some(ref extra_info) = file.extra_info {
                        if let Some(uploaders) = extra_info.get("uploaders") {
                            if let Some(uploaders_array) = uploaders.as_array() {
                                for uploader in uploaders_array {
                                    if let Some(uploader_obj) = uploader.as_object() {
                                        if let Some(uid) = uploader_obj.get("user_id").and_then(|v| v.as_u64()) {
                                            if uid == user_id {
                                                return uploader_obj.get("deleted")
                                                    .and_then(|d| d.as_u64())
                                                    == Some(2);
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                    false
                }).collect();
                
                let offset_usize = offset as usize;
                let paginated_files = if offset_usize < filtered_files.len() {
                    let end = (offset_usize + page_size as usize).min(filtered_files.len());
                    filtered_files[offset_usize..end].to_vec()
                } else {
                    Vec::new()
                };
                
                let all_files_query = sqlx::query_as::<_, FileModel>(
                    r"
                    SELECT DISTINCT f.id, f.name, f.extension, f.size, f.mime_type, f.data, f.hash_md5, 
                           f.created_at, f.updated_at, f.deleted, f.deleted_at, f.owner_id, 
                           COALESCE(f.extra_info, CAST('{}' AS JSON)) as extra_info
                    FROM file f
                    INNER JOIN file_tag_relation ftr ON f.id = ftr.file_id
                    WHERE f.deleted = 1 
                      AND (f.owner_id = ? OR JSON_CONTAINS(
                        JSON_EXTRACT(COALESCE(f.extra_info, CAST('{}' AS JSON)), '$.uploaders[*].user_id'),
                        CAST(? AS JSON)
                      ))
                      AND ftr.tag_id = ?
                    ",
                )
                .bind(user_id)
                .bind(&user_id_json)
                .bind(tid)
                .fetch_all(&self.pool)
                .await?;
                
                let total_filtered: Vec<FileModel> = all_files_query.into_iter().filter(|file| {
                    if let Some(ref extra_info) = file.extra_info {
                        if let Some(uploaders) = extra_info.get("uploaders") {
                            if let Some(uploaders_array) = uploaders.as_array() {
                                for uploader in uploaders_array {
                                    if let Some(uploader_obj) = uploader.as_object() {
                                        if let Some(uid) = uploader_obj.get("user_id").and_then(|v| v.as_u64()) {
                                            if uid == user_id {
                                                return uploader_obj.get("deleted")
                                                    .and_then(|d| d.as_u64())
                                                    == Some(2);
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                    false
                }).collect();
                
                #[allow(clippy::cast_sign_loss)]
                let total = total_filtered.len() as u64;
                (paginated_files, total)
            }
            (None, None, Some(cid)) => {
                let files_query = sqlx::query_as::<_, FileModel>(
                    r"
                    SELECT DISTINCT f.id, f.name, f.extension, f.size, f.mime_type, f.data, f.hash_md5, 
                           f.created_at, f.updated_at, f.deleted, f.deleted_at, f.owner_id, 
                           COALESCE(f.extra_info, CAST('{}' AS JSON)) as extra_info
                    FROM file f
                    INNER JOIN file_category_relation fcr ON f.id = fcr.file_id
                    WHERE f.deleted = 1 
                      AND (f.owner_id = ? OR JSON_CONTAINS(
                        JSON_EXTRACT(COALESCE(f.extra_info, CAST('{}' AS JSON)), '$.uploaders[*].user_id'),
                        CAST(? AS JSON)
                      ))
                      AND fcr.category_id = ?
                    ORDER BY f.updated_at DESC
                    LIMIT ? OFFSET ?
                    ",
                )
                .bind(user_id)
                .bind(&user_id_json)
                .bind(cid)
                .bind(i64::from(page_size * 10))
                .bind(i64::from(offset))
                .fetch_all(&self.pool)
                .await?;
                
                let filtered_files: Vec<FileModel> = files_query.into_iter().filter(|file| {
                    if let Some(ref extra_info) = file.extra_info {
                        if let Some(uploaders) = extra_info.get("uploaders") {
                            if let Some(uploaders_array) = uploaders.as_array() {
                                for uploader in uploaders_array {
                                    if let Some(uploader_obj) = uploader.as_object() {
                                        if let Some(uid) = uploader_obj.get("user_id").and_then(|v| v.as_u64()) {
                                            if uid == user_id {
                                                return uploader_obj.get("deleted")
                                                    .and_then(|d| d.as_u64())
                                                    == Some(2);
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                    false
                }).collect();
                
                let offset_usize = offset as usize;
                let paginated_files = if offset_usize < filtered_files.len() {
                    let end = (offset_usize + page_size as usize).min(filtered_files.len());
                    filtered_files[offset_usize..end].to_vec()
                } else {
                    Vec::new()
                };
                
                let all_files_query = sqlx::query_as::<_, FileModel>(
                    r"
                    SELECT DISTINCT f.id, f.name, f.extension, f.size, f.mime_type, f.data, f.hash_md5, 
                           f.created_at, f.updated_at, f.deleted, f.deleted_at, f.owner_id, 
                           COALESCE(f.extra_info, CAST('{}' AS JSON)) as extra_info
                    FROM file f
                    INNER JOIN file_category_relation fcr ON f.id = fcr.file_id
                    WHERE f.deleted = 1 
                      AND (f.owner_id = ? OR JSON_CONTAINS(
                        JSON_EXTRACT(COALESCE(f.extra_info, CAST('{}' AS JSON)), '$.uploaders[*].user_id'),
                        CAST(? AS JSON)
                      ))
                      AND fcr.category_id = ?
                    ",
                )
                .bind(user_id)
                .bind(&user_id_json)
                .bind(cid)
                .fetch_all(&self.pool)
                .await?;
                
                let total_filtered: Vec<FileModel> = all_files_query.into_iter().filter(|file| {
                    if let Some(ref extra_info) = file.extra_info {
                        if let Some(uploaders) = extra_info.get("uploaders") {
                            if let Some(uploaders_array) = uploaders.as_array() {
                                for uploader in uploaders_array {
                                    if let Some(uploader_obj) = uploader.as_object() {
                                        if let Some(uid) = uploader_obj.get("user_id").and_then(|v| v.as_u64()) {
                                            if uid == user_id {
                                                return uploader_obj.get("deleted")
                                                    .and_then(|d| d.as_u64())
                                                    == Some(2);
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                    false
                }).collect();
                
                #[allow(clippy::cast_sign_loss)]
                let total = total_filtered.len() as u64;
                (paginated_files, total)
            }
            (None, None, None) => {
                let files_query = sqlx::query_as::<_, FileModel>(
                    r"
                    SELECT f.id, f.name, f.extension, f.size, f.mime_type, f.data, f.hash_md5, 
                           f.created_at, f.updated_at, f.deleted, f.deleted_at, f.owner_id, 
                           COALESCE(f.extra_info, CAST('{}' AS JSON)) as extra_info
                    FROM file f
                    WHERE f.deleted = 1 
                      AND (f.owner_id = ? OR JSON_CONTAINS(
                        JSON_EXTRACT(COALESCE(f.extra_info, CAST('{}' AS JSON)), '$.uploaders[*].user_id'),
                        CAST(? AS JSON)
                      ))
                    ORDER BY f.updated_at DESC
                    LIMIT ? OFFSET ?
                    ",
                )
                .bind(user_id)
                .bind(&user_id_json)
                .bind(i64::from(page_size * 10))
                .bind(i64::from(offset))
                .fetch_all(&self.pool)
                .await?;
                
                let filtered_files: Vec<FileModel> = files_query.into_iter().filter(|file| {
                    if let Some(ref extra_info) = file.extra_info {
                        if let Some(uploaders) = extra_info.get("uploaders") {
                            if let Some(uploaders_array) = uploaders.as_array() {
                                for uploader in uploaders_array {
                                    if let Some(uploader_obj) = uploader.as_object() {
                                        if let Some(uid) = uploader_obj.get("user_id").and_then(|v| v.as_u64()) {
                                            if uid == user_id {
                                                return uploader_obj.get("deleted")
                                                    .and_then(|d| d.as_u64())
                                                    == Some(2);
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                    false
                }).collect();
                
                let offset_usize = offset as usize;
                let paginated_files = if offset_usize < filtered_files.len() {
                    let end = (offset_usize + page_size as usize).min(filtered_files.len());
                    filtered_files[offset_usize..end].to_vec()
                } else {
                    Vec::new()
                };
                
                let all_files_query = sqlx::query_as::<_, FileModel>(
                    r"
                    SELECT f.id, f.name, f.extension, f.size, f.mime_type, f.data, f.hash_md5, 
                           f.created_at, f.updated_at, f.deleted, f.deleted_at, f.owner_id, 
                           COALESCE(f.extra_info, CAST('{}' AS JSON)) as extra_info
                    FROM file f
                    WHERE f.deleted = 1 
                      AND (f.owner_id = ? OR JSON_CONTAINS(
                        JSON_EXTRACT(COALESCE(f.extra_info, CAST('{}' AS JSON)), '$.uploaders[*].user_id'),
                        CAST(? AS JSON)
                      ))
                    ",
                )
                .bind(user_id)
                .bind(&user_id_json)
                .fetch_all(&self.pool)
                .await?;
                
                let total_filtered: Vec<FileModel> = all_files_query.into_iter().filter(|file| {
                    if let Some(ref extra_info) = file.extra_info {
                        if let Some(uploaders) = extra_info.get("uploaders") {
                            if let Some(uploaders_array) = uploaders.as_array() {
                                for uploader in uploaders_array {
                                    if let Some(uploader_obj) = uploader.as_object() {
                                        if let Some(uid) = uploader_obj.get("user_id").and_then(|v| v.as_u64()) {
                                            if uid == user_id {
                                                return uploader_obj.get("deleted")
                                                    .and_then(|d| d.as_u64())
                                                    == Some(2);
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                    false
                }).collect();
                
                #[allow(clippy::cast_sign_loss)]
                let total = total_filtered.len() as u64;
                (paginated_files, total)
            }
        };
        
        Ok((files, total))
    }

    /// 查询最终回收站文件列表（deleted=2）
    pub async fn list_final_recycle_bin_files(
        &self,
        user_id: u64,
        search: Option<String>,
        tag_id: Option<u64>,
        category_id: Option<u64>,
        page: u32,
        page_size: u32,
    ) -> Result<(Vec<FileModel>, u64), AppError> {
        let offset = (page - 1) * page_size;
        let user_id_json = serde_json::json!(user_id).to_string();
        
        // 构建查询条件
        let (files, total) = match (search, tag_id, category_id) {
            (Some(ref s), Some(tid), Some(cid)) => {
                let search_pattern = format!("%{s}%");
                let files_query = sqlx::query_as::<_, FileModel>(
                    r"
                    SELECT DISTINCT f.id, f.name, f.extension, f.size, f.mime_type, f.data, f.hash_md5, 
                           f.created_at, f.updated_at, f.deleted, f.deleted_at, f.owner_id, 
                           COALESCE(f.extra_info, CAST('{}' AS JSON)) as extra_info
                    FROM file f
                    INNER JOIN file_tag_relation ftr ON f.id = ftr.file_id
                    INNER JOIN file_category_relation fcr ON f.id = fcr.file_id
                    WHERE f.deleted = 2 
                      AND (f.owner_id = ? OR JSON_CONTAINS(
                        JSON_EXTRACT(COALESCE(f.extra_info, CAST('{}' AS JSON)), '$.uploaders[*].user_id'),
                        CAST(? AS JSON)
                      ))
                      AND (f.name LIKE ? OR f.extension LIKE ? 
                           OR CAST(JSON_EXTRACT(COALESCE(f.extra_info, CAST('{}' AS JSON)), '$.uploaders[*].album') AS CHAR) LIKE ?
                           OR CAST(JSON_EXTRACT(COALESCE(f.extra_info, CAST('{}' AS JSON)), '$.uploaders[*].subject') AS CHAR) LIKE ?)
                      AND ftr.tag_id = ? AND fcr.category_id = ?
                    ORDER BY f.deleted_at DESC
                    LIMIT ? OFFSET ?
                    ",
                )
                .bind(user_id)
                .bind(&user_id_json)
                .bind(&search_pattern)
                .bind(&search_pattern)
                .bind(&search_pattern)
                .bind(&search_pattern)
                .bind(tid)
                .bind(cid)
                .bind(i64::from(page_size))
                .bind(i64::from(offset))
                .fetch_all(&self.pool)
                .await?;
                
                let total_query = sqlx::query_scalar::<_, i64>(
                    r"
                    SELECT COUNT(DISTINCT f.id)
                    FROM file f
                    INNER JOIN file_tag_relation ftr ON f.id = ftr.file_id
                    INNER JOIN file_category_relation fcr ON f.id = fcr.file_id
                    WHERE f.deleted = 2 
                      AND (f.owner_id = ? OR JSON_CONTAINS(
                        JSON_EXTRACT(COALESCE(f.extra_info, CAST('{}' AS JSON)), '$.uploaders[*].user_id'),
                        CAST(? AS JSON)
                      ))
                      AND (f.name LIKE ? OR f.extension LIKE ? 
                           OR CAST(JSON_EXTRACT(COALESCE(f.extra_info, CAST('{}' AS JSON)), '$.uploaders[*].album') AS CHAR) LIKE ?
                           OR CAST(JSON_EXTRACT(COALESCE(f.extra_info, CAST('{}' AS JSON)), '$.uploaders[*].subject') AS CHAR) LIKE ?)
                      AND ftr.tag_id = ? AND fcr.category_id = ?
                    ",
                )
                .bind(user_id)
                .bind(&user_id_json)
                .bind(&search_pattern)
                .bind(&search_pattern)
                .bind(&search_pattern)
                .bind(&search_pattern)
                .bind(tid)
                .bind(cid)
                .fetch_one(&self.pool)
                .await?;
                
                #[allow(clippy::cast_sign_loss)]
                let total = total_query.max(0) as u64;
                (files_query, total)
            }
            (Some(ref s), Some(tid), None) => {
                let search_pattern = format!("%{s}%");
                let files_query = sqlx::query_as::<_, FileModel>(
                    r"
                    SELECT DISTINCT f.id, f.name, f.extension, f.size, f.mime_type, f.data, f.hash_md5, 
                           f.created_at, f.updated_at, f.deleted, f.deleted_at, f.owner_id, 
                           COALESCE(f.extra_info, CAST('{}' AS JSON)) as extra_info
                    FROM file f
                    INNER JOIN file_tag_relation ftr ON f.id = ftr.file_id
                    WHERE f.deleted = 2 
                      AND (f.owner_id = ? OR JSON_CONTAINS(
                        JSON_EXTRACT(COALESCE(f.extra_info, CAST('{}' AS JSON)), '$.uploaders[*].user_id'),
                        CAST(? AS JSON)
                      ))
                      AND (f.name LIKE ? OR f.extension LIKE ? 
                           OR CAST(JSON_EXTRACT(COALESCE(f.extra_info, CAST('{}' AS JSON)), '$.uploaders[*].album') AS CHAR) LIKE ?
                           OR CAST(JSON_EXTRACT(COALESCE(f.extra_info, CAST('{}' AS JSON)), '$.uploaders[*].subject') AS CHAR) LIKE ?)
                      AND ftr.tag_id = ?
                    ORDER BY f.deleted_at DESC
                    LIMIT ? OFFSET ?
                    ",
                )
                .bind(user_id)
                .bind(&user_id_json)
                .bind(&search_pattern)
                .bind(&search_pattern)
                .bind(&search_pattern)
                .bind(&search_pattern)
                .bind(tid)
                .bind(i64::from(page_size))
                .bind(i64::from(offset))
                .fetch_all(&self.pool)
                .await?;
                
                let total_query = sqlx::query_scalar::<_, i64>(
                    r"
                    SELECT COUNT(DISTINCT f.id)
                    FROM file f
                    INNER JOIN file_tag_relation ftr ON f.id = ftr.file_id
                    WHERE f.deleted = 2 
                      AND (f.owner_id = ? OR JSON_CONTAINS(
                        JSON_EXTRACT(COALESCE(f.extra_info, CAST('{}' AS JSON)), '$.uploaders[*].user_id'),
                        CAST(? AS JSON)
                      ))
                      AND (f.name LIKE ? OR f.extension LIKE ? 
                           OR CAST(JSON_EXTRACT(COALESCE(f.extra_info, CAST('{}' AS JSON)), '$.uploaders[*].album') AS CHAR) LIKE ?
                           OR CAST(JSON_EXTRACT(COALESCE(f.extra_info, CAST('{}' AS JSON)), '$.uploaders[*].subject') AS CHAR) LIKE ?)
                      AND ftr.tag_id = ?
                    ",
                )
                .bind(user_id)
                .bind(&user_id_json)
                .bind(&search_pattern)
                .bind(&search_pattern)
                .bind(&search_pattern)
                .bind(&search_pattern)
                .bind(tid)
                .fetch_one(&self.pool)
                .await?;
                
                #[allow(clippy::cast_sign_loss)]
                let total = total_query.max(0) as u64;
                (files_query, total)
            }
            (Some(ref s), None, Some(cid)) => {
                let search_pattern = format!("%{s}%");
                let files_query = sqlx::query_as::<_, FileModel>(
                    r"
                    SELECT DISTINCT f.id, f.name, f.extension, f.size, f.mime_type, f.data, f.hash_md5, 
                           f.created_at, f.updated_at, f.deleted, f.deleted_at, f.owner_id, 
                           COALESCE(f.extra_info, CAST('{}' AS JSON)) as extra_info
                    FROM file f
                    INNER JOIN file_category_relation fcr ON f.id = fcr.file_id
                    WHERE f.deleted = 2 
                      AND (f.owner_id = ? OR JSON_CONTAINS(
                        JSON_EXTRACT(COALESCE(f.extra_info, CAST('{}' AS JSON)), '$.uploaders[*].user_id'),
                        CAST(? AS JSON)
                      ))
                      AND (f.name LIKE ? OR f.extension LIKE ? 
                           OR CAST(JSON_EXTRACT(COALESCE(f.extra_info, CAST('{}' AS JSON)), '$.uploaders[*].album') AS CHAR) LIKE ?
                           OR CAST(JSON_EXTRACT(COALESCE(f.extra_info, CAST('{}' AS JSON)), '$.uploaders[*].subject') AS CHAR) LIKE ?)
                      AND fcr.category_id = ?
                    ORDER BY f.deleted_at DESC
                    LIMIT ? OFFSET ?
                    ",
                )
                .bind(user_id)
                .bind(&user_id_json)
                .bind(&search_pattern)
                .bind(&search_pattern)
                .bind(&search_pattern)
                .bind(&search_pattern)
                .bind(cid)
                .bind(i64::from(page_size))
                .bind(i64::from(offset))
                .fetch_all(&self.pool)
                .await?;
                
                let total_query = sqlx::query_scalar::<_, i64>(
                    r"
                    SELECT COUNT(DISTINCT f.id)
                    FROM file f
                    INNER JOIN file_category_relation fcr ON f.id = fcr.file_id
                    WHERE f.deleted = 2 
                      AND (f.owner_id = ? OR JSON_CONTAINS(
                        JSON_EXTRACT(COALESCE(f.extra_info, CAST('{}' AS JSON)), '$.uploaders[*].user_id'),
                        CAST(? AS JSON)
                      ))
                      AND (f.name LIKE ? OR f.extension LIKE ? 
                           OR CAST(JSON_EXTRACT(COALESCE(f.extra_info, CAST('{}' AS JSON)), '$.uploaders[*].album') AS CHAR) LIKE ?
                           OR CAST(JSON_EXTRACT(COALESCE(f.extra_info, CAST('{}' AS JSON)), '$.uploaders[*].subject') AS CHAR) LIKE ?)
                      AND fcr.category_id = ?
                    ",
                )
                .bind(user_id)
                .bind(&user_id_json)
                .bind(&search_pattern)
                .bind(&search_pattern)
                .bind(&search_pattern)
                .bind(&search_pattern)
                .bind(cid)
                .fetch_one(&self.pool)
                .await?;
                
                #[allow(clippy::cast_sign_loss)]
                let total = total_query.max(0) as u64;
                (files_query, total)
            }
            (Some(ref s), None, None) => {
                let search_pattern = format!("%{s}%");
                let files_query = sqlx::query_as::<_, FileModel>(
                    r"
                    SELECT f.id, f.name, f.extension, f.size, f.mime_type, f.data, f.hash_md5, 
                           f.created_at, f.updated_at, f.deleted, f.deleted_at, f.owner_id, 
                           COALESCE(f.extra_info, CAST('{}' AS JSON)) as extra_info
                    FROM file f
                    WHERE f.deleted = 2 
                      AND (f.owner_id = ? OR JSON_CONTAINS(
                        JSON_EXTRACT(COALESCE(f.extra_info, CAST('{}' AS JSON)), '$.uploaders[*].user_id'),
                        CAST(? AS JSON)
                      ))
                      AND (f.name LIKE ? OR f.extension LIKE ? 
                           OR CAST(JSON_EXTRACT(COALESCE(f.extra_info, CAST('{}' AS JSON)), '$.uploaders[*].album') AS CHAR) LIKE ?
                           OR CAST(JSON_EXTRACT(COALESCE(f.extra_info, CAST('{}' AS JSON)), '$.uploaders[*].subject') AS CHAR) LIKE ?)
                    ORDER BY f.deleted_at DESC
                    LIMIT ? OFFSET ?
                    ",
                )
                .bind(user_id)
                .bind(&user_id_json)
                .bind(&search_pattern)
                .bind(&search_pattern)
                .bind(&search_pattern)
                .bind(&search_pattern)
                .bind(i64::from(page_size))
                .bind(i64::from(offset))
                .fetch_all(&self.pool)
                .await?;
                
                let total_query = sqlx::query_scalar::<_, i64>(
                    r"
                    SELECT COUNT(*) FROM file f
                    WHERE f.deleted = 2 
                      AND (f.owner_id = ? OR JSON_CONTAINS(
                        JSON_EXTRACT(COALESCE(f.extra_info, CAST('{}' AS JSON)), '$.uploaders[*].user_id'),
                        CAST(? AS JSON)
                      ))
                      AND (f.name LIKE ? OR f.extension LIKE ? 
                           OR CAST(JSON_EXTRACT(COALESCE(f.extra_info, CAST('{}' AS JSON)), '$.uploaders[*].album') AS CHAR) LIKE ?
                           OR CAST(JSON_EXTRACT(COALESCE(f.extra_info, CAST('{}' AS JSON)), '$.uploaders[*].subject') AS CHAR) LIKE ?)
                    ",
                )
                .bind(user_id)
                .bind(&user_id_json)
                .bind(&search_pattern)
                .bind(&search_pattern)
                .bind(&search_pattern)
                .bind(&search_pattern)
                .fetch_one(&self.pool)
                .await?;
                
                #[allow(clippy::cast_sign_loss)]
                let total = total_query.max(0) as u64;
                (files_query, total)
            }
            (None, Some(tid), Some(cid)) => {
                let files_query = sqlx::query_as::<_, FileModel>(
                    r"
                    SELECT DISTINCT f.id, f.name, f.extension, f.size, f.mime_type, f.data, f.hash_md5, 
                           f.created_at, f.updated_at, f.deleted, f.deleted_at, f.owner_id, 
                           COALESCE(f.extra_info, CAST('{}' AS JSON)) as extra_info
                    FROM file f
                    INNER JOIN file_tag_relation ftr ON f.id = ftr.file_id
                    INNER JOIN file_category_relation fcr ON f.id = fcr.file_id
                    WHERE f.deleted = 2 
                      AND (f.owner_id = ? OR JSON_CONTAINS(
                        JSON_EXTRACT(COALESCE(f.extra_info, CAST('{}' AS JSON)), '$.uploaders[*].user_id'),
                        CAST(? AS JSON)
                      ))
                      AND ftr.tag_id = ? AND fcr.category_id = ?
                    ORDER BY f.deleted_at DESC
                    LIMIT ? OFFSET ?
                    ",
                )
                .bind(user_id)
                .bind(&user_id_json)
                .bind(tid)
                .bind(cid)
                .bind(i64::from(page_size))
                .bind(i64::from(offset))
                .fetch_all(&self.pool)
                .await?;
                
                let total_query = sqlx::query_scalar::<_, i64>(
                    r"
                    SELECT COUNT(DISTINCT f.id)
                    FROM file f
                    INNER JOIN file_tag_relation ftr ON f.id = ftr.file_id
                    INNER JOIN file_category_relation fcr ON f.id = fcr.file_id
                    WHERE f.deleted = 2 
                      AND (f.owner_id = ? OR JSON_CONTAINS(
                        JSON_EXTRACT(COALESCE(f.extra_info, CAST('{}' AS JSON)), '$.uploaders[*].user_id'),
                        CAST(? AS JSON)
                      ))
                      AND ftr.tag_id = ? AND fcr.category_id = ?
                    ",
                )
                .bind(user_id)
                .bind(&user_id_json)
                .bind(tid)
                .bind(cid)
                .fetch_one(&self.pool)
                .await?;
                
                #[allow(clippy::cast_sign_loss)]
                let total = total_query.max(0) as u64;
                (files_query, total)
            }
            (None, Some(tid), None) => {
                let files_query = sqlx::query_as::<_, FileModel>(
                    r"
                    SELECT DISTINCT f.id, f.name, f.extension, f.size, f.mime_type, f.data, f.hash_md5, 
                           f.created_at, f.updated_at, f.deleted, f.deleted_at, f.owner_id, 
                           COALESCE(f.extra_info, CAST('{}' AS JSON)) as extra_info
                    FROM file f
                    INNER JOIN file_tag_relation ftr ON f.id = ftr.file_id
                    WHERE f.deleted = 2 
                      AND (f.owner_id = ? OR JSON_CONTAINS(
                        JSON_EXTRACT(COALESCE(f.extra_info, CAST('{}' AS JSON)), '$.uploaders[*].user_id'),
                        CAST(? AS JSON)
                      ))
                      AND ftr.tag_id = ?
                    ORDER BY f.deleted_at DESC
                    LIMIT ? OFFSET ?
                    ",
                )
                .bind(user_id)
                .bind(&user_id_json)
                .bind(tid)
                .bind(i64::from(page_size))
                .bind(i64::from(offset))
                .fetch_all(&self.pool)
                .await?;
                
                let total_query = sqlx::query_scalar::<_, i64>(
                    r"
                    SELECT COUNT(DISTINCT f.id)
                    FROM file f
                    INNER JOIN file_tag_relation ftr ON f.id = ftr.file_id
                    WHERE f.deleted = 2 
                      AND (f.owner_id = ? OR JSON_CONTAINS(
                        JSON_EXTRACT(COALESCE(f.extra_info, CAST('{}' AS JSON)), '$.uploaders[*].user_id'),
                        CAST(? AS JSON)
                      ))
                      AND ftr.tag_id = ?
                    ",
                )
                .bind(user_id)
                .bind(&user_id_json)
                .bind(tid)
                .fetch_one(&self.pool)
                .await?;
                
                #[allow(clippy::cast_sign_loss)]
                let total = total_query.max(0) as u64;
                (files_query, total)
            }
            (None, None, Some(cid)) => {
                let files_query = sqlx::query_as::<_, FileModel>(
                    r"
                    SELECT DISTINCT f.id, f.name, f.extension, f.size, f.mime_type, f.data, f.hash_md5, 
                           f.created_at, f.updated_at, f.deleted, f.deleted_at, f.owner_id, 
                           COALESCE(f.extra_info, CAST('{}' AS JSON)) as extra_info
                    FROM file f
                    INNER JOIN file_category_relation fcr ON f.id = fcr.file_id
                    WHERE f.deleted = 2 
                      AND (f.owner_id = ? OR JSON_CONTAINS(
                        JSON_EXTRACT(COALESCE(f.extra_info, CAST('{}' AS JSON)), '$.uploaders[*].user_id'),
                        CAST(? AS JSON)
                      ))
                      AND fcr.category_id = ?
                    ORDER BY f.deleted_at DESC
                    LIMIT ? OFFSET ?
                    ",
                )
                .bind(user_id)
                .bind(&user_id_json)
                .bind(cid)
                .bind(i64::from(page_size))
                .bind(i64::from(offset))
                .fetch_all(&self.pool)
                .await?;
                
                let total_query = sqlx::query_scalar::<_, i64>(
                    r"
                    SELECT COUNT(DISTINCT f.id)
                    FROM file f
                    INNER JOIN file_category_relation fcr ON f.id = fcr.file_id
                    WHERE f.deleted = 2 
                      AND (f.owner_id = ? OR JSON_CONTAINS(
                        JSON_EXTRACT(COALESCE(f.extra_info, CAST('{}' AS JSON)), '$.uploaders[*].user_id'),
                        CAST(? AS JSON)
                      ))
                      AND fcr.category_id = ?
                    ",
                )
                .bind(user_id)
                .bind(&user_id_json)
                .bind(cid)
                .fetch_one(&self.pool)
                .await?;
                
                #[allow(clippy::cast_sign_loss)]
                let total = total_query.max(0) as u64;
                (files_query, total)
            }
            (None, None, None) => {
                let files_query = sqlx::query_as::<_, FileModel>(
                    r"
                    SELECT f.id, f.name, f.extension, f.size, f.mime_type, f.data, f.hash_md5, 
                           f.created_at, f.updated_at, f.deleted, f.deleted_at, f.owner_id, 
                           COALESCE(f.extra_info, CAST('{}' AS JSON)) as extra_info
                    FROM file f
                    WHERE f.deleted = 2 
                      AND (f.owner_id = ? OR JSON_CONTAINS(
                        JSON_EXTRACT(COALESCE(f.extra_info, CAST('{}' AS JSON)), '$.uploaders[*].user_id'),
                        CAST(? AS JSON)
                      ))
                    ORDER BY f.deleted_at DESC
                    LIMIT ? OFFSET ?
                    ",
                )
                .bind(user_id)
                .bind(&user_id_json)
                .bind(i64::from(page_size))
                .bind(i64::from(offset))
                .fetch_all(&self.pool)
                .await?;
                
                let total_query = sqlx::query_scalar::<_, i64>(
                    r"
                    SELECT COUNT(*) FROM file f
                    WHERE f.deleted = 2 
                      AND (f.owner_id = ? OR JSON_CONTAINS(
                        JSON_EXTRACT(COALESCE(f.extra_info, CAST('{}' AS JSON)), '$.uploaders[*].user_id'),
                        CAST(? AS JSON)
                      ))
                    ",
                )
                .bind(user_id)
                .bind(&user_id_json)
                .fetch_one(&self.pool)
                .await?;
                
                #[allow(clippy::cast_sign_loss)]
                let total = total_query.max(0) as u64;
                (files_query, total)
            }
        };
        
        Ok((files, total))
    }

    /// 检查用户是否有权限访问文件（是所有者或在 uploaders 列表中）
    fn check_file_access(file: &FileModel, user_id: u64) -> bool {
        // 检查是否是文件所有者
        if file.owner_id == user_id {
            return true;
        }
        
        // 检查是否在 uploaders 列表中
        if let Some(ref extra_info) = file.extra_info {
            if let Some(uploaders) = extra_info.get("uploaders") {
                if let Some(uploaders_array) = uploaders.as_array() {
                    return uploaders_array.iter().any(|v| {
                        v.as_object()
                            .and_then(|o| o.get("user_id"))
                            .and_then(|id| id.as_u64())
                            == Some(user_id)
                    });
                }
            }
        }
        
        false
    }

    /// 获取文件详情（不包括已删除的文件）
    pub async fn get_file(&self, file_id: u64) -> Result<FileModel, AppError> {
        sqlx::query_as::<_, FileModel>(
            r"
            SELECT id, name, extension, size, mime_type, data, hash_md5, 
                   created_at, updated_at, deleted, deleted_at, owner_id, 
                   COALESCE(extra_info, CAST('{}' AS JSON)) as extra_info
            FROM file WHERE id = ? AND deleted = 1
            ",
        )
        .bind(file_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(AppError::Sqlx)?
        .ok_or_else(|| AppError::NotFound("File not found".to_string()))
    }

    /// 更新文件信息
    pub async fn update_file(
        &self,
        file_id: u64,
        user_id: u64,
        name: Option<String>,
        extra_info: Option<serde_json::Value>,
    ) -> Result<FileModel, AppError> {
        // 检查权限：用户必须是文件所有者或在 uploaders 列表中
        let file = self.get_file(file_id).await?;
        if !Self::check_file_access(&file, user_id) {
            return Err(AppError::Forbidden("Not authorized".to_string()));
        }

        // 如果没有要更新的字段，直接返回原文件
        if name.is_none() && extra_info.is_none() {
            return Ok(file);
        }
        
        // 在移动之前克隆值用于日志记录
        let log_name = name.clone();
        let log_extra_info = extra_info.clone();
        
        // 检查是否是文件所有者（只有所有者可以修改文件名）
        let is_owner = file.owner_id == user_id;
        
        // 处理文件名更新（只有所有者可以修改）
        if let Some(ref _new_name) = name {
            if !is_owner {
                return Err(AppError::Forbidden("Only file owner can modify file name".to_string()));
            }
        }
        
        // 处理 extra_info 更新（只允许用户更新自己的 album 和 subject）
        if let Some(ref new_extra_info) = extra_info {
            // 检查是否包含 album 或 subject
            let has_album = new_extra_info.get("album").is_some();
            let has_subject = new_extra_info.get("subject").is_some();
            
            if has_album || has_subject {
                // 只更新用户自己在 uploaders 中的 album 和 subject
                self.update_user_album_subject(file_id, user_id, new_extra_info).await?;
            }
            // 如果没有 album 或 subject，忽略其他字段（只允许更新 album 和 subject）
        }
        
        // 处理文件名更新
        if let Some(new_name) = name {
            sqlx::query(
                r"
                UPDATE file SET name = ?, updated_at = NOW()
                WHERE id = ?
                ",
            )
            .bind(new_name)
            .bind(file_id)
            .execute(&self.pool)
            .await?;
        }

        self.log_operation(
            file_id,
            "modify",
            Some(user_id),
            None,
            None,
            Some(serde_json::json!({
                "name": log_name,
                "extra_info": log_extra_info
            })),
        )
        .await?;

        // 返回更新后的文件
        // 注意：uploaders 字段的过滤和当前用户的 album/subject 提取在 handler 层处理
        self.get_file(file_id).await
    }
    
    /// 更新用户在 uploaders 中的 album 和 subject（只更新当前用户的记录）
    async fn update_user_album_subject(
        &self,
        file_id: u64,
        user_id: u64,
        new_extra_info: &serde_json::Value,
    ) -> Result<(), AppError> {
        // 获取现有的 extra_info
        let existing_file = self.get_file(file_id).await?;
        let mut final_extra_info = existing_file.extra_info.clone();
        
        // 从新的 extra_info 中提取 album 和 subject（如果存在）
        let new_album = new_extra_info.get("album")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string());
        let new_subject = new_extra_info.get("subject")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string());
        
        // 如果既没有 album 也没有 subject，直接返回
        if new_album.is_none() && new_subject.is_none() {
            return Ok(());
        }
        
        // 更新 uploaders 数组中当前用户的记录
        if let Some(ref mut info) = final_extra_info {
            if let Some(obj) = info.as_object_mut() {
                if let Some(uploaders) = obj.get_mut("uploaders") {
                    if let Some(uploaders_array) = uploaders.as_array_mut() {
                        // 查找当前用户的记录
                        if let Some(index) = uploaders_array.iter().position(|v| {
                            v.as_object()
                                .and_then(|o| o.get("user_id"))
                                .and_then(|id| id.as_u64())
                                == Some(user_id)
                        }) {
                            // 更新该用户的 album 和 subject
                            if let Some(uploader_obj) = uploaders_array.get_mut(index).and_then(|v| v.as_object_mut()) {
                                if let Some(album) = new_album {
                                    uploader_obj.insert("album".to_string(), serde_json::json!(album));
                                }
                                if let Some(subject) = new_subject {
                                    uploader_obj.insert("subject".to_string(), serde_json::json!(subject));
                                }
                            }
                        } else {
                            // 如果用户不在 uploaders 中，添加新记录
                            let mut uploader_obj = serde_json::Map::new();
                            uploader_obj.insert("user_id".to_string(), serde_json::json!(user_id));
                            uploader_obj.insert("album".to_string(), serde_json::json!(new_album.unwrap_or_default()));
                            uploader_obj.insert("subject".to_string(), serde_json::json!(new_subject.unwrap_or_default()));
                            uploaders_array.push(serde_json::Value::Object(uploader_obj));
                        }
                    }
                } else {
                    // 如果 uploaders 不存在，创建新数组并添加当前用户
                    let mut uploader_obj = serde_json::Map::new();
                    uploader_obj.insert("user_id".to_string(), serde_json::json!(user_id));
                    uploader_obj.insert("album".to_string(), serde_json::json!(new_album.unwrap_or_default()));
                    uploader_obj.insert("subject".to_string(), serde_json::json!(new_subject.unwrap_or_default()));
                    obj.insert("uploaders".to_string(), serde_json::json!([uploader_obj]));
                }
            } else {
                // 如果 extra_info 不是对象，创建新对象
                let mut uploader_obj = serde_json::Map::new();
                uploader_obj.insert("user_id".to_string(), serde_json::json!(user_id));
                uploader_obj.insert("album".to_string(), serde_json::json!(new_album.unwrap_or_default()));
                uploader_obj.insert("subject".to_string(), serde_json::json!(new_subject.unwrap_or_default()));
                final_extra_info = Some(serde_json::json!({
                    "uploaders": [uploader_obj]
                }));
            }
        } else {
            // 如果 extra_info 不存在，创建新对象
            let mut uploader_obj = serde_json::Map::new();
            uploader_obj.insert("user_id".to_string(), serde_json::json!(user_id));
            uploader_obj.insert("album".to_string(), serde_json::json!(new_album.unwrap_or_default()));
            uploader_obj.insert("subject".to_string(), serde_json::json!(new_subject.unwrap_or_default()));
            final_extra_info = Some(serde_json::json!({
                "uploaders": [uploader_obj]
            }));
        }
        
        // 更新数据库
        let extra_info_json: Option<String> = final_extra_info.as_ref().and_then(|v| {
            match serde_json::to_string(v) {
                Ok(json_str) => {
                    tracing::debug!("Updating user {} album/subject in file {}: {}", user_id, file_id, json_str);
                    Some(json_str)
                }
                Err(e) => {
                    tracing::warn!("Failed to serialize extra_info: {}, will not update", e);
                    None
                }
            }
        });
        
        if let Some(json_str) = extra_info_json {
            sqlx::query(
                r"
                UPDATE file SET extra_info = ?, updated_at = NOW()
                WHERE id = ?
                ",
            )
            .bind(&json_str)
            .bind(file_id)
            .execute(&self.pool)
            .await?;
        }
        
        Ok(())
    }

    /// 软删除文件（用户删除）
    /// 对于上传该文件的用户，在uploaders中标记deleted为true
    /// 用户删除文件（将文件移到用户回收站）
    /// 在 uploaders 中标记该用户的 deleted 为 2（用户回收站）
    /// 数据库 deleted 字段保持为 1
    pub async fn delete_file(&self, file_id: u64, user_id: u64) -> Result<(), AppError> {
        // 获取文件信息（包括已删除的文件）
        let file: FileModel = sqlx::query_as(
            r"
            SELECT id, name, extension, size, mime_type, data, hash_md5, 
                   created_at, updated_at, deleted, deleted_at, owner_id, 
                   COALESCE(extra_info, CAST('{}' AS JSON)) as extra_info
            FROM file WHERE id = ?
            ",
        )
        .bind(file_id)
        .fetch_optional(&self.pool)
        .await?
        .ok_or_else(|| AppError::NotFound("File not found".to_string()))?;

        // 检查权限：用户必须是文件所有者或在 uploaders 列表中
        if !Self::check_file_access(&file, user_id) {
            return Err(AppError::Forbidden("Not authorized".to_string()));
        }

        // 更新 extra_info，在 uploaders 中标记该用户的 deleted 为 2（用户回收站）
        let mut final_extra_info = file.extra_info.clone();
        
        if let Some(ref mut info) = final_extra_info {
            if let Some(obj) = info.as_object_mut() {
                if let Some(uploaders) = obj.get_mut("uploaders") {
                    if let Some(uploaders_array) = uploaders.as_array_mut() {
                        // 查找并更新该用户的记录
                        for uploader in uploaders_array.iter_mut() {
                            if let Some(uploader_obj) = uploader.as_object_mut() {
                                if let Some(uid) = uploader_obj.get("user_id").and_then(|v| v.as_u64()) {
                                    if uid == user_id {
                                        // 设置 deleted = 2（用户回收站）
                                        uploader_obj.insert("deleted".to_string(), serde_json::json!(2));
                                        break;
                                    }
                                }
                            }
                        }
                    }
                }
                
                // 检查用户是否在 uploaders 中
                let user_in_uploaders = if let Some(uploaders) = obj.get("uploaders") {
                    if let Some(uploaders_array) = uploaders.as_array() {
                        uploaders_array.iter().any(|v| {
                            v.as_object()
                                .and_then(|o| o.get("user_id"))
                                .and_then(|id| id.as_u64())
                                == Some(user_id)
                        })
                    } else {
                        false
                    }
                } else {
                    false
                };
                
                // 如果用户不在 uploaders 中，但用户有权限，说明可能是 owner
                // 如果 owner 不在 uploaders 中，需要添加 owner 到 uploaders 并标记 deleted = 2
                if !user_in_uploaders {
                    // 确保 uploaders 数组存在
                    if !obj.contains_key("uploaders") {
                        obj.insert("uploaders".to_string(), serde_json::json!([]));
                    }
                    
                    // 如果用户是 owner，添加到 uploaders 中
                    if file.owner_id == user_id {
                        if let Some(uploaders) = obj.get_mut("uploaders") {
                            if let Some(uploaders_array) = uploaders.as_array_mut() {
                                let mut uploader_obj = serde_json::Map::new();
                                uploader_obj.insert("user_id".to_string(), serde_json::json!(user_id));
                                uploader_obj.insert("album".to_string(), serde_json::json!(""));
                                uploader_obj.insert("subject".to_string(), serde_json::json!(""));
                                uploader_obj.insert("deleted".to_string(), serde_json::json!(2));
                                uploaders_array.push(serde_json::Value::Object(uploader_obj));
                            }
                        }
                    }
                }
            } else {
                // extra_info 不是对象，创建新对象
                let mut uploader_obj = serde_json::Map::new();
                uploader_obj.insert("user_id".to_string(), serde_json::json!(user_id));
                uploader_obj.insert("album".to_string(), serde_json::json!(""));
                uploader_obj.insert("subject".to_string(), serde_json::json!(""));
                uploader_obj.insert("deleted".to_string(), serde_json::json!(2));
                final_extra_info = Some(serde_json::json!({
                    "uploaders": [uploader_obj]
                }));
            }
        } else {
            // 没有 extra_info，创建新对象
            let mut uploader_obj = serde_json::Map::new();
            uploader_obj.insert("user_id".to_string(), serde_json::json!(user_id));
            uploader_obj.insert("album".to_string(), serde_json::json!(""));
            uploader_obj.insert("subject".to_string(), serde_json::json!(""));
            uploader_obj.insert("deleted".to_string(), serde_json::json!(2));
            final_extra_info = Some(serde_json::json!({
                "uploaders": [uploader_obj]
            }));
        }

        // 更新数据库
        // delete_file 只是将用户标记为 deleted = 2（用户回收站），不修改数据库的 deleted 字段（保持 deleted = 1）
        let extra_info_json: Option<String> = final_extra_info.as_ref().and_then(|v| {
            match serde_json::to_string(v) {
                Ok(json_str) => {
                    tracing::debug!("Updating file {} extra_info after delete: {}", file_id, json_str);
                    Some(json_str)
                }
                Err(e) => {
                    tracing::warn!("Failed to serialize extra_info: {}, will not update", e);
                    None
                }
            }
        });

        if let Some(json_str) = extra_info_json {
            // 只更新 extra_info，不修改 deleted 字段（保持 deleted = 1）
            sqlx::query(
                r"
                UPDATE file SET extra_info = ?, updated_at = NOW()
                WHERE id = ?
                ",
            )
            .bind(&json_str)
            .bind(file_id)
            .execute(&self.pool)
            .await?;
        }

        self.log_operation(
            file_id,
            "delete",
            Some(user_id),
            None,
            None,
            None,
        )
        .await?;

        Ok(())
    }

    /// 从用户回收站永久删除文件（对用户来说永久删除）
    /// 在 uploaders 中标记该用户的 deleted 为 0
    /// 当所有用户在 uploaders 中的 deleted 都为 0 时，设置数据库 deleted 为 2（最终回收站）
    pub async fn permanently_delete_from_user_recycle_bin(&self, file_id: u64, user_id: u64) -> Result<(), AppError> {
        // 获取文件信息
        let file: FileModel = sqlx::query_as(
            r"
            SELECT id, name, extension, size, mime_type, data, hash_md5, 
                   created_at, updated_at, deleted, deleted_at, owner_id, 
                   COALESCE(extra_info, CAST('{}' AS JSON)) as extra_info
            FROM file WHERE id = ?
            ",
        )
        .bind(file_id)
        .fetch_optional(&self.pool)
        .await?
        .ok_or_else(|| AppError::NotFound("File not found".to_string()))?;

        // 检查权限：用户必须是文件所有者或在 uploaders 列表中
        if !Self::check_file_access(&file, user_id) {
            return Err(AppError::Forbidden("Not authorized".to_string()));
        }

        // 更新 extra_info，在 uploaders 中标记该用户的 deleted 为 0
        let mut final_extra_info = file.extra_info.clone();
        let mut user_found_in_uploaders = false;
        
        if let Some(ref mut info) = final_extra_info {
            if let Some(obj) = info.as_object_mut() {
                if let Some(uploaders) = obj.get_mut("uploaders") {
                    if let Some(uploaders_array) = uploaders.as_array_mut() {
                        // 查找并更新该用户的记录
                        for uploader in uploaders_array.iter_mut() {
                            if let Some(uploader_obj) = uploader.as_object_mut() {
                                if let Some(uid) = uploader_obj.get("user_id").and_then(|v| v.as_u64()) {
                                    if uid == user_id {
                                        // 设置 deleted = 0（对用户来说永久删除）
                                        uploader_obj.insert("deleted".to_string(), serde_json::json!(0));
                                        user_found_in_uploaders = true;
                                        break;
                                    }
                                }
                            }
                        }
                    }
                }
                
                // 如果用户不在 uploaders 中，但通过了权限检查，说明可能是 owner
                // 如果 owner 不在 uploaders 中，需要添加 owner 到 uploaders 并标记 deleted = 0
                if !user_found_in_uploaders {
                    // 确保 uploaders 数组存在
                    if !obj.contains_key("uploaders") {
                        obj.insert("uploaders".to_string(), serde_json::json!([]));
                    }
                    
                    // 如果用户是 owner，添加到 uploaders 中
                    if file.owner_id == user_id {
                        if let Some(uploaders) = obj.get_mut("uploaders") {
                            if let Some(uploaders_array) = uploaders.as_array_mut() {
                                let mut uploader_obj = serde_json::Map::new();
                                uploader_obj.insert("user_id".to_string(), serde_json::json!(user_id));
                                uploader_obj.insert("album".to_string(), serde_json::json!(""));
                                uploader_obj.insert("subject".to_string(), serde_json::json!(""));
                                uploader_obj.insert("deleted".to_string(), serde_json::json!(0));
                                uploaders_array.push(serde_json::Value::Object(uploader_obj));
                            }
                        }
                    }
                }
            } else {
                // extra_info 不是对象，创建新对象
                let mut uploader_obj = serde_json::Map::new();
                uploader_obj.insert("user_id".to_string(), serde_json::json!(user_id));
                uploader_obj.insert("album".to_string(), serde_json::json!(""));
                uploader_obj.insert("subject".to_string(), serde_json::json!(""));
                uploader_obj.insert("deleted".to_string(), serde_json::json!(0));
                final_extra_info = Some(serde_json::json!({
                    "uploaders": [uploader_obj]
                }));
            }
        } else {
            // 没有 extra_info，创建新对象
            let mut uploader_obj = serde_json::Map::new();
            uploader_obj.insert("user_id".to_string(), serde_json::json!(user_id));
            uploader_obj.insert("album".to_string(), serde_json::json!(""));
            uploader_obj.insert("subject".to_string(), serde_json::json!(""));
            uploader_obj.insert("deleted".to_string(), serde_json::json!(0));
            final_extra_info = Some(serde_json::json!({
                "uploaders": [uploader_obj]
            }));
        }

        // 检查是否所有用户都永久删除了（deleted = 0）
        // 只有当所有用户（包括 owner 和所有 uploaders 中的用户）都标记为 deleted = 0 时，才返回 true
        let all_users_permanently_deleted = {
            if let Some(ref info) = final_extra_info {
                if let Some(obj) = info.as_object() {
                    if let Some(uploaders) = obj.get("uploaders") {
                        if let Some(uploaders_array) = uploaders.as_array() {
                            if uploaders_array.is_empty() {
                                // 如果 uploaders 为空，说明只有 owner，且 owner 刚刚执行了永久删除操作
                                // 由于 owner 已经被添加到 uploaders 中，所以这种情况不应该发生
                                false
                            } else {
                                // 检查所有 uploaders 中的用户是否都标记为 deleted = 0
                                let all_uploaders_permanently_deleted = uploaders_array.iter().all(|v| {
                                    v.as_object()
                                        .and_then(|o| o.get("deleted"))
                                        .and_then(|d| d.as_u64())
                                        == Some(0)
                                });
                                
                                // 检查 owner 是否也在 uploaders 中且 deleted = 0
                                // 如果 owner 不在 uploaders 中，说明 owner 还没有执行永久删除操作
                                let owner_in_uploaders_and_deleted = uploaders_array.iter().any(|v| {
                                    v.as_object()
                                        .and_then(|o| o.get("user_id").and_then(|id| id.as_u64()))
                                        == Some(file.owner_id)
                                        && v.as_object()
                                            .and_then(|o| o.get("deleted").and_then(|d| d.as_u64()))
                                            == Some(0)
                                });
                                
                                // 只有当所有 uploaders 中的用户都 deleted = 0，且 owner 也在 uploaders 中且 deleted = 0 时，才返回 true
                                all_uploaders_permanently_deleted && owner_in_uploaders_and_deleted
                            }
                        } else {
                            false
                        }
                    } else {
                        // 没有 uploaders 字段，说明只有 owner，且 owner 还没有执行永久删除操作
                        false
                    }
                } else {
                    false
                }
            } else {
                // 没有 extra_info，说明只有 owner，且 owner 还没有执行永久删除操作
                false
            }
        };

        // 更新数据库
        let extra_info_json: Option<String> = final_extra_info.as_ref().and_then(|v| {
            match serde_json::to_string(v) {
                Ok(json_str) => {
                    tracing::debug!("Updating file {} extra_info after permanent delete from user recycle bin: {}", file_id, json_str);
                    Some(json_str)
                }
                Err(e) => {
                    tracing::warn!("Failed to serialize extra_info: {}, will not update", e);
                    None
                }
            }
        });

        if let Some(json_str) = extra_info_json {
            if all_users_permanently_deleted {
                // 所有用户都永久删除了，设置数据库的 deleted 为 2（最终回收站）
                sqlx::query(
                    r"
                    UPDATE file SET deleted = 2, deleted_at = NOW(), extra_info = ?, updated_at = NOW()
                    WHERE id = ?
                    ",
                )
                .bind(&json_str)
                .bind(file_id)
                .execute(&self.pool)
                .await?;
            } else {
                // 只更新 extra_info，不修改 deleted 字段（保持 deleted = 1）
                sqlx::query(
                    r"
                    UPDATE file SET extra_info = ?, updated_at = NOW()
                    WHERE id = ?
                    ",
                )
                .bind(&json_str)
                .bind(file_id)
                .execute(&self.pool)
                .await?;
            }
        }

        self.log_operation(
            file_id,
            "permanent_delete_from_user_recycle_bin",
            Some(user_id),
            None,
            None,
            None,
        )
        .await?;

        Ok(())
    }

    /// 恢复文件（从用户回收站恢复）
    /// 在 uploaders 中标记该用户的 deleted 为 1（文件存在）
    /// 如果数据库的 deleted 是 2（最终回收站），且有用户恢复，则将 deleted 设为 1
    pub async fn restore_file(&self, file_id: u64, user_id: u64) -> Result<(), AppError> {
        // 获取文件信息（包括已删除的文件）
        let file: FileModel = sqlx::query_as(
            r"
            SELECT id, name, extension, size, mime_type, data, hash_md5, 
                   created_at, updated_at, deleted, deleted_at, owner_id, 
                   COALESCE(extra_info, CAST('{}' AS JSON)) as extra_info
            FROM file WHERE id = ?
            ",
        )
        .bind(file_id)
        .fetch_optional(&self.pool)
        .await?
        .ok_or_else(|| AppError::NotFound("File not found".to_string()))?;

        // 检查权限：用户必须是文件所有者或在 uploaders 列表中
        if !Self::check_file_access(&file, user_id) {
            return Err(AppError::Forbidden("Not authorized".to_string()));
        }

        // 更新 extra_info，在 uploaders 中标记该用户的 deleted 为 1（文件存在）
        let mut final_extra_info = file.extra_info.clone();
        let mut user_found_in_uploaders = false;
        
        if let Some(ref mut info) = final_extra_info {
            if let Some(obj) = info.as_object_mut() {
                if let Some(uploaders) = obj.get_mut("uploaders") {
                    if let Some(uploaders_array) = uploaders.as_array_mut() {
                        // 查找并更新该用户的记录
                        for uploader in uploaders_array.iter_mut() {
                            if let Some(uploader_obj) = uploader.as_object_mut() {
                                if let Some(uid) = uploader_obj.get("user_id").and_then(|v| v.as_u64()) {
                                    if uid == user_id {
                                        // 设置 deleted = 1（文件存在）
                                        uploader_obj.insert("deleted".to_string(), serde_json::json!(1));
                                        user_found_in_uploaders = true;
                                        break;
                                    }
                                }
                            }
                        }
                    }
                }
                
                // 如果用户不在 uploaders 中，但通过了权限检查，说明可能是 owner
                // 如果 owner 不在 uploaders 中，需要添加 owner 到 uploaders 并标记 deleted = 1
                if !user_found_in_uploaders {
                    // 确保 uploaders 数组存在
                    if !obj.contains_key("uploaders") {
                        obj.insert("uploaders".to_string(), serde_json::json!([]));
                    }
                    
                    // 如果用户是 owner，添加到 uploaders 中
                    if file.owner_id == user_id {
                        if let Some(uploaders) = obj.get_mut("uploaders") {
                            if let Some(uploaders_array) = uploaders.as_array_mut() {
                                let mut uploader_obj = serde_json::Map::new();
                                uploader_obj.insert("user_id".to_string(), serde_json::json!(user_id));
                                uploader_obj.insert("album".to_string(), serde_json::json!(""));
                                uploader_obj.insert("subject".to_string(), serde_json::json!(""));
                                uploader_obj.insert("deleted".to_string(), serde_json::json!(1));
                                uploaders_array.push(serde_json::Value::Object(uploader_obj));
                            }
                        }
                    }
                }
            } else {
                // extra_info 不是对象，创建新对象
                let mut uploader_obj = serde_json::Map::new();
                uploader_obj.insert("user_id".to_string(), serde_json::json!(user_id));
                uploader_obj.insert("album".to_string(), serde_json::json!(""));
                uploader_obj.insert("subject".to_string(), serde_json::json!(""));
                uploader_obj.insert("deleted".to_string(), serde_json::json!(1));
                final_extra_info = Some(serde_json::json!({
                    "uploaders": [uploader_obj]
                }));
            }
        } else {
            // 没有 extra_info，创建新对象
            let mut uploader_obj = serde_json::Map::new();
            uploader_obj.insert("user_id".to_string(), serde_json::json!(user_id));
            uploader_obj.insert("album".to_string(), serde_json::json!(""));
            uploader_obj.insert("subject".to_string(), serde_json::json!(""));
            uploader_obj.insert("deleted".to_string(), serde_json::json!(1));
            final_extra_info = Some(serde_json::json!({
                "uploaders": [uploader_obj]
            }));
        }

        // 更新数据库
        // 如果数据库 deleted = 2（在最终回收站中），只要有用户恢复，就应该将 deleted 设为 1
        let extra_info_json: Option<String> = final_extra_info.as_ref().and_then(|v| {
            match serde_json::to_string(v) {
                Ok(json_str) => {
                    tracing::debug!("Updating file {} extra_info after restore: {}", file_id, json_str);
                    Some(json_str)
                }
                Err(e) => {
                    tracing::warn!("Failed to serialize extra_info: {}, will not update", e);
                    None
                }
            }
        });

        if let Some(json_str) = extra_info_json {
            if file.deleted == 2 {
                // 数据库 deleted 是 2（在最终回收站中），有用户恢复，设置 deleted 为 1
                sqlx::query(
                    r"
                    UPDATE file SET deleted = 1, deleted_at = NULL, extra_info = ?, updated_at = NOW()
                    WHERE id = ?
                    ",
                )
                .bind(&json_str)
                .bind(file_id)
                .execute(&self.pool)
                .await?;
            } else {
                // 数据库 deleted 是 1，只更新 extra_info
                sqlx::query(
                    r"
                    UPDATE file SET extra_info = ?, updated_at = NOW()
                    WHERE id = ?
                    ",
                )
                .bind(&json_str)
                .bind(file_id)
                .execute(&self.pool)
                .await?;
            }
        } else if file.deleted == 2 {
            // 即使 extra_info 序列化失败，如果文件在最终回收站中，有用户恢复，也要设置 deleted 为 1
            sqlx::query(
                r"
                UPDATE file SET deleted = 1, deleted_at = NULL, updated_at = NOW()
                WHERE id = ?
                ",
            )
            .bind(file_id)
            .execute(&self.pool)
            .await?;
        }

        self.log_operation(
            file_id,
            "restore",
            Some(user_id),
            None,
            None,
            None,
        )
        .await?;

        Ok(())
    }

    /// 永久删除文件（从最终回收站删除，删除本地文件）
    /// 只有在数据库 deleted = 2 时才能执行此操作
    pub async fn permanent_delete_file(&self, file_id: u64, user_id: u64) -> Result<(), AppError> {
        // 获取文件信息（包括已删除的文件）
        let file: FileModel = sqlx::query_as(
            r"
            SELECT id, name, extension, size, mime_type, data, hash_md5, 
                   created_at, updated_at, deleted, deleted_at, owner_id, 
                   COALESCE(extra_info, CAST('{}' AS JSON)) as extra_info
            FROM file WHERE id = ?
            ",
        )
        .bind(file_id)
        .fetch_optional(&self.pool)
        .await?
        .ok_or_else(|| AppError::NotFound("File not found".to_string()))?;

        // 检查文件是否在最终回收站中（deleted = 2）
        if file.deleted != 2 {
            return Err(AppError::BadRequest(
                "File is not in final recycle bin. Please delete it first.".to_string()
            ));
        }

        // 检查权限：只有管理员或文件所有者可以永久删除
        // 这里我们允许所有有权限访问文件的用户都可以永久删除（因为已经在最终回收站中）
        if !Self::check_file_access(&file, user_id) {
            return Err(AppError::Forbidden("Not authorized".to_string()));
        }

        // 删除本地文件（所有分片）
        let root_path = std::path::PathBuf::from(&file.data.root);
        for chunk_info in &file.data.chunk_map {
            let chunk_path = root_path.join(&chunk_info.uuid);
            if let Err(e) = tokio::fs::remove_file(&chunk_path).await {
                tracing::warn!(
                    "Failed to delete chunk file {}: {}",
                    chunk_info.uuid,
                    e
                );
                // 继续删除其他分片，不因为单个分片删除失败而中断
            }
        }

        // 如果存在完整文件，也删除它
        if let Some(complete_path) = &file.data.complete_path {
            let path = std::path::PathBuf::from(complete_path);
            if let Err(e) = tokio::fs::remove_file(&path).await {
                tracing::warn!("Failed to delete complete file {}: {}", complete_path, e);
            }
        }

        // 设置数据库 deleted = 0（本地文件已被删除）
        sqlx::query(
            r"
            UPDATE file SET deleted = 0, deleted_at = NOW(), updated_at = NOW()
            WHERE id = ?
            ",
        )
        .bind(file_id)
        .execute(&self.pool)
        .await?;

        self.log_operation(
            file_id,
            "permanent_delete",
            Some(user_id),
            None,
            None,
            None,
        )
        .await?;

        Ok(())
    }

    /// 添加收藏
    pub async fn add_favorite(&self, file_id: u64, user_id: u64) -> Result<(), AppError> {
        sqlx::query(
            r"
            INSERT IGNORE INTO file_favorite (file_id, user_id, created_at)
            VALUES (?, ?, NOW())
            ",
        )
        .bind(file_id)
        .bind(user_id)
        .execute(&self.pool)
        .await?;

        self.log_operation(
            file_id,
            "favorite",
            Some(user_id),
            None,
            None,
            None,
        )
        .await?;

        Ok(())
    }

    /// 取消收藏
    pub async fn remove_favorite(&self, file_id: u64, user_id: u64) -> Result<(), AppError> {
        let rows_affected = sqlx::query(
            r"
            DELETE FROM file_favorite
            WHERE file_id = ? AND user_id = ?
            ",
        )
        .bind(file_id)
        .bind(user_id)
        .execute(&self.pool)
        .await?;

        if rows_affected.rows_affected() == 0 {
            return Err(AppError::NotFound("Favorite not found".to_string()));
        }

        // 取消收藏不记录操作日志（操作类型枚举中没有 unfavorite）

        Ok(())
    }

    /// 添加标签
    pub async fn add_tags(&self, file_id: u64, tag_ids: Vec<u64>, user_id: u64) -> Result<(), AppError> {
        // 验证所有标签都属于当前用户
        for tag_id in &tag_ids {
            let is_owner: bool = sqlx::query_scalar(
                "SELECT COUNT(*) > 0 FROM file_tag WHERE id = ? AND owner_id = ?",
            )
            .bind(tag_id)
            .bind(user_id)
            .fetch_one(&self.pool)
            .await?;

            if !is_owner {
                return Err(AppError::Forbidden(format!("Tag with id {tag_id} does not belong to you")));
            }
        }

        for tag_id in tag_ids {
            sqlx::query(
                r"
                INSERT IGNORE INTO file_tag_relation (file_id, tag_id, created_at)
                VALUES (?, ?, NOW())
                ",
            )
            .bind(file_id)
            .bind(tag_id)
            .execute(&self.pool)
            .await?;
        }
        Ok(())
    }

    /// 添加分类
    pub async fn add_categories(&self, file_id: u64, category_ids: Vec<u64>, user_id: u64) -> Result<(), AppError> {
        // 验证所有分类都属于当前用户
        for category_id in &category_ids {
            let is_owner: bool = sqlx::query_scalar(
                "SELECT COUNT(*) > 0 FROM file_category WHERE id = ? AND owner_id = ?",
            )
            .bind(category_id)
            .bind(user_id)
            .fetch_one(&self.pool)
            .await?;

            if !is_owner {
                return Err(AppError::Forbidden(format!("Category with id {category_id} does not belong to you")));
            }
        }

        for category_id in category_ids {
            sqlx::query(
                r"
                INSERT IGNORE INTO file_category_relation (file_id, category_id, created_at)
                VALUES (?, ?, NOW())
                ",
            )
            .bind(file_id)
            .bind(category_id)
            .execute(&self.pool)
            .await?;
        }
        Ok(())
    }

    /// 查找文件（通过 MD5）
    async fn find_file_by_md5(&self, hash_md5: &str) -> Result<Option<FileModel>, AppError> {
        Ok(sqlx::query_as::<_, FileModel>(
            r"
            SELECT id, name, extension, size, mime_type, data, hash_md5, 
                   created_at, updated_at, deleted, deleted_at, owner_id, 
                   COALESCE(extra_info, CAST('{}' AS JSON)) as extra_info
            FROM file WHERE hash_md5 = ? AND deleted = 1 LIMIT 1
            ",
        )
        .bind(hash_md5)
        .fetch_optional(&self.pool)
        .await?)
    }

    /// 更新已存在文件的 extra_info（添加上传者信息）
    async fn update_file_extra_info(
        &self,
        file_id: u64,
        owner_id: u64,
        new_extra_info: serde_json::Value,
    ) -> Result<(), AppError> {
        // 获取现有的 extra_info
        let existing_file = self.get_file(file_id).await?;
        let mut final_extra_info = existing_file.extra_info.clone();
        
        // 从新的 extra_info 中提取 Album 和 Subject（如果存在）
        let album = new_extra_info.get("album")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string());
        let subject = new_extra_info.get("subject")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string());
        
        // 构建上传者对象，user_id 放在最前面，然后是 album 和 subject
        // 确保 album 和 subject 键始终存在，即使值为空字符串
        let mut uploader_obj = serde_json::Map::new();
        uploader_obj.insert("user_id".to_string(), serde_json::json!(owner_id));
        uploader_obj.insert("album".to_string(), serde_json::json!(album.unwrap_or_default()));
        uploader_obj.insert("subject".to_string(), serde_json::json!(subject.unwrap_or_default()));
        let uploader_obj = serde_json::Value::Object(uploader_obj);
        
        // 添加上传者信息到 extra_info
        if let Some(ref mut info) = final_extra_info {
            // 如果 extra_info 已经存在，添加或更新 uploaders 字段
            if let Some(obj) = info.as_object_mut() {
                // 移除顶层的 album 和 subject（如果存在），因为它们已经在上传者对象中
                obj.remove("album");
                obj.remove("subject");
                
                // 如果 uploaders 字段已存在，检查是否已包含当前 owner_id
                if let Some(existing_uploaders) = obj.get("uploaders") {
                    if let Some(uploaders_array) = existing_uploaders.as_array() {
                        // 检查是否已存在该用户的上传记录
                        let existing_index = uploaders_array.iter().position(|v| {
                            v.as_object()
                                .and_then(|o| o.get("user_id"))
                                .and_then(|id| id.as_u64())
                                == Some(owner_id)
                        });
                        
                        if let Some(index) = existing_index {
                            // 如果已存在，更新该记录
                            // 如果新值不为空，使用新值；否则保留原值；如果原值也不存在，使用空字符串
                            let mut updated_uploader = uploader_obj.clone();
                            if let Some(existing_uploader) = uploaders_array.get(index).and_then(|v| v.as_object()) {
                                if let Some(updated_obj) = updated_uploader.as_object_mut() {
                                    // 处理 album：如果新值为空字符串，且原值存在，则保留原值
                                    let new_album = uploader_obj.get("album").and_then(|v| v.as_str()).unwrap_or("");
                                    if new_album.is_empty() {
                                        if let Some(existing_album) = existing_uploader.get("album").and_then(|v| v.as_str()) {
                                            updated_obj.insert("album".to_string(), serde_json::json!(existing_album));
                                        } else {
                                            // 确保 album 键存在
                                            updated_obj.insert("album".to_string(), serde_json::json!(""));
                                        }
                                    }
                                    // 如果新值不为空，使用新值（已经在 uploader_obj 中）
                                    
                                    // 处理 subject：如果新值为空字符串，且原值存在，则保留原值
                                    let new_subject = uploader_obj.get("subject").and_then(|v| v.as_str()).unwrap_or("");
                                    if new_subject.is_empty() {
                                        if let Some(existing_subject) = existing_uploader.get("subject").and_then(|v| v.as_str()) {
                                            updated_obj.insert("subject".to_string(), serde_json::json!(existing_subject));
                                        } else {
                                            // 确保 subject 键存在
                                            updated_obj.insert("subject".to_string(), serde_json::json!(""));
                                        }
                                    }
                                    // 如果新值不为空，使用新值（已经在 uploader_obj 中）
                                }
                            }
                            let mut new_uploaders = uploaders_array.clone();
                            new_uploaders[index] = updated_uploader;
                            obj.insert("uploaders".to_string(), serde_json::Value::Array(new_uploaders));
                        } else {
                            // 如果不存在，添加新记录
                            let mut new_uploaders = uploaders_array.clone();
                            new_uploaders.push(uploader_obj);
                            obj.insert("uploaders".to_string(), serde_json::Value::Array(new_uploaders));
                        }
                    } else {
                        // 如果 uploaders 不是数组，则替换为新的数组
                        obj.insert("uploaders".to_string(), serde_json::json!([uploader_obj]));
                    }
                } else {
                    // 如果 uploaders 字段不存在，则添加
                    obj.insert("uploaders".to_string(), serde_json::json!([uploader_obj]));
                }
            } else {
                // 如果 extra_info 不是对象，则创建新对象
                final_extra_info = Some(serde_json::json!({
                    "uploaders": [uploader_obj]
                }));
            }
        } else {
            // 如果 extra_info 不存在，则创建新对象
            final_extra_info = Some(serde_json::json!({
                "uploaders": [uploader_obj]
            }));
        }
        
        // 更新数据库
        let extra_info_json: Option<String> = final_extra_info.as_ref().and_then(|v| {
            match serde_json::to_string(v) {
                Ok(json_str) => {
                    tracing::debug!("Updating extra_info for existing file {}: {}", file_id, json_str);
                    Some(json_str)
                }
                Err(e) => {
                    tracing::warn!("Failed to serialize extra_info: {}, will not update", e);
                    None
                }
            }
        });
        
        if let Some(json_str) = extra_info_json {
            let rows_affected = sqlx::query(
                r"
                UPDATE file SET extra_info = ?, updated_at = NOW()
                WHERE id = ?
                ",
            )
            .bind(&json_str)
            .bind(file_id)
            .execute(&self.pool)
            .await?;
            
            tracing::debug!("更新文件 {} 的 extra_info，影响行数: {}", file_id, rows_affected.rows_affected());
        } else {
            tracing::warn!("文件 {} 的 extra_info 序列化失败，未更新数据库", file_id);
        }
        
        Ok(())
    }

    /// 记录操作日志
    async fn log_operation(
        &self,
        file_id: u64,
        operation: &str,
        operator_id: Option<u64>,
        ip_address: Option<String>,
        user_agent: Option<String>,
        details: Option<serde_json::Value>,
    ) -> Result<(), AppError> {
        sqlx::query(
            r"
            INSERT INTO file_operation_log (file_id, operation, operator_id, ip_address, user_agent, details, created_at)
            VALUES (?, ?, ?, ?, ?, ?, NOW())
            ",
        )
        .bind(file_id)
        .bind(operation)
        .bind(operator_id)
        .bind(ip_address)
        .bind(user_agent)
        .bind(details.map(|v| {
            serde_json::to_string(&v).unwrap_or_else(|e| {
                tracing::warn!("Failed to serialize log details: {}", e);
                String::new()
            })
        }))
        .execute(&self.pool)
        .await?;

        Ok(())
    }

    /// 生成文件缩略图
    pub async fn generate_thumbnail(
        &self,
        file_id: u64,
        user_id: u64,
    ) -> Result<String, AppError> {
        use crate::utils::thumbnail::{
            generate_and_encrypt_thumbnail, generate_thumbnail_dir, save_encrypted_thumbnail,
        };

        // 查询文件
        let file: FileModel = sqlx::query_as(
            r"
            SELECT id, name, extension, size, mime_type, data, hash_md5, 
                   created_at, updated_at, deleted, deleted_at, owner_id, 
                   COALESCE(extra_info, CAST('{}' AS JSON)) as extra_info
            FROM file 
            WHERE id = ? AND deleted = 1
            ",
        )
        .bind(file_id)
        .fetch_optional(&self.pool)
        .await?
        .ok_or_else(|| AppError::NotFound("File not found".to_string()))?;

        // 检查权限
        if !Self::check_file_access(&file, user_id) {
            return Err(AppError::Forbidden("No permission".to_string()));
        }

        // 检查是否已有缩略图
        if let Some(ref thumbnail_path) = file.data.thumbnail_path {
            // 规范化路径分隔符（统一使用正斜杠）
            let normalized_path = thumbnail_path.replace('\\', "/");
            let path = std::path::PathBuf::from(&normalized_path);
            if tokio::fs::metadata(&path).await.is_ok() {
                // 从路径中提取UUID（路径格式：Media/thumbnails/.../{uuid}.thumb）
                if let Some(file_name) = path.file_name().and_then(|n| n.to_str()) {
                    if let Some(uuid) = file_name.strip_suffix(".thumb") {
                        return Ok(uuid.to_string());
                    }
                }
            }
        }

        // 获取文件路径（临时合并）
        let file_path = self.download_file(file_id, user_id).await?;
        let is_temp_file = file_path
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| name.starts_with("temp_download_"));

        // 生成缩略图
        let (encrypted_data, thumbnail_uuid) =
            generate_and_encrypt_thumbnail(&file_path, file.mime_type.as_deref(), &self.thumbnail_encryption_key).await?;

        // 保存加密的缩略图
        let thumbnail_dir = generate_thumbnail_dir(&file.hash_md5);
        let thumbnail_path = save_encrypted_thumbnail(&thumbnail_dir, &thumbnail_uuid, &encrypted_data).await?;
        
        // 将缩略图路径转换为字符串（相对于项目根目录）
        // 统一使用正斜杠，确保跨平台兼容性
        let thumbnail_path_str = thumbnail_path.to_string_lossy().replace('\\', "/");

        // 更新文件的data字段，添加缩略图路径
        let mut file_data = file.data.clone();
        file_data.thumbnail_path = Some(thumbnail_path_str);

        let data_json = serde_json::to_string(&file_data)
            .map_err(|e| AppError::Internal(format!("Failed to serialize file data: {}", e)))?;

        sqlx::query(
            r"
            UPDATE file SET data = ?, updated_at = NOW()
            WHERE id = ?
            ",
        )
        .bind(&data_json)
        .bind(file_id)
        .execute(&self.pool)
        .await?;

        // 清理临时文件
        if is_temp_file {
            tokio::fs::remove_file(&file_path).await.ok();
        }

        Ok(thumbnail_uuid)
    }

    /// 获取缩略图（解密后返回）
    pub async fn get_thumbnail(
        &self,
        file_id: u64,
        user_id: u64,
    ) -> Result<Vec<u8>, AppError> {
        use crate::utils::thumbnail::{decrypt_thumbnail, load_encrypted_thumbnail};

        // 查询文件
        let file: FileModel = sqlx::query_as(
            r"
            SELECT id, name, extension, size, mime_type, data, hash_md5, 
                   created_at, updated_at, deleted, deleted_at, owner_id, 
                   COALESCE(extra_info, CAST('{}' AS JSON)) as extra_info
            FROM file 
            WHERE id = ? AND deleted = 1
            ",
        )
        .bind(file_id)
        .fetch_optional(&self.pool)
        .await?
        .ok_or_else(|| AppError::NotFound("File not found".to_string()))?;

        // 检查权限
        if !Self::check_file_access(&file, user_id) {
            return Err(AppError::Forbidden("No permission".to_string()));
        }

        // 获取缩略图路径
        let thumbnail_path_str = file
            .data
            .thumbnail_path
            .ok_or_else(|| AppError::NotFound("Thumbnail not found".to_string()))?;

        // 规范化路径分隔符（PathBuf可以正确处理正斜杠，统一使用正斜杠存储）
        // 将可能的反斜杠转换为正斜杠，确保跨平台兼容性
        let normalized_path = thumbnail_path_str.replace('\\', "/");
        let thumbnail_path = std::path::PathBuf::from(&normalized_path);
        
        // 检查文件是否存在（使用异步检查）
        match tokio::fs::metadata(&thumbnail_path).await {
            Ok(_) => {
                // 文件存在，继续加载
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                tracing::warn!("Thumbnail file not found: {} (stored path: {})", thumbnail_path.display(), thumbnail_path_str);
                return Err(AppError::NotFound(format!("Thumbnail file not found: {}", thumbnail_path.display())));
            }
            Err(e) => {
                tracing::error!("Failed to check thumbnail file: {} (error: {})", thumbnail_path.display(), e);
                return Err(AppError::Io(e));
            }
        }
        
        // 加载加密的缩略图
        let encrypted_data = load_encrypted_thumbnail(&thumbnail_path).await?;

        // 解密缩略图
        let thumbnail_data = decrypt_thumbnail(&encrypted_data, &self.thumbnail_encryption_key)?;

        Ok(thumbnail_data)
    }

    /// 生成 HLS 流文件
    pub async fn generate_hls(
        &self,
        file_id: u64,
        user_id: u64,
    ) -> Result<String, AppError> {
        use std::path::Path;
        use tokio::process::Command;

        tracing::info!("Starting HLS generation for file_id: {}, user_id: {}", file_id, user_id);

        // 查询文件
        let file: FileModel = sqlx::query_as(
            r"
            SELECT id, name, extension, size, mime_type, data, hash_md5, 
                   created_at, updated_at, deleted, deleted_at, owner_id, 
                   COALESCE(extra_info, CAST('{}' AS JSON)) as extra_info
            FROM file 
            WHERE id = ? AND deleted = 1
            ",
        )
        .bind(file_id)
        .fetch_optional(&self.pool)
        .await?
        .ok_or_else(|| AppError::NotFound("File not found".to_string()))?;

        // 检查权限
        if !Self::check_file_access(&file, user_id) {
            return Err(AppError::Forbidden("No permission".to_string()));
        }

        // 检查是否是视频文件
        let is_video = file.mime_type
            .as_deref()
            .map(|m| m.starts_with("video/"))
            .unwrap_or(false);

        if !is_video {
            return Err(AppError::BadRequest("File is not a video".to_string()));
        }

        // 如果已经存在 HLS 路径，直接返回
        if let Some(ref hls_path) = file.data.hls_path {
            let path = Path::new(hls_path);
            // 使用 metadata 安全地检查路径是否存在
            match tokio::fs::metadata(path).await {
                Ok(metadata) if metadata.is_file() => {
                    tracing::info!("HLS file already exists: {}", hls_path);
                    return Ok(hls_path.clone());
                }
                Ok(_) => {
                    tracing::warn!("HLS path exists but is not a file: {}", hls_path);
                    // 继续生成新的 HLS
                }
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                    tracing::debug!("HLS file not found, will generate new one: {}", hls_path);
                    // 文件不存在，继续生成
                }
                Err(e) => {
                    // 权限错误或其他错误，记录警告但继续尝试生成
                    tracing::warn!(
                        "Failed to check HLS file '{}': {} (kind: {:?}), will try to generate new one",
                        hls_path,
                        e,
                        e.kind()
                    );
                }
            }
        }

        // 获取视频文件路径
        tracing::info!("Getting video file path...");
        let video_path = if let Some(ref complete_path) = file.data.complete_path {
            tracing::info!("Using existing complete_path: {}", complete_path);
            PathBuf::from(complete_path)
        } else {
            // 动态合并分片文件
            tracing::info!("No complete_path, calling download_file to merge chunks...");
            match self.download_file(file_id, user_id).await {
                Ok(path) => {
                    tracing::info!("Successfully merged chunks to: {}", path.display());
                    path
                }
                Err(e) => {
                    tracing::error!("Failed to download/merge file chunks: {} (kind: {:?})", e, e);
                    return Err(e);
                }
            }
        };

        // 检查视频文件是否存在（使用 metadata 安全检查）
        match tokio::fs::metadata(&video_path).await {
            Ok(metadata) if metadata.is_file() => {
                tracing::debug!("Video file found: {} (size: {} bytes)", video_path.display(), metadata.len());
            }
            Ok(_) => {
                tracing::error!("Video path exists but is not a file: {}", video_path.display());
                return Err(AppError::NotFound(format!("Video path is not a file: {}", video_path.display())));
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                tracing::error!("Video file not found: {}", video_path.display());
                return Err(AppError::NotFound(format!("Video file not found: {}", video_path.display())));
            }
            Err(e) => {
                tracing::error!(
                    "Failed to check video file '{}': {} (kind: {:?}, os_error: {})",
                    video_path.display(),
                    e,
                    e.kind(),
                    e.raw_os_error().unwrap_or(-1)
                );
                return Err(AppError::Io(std::io::Error::new(
                    e.kind(),
                    format!(
                        "无法访问视频文件 '{}': {} (错误代码: {})",
                        video_path.display(),
                        e,
                        e.raw_os_error().unwrap_or(-1)
                    ),
                )));
            }
        }

        // 生成 HLS 输出目录（在数据块目录下的 hls 目录）
        let root_path = PathBuf::from(&file.data.root);
        
        // 尝试获取绝对路径（如果路径存在），否则使用相对路径
        // 注意：canonicalize() 在路径不存在或权限不足时会失败，需要安全处理
        let absolute_path_display = match root_path.canonicalize() {
            Ok(abs_path) => abs_path.display().to_string(),
            Err(e) => {
                // 如果 canonicalize 失败（路径不存在或权限问题），使用相对路径
                tracing::debug!(
                    "Cannot canonicalize path '{}': {} (kind: {:?}), using relative path",
                    root_path.display(),
                    e,
                    e.kind()
                );
                format!("{} (相对路径)", root_path.display())
            }
        };
        
        tracing::info!(
            "Creating HLS directory structure. Root path: {} (absolute: {})",
            root_path.display(),
            absolute_path_display
        );
        
        // 确保 Media 基础目录存在（如果路径以 Media 开头）
        // 检查路径的第一个组件是否为 "Media"
        if root_path.components().next()
            .and_then(|c| c.as_os_str().to_str())
            .map(|s| s == "Media")
            .unwrap_or(false)
        {
            let media_path = PathBuf::from("Media");
            tracing::info!("Ensuring Media base directory exists: {}", media_path.display());
            if let Err(e) = ensure_dir_exists(&media_path).await {
                tracing::warn!(
                    "Failed to ensure Media directory exists: {} (kind: {:?}, os_error: {}), continuing anyway",
                    e,
                    e.kind(),
                    e.raw_os_error().unwrap_or(-1)
                );
            } else {
                tracing::info!("Media base directory ensured");
            }
        }
        
        // 先确保根目录存在
        tracing::info!("Ensuring root directory exists: {}", root_path.display());
        ensure_dir_exists(&root_path).await.map_err(|e| {
            tracing::error!(
                "Failed to create root directory '{}': {} (kind: {:?}, os_error: {})",
                root_path.display(),
                e,
                e.kind(),
                e.raw_os_error().unwrap_or(-1)
            );
            AppError::Io(std::io::Error::new(
                e.kind(),
                format!(
                    "无法创建根目录 '{}': {} (错误代码: {})",
                    root_path.display(),
                    e,
                    e.raw_os_error().unwrap_or(-1)
                ),
            ))
        })?;
        tracing::info!("Root directory ensured: {}", root_path.display());
        
        let hls_dir = root_path.join("hls");
        tracing::info!("HLS directory path: {}", hls_dir.display());

        // 确保 HLS 目录存在
        tracing::info!("Ensuring HLS directory exists: {}", hls_dir.display());
        ensure_dir_exists(&hls_dir).await.map_err(|e| {
            let os_error = e.raw_os_error().unwrap_or(-1);
            tracing::error!(
                "Failed to create HLS directory '{}': {} (kind: {:?}, os_error: {})",
                hls_dir.display(),
                e,
                e.kind(),
                os_error
            );
            AppError::Io(std::io::Error::new(
                e.kind(),
                format!(
                    "无法创建 HLS 目录 '{}': {} (错误代码: {})",
                    hls_dir.display(),
                    e,
                    os_error
                ),
            ))
        })?;
        
        tracing::info!("Successfully created HLS directory structure: {}", hls_dir.display());

        // HLS 输出文件路径（临时未加密的m3u8文件）
        let temp_m3u8_path = hls_dir.join("playlist_temp.m3u8");
        // 加密后的m3u8文件路径
        let encrypted_m3u8_path = hls_dir.join("playlist.m3u8.encrypted");
        // 存储路径（相对于项目根目录）
        let hls_path_str = encrypted_m3u8_path.to_string_lossy().to_string();

        // 如果加密的 HLS 文件已存在，直接返回（使用 metadata 安全检查）
        match tokio::fs::metadata(&encrypted_m3u8_path).await {
            Ok(metadata) if metadata.is_file() => {
                tracing::info!("Encrypted HLS file already exists: {}", encrypted_m3u8_path.display());
                // 更新数据库中的 hls_path
                let mut file_data = file.data.clone();
                file_data.hls_path = Some(hls_path_str.clone());
                let data_json = serde_json::to_string(&file_data)
                    .map_err(|e| AppError::Internal(format!("Failed to serialize file data: {}", e)))?;

                sqlx::query(
                    r"
                    UPDATE file SET data = ?, updated_at = NOW()
                    WHERE id = ?
                    ",
                )
                .bind(&data_json)
                .bind(file_id)
                .execute(&self.pool)
                .await?;

                return Ok(hls_path_str);
            }
            Ok(_) => {
                tracing::warn!("HLS path exists but is not a file: {}", encrypted_m3u8_path.display());
                // 继续生成新的 HLS
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                tracing::debug!("Encrypted HLS file not found, will generate new one: {}", encrypted_m3u8_path.display());
                // 文件不存在，继续生成
            }
            Err(e) => {
                // 权限错误或其他错误，记录警告但继续尝试生成
                tracing::warn!(
                    "Failed to check encrypted HLS file '{}': {} (kind: {:?}, os_error: {}), will try to generate new one",
                    encrypted_m3u8_path.display(),
                    e,
                    e.kind(),
                    e.raw_os_error().unwrap_or(-1)
                );
            }
        }

        // 使用 ffmpeg 生成 HLS（生成到临时文件）
        // ffmpeg -i input.mp4 -c:v libx264 -c:a aac -hls_time 10 -hls_list_size 0 -hls_segment_filename "segment_%03d.ts" playlist_temp.m3u8
        let output = Command::new("ffmpeg")
            .arg("-i")
            .arg(video_path.as_os_str())
            .arg("-c:v")
            .arg("libx264")
            .arg("-c:a")
            .arg("aac")
            .arg("-hls_time")
            .arg("10")
            .arg("-hls_list_size")
            .arg("0")
            .arg("-hls_segment_filename")
            .arg(hls_dir.join("segment_%03d.ts").as_os_str())
            .arg(&temp_m3u8_path)
            .arg("-y")
            .output()
            .await
            .map_err(|e| {
                if e.kind() == std::io::ErrorKind::NotFound {
                    AppError::BadRequest(
                        "ffmpeg not found. Please install ffmpeg to generate HLS streams.".to_string()
                    )
                } else {
                    AppError::Io(std::io::Error::other(
                        format!("Failed to execute ffmpeg: {}", e),
                    ))
                }
            })?;

        if !output.status.success() {
            let error_msg = String::from_utf8_lossy(&output.stderr);
            return Err(AppError::BadRequest(format!(
                "Failed to generate HLS: {}",
                error_msg
            )));
        }

        // 读取生成的 m3u8 文件内容
        let m3u8_content = tokio::fs::read(&temp_m3u8_path).await?;

        // 加密 m3u8 文件内容
        use crate::utils::thumbnail::encrypt_hls_m3u8;
        let encrypted_m3u8 = encrypt_hls_m3u8(&m3u8_content, &self.thumbnail_encryption_key)?;

        // 保存加密后的 m3u8 文件
        tokio::fs::write(&encrypted_m3u8_path, &encrypted_m3u8).await?;

        // 删除临时未加密的 m3u8 文件
        tokio::fs::remove_file(&temp_m3u8_path).await.ok();

        // 更新数据库中的 hls_path
        let mut file_data = file.data.clone();
        file_data.hls_path = Some(hls_path_str.clone());
        let data_json = serde_json::to_string(&file_data)
            .map_err(|e| AppError::Internal(format!("Failed to serialize file data: {}", e)))?;

        sqlx::query(
            r"
            UPDATE file SET data = ?, updated_at = NOW()
            WHERE id = ?
            ",
        )
        .bind(&data_json)
        .bind(file_id)
        .execute(&self.pool)
        .await?;

        // 清理临时文件（如果是动态合并的）
        if file.data.complete_path.is_none() {
            tokio::fs::remove_file(&video_path).await.ok();
        }

        Ok(hls_path_str)
    }

    /// 获取 HLS 播放 URL（返回hls_path用于前端构建URL）
    pub async fn get_hls_url(
        &self,
        file_id: u64,
        user_id: u64,
    ) -> Result<String, AppError> {
        // 查询文件
        let file: FileModel = sqlx::query_as(
            r"
            SELECT id, name, extension, size, mime_type, data, hash_md5, 
                   created_at, updated_at, deleted, deleted_at, owner_id, 
                   COALESCE(extra_info, CAST('{}' AS JSON)) as extra_info
            FROM file 
            WHERE id = ? AND deleted = 1
            ",
        )
        .bind(file_id)
        .fetch_optional(&self.pool)
        .await?
        .ok_or_else(|| AppError::NotFound("File not found".to_string()))?;

        // 检查权限
        if !Self::check_file_access(&file, user_id) {
            return Err(AppError::Forbidden("No permission".to_string()));
        }

        // 获取 HLS 路径
        let hls_path = file.data.hls_path
            .ok_or_else(|| AppError::NotFound("HLS not generated".to_string()))?;

        // 检查文件是否存在
        let path = PathBuf::from(&hls_path);
        if !path.exists() {
            return Err(AppError::NotFound("HLS file not found".to_string()));
        }

        // 返回相对路径，前端会拼接基础 URL
        Ok(hls_path)
    }

    /// 获取解密后的 HLS m3u8 内容
    pub async fn get_decrypted_hls_m3u8(
        &self,
        file_id: u64,
        user_id: u64,
    ) -> Result<String, AppError> {
        use crate::utils::thumbnail::decrypt_hls_m3u8;

        // 查询文件
        let file: FileModel = sqlx::query_as(
            r"
            SELECT id, name, extension, size, mime_type, data, hash_md5, 
                   created_at, updated_at, deleted, deleted_at, owner_id, 
                   COALESCE(extra_info, CAST('{}' AS JSON)) as extra_info
            FROM file 
            WHERE id = ? AND deleted = 1
            ",
        )
        .bind(file_id)
        .fetch_optional(&self.pool)
        .await?
        .ok_or_else(|| AppError::NotFound("File not found".to_string()))?;

        // 检查权限
        if !Self::check_file_access(&file, user_id) {
            return Err(AppError::Forbidden("No permission".to_string()));
        }

        // 获取 HLS 路径
        let hls_path = file.data.hls_path
            .ok_or_else(|| AppError::NotFound("HLS not generated".to_string()))?;

        // 检查文件是否存在
        let encrypted_path = PathBuf::from(&hls_path);
        if !encrypted_path.exists() {
            return Err(AppError::NotFound("HLS file not found".to_string()));
        }

        // 读取加密的 m3u8 文件
        let encrypted_data = tokio::fs::read(&encrypted_path).await?;

        // 解密 m3u8 文件内容
        let decrypted_data = decrypt_hls_m3u8(&encrypted_data, &self.thumbnail_encryption_key)?;

        // 转换为字符串
        let m3u8_content = String::from_utf8(decrypted_data)
            .map_err(|e| AppError::Internal(format!("Failed to decode m3u8 content: {}", e)))?;

        Ok(m3u8_content)
    }
}

