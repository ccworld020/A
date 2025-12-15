use crate::error::AppError;
use crate::services::cleanup_service::{CleanupConfig, CleanupService, CleanupStats};
use crate::services::FileService;
use crate::state::AppState;
use actix_web::{HttpResponse, Result, web};
use serde::{Deserialize, Serialize};

#[derive(Debug, Deserialize)]
pub struct CleanupRequest {
    /// 回收站文件保留天数，超过此时间的文件将被永久删除
    pub recycle_bin_retention_days: Option<i64>,
    /// 分片临时文件保留小时数
    pub chunk_temp_retention_hours: Option<i64>,
    /// 是否执行干运行（不实际删除文件）
    pub dry_run: Option<bool>,
    /// 每次处理的批次大小
    pub batch_size: Option<u64>,
}

#[derive(Debug, Serialize)]
pub struct CleanupResponse {
    pub success: bool,
    pub message: String,
    pub stats: Option<CleanupStats>,
}

/// 执行文件清理操作
/// POST /api/admin/cleanup
/// 管理员权限
pub async fn perform_cleanup(
    req: web::Json<CleanupRequest>,
    state: web::Data<AppState>,
) -> Result<HttpResponse> {
    let config = CleanupConfig {
        recycle_bin_retention_days: req.recycle_bin_retention_days.unwrap_or(30),
        chunk_temp_retention_hours: req.chunk_temp_retention_hours.unwrap_or(24),
        dry_run: req.dry_run.unwrap_or(true), // 默认干运行
        batch_size: req.batch_size.unwrap_or(100),
    };

    let cleanup_service = CleanupService::new(state.sqlx_pool.clone());

    match cleanup_service.perform_full_cleanup(&config).await {
        Ok(stats) => {
            let message = if config.dry_run {
                format!(
                    "清理扫描完成，发现 {} 个文件, {} 个分片需要清理，可释放空间: {} bytes",
                    stats.deleted_files, stats.deleted_chunks, stats.freed_space
                )
            } else {
                format!(
                    "清理完成，删除 {} 个文件, {} 个分片，释放空间: {} bytes",
                    stats.deleted_files, stats.deleted_chunks, stats.freed_space
                )
            };

            let response = CleanupResponse {
                success: true,
                message,
                stats: Some(stats),
            };

            Ok(HttpResponse::Ok().json(response))
        }
        Err(e) => {
            let error_msg = format!("清理操作失败: {}", e);
            tracing::error!("{}", error_msg);

            let response = CleanupResponse {
                success: false,
                message: error_msg,
                stats: None,
            };

            Ok(HttpResponse::InternalServerError().json(response))
        }
    }
}

/// 扫描需要清理的文件（不执行删除）
/// GET /api/admin/cleanup/scan
/// 管理员权限
pub async fn scan_cleanup(state: web::Data<AppState>) -> Result<HttpResponse> {
    let config = CleanupConfig {
        recycle_bin_retention_days: 30,
        chunk_temp_retention_hours: 24,
        dry_run: true, // 扫描模式
        batch_size: 100,
    };

    let cleanup_service = CleanupService::new(state.sqlx_pool.clone());

    match cleanup_service.scan_cleanup_candidates(&config).await {
        Ok(stats) => {
            let message = format!(
                "扫描完成，发现 {} 个文件, {} 个分片需要清理，可释放空间: {} bytes",
                stats.deleted_files, stats.deleted_chunks, stats.freed_space
            );

            let response = CleanupResponse {
                success: true,
                message,
                stats: Some(stats),
            };

            Ok(HttpResponse::Ok().json(response))
        }
        Err(e) => {
            let error_msg = format!("扫描操作失败: {}", e);
            tracing::error!("{}", error_msg);

            let response = CleanupResponse {
                success: false,
                message: error_msg,
                stats: None,
            };

            Ok(HttpResponse::InternalServerError().json(response))
        }
    }
}

