use actix_multipart::Multipart;
use actix_web::{HttpMessage, HttpRequest, HttpResponse, web};
use futures_util::stream::TryStreamExt;
use serde::{Deserialize, Serialize};
use sqlx::Row;
use std::collections::HashMap;
use validator::Validate;

use crate::dto::response::ApiResponse;
use crate::error::{AppError, Result};
use crate::handlers::common::{create_file_service, get_user_id};
use crate::middleware::auth::{AuthenticatedUser, get_authenticated_user};
use crate::services::FileService;
use crate::state::AppState;
use crate::utils::sanitize_filename;

#[derive(Debug, Deserialize, Validate)]
pub struct InitChunkUploadRequest {
    #[validate(length(
        min = 1,
        max = 255,
        message = "File name must be between 1 and 255 characters"
    ))]
    pub name: String,

    #[validate(range(min = 1, message = "File size must be greater than 0"))]
    pub size: u64,

    #[validate(range(
        min = 1,
        max = 100_000,
        message = "Number of chunks must be between 1 and 100000"
    ))]
    pub chunks: u32,

    #[validate(length(
        min = 64,
        max = 64,
        message = "Blake3 hash must be exactly 64 characters"
    ))]
    pub hash_blake3: String,

    #[validate(length(max = 255, message = "MIME type must not exceed 255 characters"))]
    pub mime_type: Option<String>,

    /// 扩展信息（JSON格式），将在文件上传完成后保存到 file 表的 `extra_info` 字段
    pub extra_info: Option<serde_json::Value>,
}

#[derive(Debug, Clone, Serialize)]
pub struct FileCategoryResponse {
    pub id: u64,
    pub name: String,
}

#[derive(Debug, Serialize, Default)]
pub struct FileResponse {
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
    pub thumbnail_path: Option<String>,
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
    pub share_expires: Option<String>,
    pub download_count: u64,
    pub view_count: u64,
    pub version: u32,
    pub parent_version_id: Option<u64>,
    pub status: String,
    pub folder_id: Option<u64>,
    pub created_at: String,
    pub updated_at: String,
    pub accessed_at: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub thumbnail_uuid: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub is_favorite: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub categories: Option<Vec<FileCategoryResponse>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub extra_info: Option<serde_json::Value>,
}

#[derive(Debug, Deserialize)]
pub struct AddTagsRequest {
    pub tag_ids: Vec<u64>,
}

#[derive(Debug, Deserialize)]
pub struct AddCategoriesRequest {
    pub category_ids: Vec<u64>,
}

#[derive(Debug, Deserialize, Validate)]
pub struct UpdateFileRequest {
    #[validate(length(
        min = 1,
        max = 255,
        message = "File name must be between 1 and 255 characters"
    ))]
    pub name: Option<String>,

    /// 扩展信息（JSON格式）
    pub extra_info: Option<serde_json::Value>,
}

#[derive(Debug, Deserialize)]
pub struct FileListQuery {
    pub search: Option<String>,
    pub tag_id: Option<String>,
    pub category_id: Option<String>,
    /// 回收站类型：user_recycle_bin（用户回收站）、final_recycle_bin（最终回收站）、不传或normal（正常文件）
    pub recycle_bin: Option<String>,
    #[serde(default = "default_page")]
    pub page: u32,
    #[serde(default = "default_page_size")]
    pub page_size: u32,
}

const fn default_page() -> u32 {
    1
}

const fn default_page_size() -> u32 {
    50
}

/// 初始化分片上传
pub async fn init_chunk_upload(
    req: web::Json<InitChunkUploadRequest>,
    state: web::Data<AppState>,
    http_req: HttpRequest,
) -> Result<HttpResponse> {
    req.validate()
        .map_err(|e| AppError::Validation(e.to_string()))?;
    let user_id = get_user_id(&http_req)?;

    // Sanitize filename for security
    let sanitized_name = sanitize_filename(&req.name);
    // 记录接收到的 extra_info 用于调试
    if let Some(ref info) = req.extra_info {
        tracing::debug!(
            "Received extra_info in init_chunk_upload: {}",
            serde_json::to_string(info).unwrap_or_else(|_| "serialization failed".to_string())
        );
    } else {
        tracing::debug!("No extra_info in init_chunk_upload request");
    }

    let file_service = create_file_service(&state);

    let result = file_service
        .init_chunk_upload(
            sanitized_name,
            req.size,
            req.hash_blake3.clone(),
            req.mime_type.clone().unwrap_or_else(|| "application/octet-stream".to_string()),
            user_id,
            req.extra_info.clone(),
        )
        .await?;

    // 检查是否是秒传
    if let Some(file_id_str) = result.strip_prefix("existing:")
        && let Ok(file_id) = file_id_str.parse::<u64>() {
            return Ok(
                HttpResponse::Ok().json(ApiResponse::success(serde_json::json!({
                    "upload_id": result,
                    "existing_file_id": file_id
                }))),
            );
        }

    Ok(
        HttpResponse::Ok().json(ApiResponse::success(serde_json::json!({
            "upload_id": result
        }))),
    )
}

/// 上传单个分片
pub async fn upload_chunk(
    mut payload: Multipart,
    state: web::Data<AppState>,
    http_req: HttpRequest,
) -> Result<HttpResponse> {
    let user_id = { get_authenticated_user(&http_req)?.0.id };
    let file_service = FileService::new(
        state.db.clone(),
        state.sqlx_pool.clone(),
        state.chunk_manager.clone(),
        state.config.thumbnail_encryption_key().to_string(),
    );

    let mut upload_id = None;
    let mut chunk_index = None;
    let mut chunk_data = Vec::new();

    // 解析 multipart 数据
    while let Some(mut field) = payload.try_next().await? {
        let name = field.name();
        match name {
            "upload_id" => {
                let mut bytes = Vec::new();
                while let Some(chunk) = field.try_next().await? {
                    bytes.extend_from_slice(&chunk);
                }
                upload_id = Some(String::from_utf8(bytes).map_err(|e| {
                    AppError::BadRequest(format!("Invalid upload_id encoding: {e}"))
                })?);
            }
            "chunk_index" => {
                let mut bytes = Vec::new();
                while let Some(chunk) = field.try_next().await? {
                    bytes.extend_from_slice(&chunk);
                }
                let index_str = String::from_utf8(bytes).map_err(|e| {
                    AppError::BadRequest(format!("Invalid chunk_index encoding: {e}"))
                })?;
                chunk_index = Some(index_str.parse::<u32>().map_err(|e| {
                    AppError::BadRequest(format!("Invalid chunk_index format: {e}"))
                })?);
            }
            "file" => {
                while let Some(chunk) = field.try_next().await? {
                    chunk_data.extend_from_slice(&chunk);
                }
            }
            _ => {}
        }
    }

    let upload_id =
        upload_id.ok_or_else(|| AppError::BadRequest("Missing upload_id".to_string()))?;
    let chunk_index =
        chunk_index.ok_or_else(|| AppError::BadRequest("Missing chunk_index".to_string()))?;

    file_service
        .upload_chunk(upload_id, chunk_index, chunk_data, user_id)
        .await?;

    Ok(HttpResponse::Ok().json(ApiResponse::success(())))
}

#[derive(Debug, Deserialize, Validate)]
pub struct CompleteUploadRequest {
    #[validate(length(min = 1, message = "Upload ID is required"))]
    pub upload_id: String,
    pub category_ids: Option<Vec<u64>>,
    pub tag_ids: Option<Vec<u64>>,
    /// 扩展信息（JSON格式），如果提供则覆盖初始化时设置的 `extra_info`
    pub extra_info: Option<serde_json::Value>,
    /// 是否生成缩略图（默认为 true）
    #[serde(default = "default_true")]
    pub generate_thumbnail: bool,
}

fn default_true() -> bool {
    true
}

/// 完成上传
pub async fn complete_upload(
    req: web::Json<CompleteUploadRequest>,
    state: web::Data<AppState>,
    http_req: HttpRequest,
) -> Result<HttpResponse> {
    req.validate()
        .map_err(|e| AppError::Validation(e.to_string()))?;
    let user_id = { get_authenticated_user(&http_req)?.0.id };

    // 记录接收到的 extra_info 用于调试
    if let Some(ref info) = req.extra_info {
        tracing::debug!(
            "Received extra_info in complete_upload: {}",
            serde_json::to_string(info).unwrap_or_else(|_| "serialization failed".to_string())
        );
    } else {
        tracing::debug!("No extra_info in complete_upload request");
    }

    let file_service = FileService::new(
        state.db.clone(),
        state.sqlx_pool.clone(),
        state.chunk_manager.clone(),
        state.config.thumbnail_encryption_key().to_string(),
    );
    let file_id = file_service
        .complete_upload(
            req.upload_id.clone(),
            user_id,
            req.extra_info.clone(),
            req.generate_thumbnail,
        )
        .await?;

    // 添加分类和标签
    // 如果任何操作失败，需要回滚文件记录和文件
    let mut should_rollback = false;
    let mut rollback_error = None;

    // 添加分类
    if let Some(ref category_ids) = req.category_ids
        && !category_ids.is_empty()
            && let Err(e) = file_service
                .add_categories(file_id, category_ids.clone(), user_id)
                .await
            {
                should_rollback = true;
                rollback_error = Some(e);
            }

    // 添加标签（只有在分类添加成功或没有分类时才执行）
    if !should_rollback
        && let Some(ref tag_ids) = req.tag_ids
            && !tag_ids.is_empty()
                && let Err(e) = file_service
                    .add_tags(file_id, tag_ids.clone(), user_id)
                    .await
                {
                    should_rollback = true;
                    rollback_error = Some(e);
                }

    // 如果添加分类或标签失败，回滚文件记录和文件
    if should_rollback {
        // 先获取文件信息以便清理文件（在删除数据库记录之前）
        let file_info = file_service.get_file(file_id).await.ok();

        // 删除文件记录（硬删除，因为文件还没有完全成功保存）
        if let Err(delete_err) = sqlx::query("DELETE FROM file WHERE id = ?")
            .bind(file_id)
            .execute(&state.sqlx_pool)
            .await
        {
            tracing::error!(
                "Failed to rollback file record after category/tag error: {} (original error: {:?})",
                delete_err,
                rollback_error
            );
        }

        // 清理文件系统中的文件（只删除分片文件）
        if let Some(file) = file_info {
            // 删除所有分片文件
            let root_path = std::path::PathBuf::from(&file.data().root);
            for chunk_info in &file.data().chunk_map {
                let chunk_path = root_path.join(&chunk_info.uuid);
                if let Err(cleanup_err) = tokio::fs::remove_file(&chunk_path).await {
                    tracing::warn!(
                        "Failed to cleanup chunk file {} during rollback: {}",
                        chunk_info.uuid,
                        cleanup_err
                    );
                }
            }
        }

        // 返回原始错误
        return Err(rollback_error.unwrap_or_else(|| {
            AppError::Internal("Failed to add categories or tags".to_string())
        }));
    }

    Ok(
        HttpResponse::Ok().json(ApiResponse::success(serde_json::json!({
            "file_id": file_id
        }))),
    )
}

/// 获取上传状态
pub async fn get_upload_status(
    path: web::Path<String>,
    state: web::Data<AppState>,
) -> Result<HttpResponse> {
    let upload_id = path.into_inner();

    let file_service = FileService::new(
        state.db.clone(),
        state.sqlx_pool.clone(),
        state.chunk_manager.clone(),
        state.config.thumbnail_encryption_key().to_string(),
    );
    let (uploaded_chunks, total_chunks, is_complete) =
        file_service.get_upload_status_full(&upload_id).await?;

    Ok(
        HttpResponse::Ok().json(ApiResponse::success(serde_json::json!({
            "uploaded_chunks": uploaded_chunks,
            "total_chunks": total_chunks,
            "is_complete": is_complete
        }))),
    )
}

/// 下载文件
pub async fn download_file(
    path: web::Path<u64>,
    state: web::Data<AppState>,
    req: HttpRequest,
) -> Result<HttpResponse> {
    let file_id = path.into_inner();
    let user_id = {
        let extensions = req.extensions();
        extensions
            .get::<AuthenticatedUser>()
            .ok_or_else(|| AppError::Auth("Authentication required".to_string()))?
            .0
            .id
    };

    let file_service = FileService::new(
        state.db.clone(),
        state.sqlx_pool.clone(),
        state.chunk_manager.clone(),
        state.config.thumbnail_encryption_key().to_string(),
    );

    // 先获取文件信息以获取文件名
    let file_info = file_service.get_file(file_id).await?;
    let file_path = file_service.download_file(file_id, user_id).await?;

    // 检查是否是临时文件（动态合并的分片文件）
    let is_temp_file = file_path
        .file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| name.starts_with("temp_download_"));

    // 构建文件名（包含扩展名）
    let download_filename = if let Some(ext) = &file_info.extension {
        format!("{}.{}", file_info.name, ext)
    } else {
        file_info.name.clone()
    };

    // 读取文件并流式返回
    let mut file = actix_files::NamedFile::open(&file_path).map_err(AppError::Io)?;

    // 设置下载文件名
    file = file.set_content_disposition(actix_web::http::header::ContentDisposition {
        disposition: actix_web::http::header::DispositionType::Attachment,
        parameters: vec![actix_web::http::header::DispositionParam::Filename(
            download_filename.clone(),
        )],
    });

    let response = file.into_response(&req);

    // 如果是临时文件，在响应完成后异步清理
    if is_temp_file {
        let temp_path = file_path.clone();
        actix_web::rt::spawn(async move {
            // 等待一小段时间确保文件传输完成
            tokio::time::sleep(tokio::time::Duration::from_secs(1)).await;
            if let Err(e) = tokio::fs::remove_file(&temp_path).await {
                tracing::warn!("Failed to cleanup temporary download file: {}", e);
            }
        });
    }

    Ok(response)
}