/// 获取清理配置建议
/// GET /api/admin/cleanup/config
/// 管理员权限
pub async fn get_cleanup_config() -> Result<HttpResponse> {
    let default_config = CleanupConfig::default();

    let config_info = serde_json::json!({
        "default_config": {
            "recycle_bin_retention_days": default_config.recycle_bin_retention_days,
            "chunk_temp_retention_hours": default_config.chunk_temp_retention_hours,
            "dry_run": default_config.dry_run,
            "batch_size": default_config.batch_size
        },
        "description": {
            "recycle_bin_retention_days": "回收站文件保留天数，超过此时间的文件将被永久删除",
            "chunk_temp_retention_hours": "分片临时文件保留小时数，超过此时间的临时文件将被清理",
            "dry_run": "是否执行干运行（true=只扫描不删除，false=执行实际删除）",
            "batch_size": "每次处理的批次大小，影响处理速度和内存使用"
        },
        "recommendations": {
            "safe_config": {
                "recycle_bin_retention_days": 30,
                "chunk_temp_retention_hours": 24,
                "dry_run": true,
                "batch_size": 50
            },
            "aggressive_config": {
                "recycle_bin_retention_days": 7,
                "chunk_temp_retention_hours": 6,
                "dry_run": false,
                "batch_size": 200
            }
        }
    });

    Ok(HttpResponse::Ok().json(config_info))
}

#[derive(Debug, Serialize)]
pub struct OrphanedFileCleanupResponse {
    pub success: bool,
    pub message: String,
    pub result: Option<crate::services::file_service::CleanupResult>,
}

/// 清理没有数据库记录的孤立文件
/// POST /api/admin/cleanup/orphaned-files
/// 管理员权限
pub async fn cleanup_orphaned_files(state: web::Data<AppState>) -> Result<HttpResponse> {
    // 创建FileService实例
    let file_service = FileService::new(
        state.db.clone(),
        state.sqlx_pool.clone(),
        state.chunk_manager.clone(),
        state.config.thumbnail_encryption_key().to_string(),
    );

    match file_service.cleanup_orphaned_files().await {
        Ok(result) => {
            let message = format!(
                "孤立文件清理完成: 删除 {} 个文件目录, 释放 {:.2} MB 空间",
                result.deleted_dirs,
                result.total_size_cleaned as f64 / 1024.0 / 1024.0
            );

            if !result.errors.is_empty() {
                tracing::warn!("清理过程中出现 {} 个错误", result.errors.len());
                for error in &result.errors {
                    tracing::warn!("清理错误: {}", error);
                }
            }

            let response = OrphanedFileCleanupResponse {
                success: true,
                message,
                result: Some(result),
            };

            Ok(HttpResponse::Ok().json(response))
        }
        Err(e) => {
            let error_msg = format!("孤立文件清理失败: {}", e);
            tracing::error!("{}", error_msg);

            let response = OrphanedFileCleanupResponse {
                success: false,
                message: error_msg,
                result: None,
            };

            Ok(HttpResponse::InternalServerError().json(response))
        }
    }
}