/// 文件列表
pub async fn list_files(
    query: web::Query<FileListQuery>,
    state: web::Data<AppState>,
    http_req: HttpRequest,
) -> Result<HttpResponse> {
    let user_id = {
        let extensions = http_req.extensions();
        extensions
            .get::<AuthenticatedUser>()
            .ok_or_else(|| AppError::Auth("Authentication required".to_string()))?
            .0
            .id
    };

    let file_service = FileService::new(
        state.db.clone(),
        state.sqlx_pool.clone(),
        state.chunk_manager.clone(),
        state.config.thumbnail_encryption_key().to_string(),
    );

    let search = query
        .search
        .as_ref()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    // 解析 tag_id：从字符串转换为 u64（忽略空字符串）
    let tag_id = query
        .tag_id
        .as_ref()
        .filter(|s| !s.trim().is_empty())
        .and_then(|s| s.trim().parse::<u64>().ok());
    // 解析 category_id：从字符串转换为 u64（忽略空字符串）
    let category_id = query
        .category_id
        .as_ref()
        .filter(|s| !s.trim().is_empty())
        .and_then(|s| s.trim().parse::<u64>().ok());
    let page = query.page.max(1);
    let page_size = query.page_size.clamp(1, 1000);

    // 解析 recycle_bin 参数
    let recycle_bin_type = query
        .recycle_bin
        .as_ref()
        .map(|s| s.trim().to_lowercase())
        .filter(|s| !s.is_empty());

    tracing::debug!(
        "文件列表查询参数: user_id={}, search={:?}, tag_id={:?}, category_id={:?}, recycle_bin={:?}, page={}, page_size={}",
        user_id,
        search,
        tag_id,
        category_id,
        recycle_bin_type,
        page,
        page_size
    );

    let (files, total) = match recycle_bin_type.as_deref() {
        Some("user_recycle_bin") => {
            // 查询用户回收站（deleted=1，但用户在uploaders中deleted=2）
            file_service
                .list_user_recycle_bin_files(user_id, search, tag_id, category_id, page, page_size)
                .await?
        }
        Some("final_recycle_bin") => {
            // 查询最终回收站（deleted=2）- 只有admin可以访问
            // 在await之前先获取user信息，避免RefCell引用跨await点
            let user_role = {
                let extensions = http_req.extensions();
                let user = extensions
                    .get::<AuthenticatedUser>()
                    .ok_or_else(|| AppError::Auth("Authentication required".to_string()))?;
                user.0.role.clone()
            };

            if user_role != crate::models::user::Role::Admin {
                return Err(AppError::Authorization(
                    "Admin access required for final recycle bin".to_string(),
                ));
            }

            file_service
                .list_user_recycle_bin_files(user_id, search, tag_id, category_id, page, page_size)
                .await?
        }
        _ => {
            // 查询正常文件（deleted=1，且用户在uploaders中deleted=1或不存在）
            file_service
                .list_files(Some(user_id), search, tag_id, category_id, page, page_size)
                .await?
        }
    };

    let file_responses: Vec<FileResponse> = files
        .into_iter()
        .map(|mut f| {
            // 从data中提取thumbnail_path，并提取UUID
            let thumbnail_uuid = f.data().thumbnail_path.as_ref().and_then(|path| {
                // 从路径中提取UUID（路径格式：Media/thumbnails/.../{uuid}.thumb）
                std::path::Path::new(path)
                    .file_name()
                    .and_then(|n| n.to_str())
                    .and_then(|name| name.strip_suffix(".thumb"))
                    .map(|s| s.to_string())
            });

            // 检查是否收藏（需要查询数据库）
            // 这里暂时设为None，后续可以优化
            let is_favorite = None;

            // 从 uploaders 中提取当前用户的 album 和 subject，作为 extra_info 的顶层字段
            // 同时移除 uploaders 字段，前端不需要展示上传者信息
            if let Some(ref mut extra_info) = f.extra_info
                && let Some(obj) = extra_info.as_object_mut() {
                    // 从 uploaders 中提取当前用户的信息（先克隆以避免借用冲突）
                    let mut album_value = None;
                    let mut subject_value = None;
                    if let Some(uploaders) = obj.get("uploaders")
                        && let Some(uploaders_array) = uploaders.as_array()
                            && let Some(current_user_uploader) = uploaders_array.iter().find(|v| {
                                v.as_object()
                                    .and_then(|o| o.get("user_id"))
                                    .and_then(|id| id.as_u64())
                                    == Some(user_id)
                            })
                                && let Some(uploader_obj) = current_user_uploader.as_object() {
                                    // 提取 album 和 subject（克隆值）
                                    if let Some(album) =
                                        uploader_obj.get("album").and_then(|v| v.as_str())
                                    {
                                        album_value = Some(album.to_string());
                                    }
                                    if let Some(subject) =
                                        uploader_obj.get("subject").and_then(|v| v.as_str())
                                    {
                                        subject_value = Some(subject.to_string());
                                    }
                                }
                    // 移除 uploaders 字段
                    obj.remove("uploaders");
                    // 添加 album 和 subject 到顶层
                    if let Some(album) = album_value {
                        obj.insert("album".to_string(), serde_json::json!(album));
                    }
                    if let Some(subject) = subject_value {
                        obj.insert("subject".to_string(), serde_json::json!(subject));
                    }
                }

            // 先获取data()的结果，避免所有权问题
            let file_data = f.data();
            FileResponse {
                id: f.id,
                name: f.name,
                original_name: f.original_name,
                extension: f.extension,
                size: f.size,
                mime_type: f.mime_type,
                hash_blake3: f.hash_blake3,
                hash_md5: f.hash_md5,
                chunk_count: f.chunk_count,
                chunk_size: f.chunk_size,
                thumbnail_path: f.thumbnail_path,
                preview_status: f.preview_status,
                width: file_data.width,
                height: file_data.height,
                duration: f.duration,
                pages: f.pages,
                encoding: f.encoding,
                compression: f.compression,
                quality: f.quality,
                is_public: f.is_public,
                share_token: f.share_token,
                share_expires: f.share_expires.map(|dt| dt.to_rfc3339()),
                download_count: f.download_count,
                view_count: f.view_count,
                version: f.version,
                parent_version_id: f.parent_version_id,
                status: f.status,
                folder_id: f.folder_id,
                created_at: f.created_at.to_rfc3339(),
                updated_at: f.updated_at.to_rfc3339(),
                accessed_at: f.accessed_at.map(|dt| dt.to_rfc3339()),
                thumbnail_uuid,
                is_favorite,
                categories: None, // 普通文件列表API不查询分类信息
                extra_info: f.extra_info,
            }
        })
        .collect();

    Ok(
        HttpResponse::Ok().json(ApiResponse::success(serde_json::json!({
            "files": file_responses,
            "total": total,
            "page": page,
            "page_size": page_size
        }))),
    )
}

/// 获取文件详情
pub async fn get_file(
    path: web::Path<u64>,
    state: web::Data<AppState>,
    http_req: HttpRequest,
) -> Result<HttpResponse> {
    let file_id = path.into_inner();
    let user_id = {
        let extensions = http_req.extensions();
        extensions
            .get::<AuthenticatedUser>()
            .ok_or_else(|| AppError::Auth("Authentication required".to_string()))?
            .0
            .id
    };

    let file_service = FileService::new(
        state.db.clone(),
        state.sqlx_pool.clone(),
        state.chunk_manager.clone(),
        state.config.thumbnail_encryption_key().to_string(),
    );
    let mut file = file_service.get_file(file_id).await?;

    // 从 uploaders 中提取当前用户的 album 和 subject，作为 extra_info 的顶层字段
    // 同时移除 uploaders 字段，前端不需要展示上传者信息
    if let Some(ref mut extra_info) = file.extra_info
        && let Some(obj) = extra_info.as_object_mut() {
            // 从 uploaders 中提取当前用户的信息（先克隆以避免借用冲突）
            let mut album_value = None;
            let mut subject_value = None;
            if let Some(uploaders) = obj.get("uploaders")
                && let Some(uploaders_array) = uploaders.as_array()
                    && let Some(current_user_uploader) = uploaders_array.iter().find(|v| {
                        v.as_object()
                            .and_then(|o| o.get("user_id"))
                            .and_then(|id| id.as_u64())
                            == Some(user_id)
                    })
                        && let Some(uploader_obj) = current_user_uploader.as_object() {
                            // 提取 album 和 subject（克隆值）
                            if let Some(album) = uploader_obj.get("album").and_then(|v| v.as_str())
                            {
                                album_value = Some(album.to_string());
                            }
                            if let Some(subject) =
                                uploader_obj.get("subject").and_then(|v| v.as_str())
                            {
                                subject_value = Some(subject.to_string());
                            }
                        }
            // 移除 uploaders 字段
            obj.remove("uploaders");
            // 添加 album 和 subject 到顶层
            if let Some(album) = album_value {
                obj.insert("album".to_string(), serde_json::json!(album));
            }
            if let Some(subject) = subject_value {
                obj.insert("subject".to_string(), serde_json::json!(subject));
            }
        }

    Ok(HttpResponse::Ok().json(ApiResponse::success(file)))
}

/// 软删除文件
pub async fn delete_file(
    path: web::Path<u64>,
    state: web::Data<AppState>,
    http_req: HttpRequest,
) -> Result<HttpResponse> {
    let file_id = path.into_inner();
    let user_id = { get_authenticated_user(&http_req)?.0.id };

    let file_service = FileService::new(
        state.db.clone(),
        state.sqlx_pool.clone(),
        state.chunk_manager.clone(),
        state.config.thumbnail_encryption_key().to_string(),
    );
    file_service.delete_file(file_id, user_id).await?;

    Ok(HttpResponse::Ok().json(ApiResponse::success(())))
}

/// 恢复文件（从用户回收站恢复）
pub async fn restore_file(
    path: web::Path<u64>,
    state: web::Data<AppState>,
    http_req: HttpRequest,
) -> Result<HttpResponse> {
    let file_id = path.into_inner();
    let user_id = { get_authenticated_user(&http_req)?.0.id };

    let file_service = FileService::new(
        state.db.clone(),
        state.sqlx_pool.clone(),
        state.chunk_manager.clone(),
        state.config.thumbnail_encryption_key().to_string(),
    );
    file_service.restore_file_from_recycle_bin(file_id, user_id).await?;

    Ok(HttpResponse::Ok().json(ApiResponse::success(())))
}

/// 从用户回收站永久删除文件（对用户来说永久删除）
pub async fn permanently_delete_from_user_recycle_bin(
    path: web::Path<u64>,
    state: web::Data<AppState>,
    http_req: HttpRequest,
) -> Result<HttpResponse> {
    let file_id = path.into_inner();
    let user_id = { get_authenticated_user(&http_req)?.0.id };

    let file_service = FileService::new(
        state.db.clone(),
        state.sqlx_pool.clone(),
        state.chunk_manager.clone(),
        state.config.thumbnail_encryption_key().to_string(),
    );
    file_service
        .permanently_delete_from_user_recycle_bin(file_id, user_id)
        .await?;

    Ok(HttpResponse::Ok().json(ApiResponse::success(())))
}

/// 永久删除文件（从最终回收站删除，删除本地文件）- 只有admin可以执行
pub async fn permanent_delete_file(
    path: web::Path<u64>,
    state: web::Data<AppState>,
    http_req: HttpRequest,
) -> Result<HttpResponse> {
    let file_id = path.into_inner();
    let user_id = {
        let extensions = http_req.extensions();
        let user = extensions
            .get::<AuthenticatedUser>()
            .ok_or_else(|| AppError::Auth("Authentication required".to_string()))?;

        // 检查用户角色，只有admin才能永久删除文件
        if user.0.role != crate::models::user::Role::Admin {
            return Err(AppError::Authorization(
                "Admin access required for permanent delete".to_string(),
            ));
        }

        user.0.id
    };

    let file_service = FileService::new(
        state.db.clone(),
        state.sqlx_pool.clone(),
        state.chunk_manager.clone(),
        state.config.thumbnail_encryption_key().to_string(),
    );
    file_service.delete_file(file_id, user_id).await?;

    Ok(HttpResponse::Ok().json(ApiResponse::success(())))
}

/// 添加收藏
pub async fn add_favorite(
    path: web::Path<u64>,
    state: web::Data<AppState>,
    http_req: HttpRequest,
) -> Result<HttpResponse> {
    let file_id = path.into_inner();
    let user_id = {
        let extensions = http_req.extensions();
        extensions
            .get::<AuthenticatedUser>()
            .ok_or_else(|| AppError::Auth("Authentication required".to_string()))?
            .0
            .id
    };

    let file_service = FileService::new(
        state.db.clone(),
        state.sqlx_pool.clone(),
        state.chunk_manager.clone(),
        state.config.thumbnail_encryption_key().to_string(),
    );
    file_service.add_favorite(file_id, user_id).await?;

    Ok(HttpResponse::Ok().json(ApiResponse::success(())))
}

/// 取消收藏
pub async fn remove_favorite(
    path: web::Path<u64>,
    state: web::Data<AppState>,
    http_req: HttpRequest,
) -> Result<HttpResponse> {
    let file_id = path.into_inner();
    let user_id = {
        let extensions = http_req.extensions();
        extensions
            .get::<AuthenticatedUser>()
            .ok_or_else(|| AppError::Auth("Authentication required".to_string()))?
            .0
            .id
    };

    let file_service = FileService::new(
        state.db.clone(),
        state.sqlx_pool.clone(),
        state.chunk_manager.clone(),
        state.config.thumbnail_encryption_key().to_string(),
    );
    file_service.remove_favorite(file_id, user_id).await?;

    Ok(HttpResponse::Ok().json(ApiResponse::success(())))
}

/// 添加标签
pub async fn add_tags(
    path: web::Path<u64>,
    req: web::Json<AddTagsRequest>,
    state: web::Data<AppState>,
    http_req: HttpRequest,
) -> Result<HttpResponse> {
    let file_id = path.into_inner();
    let user_id = {
        let extensions = http_req.extensions();
        extensions
            .get::<AuthenticatedUser>()
            .ok_or_else(|| AppError::Auth("Authentication required".to_string()))?
            .0
            .id
    };

    let file_service = FileService::new(
        state.db.clone(),
        state.sqlx_pool.clone(),
        state.chunk_manager.clone(),
        state.config.thumbnail_encryption_key().to_string(),
    );

    // 检查文件是否存在以及用户权限
    let _file = file_service.get_file(file_id).await?;
    // 检查用户是否有编辑权限（通过file_user表）
    file_service.check_file_access(file_id, user_id).await?;

    file_service
        .add_tags(file_id, req.tag_ids.clone(), user_id)
        .await?;

    Ok(HttpResponse::Ok().json(ApiResponse::success(())))
}

/// 添加分类
pub async fn add_categories(
    path: web::Path<u64>,
    req: web::Json<AddCategoriesRequest>,
    state: web::Data<AppState>,
    http_req: HttpRequest,
) -> Result<HttpResponse> {
    let file_id = path.into_inner();
    let user_id = {
        let extensions = http_req.extensions();
        extensions
            .get::<AuthenticatedUser>()
            .ok_or_else(|| AppError::Auth("Authentication required".to_string()))?
            .0
            .id
    };

    let file_service = FileService::new(
        state.db.clone(),
        state.sqlx_pool.clone(),
        state.chunk_manager.clone(),
        state.config.thumbnail_encryption_key().to_string(),
    );

    // 检查文件是否存在以及用户权限
    let _file = file_service.get_file(file_id).await?;
    // 检查用户是否有编辑权限（通过file_user表）
    file_service.check_file_access(file_id, user_id).await?;

    file_service
        .add_categories(file_id, req.category_ids.clone(), user_id)
        .await?;

    Ok(HttpResponse::Ok().json(ApiResponse::success(())))
}