/// 扫描孤立文件（不执行删除）
/// GET /api/admin/cleanup/orphaned-files/scan
/// 管理员权限
pub async fn scan_orphaned_files(state: web::Data<AppState>) -> Result<HttpResponse> {
    use std::collections::HashSet;
    use std::path::PathBuf;

    // 获取所有分片信息，按哈希分组统计
    use std::collections::HashMap;
    let chunk_info: Vec<(String, String, chrono::DateTime<chrono::Utc>)> = match sqlx::query_as::<_, (String, String, chrono::DateTime<chrono::Utc>)>(
        "SELECT uuid_filename, hash_blake3, created_at FROM file_chunk_temp ORDER BY hash_blake3, chunk_index"
    )
    .fetch_all(&state.sqlx_pool)
    .await
    {
        Ok(info) => {
            tracing::info!("成功获取 {} 个分片信息记录", info.len());
            info
        },
        Err(e) => {
            let error_msg = format!("获取分片信息失败: {}", e);
            let response = OrphanedFileCleanupResponse {
                success: false,
                message: error_msg,
                result: None,
            };
            return Ok(HttpResponse::InternalServerError().json(response));
        }
    };

    // 按哈希分组统计分片信息
    let mut chunks_by_hash: HashMap<String, Vec<(String, chrono::DateTime<chrono::Utc>)>> = HashMap::new();
    for (uuid, hash, created_at) in chunk_info {
        chunks_by_hash.entry(hash).or_default().push((uuid, created_at));
    }

    // 获取所有有效的文件路径（用于标识存在的文件）
    let mut valid_file_paths = HashSet::new();

    // 从file表获取有效文件的哈希（用于清理分片）
    let file_hashes: Vec<String> = match sqlx::query_scalar(
        "SELECT hash_blake3 FROM file WHERE deleted IN (1, 2)"
    )
    .fetch_all(&state.sqlx_pool)
    .await
    {
        Ok(hashes) => {
            tracing::info!("成功获取 {} 个文件哈希", hashes.len());
            hashes
        },
        Err(e) => {
            let error_msg = format!("获取文件哈希失败: {}", e);
            let response = OrphanedFileCleanupResponse {
                success: false,
                message: error_msg,
                result: None,
            };
            return Ok(HttpResponse::InternalServerError().json(response));
        }
    };

    // 将哈希转换为路径格式用于后续比较
    for hash in &file_hashes {
        let chunk_dir = format!("chunks/{}", hash);
        valid_file_paths.insert(chunk_dir);
    }

    // 从file_chunk_temp表获取有效的分片文件路径
    let chunk_paths: Vec<String> = match sqlx::query_scalar(
        "SELECT file_path FROM file_chunk_temp"
    )
    .fetch_all(&state.sqlx_pool)
    .await
    {
        Ok(paths) => {
            tracing::info!("成功获取 {} 个分片文件路径", paths.len());
            paths
        },
        Err(e) => {
            let error_msg = format!("获取分片文件路径失败: {}", e);
            let response = OrphanedFileCleanupResponse {
                success: false,
                message: error_msg,
                result: None,
            };
            return Ok(HttpResponse::InternalServerError().json(response));
        }
    };

    for path in chunk_paths {
        valid_file_paths.insert(path);
    }

    // 获取所有有效的文件哈希（用于标识完整的文件目录）
    let valid_file_hashes: HashSet<String> = match sqlx::query_scalar(
        "SELECT hash_blake3 FROM file WHERE deleted != 0"
    )
    .fetch_all(&state.sqlx_pool)
    .await
    {
        Ok(hashes) => {
            tracing::info!("成功获取 {} 个文件哈希", hashes.len());
            hashes.into_iter().collect()
        },
        Err(e) => {
            let error_msg = format!("获取文件哈希失败: {}", e);
            let response = OrphanedFileCleanupResponse {
                success: false,
                message: error_msg,
                result: None,
            };
            return Ok(HttpResponse::InternalServerError().json(response));
        }
    };

    // 分析哪些分片是孤立的
    let mut valid_chunk_uuids = HashSet::new();
    let mut orphaned_chunk_uuids = HashSet::new();
    let now = chrono::Utc::now();

    for (hash, chunks) in &chunks_by_hash {
        // 检查是否有对应的完整文件存在
        let mut file_exists = false;
        for (_, created_at) in chunks {
            // 构造可能的完整文件路径（基于第一个分片的创建时间和哈希）
            let year = created_at.format("%Y");
            let month = created_at.format("%m");
            let day = created_at.format("%d");
            let possible_path = format!("Media/{}/{}/{}/{}", year, month, day, hash);

            if valid_file_paths.contains(&possible_path) {
                file_exists = true;
                break;
            }
        }

        if file_exists {
            // 如果文件已存在，保留所有分片（可能是正在更新的文件）
            for (uuid, _) in chunks {
                valid_chunk_uuids.insert(uuid.clone());
            }
            tracing::debug!("文件 {} 已存在，保留 {} 个分片", hash, chunks.len());
        } else {
            // 文件不存在，检查分片是否过期
            if chunks.is_empty() {
                continue;
            }
            let oldest_chunk = chunks.iter().min_by_key(|(_, created_at)| created_at).unwrap();
            let age_hours = (now - oldest_chunk.1).num_hours();

            if age_hours > 24 {
                // 超过24小时的分片视为孤立
                for (uuid, _) in chunks {
                    orphaned_chunk_uuids.insert(uuid.clone());
                }
                tracing::info!("发现孤立文件 {}: {} 个分片，年龄 {} 小时", hash, chunks.len(), age_hours);
            } else {
                // 保留较新的分片（可能正在上传）
                for (uuid, _) in chunks {
                    valid_chunk_uuids.insert(uuid.clone());
                }
                tracing::debug!("保留正在上传的文件 {}: {} 个分片，年龄 {} 小时", hash, chunks.len(), age_hours);
            }
        }
    }

    tracing::info!("分析结果: 有效分片={}, 孤立分片={}, 有效文件路径={}",
                   valid_chunk_uuids.len(), orphaned_chunk_uuids.len(), valid_file_paths.len());

    let mut orphaned_chunks = Vec::new();
    let mut orphaned_dirs = Vec::new();
    let mut total_orphaned_size = 0u64;

    // 扫描Media目录
    let media_dir = PathBuf::from("Media");
    tracing::info!("扫描Media目录: {:?}", media_dir);
    tracing::info!("Media目录存在: {}", media_dir.exists());

    if !media_dir.exists() {
        let message = "Media目录不存在，无需清理".to_string();
        let response = OrphanedFileCleanupResponse {
            success: true,
            message,
            result: Some(crate::services::file_service::CleanupResult {
                deleted_files: 0,
                deleted_dirs: 0,
                total_size_cleaned: 0,
                errors: Vec::new(),
            }),
        };
        return Ok(HttpResponse::Ok().json(response));
    }

    tracing::info!("开始遍历Media目录");

    // 使用栈来实现非递归遍历，限制深度避免过度扫描
    let mut dirs_to_scan = vec![media_dir.to_path_buf()];
    let mut scanned_dirs = 0;
    let max_scan_dirs = 10000; // 限制最多扫描10000个目录

    while let Some(current_dir) = dirs_to_scan.pop() {
        scanned_dirs += 1;

        // 防止扫描过多目录
        if scanned_dirs > max_scan_dirs {
            tracing::warn!("已达到最大扫描目录数限制: {}", max_scan_dirs);
            break;
        }

        tracing::debug!("扫描目录 {}: {:?}", scanned_dirs, current_dir);

        match tokio::fs::read_dir(&current_dir).await {
            Ok(mut entries) => {
                while let Ok(Some(entry)) = entries.next_entry().await {
                    let path = entry.path();

                    if path.is_dir() {
                        // 获取相对路径
                        if let Ok(relative_path) = path.strip_prefix(&media_dir) {
                            let path_str = relative_path.to_string_lossy();

                            tracing::debug!("检查目录: {}", path_str);

                            // 检查是否是哈希目录（格式：YYYY/MM/DD/hash）
                            let slash_count = path_str.chars().filter(|c| *c == '/').count();

                            if slash_count == 3 {
                                // 这是文件存储目录，检查里面的数据块文件
                                if let Some(hash) = path_str.split('/').next_back() {
                                    tracing::debug!("检查文件目录: {} (哈希: {})", path_str, hash);

                                    // 扫描这个目录里的文件
                                    match tokio::fs::read_dir(&path).await {
                                        Ok(mut file_entries) => {
                                            while let Ok(Some(file_entry)) = file_entries.next_entry().await {
                                                let file_path = file_entry.path();

                                                if file_path.is_file() {
                                                    // 检查文件名是否是UUID格式（数据块文件）
                                                    if let Some(filename) = file_path.file_name() {
                                                        let filename_str = filename.to_string_lossy();

                                                        // UUID格式检查（基本检查：包含连字符且长度合适）
                                                        if filename_str.len() >= 32 && filename_str.contains('-') {
                                                            let filename_string = filename_str.to_string();
                                                            tracing::debug!("发现数据块文件: {} (在目录: {})", filename_string, path_str);

                                                            if orphaned_chunk_uuids.contains(&filename_string) {
                                                                tracing::info!("发现孤立数据块: {} (目录: {})", filename_str, path_str);

                                                                match file_entry.metadata().await {
                                                                    Ok(metadata) => {
                                                                        let file_size = metadata.len();
                                                                        orphaned_chunks.push((format!("{}/{}", path_str, filename_str), file_size));
                                                                        total_orphaned_size += file_size;
                                                                    }
                                                                    Err(e) => {
                                                                        tracing::warn!("获取文件 {} 元数据失败: {}", file_path.display(), e);
                                                                    }
                                                                }
                                                            } else {
                                                                tracing::debug!("数据块 {} 在数据库中存在", filename_str);
                                                            }
                                                        } else {
                                                            tracing::debug!("跳过非UUID文件: {} (目录: {})", filename_str, path_str);
                                                        }
                                                    }
                                                }
                                            }
                                        }
                                        Err(e) => {
                                            tracing::warn!("读取目录 {} 内容失败: {}", path.display(), e);
                                        }
                                    }

                                    // 检查整个目录是否应该存在
                                    // 如果这个哈希对应的完整文件不存在，说明整个目录都是孤立的
                                    if !valid_file_hashes.contains(hash) {
                                        tracing::info!("发现孤立文件目录: {} (哈希: {})", path_str, hash);

                                        match FileService::calculate_dir_size(&path).await {
                                            Ok(dir_size) => {
                                                orphaned_dirs.push((path_str.to_string(), dir_size));
                                                total_orphaned_size += dir_size;
                                            }
                                            Err(e) => {
                                                tracing::warn!("计算目录 {} 大小失败: {}", path_str, e);
                                            }
                                        }
                                    }
                                }
                            }

                            // 将子目录加入扫描队列
                            dirs_to_scan.push(path);
                        }
                    }
                }
            }
            Err(e) => {
                tracing::warn!("读取目录 {:?} 失败: {}", current_dir, e);
            }
        }
    }

    let total_orphaned_items = orphaned_chunks.len() + orphaned_dirs.len();

    let message = format!(
        "孤立内容扫描完成: 发现 {} 个孤立数据块文件, {} 个孤立文件目录, 总占用 {:.2} MB 空间",
        orphaned_chunks.len(),
        orphaned_dirs.len(),
        total_orphaned_size as f64 / 1024.0 / 1024.0
    );

    tracing::info!("{}", message);
    tracing::info!("扫描完成: 扫描了 {} 个目录, 发现 {} 个孤立数据块, {} 个孤立目录",
                   scanned_dirs, orphaned_chunks.len(), orphaned_dirs.len());

    // 详细记录孤立内容
    for (path, size) in &orphaned_chunks {
        tracing::info!("孤立数据块: {} (大小: {} bytes)", path, size);
    }
    for (path, size) in &orphaned_dirs {
        tracing::info!("孤立目录: {} (大小: {} bytes)", path, size);
    }

    let response = OrphanedFileCleanupResponse {
        success: true,
        message,
        result: Some(crate::services::file_service::CleanupResult {
            deleted_files: total_orphaned_items as u32,
            deleted_dirs: orphaned_dirs.len() as u32,
            total_size_cleaned: total_orphaned_size,
            errors: Vec::new(),
        }),
    };

    Ok(HttpResponse::Ok().json(response))
}

#[derive(Debug, Deserialize)]
pub struct Blake3TestRequest {
    pub data: String, // base64 encoded data
}

#[derive(Debug, Serialize)]
pub struct Blake3TestResponse {
    pub success: bool,
    pub backend_hash: String,
    pub data_length: usize,
}

/// 测试Blake3哈希计算一致性
/// POST /api/admin/test/blake3
/// 管理员权限
pub async fn test_blake3(
    req: web::Json<Blake3TestRequest>,
) -> Result<HttpResponse> {
    use base64::{Engine as _, engine::general_purpose};

    // 解码base64数据
    let data = general_purpose::STANDARD.decode(&req.data)
        .map_err(|e| AppError::BadRequest(format!("Invalid base64 data: {}", e)))?;

    // 计算Blake3哈希
    use blake3::Hasher;
    let mut hasher = Hasher::new();
    hasher.update(&data);
    let hash = hasher.finalize().to_hex().to_string();

    let response = Blake3TestResponse {
        success: true,
        backend_hash: hash,
        data_length: data.len(),
    };

    Ok(HttpResponse::Ok().json(response))
}

#[derive(Debug, Deserialize)]
pub struct SelectiveCleanupRequest {
    /// 清理类型
    pub cleanup_types: Vec<String>,
    /// 海量清理配置
    pub recycle_bin_retention_days: Option<i64>,
    pub chunk_temp_retention_hours: Option<i64>,
    pub batch_size: Option<u64>,
    pub dry_run: Option<bool>,
    /// 海量模式
    pub massive_mode: Option<bool>,
}