/// 更新文件信息
pub async fn update_file(
    path: web::Path<u64>,
    req: web::Json<UpdateFileRequest>,
    state: web::Data<AppState>,
    http_req: HttpRequest,
) -> Result<HttpResponse> {
    req.validate()
        .map_err(|e| AppError::Validation(e.to_string()))?;
    let file_id = path.into_inner();
    let user_id = get_user_id(&http_req)?;

    // Sanitize filename if provided
    let sanitized_name = req.name.as_ref().map(|name| sanitize_filename(name));

    let file_service = create_file_service(&state);
    let mut updated_file = file_service
        .update_file(file_id, user_id, sanitized_name.unwrap_or_default(), req.extra_info.clone())
        .await?;

    // 从 uploaders 中提取当前用户的 album 和 subject，作为 extra_info 的顶层字段
    // 同时移除 uploaders 字段，前端不需要展示上传者信息
    if let Some(ref mut extra_info) = updated_file.extra_info
        && let Some(obj) = extra_info.as_object_mut() {
            // 从 uploaders 中提取当前用户的信息（先克隆以避免借用冲突）
            let mut album_value = None;
            let mut subject_value = None;
            if let Some(uploaders) = obj.get("uploaders")
                && let Some(uploaders_array) = uploaders.as_array()
                    && let Some(current_user_uploader) = uploaders_array.iter().find(|v| {
                        v.as_object()
                            .and_then(|o| o.get("user_id"))
                            .and_then(|id| id.as_u64())
                            == Some(user_id)
                    })
                        && let Some(uploader_obj) = current_user_uploader.as_object() {
                            // 提取 album 和 subject（克隆值）
                            if let Some(album) = uploader_obj.get("album").and_then(|v| v.as_str())
                            {
                                album_value = Some(album.to_string());
                            }
                            if let Some(subject) =
                                uploader_obj.get("subject").and_then(|v| v.as_str())
                            {
                                subject_value = Some(subject.to_string());
                            }
                        }
            // 移除 uploaders 字段
            obj.remove("uploaders");
            // 添加 album 和 subject 到顶层
            if let Some(album) = album_value {
                obj.insert("album".to_string(), serde_json::json!(album));
            }
            if let Some(subject) = subject_value {
                obj.insert("subject".to_string(), serde_json::json!(subject));
            }
        }

    Ok(HttpResponse::Ok().json(ApiResponse::success(updated_file)))
}

/// 生成文件缩略图
pub async fn generate_thumbnail(
    path: web::Path<u64>,
    state: web::Data<AppState>,
    http_req: HttpRequest,
) -> Result<HttpResponse> {
    let file_id = path.into_inner();
    let user_id = {
        let extensions = http_req.extensions();
        extensions
            .get::<AuthenticatedUser>()
            .ok_or_else(|| AppError::Auth("Authentication required".to_string()))?
            .0
            .id
    };

    let file_service = FileService::new(
        state.db.clone(),
        state.sqlx_pool.clone(),
        state.chunk_manager.clone(),
        state.config.thumbnail_encryption_key().to_string(),
    );
    let thumbnail_uuid = file_service.generate_thumbnail(file_id, user_id).await?;

    Ok(
        HttpResponse::Ok().json(ApiResponse::success(serde_json::json!({
            "thumbnail_uuid": thumbnail_uuid
        }))),
    )
}

/// 获取文件缩略图（解密后返回）
pub async fn get_thumbnail(
    path: web::Path<u64>,
    state: web::Data<AppState>,
    http_req: HttpRequest,
) -> Result<HttpResponse> {
    let file_id = path.into_inner();
    let user_id = {
        let extensions = http_req.extensions();
        extensions
            .get::<AuthenticatedUser>()
            .ok_or_else(|| AppError::Auth("Authentication required".to_string()))?
            .0
            .id
    };

    let file_service = FileService::new(
        state.db.clone(),
        state.sqlx_pool.clone(),
        state.chunk_manager.clone(),
        state.config.thumbnail_encryption_key().to_string(),
    );
    let thumbnail_data = file_service.get_thumbnail(file_id, user_id).await?;

    Ok(HttpResponse::Ok()
        .content_type("image/jpeg")
        .body(thumbnail_data))
}

/// 获取缩略图 - 公开接口（不需要认证，用于标签文件展示）
pub async fn get_thumbnail_public(
    path: web::Path<u64>,
    state: web::Data<AppState>,
) -> Result<HttpResponse> {
    use crate::models::file::File as FileModel;
    use crate::utils::thumbnail::decrypt_thumbnail;

    let file_id = path.into_inner();

    tracing::info!("获取公开缩略图: file_id={}", file_id);

    // 查询文件信息 - 公开API允许访问所有未永久删除的文件
    let file: FileModel = sqlx::query_as(
        r"
        SELECT id, name, extension, size, mime_type, data, hash_blake3,
               created_at, updated_at, deleted, deleted_at, owner_id,
               COALESCE(extra_info, CAST('{}' AS JSON)) as extra_info
        FROM file
        WHERE id = ? AND deleted != 0
        ",
    )
    .bind(file_id)
    .fetch_optional(&state.sqlx_pool)
    .await?
    .ok_or_else(|| {
        tracing::warn!("文件不存在或已永久删除: file_id={}", file_id);
        AppError::NotFound("File not found".to_string())
    })?;

    tracing::info!(
        "找到文件: file_id={}, name={}, has_thumbnail={}",
        file.id,
        file.name,
        file.data().thumbnail_path.is_some()
    );

    // 检查是否有缩略图
    if let Some(ref thumbnail_path) = file.data().thumbnail_path {
        let normalized_path = thumbnail_path.replace('\\', "/").to_string();
        tracing::info!("缩略图路径: {}", normalized_path);

        let path = std::path::PathBuf::from(&normalized_path);

        match tokio::fs::metadata(&path).await {
            Ok(metadata) => {
                tracing::info!("缩略图文件存在: size={}", metadata.len());

                // 读取并解密缩略图
                let thumbnail_data = tokio::fs::read(&path).await.map_err(AppError::Io)?;
                tracing::info!("读取缩略图数据成功: size={}", thumbnail_data.len());

                let decrypted_data =
                    decrypt_thumbnail(&thumbnail_data, state.config.thumbnail_encryption_key())?;
                tracing::info!("解密缩略图成功: size={}", decrypted_data.len());

                return Ok(HttpResponse::Ok()
                    .content_type("image/jpeg")
                    .body(decrypted_data));
            }
            Err(e) => {
                tracing::warn!("缩略图文件不存在或无法访问: {} - {}", normalized_path, e);
            }
        }
    } else {
        tracing::warn!("文件没有缩略图: file_id={}", file_id);
    }

    Err(AppError::NotFound("Thumbnail not found".to_string()))
}

/// 文件列表 - 公开接口（不需要认证，用于首页展示）
/// 获取所有文件数据（一次性返回，无分页）
/// GET /api/v1/files/all
/// 返回当前用户的所有文件数据，用于批量操作或数据导出
pub async fn get_all_files(
    state: web::Data<AppState>,
    http_req: HttpRequest,
) -> Result<HttpResponse> {
    let user_id = {
        let extensions = http_req.extensions();
        extensions
            .get::<AuthenticatedUser>()
            .ok_or_else(|| AppError::Auth("Authentication required".to_string()))?
            .0
            .id
    };

    let file_service = FileService::new(
        state.db.clone(),
        state.sqlx_pool.clone(),
        state.chunk_manager.clone(),
        state.config.thumbnail_encryption_key().to_string(),
    );

    // 获取所有正常文件（不包括回收站文件）
    let files = file_service.get_all_files(user_id).await?;

    // 获取所有文件的分类信息
    let mut file_categories = HashMap::new();

    if !files.is_empty() {
        // 为每个文件查询其分类信息
        for file in &files {
            // 使用运行时查询避免编译时宏问题
            let query = r"
                SELECT fc.id as category_id, fc.name as category_name
                FROM file_category_relation fcr
                INNER JOIN file_category fc ON fcr.category_id = fc.id
                WHERE fcr.file_id = ?
                ORDER BY fc.name
            ";

            let categories: Vec<(u64, String)> = sqlx::query(query)
                .bind(file.id)
                .fetch_all(&state.sqlx_pool)
                .await?
                .into_iter()
                .map(|row| {
                    let category_id: u64 = row.get(0);
                    let category_name: String = row.get(1);
                    (category_id, category_name)
                })
                .collect();

            if !categories.is_empty() {
                let category_list: Vec<FileCategoryResponse> = categories
                    .into_iter()
                    .map(|(category_id, category_name)| FileCategoryResponse {
                        id: category_id,
                        name: category_name,
                    })
                    .collect();
                file_categories.insert(file.id, category_list);
            }
        }
    }

    let file_responses: Vec<FileResponse> = files
        .into_iter()
        .map(|f| {
            let categories = file_categories.get(&f.id).cloned();
            // 从data中提取thumbnail_path，并提取UUID
            let thumbnail_uuid = f.data().thumbnail_path.as_ref().and_then(|path| {
                std::path::Path::new(path)
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .map(|s| s.to_string())
            });

            // 缩略图UUID已在上面提取，这里不需要额外处理

            // 先获取data()的结果，避免所有权问题
            let file_data = f.data();
            FileResponse {
                id: f.id,
                name: f.name,
                original_name: f.original_name,
                extension: f.extension,
                size: f.size,
                mime_type: f.mime_type,
                hash_blake3: f.hash_blake3,
                hash_md5: f.hash_md5,
                chunk_count: f.chunk_count,
                chunk_size: f.chunk_size,
                thumbnail_path: f.thumbnail_path,
                preview_status: f.preview_status,
                width: file_data.width,
                height: file_data.height,
                duration: f.duration,
                pages: f.pages,
                encoding: f.encoding,
                compression: f.compression,
                quality: f.quality,
                is_public: f.is_public,
                share_token: f.share_token,
                share_expires: f.share_expires.map(|dt| dt.to_rfc3339()),
                download_count: f.download_count,
                view_count: f.view_count,
                version: f.version,
                parent_version_id: f.parent_version_id,
                status: f.status.clone(),
                folder_id: f.folder_id,
                created_at: f.created_at.to_rfc3339(),
                updated_at: f.updated_at.to_rfc3339(),
                accessed_at: f.accessed_at.map(|dt| dt.to_rfc3339()),
                thumbnail_uuid,
                is_favorite: None, // 暂时不检查收藏状态，提高性能
                categories,
                extra_info: f.extra_info,
            }
        })
        .collect();

    let response = ApiResponse {
        code: 0,
        msg: "success".to_string(),
        data: file_responses,
    };

    Ok(HttpResponse::Ok().json(response))
}

pub async fn list_files_public(
    query: web::Query<FileListQuery>,
    state: web::Data<AppState>,
) -> Result<HttpResponse> {
    use crate::models::file::File as FileModel;

    let search = query
        .search
        .as_ref()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let tag_id = query
        .tag_id
        .as_ref()
        .filter(|s| !s.trim().is_empty())
        .and_then(|s| s.trim().parse::<u64>().ok());
    let category_id = query
        .category_id
        .as_ref()
        .filter(|s| !s.trim().is_empty())
        .and_then(|s| s.trim().parse::<u64>().ok());
    let page = query.page.max(1);
    let page_size = query.page_size.clamp(1, 1000);

    let offset = (page - 1) * page_size;

    // 执行查询
    let files: Vec<FileModel> = if tag_id.is_some() || category_id.is_some() {
        // 如果有tag_id或category_id，使用JOIN查询
        if let (Some(tag), Some(cat)) = (tag_id, category_id) {
            sqlx::query_as(
                r"
                SELECT DISTINCT f.id, f.name, f.extension, f.size, f.mime_type, f.data(), f.hash_blake3,
                       f.created_at, f.updated_at, f.deleted, f.deleted_at, f.owner_id,
                       COALESCE(f.extra_info, CAST('{}' AS JSON)) as extra_info
                FROM file f
                INNER JOIN file_tag_relation ftr ON f.id = ftr.file_id
                INNER JOIN file_category_relation fcr ON f.id = fcr.file_id
                WHERE f.deleted = 1 AND ftr.tag_id = ? AND fcr.category_id = ?
                ORDER BY f.created_at DESC
                LIMIT ? OFFSET ?
                ",
            )
            .bind(tag)
            .bind(cat)
            .bind(i64::from(page_size))
            .bind(i64::from(offset))
            .fetch_all(&state.sqlx_pool)
            .await?
        } else if let Some(tag) = tag_id {
            sqlx::query_as(
                r"
                SELECT DISTINCT f.id, f.name, f.extension, f.size, f.mime_type, f.data(), f.hash_blake3,
                       f.created_at, f.updated_at, f.deleted, f.deleted_at, f.owner_id,
                       COALESCE(f.extra_info, CAST('{}' AS JSON)) as extra_info
                FROM file f
                INNER JOIN file_tag_relation ftr ON f.id = ftr.file_id
                WHERE f.deleted = 1 AND ftr.tag_id = ?
                ORDER BY f.created_at DESC
                LIMIT ? OFFSET ?
                ",
            )
            .bind(tag)
            .bind(i64::from(page_size))
            .bind(i64::from(offset))
            .fetch_all(&state.sqlx_pool)
            .await?
        } else if let Some(cat) = category_id {
            sqlx::query_as(
                r"
                SELECT DISTINCT f.id, f.name, f.extension, f.size, f.mime_type, f.data(), f.hash_blake3,
                       f.created_at, f.updated_at, f.deleted, f.deleted_at, f.owner_id,
                       COALESCE(f.extra_info, CAST('{}' AS JSON)) as extra_info
                FROM file f
                INNER JOIN file_category_relation fcr ON f.id = fcr.file_id
                WHERE f.deleted = 1 AND fcr.category_id = ?
                ORDER BY f.created_at DESC
                LIMIT ? OFFSET ?
                ",
            )
            .bind(cat)
            .bind(i64::from(page_size))
            .bind(i64::from(offset))
            .fetch_all(&state.sqlx_pool)
            .await?
        } else {
            Vec::new()
        }
    } else {
        // 没有tag_id和category_id，直接查询
        let query_sql = if search.is_some() {
            r"
            SELECT DISTINCT f.id, f.name, f.extension, f.size, f.mime_type, f.data(), f.hash_blake3, 
                   f.created_at, f.updated_at, f.deleted, f.deleted_at, f.owner_id, 
                   COALESCE(f.extra_info, CAST('{}' AS JSON)) as extra_info
            FROM file f
            WHERE f.deleted = 1 AND f.name LIKE ?
            ORDER BY f.created_at DESC
            LIMIT ? OFFSET ?
            "
        } else {
            r"
            SELECT DISTINCT f.id, f.name, f.extension, f.size, f.mime_type, f.data(), f.hash_blake3, 
                   f.created_at, f.updated_at, f.deleted, f.deleted_at, f.owner_id, 
                   COALESCE(f.extra_info, CAST('{}' AS JSON)) as extra_info
            FROM file f
            WHERE f.deleted = 1
            ORDER BY f.created_at DESC
            LIMIT ? OFFSET ?
            "
        };

        if let Some(ref search_str) = search {
            sqlx::query_as(query_sql)
                .bind(format!("%{}%", search_str))
                .bind(i64::from(page_size))
                .bind(i64::from(offset))
                .fetch_all(&state.sqlx_pool)
                .await?
        } else {
            sqlx::query_as(query_sql)
                .bind(i64::from(page_size))
                .bind(i64::from(offset))
                .fetch_all(&state.sqlx_pool)
                .await?
        }
    };

    // 获取总数
    let total: i64 = if let (Some(tag), Some(cat)) = (tag_id, category_id) {
        sqlx::query_scalar(
            "SELECT COUNT(DISTINCT f.id) FROM file f INNER JOIN file_tag_relation ftr ON f.id = ftr.file_id INNER JOIN file_category_relation fcr ON f.id = fcr.file_id WHERE f.deleted = 1 AND ftr.tag_id = ? AND fcr.category_id = ?"
        )
        .bind(tag)
        .bind(cat)
        .fetch_one(&state.sqlx_pool)
        .await?
    } else if let Some(tag) = tag_id {
        sqlx::query_scalar(
            "SELECT COUNT(DISTINCT f.id) FROM file f INNER JOIN file_tag_relation ftr ON f.id = ftr.file_id WHERE f.deleted = 1 AND ftr.tag_id = ?"
        )
        .bind(tag)
        .fetch_one(&state.sqlx_pool)
        .await?
    } else if let Some(cat) = category_id {
        sqlx::query_scalar(
            "SELECT COUNT(DISTINCT f.id) FROM file f INNER JOIN file_category_relation fcr ON f.id = fcr.file_id WHERE f.deleted = 1 AND fcr.category_id = ?"
        )
        .bind(cat)
        .fetch_one(&state.sqlx_pool)
        .await?
    } else if let Some(search_term) = &search {
        sqlx::query_scalar(
            "SELECT COUNT(DISTINCT f.id) FROM file f WHERE f.deleted = 1 AND f.name LIKE ?",
        )
        .bind(format!("%{}%", search_term))
        .fetch_one(&state.sqlx_pool)
        .await?
    } else {
        sqlx::query_scalar("SELECT COUNT(DISTINCT f.id) FROM file f WHERE f.deleted = 1")
            .fetch_one(&state.sqlx_pool)
            .await?
    };

    // 转换为 FileResponse
    let file_responses: Vec<FileResponse> = files
        .into_iter()
        .map(|f| {
            // 从data中提取thumbnail_path，并提取UUID
            let thumbnail_uuid = f.data().thumbnail_path.as_ref().and_then(|path| {
                // 从路径中提取UUID（路径格式：Media/thumbnails/.../{uuid}.thumb）
                std::path::Path::new(path)
                    .file_name()
                    .and_then(|n| n.to_str())
                    .and_then(|name| name.strip_suffix(".thumb"))
                    .map(|s| s.to_string())
            });

            FileResponse {
                id: f.id,
                name: f.name,
                original_name: f.original_name,
                extension: f.extension,
                size: f.size,
                mime_type: f.mime_type,
                hash_blake3: f.hash_blake3,
                hash_md5: f.hash_md5,
                chunk_count: f.chunk_count,
                chunk_size: f.chunk_size,
                thumbnail_path: f.thumbnail_path.clone(),
                preview_status: f.preview_status,
                width: f.width,
                height: f.height,
                duration: f.duration,
                pages: f.pages,
                encoding: f.encoding,
                compression: f.compression,
                quality: f.quality,
                is_public: f.is_public,
                share_token: f.share_token,
                share_expires: f.share_expires.map(|dt| dt.to_rfc3339()),
                download_count: f.download_count,
                view_count: f.view_count,
                version: f.version,
                parent_version_id: f.parent_version_id,
                status: f.status,
                folder_id: f.folder_id,
                created_at: f.created_at.to_rfc3339(),
                updated_at: f.updated_at.to_rfc3339(),
                accessed_at: f.accessed_at.map(|dt| dt.to_rfc3339()),
                thumbnail_uuid,
                is_favorite: None,
                categories: None, // 公开接口不返回分类信息
                extra_info: f.extra_info.clone(),
            }
        })
        .collect();

    Ok(
        HttpResponse::Ok().json(ApiResponse::success(serde_json::json!({
            "files": file_responses,
            "total": total as u64,
            "page": page,
            "page_size": page_size
        }))),
    )
}