#[derive(Debug, Serialize)]
pub struct SelectiveCleanupResponse {
    pub success: bool,
    pub message: String,
    pub stats: Option<crate::services::cleanup_service::CleanupStats>,
}

/// 执行选择性清理（支持指定清理类型）
/// POST /api/admin/cleanup/selective
/// 管理员权限
pub async fn perform_selective_cleanup(
    req: web::Json<SelectiveCleanupRequest>,
    state: web::Data<AppState>,
) -> Result<HttpResponse> {
    let cleanup_types = &req.cleanup_types;

    // 如果是海量模式，使用海量清理服务
    if req.massive_mode.unwrap_or(false) {
        let massive_config = crate::services::cleanup_service::MassiveCleanupConfig {
            batch_size: req.batch_size.unwrap_or(100),
            concurrency: 4, // 默认并发数
            time_window_hours: req.chunk_temp_retention_hours.unwrap_or(24),
            max_processing_time_seconds: 3600, // 1小时超时
            incremental_mode: false, // 选择性清理不使用增量模式
            incremental_cursor: None,
        };

        let cleanup_service = crate::services::cleanup_service::CleanupService::new(state.sqlx_pool.clone());

        // 根据清理类型执行相应的操作
        let mut total_stats = crate::services::cleanup_service::CleanupStats {
            deleted_files: 0,
            deleted_chunks: 0,
            freed_space: 0,
            errors: Vec::new(),
            steps: Vec::new(),
        };

        for cleanup_type in cleanup_types {
            match cleanup_type.as_str() {
                "expired_chunks" => {
                    let chunk_stats = cleanup_service.cleanup_expired_chunks_massive(&massive_config).await?;
                    total_stats.deleted_chunks += chunk_stats.deleted_count;
                    total_stats.freed_space += chunk_stats.freed_space;
                    total_stats.steps.push(chunk_stats);
                }
                "recycle_bin" => {
                    let recycle_stats = cleanup_service.cleanup_expired_recycle_files_massive(&massive_config).await?;
                    total_stats.deleted_files += recycle_stats.deleted_count;
                    total_stats.freed_space += recycle_stats.freed_space;
                    total_stats.steps.push(recycle_stats);
                }
                "permanent_records" => {
                    let permanent_stats = cleanup_service.cleanup_permanently_deleted_files_massive(&massive_config).await?;
                    total_stats.deleted_files += permanent_stats.deleted_count;
                    total_stats.steps.push(permanent_stats);
                }
                _ => {
                    tracing::warn!("未知的清理类型: {}", cleanup_type);
                }
            }
        }

        let message = format!(
            "选择性清理完成，清理类型: {:?}, 删除文件: {}, 删除分片: {}, 释放空间: {} bytes",
            cleanup_types,
            total_stats.deleted_files,
            total_stats.deleted_chunks,
            total_stats.freed_space
        );

        let response = SelectiveCleanupResponse {
            success: true,
            message,
            stats: Some(total_stats),
        };

        Ok(HttpResponse::Ok().json(response))
    } else {
        // 使用标准清理服务
        let config = crate::services::cleanup_service::CleanupConfig {
            recycle_bin_retention_days: req.recycle_bin_retention_days.unwrap_or(30),
            chunk_temp_retention_hours: req.chunk_temp_retention_hours.unwrap_or(24),
            dry_run: req.dry_run.unwrap_or(true),
            batch_size: req.batch_size.unwrap_or(100),
        };

        let cleanup_service = crate::services::cleanup_service::CleanupService::new(state.sqlx_pool.clone());

        match cleanup_service.perform_full_cleanup(&config).await {
            Ok(stats) => {
                let message = if config.dry_run {
                    format!("选择性扫描完成，发现 {} 个文件, {} 个分片需要清理，可释放空间: {} bytes", stats.deleted_files, stats.deleted_chunks, stats.freed_space)
                } else {
                    format!("选择性清理完成，删除 {} 个文件, {} 个分片，释放空间: {} bytes", stats.deleted_files, stats.deleted_chunks, stats.freed_space)
                };

                let response = SelectiveCleanupResponse {
                    success: true,
                    message,
                    stats: Some(stats),
                };

                Ok(HttpResponse::Ok().json(response))
            }
            Err(e) => {
                let error_msg = format!("选择性清理操作失败: {}", e);
                tracing::error!("{}", error_msg);

                let response = SelectiveCleanupResponse {
                    success: false,
                    message: error_msg,
                    stats: None,
                };

                Ok(HttpResponse::InternalServerError().json(response))
            }
        }
    }
}