/// 下载文件 - 公开接口（不需要认证，用于标签文件展示）
pub async fn download_file_public(
    path: web::Path<u64>,
    state: web::Data<AppState>,
    req: HttpRequest,
) -> Result<HttpResponse> {
    use crate::models::file::File as FileModel;
    use crate::utils::file_utils::ensure_dir_exists;
    use std::path::PathBuf;
    use tokio::fs::{File, OpenOptions};
    use tokio::io::{AsyncReadExt, AsyncWriteExt, BufWriter};
    use uuid::Uuid;

    let file_id = path.into_inner();

    // 查询文件信息（不检查用户权限）
    let file_info: FileModel = sqlx::query_as(
        r"
        SELECT id, name, extension, size, mime_type, data, hash_blake3, 
               created_at, updated_at, deleted, deleted_at, owner_id, 
               COALESCE(extra_info, CAST('{}' AS JSON)) as extra_info
        FROM file 
        WHERE id = ? AND deleted = 1
        ",
    )
    .bind(file_id)
    .fetch_optional(&state.sqlx_pool)
    .await?
    .ok_or_else(|| AppError::NotFound("File not found".to_string()))?;

    // 如果存在完整文件，优先返回
    let file_path = if let Some(complete_path) = &file_info.data().complete_path {
        let path = PathBuf::from(complete_path);
        tracing::debug!("尝试访问完整文件路径: {}", path.display());
        if tokio::fs::metadata(&path).await.is_ok() {
            tracing::debug!("完整文件存在，直接返回");
            path
        } else {
            tracing::warn!("完整文件不存在: {}，将动态合并分片", path.display());
            // 动态合并分片
            let root_path = PathBuf::from(&file_info.data().root);
            tracing::debug!("分片根路径: {}", root_path.display());
            ensure_dir_exists(&root_path).await.map_err(AppError::Io)?;

            let temp_complete_path = root_path.join(format!("temp_download_{}", Uuid::new_v4()));
            let mut complete_file = BufWriter::new(
                OpenOptions::new()
                    .create(true)
                    .write(true)
                    .truncate(true)
                    .open(&temp_complete_path)
                    .await
                    .map_err(AppError::Io)?,
            );

            for chunk_info in &file_info.data().chunk_map {
                let chunk_path = root_path.join(&chunk_info.uuid);
                tracing::debug!(
                    "尝试读取分片文件: {} (索引: {}, 大小: {})",
                    chunk_path.display(),
                    chunk_info.index,
                    chunk_info.size
                );

                if !chunk_path.exists() {
                    tracing::error!("分片文件不存在: {}", chunk_path.display());
                    return Err(AppError::NotFound(format!(
                        "分片文件不存在: {}",
                        chunk_path.display()
                    )));
                }

                let mut chunk_file = File::open(&chunk_path).await.map_err(AppError::Io)?;
                let mut buffer = vec![0u8; 8192];

                loop {
                    let n = chunk_file.read(&mut buffer).await.map_err(AppError::Io)?;
                    if n == 0 {
                        break;
                    }
                    complete_file
                        .write_all(&buffer[..n])
                        .await
                        .map_err(AppError::Io)?;
                }
            }

            complete_file.flush().await.map_err(AppError::Io)?;
            drop(complete_file);
            temp_complete_path
        }
    } else {
        // 动态合并分片
        let root_path = PathBuf::from(&file_info.data().root);
        tracing::debug!("分片根路径: {}", root_path.display());
        ensure_dir_exists(&root_path).await.map_err(AppError::Io)?;

        let temp_complete_path = root_path.join(format!("temp_download_{}", Uuid::new_v4()));
        tracing::debug!("临时完整文件路径: {}", temp_complete_path.display());
        let mut complete_file = BufWriter::new(
            OpenOptions::new()
                .create(true)
                .write(true)
                .truncate(true)
                .open(&temp_complete_path)
                .await
                .map_err(AppError::Io)?,
        );

        for chunk_info in &file_info.data().chunk_map {
            let chunk_path = root_path.join(&chunk_info.uuid);
            tracing::debug!(
                "尝试读取分片文件: {} (索引: {}, 大小: {})",
                chunk_path.display(),
                chunk_info.index,
                chunk_info.size
            );

            if !chunk_path.exists() {
                tracing::error!("分片文件不存在: {}", chunk_path.display());
                return Err(AppError::NotFound(format!(
                    "分片文件不存在: {}",
                    chunk_path.display()
                )));
            }

            let mut chunk_file = File::open(&chunk_path).await.map_err(AppError::Io)?;
            let mut buffer = vec![0u8; 8192];

            loop {
                let n = chunk_file.read(&mut buffer).await.map_err(AppError::Io)?;
                if n == 0 {
                    break;
                }
                complete_file
                    .write_all(&buffer[..n])
                    .await
                    .map_err(AppError::Io)?;
            }
        }

        complete_file.flush().await.map_err(AppError::Io)?;
        drop(complete_file);
        temp_complete_path
    };

    // 检查是否是临时文件
    let is_temp_file = file_path
        .file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| name.starts_with("temp_download_"));

    // 构建文件名
    let download_filename = if let Some(ext) = &file_info.extension {
        format!("{}.{}", file_info.name, ext)
    } else {
        file_info.name.clone()
    };

    // 读取文件并流式返回
    let mut file = actix_files::NamedFile::open(&file_path).map_err(AppError::Io)?;

    file = file.set_content_disposition(actix_web::http::header::ContentDisposition {
        disposition: actix_web::http::header::DispositionType::Attachment,
        parameters: vec![actix_web::http::header::DispositionParam::Filename(
            download_filename.clone(),
        )],
    });

    let response = file.into_response(&req);

    // 如果是临时文件，在响应完成后异步清理
    if is_temp_file {
        let temp_path = file_path.clone();
        actix_web::rt::spawn(async move {
            tokio::time::sleep(tokio::time::Duration::from_secs(1)).await;
            if let Err(e) = tokio::fs::remove_file(&temp_path).await {
                tracing::warn!("Failed to cleanup temporary download file: {}", e);
            }
        });
    }

    Ok(response)
}

/// 生成 HLS 流文件
pub async fn generate_hls(
    path: web::Path<u64>,
    state: web::Data<AppState>,
    http_req: HttpRequest,
) -> Result<HttpResponse> {
    let file_id = path.into_inner();
    let user_id = {
        let extensions = http_req.extensions();
        extensions
            .get::<AuthenticatedUser>()
            .ok_or_else(|| AppError::Auth("Authentication required".to_string()))?
            .0
            .id
    };

    let file_service = FileService::new(
        state.db.clone(),
        state.sqlx_pool.clone(),
        state.chunk_manager.clone(),
        state.config.thumbnail_encryption_key().to_string(),
    );
    let hls_path = file_service.generate_hls(file_id, user_id).await?;

    Ok(
        HttpResponse::Ok().json(ApiResponse::success(serde_json::json!({
            "hls_path": hls_path
        }))),
    )
}

/// 获取 HLS 播放 URL
pub async fn get_hls_url(
    path: web::Path<u64>,
    state: web::Data<AppState>,
    http_req: HttpRequest,
) -> Result<HttpResponse> {
    let file_id = path.into_inner();
    let user_id = {
        let extensions = http_req.extensions();
        extensions
            .get::<AuthenticatedUser>()
            .ok_or_else(|| AppError::Auth("Authentication required".to_string()))?
            .0
            .id
    };

    let file_service = FileService::new(
        state.db.clone(),
        state.sqlx_pool.clone(),
        state.chunk_manager.clone(),
        state.config.thumbnail_encryption_key().to_string(),
    );
    let hls_path = file_service.get_hls_url(file_id, user_id).await?;

    Ok(
        HttpResponse::Ok().json(ApiResponse::success(serde_json::json!({
            "hls_path": hls_path
        }))),
    )
}

/// 获取解密后的 HLS m3u8 内容
pub async fn get_decrypted_hls_m3u8(
    path: web::Path<u64>,
    state: web::Data<AppState>,
    http_req: HttpRequest,
) -> Result<HttpResponse> {
    let file_id = path.into_inner();
    let user_id = {
        let extensions = http_req.extensions();
        extensions
            .get::<AuthenticatedUser>()
            .ok_or_else(|| AppError::Auth("Authentication required".to_string()))?
            .0
            .id
    };

    let file_service = FileService::new(
        state.db.clone(),
        state.sqlx_pool.clone(),
        state.chunk_manager.clone(),
        state.config.thumbnail_encryption_key().to_string(),
    );
    let m3u8_content = file_service
        .get_decrypted_hls_m3u8(file_id, user_id)
        .await?;

    Ok(HttpResponse::Ok()
        .content_type("application/vnd.apple.mpegurl")
        .body(m3u8_content))
}

/// 批量下载文件（按Album/Subject结构组织）- 仅限当前用户文件
pub async fn bulk_download_files(
    state: web::Data<AppState>,
    http_req: HttpRequest,
) -> Result<HttpResponse> {
    let user_id = { get_authenticated_user(&http_req)?.0.id };

    let file_service = FileService::new(
        state.db.clone(),
        state.sqlx_pool.clone(),
        state.chunk_manager.clone(),
        state.config.thumbnail_encryption_key().to_string(),
    );

    // 创建ZIP文件
    let zip_path = file_service.create_bulk_download_zip(user_id).await?;

    // 检查ZIP文件是否存在
    if !zip_path.exists() {
        return Err(AppError::Internal(
            "Failed to create bulk download ZIP".to_string(),
        ));
    }

    // 读取ZIP文件内容
    let zip_content = tokio::fs::read(&zip_path).await.map_err(AppError::Io)?;

    // 清理临时ZIP文件
    if let Err(e) = tokio::fs::remove_file(&zip_path).await {
        tracing::warn!("Failed to cleanup temporary ZIP file: {}", e);
    }

    // 生成下载文件名
    let timestamp = chrono::Utc::now().format("%Y%m%d_%H%M%S");
    let filename = format!("bulk_download_{}_{}.zip", user_id, timestamp);

    // 返回ZIP文件
    Ok(HttpResponse::Ok()
        .content_type("application/zip")
        .insert_header((
            "Content-Disposition",
            format!("attachment; filename=\"{}\"", filename),
        ))
        .body(zip_content))
}

/// 提供 HLS 文件访问（静态文件服务，用于TS segment文件）
#[allow(dead_code)] // 通过路由使用
pub async fn serve_hls_file(req: HttpRequest, _state: web::Data<AppState>) -> Result<HttpResponse> {
    use std::path::PathBuf;

    // 验证用户身份（通过认证中间件）
    // 注意：虽然这里获取了user_id，但由于静态文件服务已经通过认证中间件验证，
    // 这里主要用于确保请求已通过认证，不需要额外的权限检查
    let _user_id = {
        let extensions = req.extensions();
        extensions
            .get::<AuthenticatedUser>()
            .ok_or_else(|| AppError::Auth("Authentication required".to_string()))?
            .0
            .id
    };

    // 从请求路径中提取文件路径
    // 路径格式：Media/{year}/{month}/{day}/{md5}/hls/segment_xxx.ts
    let path = req.match_info().query("file_path");
    let file_path = PathBuf::from("Media").join(path);

    // 安全检查：确保路径在 Media 目录下
    let normalized_path = file_path
        .canonicalize()
        .map_err(|_| AppError::NotFound("File not found".to_string()))?;

    let media_path = PathBuf::from("Media")
        .canonicalize()
        .map_err(|_| AppError::NotFound("Media directory not found".to_string()))?;

    if !normalized_path.starts_with(&media_path) {
        return Err(AppError::Forbidden("Access denied".to_string()));
    }

    // 检查文件是否存在
    if !normalized_path.exists() {
        return Err(AppError::NotFound("File not found".to_string()));
    }

    // 根据文件扩展名设置 Content-Type
    let content_type = if normalized_path.extension().and_then(|e| e.to_str()) == Some("m3u8") {
        "application/vnd.apple.mpegurl"
    } else if normalized_path.extension().and_then(|e| e.to_str()) == Some("ts") {
        "video/mp2t"
    } else {
        "application/octet-stream"
    };

    // 读取文件内容
    let file_content = tokio::fs::read(&normalized_path)
        .await
        .map_err(AppError::Io)?;

    // 构建响应并设置 Content-Type
    Ok(HttpResponse::Ok()
        .content_type(content_type)
        .body(file_content))
}