#[derive(Debug, Serialize)]
pub struct CleanupHistoryResponse {
    pub success: bool,
    pub history: Vec<CleanupHistoryItem>,
    pub total_pages: u32,
    pub current_page: u32,
    pub total_count: u64,
}

#[derive(Debug, Serialize)]
pub struct CleanupHistoryItem {
    pub id: String,
    pub operation_type: String,
    pub start_time: chrono::DateTime<chrono::Utc>,
    pub end_time: Option<chrono::DateTime<chrono::Utc>>,
    pub status: String,
    pub files_cleaned: u64,
    pub chunks_cleaned: u64,
    pub space_freed: u64,
    pub created_at: chrono::DateTime<chrono::Utc>,
}

#[derive(Debug, Serialize)]
pub struct CleanupStatsResponse {
    pub success: bool,
    pub stats: CleanupStatsSummary,
}

#[derive(Debug, Serialize)]
pub struct CleanupStatsSummary {
    pub total_cleanups: u64,
    pub total_files_cleaned: u64,
    pub total_chunks_cleaned: u64,
    pub total_space_freed: u64,
    pub last_cleanup_time: Option<chrono::DateTime<chrono::Utc>>,
}

/// 获取清理历史记录
/// GET /api/admin/cleanup/history?page=1&page_size=20
/// 管理员权限
pub async fn get_cleanup_history(
    query: web::Query<std::collections::HashMap<String, String>>,
    _state: web::Data<AppState>,
) -> Result<HttpResponse> {
    let page = query.get("page").and_then(|p| p.parse::<u32>().ok()).unwrap_or(1);
    let page_size = query.get("page_size").and_then(|p| p.parse::<u32>().ok()).unwrap_or(20);

    // 这里应该从数据库查询清理历史
    // 由于我们还没有清理历史表，这里返回模拟数据
    let mock_history = vec![
        CleanupHistoryItem {
            id: "cleanup_001".to_string(),
            operation_type: "quick_cleanup".to_string(),
            start_time: chrono::Utc::now() - chrono::Duration::hours(2),
            end_time: Some(chrono::Utc::now() - chrono::Duration::hours(1) - chrono::Duration::minutes(30)),
            status: "completed".to_string(),
            files_cleaned: 150,
            chunks_cleaned: 45,
            space_freed: 1024 * 1024 * 500, // 500MB
            created_at: chrono::Utc::now() - chrono::Duration::hours(2),
        },
        CleanupHistoryItem {
            id: "cleanup_002".to_string(),
            operation_type: "expired_chunks".to_string(),
            start_time: chrono::Utc::now() - chrono::Duration::hours(6),
            end_time: Some(chrono::Utc::now() - chrono::Duration::hours(5) - chrono::Duration::minutes(45)),
            status: "completed".to_string(),
            files_cleaned: 0,
            chunks_cleaned: 120,
            space_freed: 1024 * 1024 * 200, // 200MB
            created_at: chrono::Utc::now() - chrono::Duration::hours(6),
        },
    ];

    let total_count = mock_history.len() as u64;
    let total_pages = total_count.div_ceil(page_size as u64) as u32;

    let response = CleanupHistoryResponse {
        success: true,
        history: mock_history,
        total_pages,
        current_page: page,
        total_count,
    };

    Ok(HttpResponse::Ok().json(response))
}

/// 获取清理统计信息
/// GET /api/admin/cleanup/stats
/// 管理员权限
pub async fn get_cleanup_stats(_state: web::Data<AppState>) -> Result<HttpResponse> {
    // 这里应该从数据库查询统计信息
    // 由于我们还没有统计表，这里返回模拟数据
    let stats = CleanupStatsSummary {
        total_cleanups: 25,
        total_files_cleaned: 1250,
        total_chunks_cleaned: 380,
        total_space_freed: 1024 * 1024 * 1024 * 5, // 5GB
        last_cleanup_time: Some(chrono::Utc::now() - chrono::Duration::hours(2)),
    };

    let response = CleanupStatsResponse {
        success: true,
        stats,
    };

    Ok(HttpResponse::Ok().json(response))
}
