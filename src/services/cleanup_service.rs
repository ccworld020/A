use crate::error::AppError;
use crate::models::{File as FileModel, file_chunk_temp::Model as FileChunkTempModel};
use chrono::{Duration, Utc};
use serde::{Deserialize, Serialize};
use sqlx::MySqlPool;
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Instant;
use tokio::fs;
use tokio::sync::mpsc;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CleanupStepResult {
    pub step_name: String,
    pub step_description: String,
    pub deleted_count: u64,
    pub freed_space: u64,
    pub errors: Vec<String>,
    pub duration_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CleanupStats {
    pub deleted_files: u64,
    pub deleted_chunks: u64,
    pub freed_space: u64,
    pub errors: Vec<String>,
    pub steps: Vec<CleanupStepResult>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CleanupConfig {
    /// 回收站文件保留天数，超过此时间的文件将被永久删除
    pub recycle_bin_retention_days: i64,
    /// 分片临时文件保留小时数
    pub chunk_temp_retention_hours: i64,
    /// 是否执行干运行（不实际删除文件）
    pub dry_run: bool,
    /// 每次处理的批次大小
    pub batch_size: u64,
}

impl Default for CleanupConfig {
    fn default() -> Self {
        Self {
            recycle_bin_retention_days: 30,
            chunk_temp_retention_hours: 24,
            dry_run: true,
            batch_size: 100,
        }
    }
}

/// 文件清理服务
/// 负责清理数据库记录外的数据块，包括：
/// 1. 永久删除的文件（数据库标记为deleted=0但文件仍存在）
/// 2. 回收站过期文件（超过保留期的deleted=2文件）
/// 3. 孤立的分片临时文件
/// 4. 过期的分片上传记录
/// 5. 海量文件系统的优化清理策略
pub struct CleanupService {
    pool: MySqlPool,
}

/// 海量文件清理配置
#[derive(Debug, Clone)]
pub struct MassiveCleanupConfig {
    /// 批处理大小（每次处理的记录数）
    pub batch_size: u64,
    /// 并发处理数
    pub concurrency: usize,
    /// 清理时间窗口（小时）
    pub time_window_hours: i64,
    /// 最大处理时间（秒）
    pub max_processing_time_seconds: u64,
    /// 是否启用增量清理
    pub incremental_mode: bool,
    /// 增量清理的游标（上次处理的文件ID）
    pub incremental_cursor: Option<i64>,
}

/// 清理进度跟踪
#[derive(Debug, Clone, Serialize, Deserialize)]
#[allow(dead_code)]
pub struct CleanupProgress {
    pub cleanup_type: String,
    pub last_processed_id: Option<i64>,
    pub last_processed_time: Option<chrono::DateTime<chrono::Utc>>,
    pub total_processed: u64,
    pub status: String,
    pub error_message: Option<String>,
    pub updated_at: chrono::DateTime<chrono::Utc>,
}

/// 清理统计信息
#[derive(Debug, Clone, Serialize, Deserialize)]
#[allow(dead_code)]
pub struct CleanupStatistics {
    pub cleanup_type: String,
    pub start_time: chrono::DateTime<chrono::Utc>,
    pub end_time: Option<chrono::DateTime<chrono::Utc>>,
    pub duration_seconds: Option<u64>,
    pub files_processed: u64,
    pub chunks_processed: u64,
    pub space_freed_bytes: u64,
    pub errors_count: u32,
    pub status: String,
    pub config: Option<serde_json::Value>,
    pub details: Option<serde_json::Value>,
}

/// 清理进度报告
#[derive(Debug, Clone, Serialize, Deserialize)]
#[allow(dead_code)]
pub struct CleanupProgressReport {
    pub cleanup_type: String,
    pub total_steps: u32,
    pub current_step: u32,
    pub step_name: String,
    pub processed_count: u64,
    pub total_estimated: Option<u64>,
    pub space_freed: u64,
    pub errors_count: u32,
    pub elapsed_seconds: u64,
    pub estimated_remaining_seconds: Option<u64>,
    pub status: String,
    pub can_interrupt: bool,
}

/// 中断信号
#[allow(dead_code)]
pub type InterruptSignal = Arc<AtomicBool>;

/// 进度报告通道
#[allow(dead_code)]
pub type ProgressSender = mpsc::UnboundedSender<CleanupProgressReport>;
#[allow(dead_code)]
pub type ProgressReceiver = mpsc::UnboundedReceiver<CleanupProgressReport>;

#[allow(dead_code)]
impl CleanupService {
    pub fn new(pool: MySqlPool) -> Self {
        Self { pool }
    }

    /// 执行完整的清理操作
    pub async fn perform_full_cleanup(
        &self,
        config: &CleanupConfig,
    ) -> Result<CleanupStats, AppError> {
        let mut stats = CleanupStats {
            deleted_files: 0,
            deleted_chunks: 0,
            freed_space: 0,
            errors: Vec::new(),
            steps: Vec::new(),
        };

        tracing::info!("开始执行文件清理操作，配置: {:?}", config);

        // 1. 清理永久删除的文件
        let start_time = Instant::now();
        match self.cleanup_permanently_deleted_files(config).await {
            Ok((count, space)) => {
                let duration = start_time.elapsed().as_millis() as u64;
                stats.deleted_files += count;
                stats.freed_space += space;
                stats.steps.push(CleanupStepResult {
                    step_name: "永久删除文件清理".to_string(),
                    step_description: "清理数据库标记为已删除但文件仍存在于磁盘的文件".to_string(),
                    deleted_count: count,
                    freed_space: space,
                    errors: Vec::new(),
                    duration_ms: duration,
                });
                tracing::info!(
                    "永久删除文件清理完成: {} 个文件, 释放空间: {} bytes, 耗时: {}ms",
                    count,
                    space,
                    duration
                );
            }
            Err(e) => {
                let duration = start_time.elapsed().as_millis() as u64;
                let err_msg = format!("清理永久删除文件失败: {}", e);
                tracing::error!("{}", err_msg);
                stats.errors.push(err_msg.clone());
                stats.steps.push(CleanupStepResult {
                    step_name: "永久删除文件清理".to_string(),
                    step_description: "清理数据库标记为已删除但文件仍存在于磁盘的文件".to_string(),
                    deleted_count: 0,
                    freed_space: 0,
                    errors: vec![err_msg],
                    duration_ms: duration,
                });
            }
        }

        // 2. 清理回收站过期文件
        let start_time = Instant::now();
        match self.cleanup_expired_recycle_bin_files(config).await {
            Ok((count, space)) => {
                let duration = start_time.elapsed().as_millis() as u64;
                stats.deleted_files += count;
                stats.freed_space += space;
                stats.steps.push(CleanupStepResult {
                    step_name: "回收站过期文件清理".to_string(),
                    step_description: format!(
                        "清理回收站中超过 {} 天的文件",
                        config.recycle_bin_retention_days
                    ),
                    deleted_count: count,
                    freed_space: space,
                    errors: Vec::new(),
                    duration_ms: duration,
                });
                tracing::info!(
                    "回收站过期文件清理完成: {} 个文件, 释放空间: {} bytes, 耗时: {}ms",
                    count,
                    space,
                    duration
                );
            }
            Err(e) => {
                let duration = start_time.elapsed().as_millis() as u64;
                let err_msg = format!("清理回收站过期文件失败: {}", e);
                tracing::error!("{}", err_msg);
                stats.errors.push(err_msg.clone());
                stats.steps.push(CleanupStepResult {
                    step_name: "回收站过期文件清理".to_string(),
                    step_description: format!(
                        "清理回收站中超过 {} 天的文件",
                        config.recycle_bin_retention_days
                    ),
                    deleted_count: 0,
                    freed_space: 0,
                    errors: vec![err_msg],
                    duration_ms: duration,
                });
            }
        }

        // 3. 清理过期的分片上传记录和文件
        let start_time = Instant::now();
        match self.cleanup_expired_chunk_temp_records(config).await {
            Ok((count, space)) => {
                let duration = start_time.elapsed().as_millis() as u64;
                stats.deleted_chunks += count;
                stats.freed_space += space;
                stats.steps.push(CleanupStepResult {
                    step_name: "过期分片文件清理".to_string(),
                    step_description: format!(
                        "清理超过 {} 小时的临时分片文件和记录",
                        config.chunk_temp_retention_hours
                    ),
                    deleted_count: count,
                    freed_space: space,
                    errors: Vec::new(),
                    duration_ms: duration,
                });
                tracing::info!(
                    "过期分片记录清理完成: {} 条记录, 释放空间: {} bytes, 耗时: {}ms",
                    count,
                    space,
                    duration
                );
            }
            Err(e) => {
                let duration = start_time.elapsed().as_millis() as u64;
                let err_msg = format!("清理过期分片记录失败: {}", e);
                tracing::error!("{}", err_msg);
                stats.errors.push(err_msg.clone());
                stats.steps.push(CleanupStepResult {
                    step_name: "过期分片文件清理".to_string(),
                    step_description: format!(
                        "清理超过 {} 小时的临时分片文件和记录",
                        config.chunk_temp_retention_hours
                    ),
                    deleted_count: 0,
                    freed_space: 0,
                    errors: vec![err_msg],
                    duration_ms: duration,
                });
            }
        }

        // 4. 清理硬盘上的孤立文件（没有数据库记录的文件）
        let start_time = Instant::now();
        match self.cleanup_orphaned_physical_files(config).await {
            Ok((count, space)) => {
                let duration = start_time.elapsed().as_millis() as u64;
                stats.deleted_files += count;
                stats.freed_space += space;
                stats.steps.push(CleanupStepResult {
                    step_name: "孤立文件清理".to_string(),
                    step_description: "清理硬盘上没有对应数据库记录的文件".to_string(),
                    deleted_count: count,
                    freed_space: space,
                    errors: Vec::new(),
                    duration_ms: duration,
                });
                tracing::info!(
                    "孤立文件清理完成: {} 个文件, 释放空间: {} bytes, 耗时: {}ms",
                    count,
                    space,
                    duration
                );
            }
            Err(e) => {
                let duration = start_time.elapsed().as_millis() as u64;
                let err_msg = format!("清理孤立文件失败: {}", e);
                tracing::error!("{}", err_msg);
                stats.errors.push(err_msg.clone());
                stats.steps.push(CleanupStepResult {
                    step_name: "孤立文件清理".to_string(),
                    step_description: "清理硬盘上没有对应数据库记录的文件".to_string(),
                    deleted_count: 0,
                    freed_space: 0,
                    errors: vec![err_msg],
                    duration_ms: duration,
                });
            }
        }

        tracing::info!(
            "文件清理操作完成，总计删除文件: {}, 删除分片: {}, 释放空间: {} bytes",
            stats.deleted_files,
            stats.deleted_chunks,
            stats.freed_space
        );

        Ok(stats)
    }

    /// 清理永久删除的文件记录（deleted=0的数据库记录）
    /// 注意：这些记录对应的物理文件应该已经被删除，这里只清理数据库记录
    async fn cleanup_permanently_deleted_files(
        &self,
        config: &CleanupConfig,
    ) -> Result<(u64, u64), AppError> {
        let mut total_deleted = 0u64;
        let mut total_space = 0u64;

        // 查询永久删除的文件记录（deleted=0表示物理文件已被删除，只需要清理数据库记录）
        let files = sqlx::query_as::<_, FileModel>(
            "SELECT id, name, extension, size, mime_type, data, hash_blake3, created_at, updated_at, deleted, deleted_at, owner_id, extra_info FROM file WHERE deleted = 0 ORDER BY id LIMIT ?"
        )
        .bind(config.batch_size as i32)
        .fetch_all(&self.pool)
        .await?;

        for file_record in files {
            if !config.dry_run {
                // 删除相关的标签关联
                sqlx::query("DELETE FROM file_tag_relation WHERE file_id = ?")
                    .bind(file_record.id)
                    .execute(&self.pool)
                    .await?;

                // 删除相关的分类关联
                sqlx::query("DELETE FROM file_category_relation WHERE file_id = ?")
                    .bind(file_record.id)
                    .execute(&self.pool)
                    .await?;

                // 删除文件记录本身
                sqlx::query("DELETE FROM file WHERE id = ?")
                    .bind(file_record.id)
                    .execute(&self.pool)
                    .await?;

                total_deleted += 1;
                total_space += file_record.size;
                tracing::debug!(
                    "清理永久删除文件记录: {} (ID: {}, 大小: {} bytes)",
                    file_record.name,
                    file_record.id,
                    file_record.size
                );
            } else {
                total_deleted += 1;
                total_space += file_record.size;
                tracing::debug!(
                    "[DRY RUN] 发现需要清理的永久删除文件记录: {} (ID: {}, 大小: {} bytes)",
                    file_record.name,
                    file_record.id,
                    file_record.size
                );
            }
        }

        Ok((total_deleted, total_space))
    }

    /// 清理回收站过期文件
    async fn cleanup_expired_recycle_bin_files(
        &self,
        config: &CleanupConfig,
    ) -> Result<(u64, u64), AppError> {
        let mut total_deleted = 0u64;
        let mut total_space = 0u64;

        // 计算过期时间
        let expiry_time = Utc::now() - Duration::days(config.recycle_bin_retention_days);

        // 查询回收站过期文件
        let files = sqlx::query_as::<_, FileModel>(
            "SELECT * FROM file WHERE deleted = 2 AND deleted_at < ? ORDER BY id LIMIT ?",
        )
        .bind(expiry_time)
        .bind(config.batch_size as i32)
        .fetch_all(&self.pool)
        .await?;

        for file_record in files {
            if let Some(complete_path) = &file_record.data().complete_path {
                let file_path = PathBuf::from(complete_path);

                if fs::metadata(&file_path).await.is_ok() {
                    if !config.dry_run {
                        match fs::remove_file(&file_path).await {
                            Ok(_) => {
                                // 更新数据库记录为永久删除
                                sqlx::query("UPDATE file SET deleted = 0 WHERE id = ?")
                                    .bind(file_record.id)
                                    .execute(&self.pool)
                                    .await?;

                                total_deleted += 1;
                                total_space += file_record.size;
                                tracing::debug!("删除回收站过期文件: {}", complete_path);
                            }
                            Err(e) => {
                                tracing::warn!("删除回收站文件失败 {}: {}", complete_path, e);
                            }
                        }
                    } else {
                        total_deleted += 1;
                        total_space += file_record.size;
                        tracing::debug!(
                            "[DRY RUN] 发现需要删除的回收站过期文件: {}",
                            complete_path
                        );
                    }
                }
            }
        }

        Ok((total_deleted, total_space))
    }

    /// 清理过期的分片上传记录和文件
    async fn cleanup_expired_chunk_temp_records(
        &self,
        config: &CleanupConfig,
    ) -> Result<(u64, u64), AppError> {
        let mut total_deleted = 0u64;
        let mut total_space = 0u64;

        // 计算过期时间
        let expiry_time = Utc::now() - Duration::hours(config.chunk_temp_retention_hours);

        // 查询过期的记录
        let expired_records = sqlx::query_as::<_, FileChunkTempModel>(
            "SELECT * FROM file_chunk_temp WHERE created_at < ? ORDER BY id LIMIT ?",
        )
        .bind(expiry_time)
        .bind(config.batch_size as i32)
        .fetch_all(&self.pool)
        .await?;

        // 删除对应的物理文件和数据库记录
        for record in expired_records {
            if !config.dry_run {
                // 删除物理文件
                if let Err(e) = fs::remove_file(&record.file_path).await {
                    tracing::warn!("删除过期分片文件失败 {}: {}", record.file_path, e);
                } else {
                    total_space += record.size;
                }

                // 删除数据库记录
                sqlx::query("DELETE FROM file_chunk_temp WHERE id = ?")
                    .bind(record.id)
                    .execute(&self.pool)
                    .await?;
            } else {
                total_space += record.size;
                tracing::debug!("[DRY RUN] 发现需要删除的过期分片文件: {}", record.file_path);
            }
            total_deleted += 1;
        }

        Ok((total_deleted, total_space))
    }

    /// 清理硬盘上的孤立文件（没有数据库记录的文件）
    /// 注意：这个函数只处理分片文件，完整的文件清理由专门的孤立文件清理函数处理
    async fn cleanup_orphaned_physical_files(
        &self,
        config: &CleanupConfig,
    ) -> Result<(u64, u64), AppError> {
        self.cleanup_orphaned_physical_files_optimized(config, false).await
    }

    /// 优化的孤立文件清理（针对海量文件系统）
    /// 增强安全性，避免误删除
    async fn cleanup_orphaned_physical_files_optimized(
        &self,
        config: &CleanupConfig,
        use_sampling: bool,
    ) -> Result<(u64, u64), AppError> {
        let mut total_deleted = 0u64;
        let mut total_space = 0u64;

        // 获取所有有效的文件路径（从数据库记录中）
        let mut valid_file_paths = HashSet::new();
        let mut valid_file_hashes = HashSet::new();

        // 1. 从file表获取所有有效文件信息（包括回收站中的文件）
        // 增强查询：获取更多信息用于验证
        let file_records: Vec<(String, i32, Option<String>)> = sqlx::query_as::<_, (String, i32, Option<String>)>(
            "SELECT hash_blake3, deleted, deleted_at FROM file WHERE deleted IN (1, 2)"
        )
        .fetch_all(&self.pool)
        .await?;

        let mut recent_files = 0;
        let now = Utc::now();

        for (hash, deleted, deleted_at) in file_records {
            // 记录哈希用于验证（分片存储模式）
            valid_file_hashes.insert(hash);

            // 统计最近删除的文件（避免误删刚删除的文件）
            if deleted == 2 { // 永久删除状态
                if let Some(deleted_time) = deleted_at {
                    if let Ok(dt) = deleted_time.parse::<chrono::DateTime<chrono::Utc>>() {
                        let hours_since_deleted = (now - dt).num_hours();
                        if hours_since_deleted < 24 { // 24小时内删除的文件
                            recent_files += 1;
                        }
                    }
                }
            }
        }

        // 2. 从file_chunk_temp表获取所有有效的分片文件路径
        // 增强：只获取最近24小时内的分片（避免清理正在上传的文件）
        let chunk_records: Vec<(String, String, chrono::DateTime<chrono::Utc>)> = sqlx::query_as::<_, (String, String, chrono::DateTime<chrono::Utc>)>(
            "SELECT file_path, hash_blake3, created_at FROM file_chunk_temp WHERE created_at > DATE_SUB(NOW(), INTERVAL 24 HOUR)"
        )
        .fetch_all(&self.pool)
        .await?;

        for (file_path, hash, _created_at) in chunk_records {
            let normalized_path = self.normalize_file_path(&file_path);
            valid_file_paths.insert(normalized_path);

            // 如果分片对应的完整文件存在，保留分片的哈希
            if valid_file_hashes.contains(&hash) {
                // 保留逻辑
            }
        }

        // 3. 多重安全检查
        let safety_checks = self.perform_orphaned_file_safety_checks(
            &valid_file_paths,
            &valid_file_hashes,
            recent_files
        ).await?;

        if !safety_checks.can_proceed {
            tracing::warn!("安全检查未通过，跳过孤立文件清理: {}", safety_checks.reason);
            return Ok((0, 0));
        }

        tracing::info!(
            "开始扫描孤立文件，有效文件路径数量: {}, 有效文件哈希数量: {}, 最近删除文件: {}",
            valid_file_paths.len(),
            valid_file_hashes.len(),
            recent_files
        );

        // 4. 优化的文件系统扫描策略
        let media_dir = PathBuf::from("Media");
        if fs::metadata(&media_dir).await.is_err() {
            tracing::info!("Media目录不存在，跳过孤立文件清理");
            return Ok((0, 0));
        }

        // 使用优化的扫描策略，增加安全检查
        self.perform_safe_filesystem_scan(
            &media_dir,
            &valid_file_paths,
            &valid_file_hashes,
            config,
            use_sampling,
            &mut total_deleted,
            &mut total_space,
        ).await?;

        tracing::info!(
            "孤立文件清理完成，删除 {} 个文件，释放 {} bytes，安全检查通过",
            total_deleted,
            total_space
        );
        Ok((total_deleted, total_space))
    }

    /// 扫描年份目录
    async fn scan_year_directory(
        &self,
        year_dir: &PathBuf,
        valid_file_paths: &HashSet<String>,
        config: &CleanupConfig,
        total_deleted: &mut u64,
        total_space: &mut u64,
    ) -> Result<(), AppError> {
        match fs::read_dir(year_dir).await {
                    Ok(mut entries) => {
                while let Ok(Some(entry)) = entries.next_entry().await {
                            let path = entry.path();

                            if path.is_dir() {
                        // 检查是否是月份目录（2位数字）
                        if let Some(dir_name) = path.file_name() {
                            let dir_name_str = dir_name.to_string_lossy();

                            if dir_name_str.len() == 2 && dir_name_str.chars().all(|c| c.is_numeric()) {
                                // 递归扫描月份目录
                                self.scan_month_directory(&path, valid_file_paths, config, total_deleted, total_space).await?;
                            }
                        }
                    }
                }
            }
            Err(e) => {
                tracing::warn!("读取年份目录失败 {}: {}", year_dir.display(), e);
            }
        }

        Ok(())
    }

    /// 扫描月份目录
    async fn scan_month_directory(
        &self,
        month_dir: &PathBuf,
        valid_file_paths: &HashSet<String>,
        config: &CleanupConfig,
        total_deleted: &mut u64,
        total_space: &mut u64,
    ) -> Result<(), AppError> {
        match fs::read_dir(month_dir).await {
            Ok(mut entries) => {
                while let Ok(Some(entry)) = entries.next_entry().await {
                    let path = entry.path();

                    if path.is_dir() {
                        // 检查是否是日期目录（2位数字）
                        if let Some(dir_name) = path.file_name() {
                            let dir_name_str = dir_name.to_string_lossy();

                            if dir_name_str.len() == 2 && dir_name_str.chars().all(|c| c.is_numeric()) {
                                // 扫描日期目录下的文件
                                self.scan_date_directory(&path, valid_file_paths, config, total_deleted, total_space).await?;
                            }
                        }
                    }
                }
            }
            Err(e) => {
                tracing::warn!("读取月份目录失败 {}: {}", month_dir.display(), e);
            }
        }

        Ok(())
    }

    /// 扫描日期目录下的文件
    async fn scan_date_directory(
        &self,
        date_dir: &PathBuf,
        valid_file_paths: &HashSet<String>,
        config: &CleanupConfig,
        total_deleted: &mut u64,
        total_space: &mut u64,
    ) -> Result<(), AppError> {
        match fs::read_dir(date_dir).await {
            Ok(mut entries) => {
                while let Ok(Some(entry)) = entries.next_entry().await {
                    let path = entry.path();

                    if path.is_file() {
                                let path_str = path.to_string_lossy().to_string();

                                // 检查这个文件是否在有效文件列表中
                                if !valid_file_paths.contains(&path_str) {
                            self.handle_orphaned_file(&path, &path_str, config, total_deleted, total_space).await?;
                        }
                    }
                    // 忽略子目录（文件存储结构不应该有子目录）
                }
            }
            Err(e) => {
                tracing::warn!("读取日期目录失败 {}: {}", date_dir.display(), e);
            }
        }

        Ok(())
    }

    /// 处理孤立文件
    async fn handle_orphaned_file(
        &self,
        path: &PathBuf,
        path_str: &str,
        config: &CleanupConfig,
        total_deleted: &mut u64,
        total_space: &mut u64,
    ) -> Result<(), AppError> {
                                    if !config.dry_run {
                                        match fs::remove_file(&path).await {
                                            Ok(_) => {
                    // 获取文件大小（在删除前获取）
                                                if let Ok(metadata) = fs::metadata(&path).await {
                        *total_space += metadata.len();
                                                }
                    *total_deleted += 1;
                                                tracing::debug!("删除孤立文件: {}", path_str);
                                            }
                                            Err(e) => {
                    tracing::warn!("删除孤立文件失败 {}: {}", path_str, e);
                                            }
                                        }
                                    } else {
            // 获取文件大小用于统计
                                        if let Ok(metadata) = fs::metadata(&path).await {
                *total_space += metadata.len();
                                        }
            *total_deleted += 1;
                                        tracing::debug!("[DRY RUN] 发现孤立文件: {}", path_str);
                                    }

        Ok(())
    }

    /// 扫描并报告需要清理的文件（不执行实际删除）
    pub async fn scan_cleanup_candidates(
        &self,
        config: &CleanupConfig,
    ) -> Result<CleanupStats, AppError> {
        let mut scan_config = config.clone();
        scan_config.dry_run = true;
        self.perform_full_cleanup(&scan_config).await
    }

    /// 海量文件系统的优化清理策略
    /// 适用于处理上亿文件的系统，使用分批处理和增量清理
    pub async fn perform_massive_cleanup(
        &self,
        config: &MassiveCleanupConfig,
    ) -> Result<CleanupStats, AppError> {
        let start_time = Instant::now();
        let mut stats = CleanupStats {
            deleted_files: 0,
            deleted_chunks: 0,
            freed_space: 0,
            errors: Vec::new(),
            steps: Vec::new(),
        };

        tracing::info!("开始海量文件清理，配置: {:?}", config);

        // 1. 分批清理过期分片
        let chunk_stats = self.cleanup_expired_chunks_massive(config).await?;
        stats.deleted_chunks += chunk_stats.deleted_count;
        stats.freed_space += chunk_stats.freed_space;
        stats.steps.push(chunk_stats);

        // 2. 分批清理回收站过期文件
        let recycle_stats = self.cleanup_expired_recycle_files_massive(config).await?;
        stats.deleted_files += recycle_stats.deleted_count;
        stats.freed_space += recycle_stats.freed_space;
        stats.steps.push(recycle_stats);

        // 3. 分批清理永久删除的文件记录
        let permanent_stats = self.cleanup_permanently_deleted_files_massive(config).await?;
        stats.deleted_files += permanent_stats.deleted_count;
        stats.steps.push(permanent_stats);

        // 检查是否超时
        if start_time.elapsed().as_secs() > config.max_processing_time_seconds {
            tracing::warn!("清理处理超时，已处理时间: {}秒", start_time.elapsed().as_secs());
        }

        tracing::info!(
            "海量文件清理完成，总计删除文件: {}, 删除分片: {}, 释放空间: {} bytes，耗时: {}秒",
            stats.deleted_files,
            stats.deleted_chunks,
            stats.freed_space,
            start_time.elapsed().as_secs()
        );

        Ok(stats)
    }

    /// 分批清理过期分片（海量文件优化版）
    pub async fn cleanup_expired_chunks_massive(
        &self,
        config: &MassiveCleanupConfig,
    ) -> Result<CleanupStepResult, AppError> {
        let start_time = Instant::now();
        let mut deleted_count = 0u64;
        let mut freed_space = 0u64;
        let mut errors = Vec::new();

        let expiry_time = Utc::now() - Duration::hours(config.time_window_hours);

        // 分页处理过期分片
        let mut offset = 0u64;
        loop {
            // 检查是否超时
            if start_time.elapsed().as_secs() > config.max_processing_time_seconds {
                tracing::warn!("分片清理超时，停止处理");
                break;
            }

            let records = sqlx::query_as::<_, FileChunkTempModel>(
                "SELECT id, upload_id, chunk_index, uuid_filename, file_path, size, hash_blake3, created_at FROM file_chunk_temp WHERE created_at < ? ORDER BY id LIMIT ? OFFSET ?"
            )
            .bind(expiry_time)
            .bind(config.batch_size as i32)
            .bind(offset as i64)
            .fetch_all(&self.pool)
            .await?;

            if records.is_empty() {
                break;
            }

            // 并发处理这一批记录
            let batch_results = self.process_chunk_batch(&records, config.concurrency).await;

            for result in batch_results {
                match result {
                    Ok((count, space)) => {
                        deleted_count += count;
                        freed_space += space;
                    }
                    Err(e) => {
                        errors.push(format!("批量处理错误: {}", e));
                    }
                }
            }

            offset += config.batch_size;

            // 如果是增量模式，记录处理进度
            if config.incremental_mode && config.incremental_cursor.is_none() {
                // 这里可以保存处理进度到数据库或缓存
                tracing::debug!("已处理 {} 条分片记录", offset);
            }
        }

        Ok(CleanupStepResult {
            step_name: "过期分片清理(海量优化)".to_string(),
            step_description: format!("分批清理超过 {} 小时的过期分片", config.time_window_hours),
            deleted_count,
            freed_space,
            errors,
            duration_ms: start_time.elapsed().as_millis() as u64,
        })
    }

    /// 分批清理回收站过期文件（海量文件优化版）
    pub async fn cleanup_expired_recycle_files_massive(
        &self,
        config: &MassiveCleanupConfig,
    ) -> Result<CleanupStepResult, AppError> {
        let start_time = Instant::now();
        let mut deleted_count = 0u64;
        let mut freed_space = 0u64;
        let mut errors = Vec::new();

        let expiry_time = Utc::now() - Duration::days(30); // 默认30天

        // 分页处理过期回收站文件
        let mut offset = 0u64;
        loop {
            // 检查是否超时
            if start_time.elapsed().as_secs() > config.max_processing_time_seconds {
                tracing::warn!("回收站文件清理超时，停止处理");
                break;
            }

            let files = sqlx::query_as::<_, FileModel>(
                "SELECT id, name, extension, size, mime_type, data, hash_blake3, created_at, updated_at, deleted, deleted_at, owner_id, extra_info FROM file WHERE deleted = 2 AND deleted_at < ? ORDER BY id LIMIT ? OFFSET ?"
            )
            .bind(expiry_time)
            .bind(config.batch_size as i32)
            .bind(offset as i64)
            .fetch_all(&self.pool)
            .await?;

            if files.is_empty() {
                break;
            }

            // 并发处理这一批文件
            let batch_results = self.process_recycle_file_batch(&files, config.concurrency).await;

            for result in batch_results {
                match result {
                    Ok((count, space)) => {
                        deleted_count += count;
                        freed_space += space;
                    }
                    Err(e) => {
                        errors.push(format!("批量处理回收站文件错误: {}", e));
                    }
                }
            }

            offset += config.batch_size;
        }

        Ok(CleanupStepResult {
            step_name: "回收站过期文件清理(海量优化)".to_string(),
            step_description: "分批清理回收站中过期的文件".to_string(),
            deleted_count,
            freed_space,
            errors,
            duration_ms: start_time.elapsed().as_millis() as u64,
        })
    }

    /// 分批清理永久删除文件记录（海量文件优化版）
    pub async fn cleanup_permanently_deleted_files_massive(
        &self,
        config: &MassiveCleanupConfig,
    ) -> Result<CleanupStepResult, AppError> {
        let start_time = Instant::now();
        let mut deleted_count = 0u64;
        let mut errors = Vec::new();

        // 分页处理永久删除的文件记录
        let mut offset = 0u64;
        loop {
            // 检查是否超时
            if start_time.elapsed().as_secs() > config.max_processing_time_seconds {
                tracing::warn!("永久删除文件清理超时，停止处理");
                break;
            }

            let files = sqlx::query_as::<_, FileModel>(
                "SELECT id, name, extension, size, mime_type, data, hash_blake3, created_at, updated_at, deleted, deleted_at, owner_id, extra_info FROM file WHERE deleted = 0 ORDER BY id LIMIT ? OFFSET ?"
            )
            .bind(config.batch_size as i32)
            .bind(offset as i64)
            .fetch_all(&self.pool)
            .await?;

            if files.is_empty() {
                break;
            }

            // 处理这一批记录（只需要删除数据库记录）
            for file_record in files {
                match self.delete_permanently_deleted_file_record(&file_record).await {
                    Ok(_) => {
                        deleted_count += 1;
                    }
                    Err(e) => {
                        errors.push(format!("删除文件记录 {} 失败: {}", file_record.id, e));
                    }
                }
            }

            offset += config.batch_size;
        }

        Ok(CleanupStepResult {
            step_name: "永久删除文件记录清理(海量优化)".to_string(),
            step_description: "分批清理数据库中标记为已删除的文件记录".to_string(),
            deleted_count,
            freed_space: 0, // 只清理数据库记录，不释放磁盘空间
            errors,
            duration_ms: start_time.elapsed().as_millis() as u64,
        })
    }

    /// 并发处理一批分片记录
    async fn process_chunk_batch(
        &self,
        records: &[FileChunkTempModel],
        concurrency: usize,
    ) -> Vec<Result<(u64, u64), AppError>> {
        use futures::stream::{self, StreamExt};

        let chunks: Vec<_> = records.chunks((records.len() / concurrency).max(1))
            .map(|chunk| chunk.to_vec())
            .collect();

        stream::iter(chunks)
            .map(|batch| async move {
                let mut deleted_count = 0u64;
                let mut freed_space = 0u64;

                for record in batch {
                    // 删除物理文件
                    if let Err(e) = fs::remove_file(&record.file_path).await {
                        tracing::warn!("删除过期分片文件失败 {}: {}", record.file_path, e);
                    } else {
                        freed_space += record.size;
                    }

                    // 删除数据库记录
                    if let Err(e) = sqlx::query("DELETE FROM file_chunk_temp WHERE id = ?")
                        .bind(record.id)
                        .execute(&self.pool)
                        .await
                    {
                        tracing::error!("删除分片记录失败 {}: {}", record.id, e);
                    } else {
                        deleted_count += 1;
                    }
                }

                Ok((deleted_count, freed_space))
            })
            .buffer_unordered(concurrency)
            .collect()
            .await
    }

    /// 并发处理一批回收站文件
    async fn process_recycle_file_batch(
        &self,
        files: &[FileModel],
        concurrency: usize,
    ) -> Vec<Result<(u64, u64), AppError>> {
        use futures::stream::{self, StreamExt};

        let chunks: Vec<_> = files.chunks((files.len() / concurrency).max(1))
            .map(|chunk| chunk.to_vec())
            .collect();

        stream::iter(chunks)
            .map(|batch| async move {
                let mut deleted_count = 0u64;
                let mut freed_space = 0u64;

                for file_record in batch {
                    if let Some(complete_path) = &file_record.data().complete_path {
                        let file_path = PathBuf::from(complete_path);

                        if fs::metadata(&file_path).await.is_ok() {
                            if let Err(e) = fs::remove_file(&file_path).await {
                                tracing::warn!("删除回收站文件失败 {}: {}", complete_path, e);
                            } else {
                                freed_space += file_record.size;
                            }
                        }

                        // 更新数据库记录为永久删除
                        if let Err(e) = sqlx::query("UPDATE file SET deleted = 0 WHERE id = ?")
                            .bind(file_record.id)
                            .execute(&self.pool)
                            .await
                        {
                            tracing::error!("更新文件状态失败 {}: {}", file_record.id, e);
                        } else {
                            deleted_count += 1;
                        }
                    }
                }

                Ok((deleted_count, freed_space))
            })
            .buffer_unordered(concurrency)
            .collect()
            .await
    }

    /// 删除永久删除的文件记录（清理关联数据）
    async fn delete_permanently_deleted_file_record(
        &self,
        file_record: &FileModel,
    ) -> Result<(), AppError> {
        // 删除相关的标签关联
        sqlx::query("DELETE FROM file_tag_relation WHERE file_id = ?")
            .bind(file_record.id)
            .execute(&self.pool)
            .await?;

        // 删除相关的分类关联
        sqlx::query("DELETE FROM file_category_relation WHERE file_id = ?")
            .bind(file_record.id)
            .execute(&self.pool)
            .await?;

        // 删除文件记录
        sqlx::query("DELETE FROM file WHERE id = ?")
            .bind(file_record.id)
            .execute(&self.pool)
            .await?;

        Ok(())
    }

    /// 执行增量海量清理（基于上次清理进度继续）
    pub async fn perform_incremental_massive_cleanup(
        &self,
        config: &MassiveCleanupConfig,
    ) -> Result<CleanupStats, AppError> {
        let start_time = Instant::now();
        let mut stats = CleanupStats {
            deleted_files: 0,
            deleted_chunks: 0,
            freed_space: 0,
            errors: Vec::new(),
            steps: Vec::new(),
        };

        tracing::info!("开始增量海量文件清理");

        // 1. 加载或初始化清理进度
        let mut progress = self.load_or_create_progress("massive_cleanup").await?;

        // 2. 执行增量清理各个步骤
        if progress.last_processed_id.is_none() || progress.total_processed == 0 {
            // 首次运行或重新开始，清理过期分片
            let chunk_config = MassiveCleanupConfig {
                incremental_cursor: progress.last_processed_id,
                ..config.clone()
            };
            let chunk_stats = self.cleanup_expired_chunks_incremental(&mut progress, &chunk_config).await?;
            stats.deleted_chunks += chunk_stats.deleted_count;
            stats.freed_space += chunk_stats.freed_space;
            stats.steps.push(chunk_stats);
        }

        if progress.last_processed_id.is_some() {
            // 分批清理回收站过期文件
            let recycle_config = MassiveCleanupConfig {
                incremental_cursor: progress.last_processed_id,
                ..config.clone()
            };
            let recycle_stats = self.cleanup_expired_recycle_files_incremental(&mut progress, &recycle_config).await?;
            stats.deleted_files += recycle_stats.deleted_count;
            stats.freed_space += recycle_stats.freed_space;
            stats.steps.push(recycle_stats);
        }

        if progress.last_processed_id.is_some() {
            // 分批清理永久删除文件记录
            let permanent_config = MassiveCleanupConfig {
                incremental_cursor: progress.last_processed_id,
                ..config.clone()
            };
            let permanent_stats = self.cleanup_permanently_deleted_files_incremental(&mut progress, &permanent_config).await?;
            stats.deleted_files += permanent_stats.deleted_count;
            stats.steps.push(permanent_stats);
        }

        // 3. 保存清理进度
        self.save_progress(&progress).await?;

        // 4. 检查是否完成
        if start_time.elapsed().as_secs() > config.max_processing_time_seconds {
            progress.status = "interrupted".to_string();
            self.save_progress(&progress).await?;
            tracing::warn!("增量清理被中断，已保存进度");
        } else {
            progress.status = "completed".to_string();
            self.save_progress(&progress).await?;
            tracing::info!("增量清理完成");
        }

        Ok(stats)
    }

    /// 增量清理过期分片
    async fn cleanup_expired_chunks_incremental(
        &self,
        progress: &mut CleanupProgress,
        config: &MassiveCleanupConfig,
    ) -> Result<CleanupStepResult, AppError> {
        let start_time = Instant::now();
        let mut deleted_count = 0u64;
        let mut freed_space = 0u64;
        let mut errors = Vec::new();

        let expiry_time = Utc::now() - Duration::hours(config.time_window_hours);

        // 使用游标分页查询
        let mut cursor = config.incremental_cursor.unwrap_or(0);
        loop {
            if start_time.elapsed().as_secs() > config.max_processing_time_seconds {
                break;
            }

            let records = sqlx::query_as::<_, FileChunkTempModel>(
                "SELECT id, upload_id, chunk_index, uuid_filename, file_path, size, hash_blake3, created_at FROM file_chunk_temp WHERE created_at < ? AND id > ? ORDER BY id LIMIT ?"
            )
            .bind(expiry_time)
            .bind(cursor)
            .bind(config.batch_size as i32)
            .fetch_all(&self.pool)
            .await?;

            if records.is_empty() {
                break;
            }

            // 处理这一批记录
            let record_count = records.len() as u64;
            for record in &records {
                if let Err(e) = self.delete_expired_chunk_record(record).await {
                    errors.push(format!("删除分片记录失败 {}: {}", record.id, e));
                } else {
                    deleted_count += 1;
                    freed_space += record.size;
                    cursor = record.id as i64;
                }
            }

            // 更新进度
            progress.last_processed_id = Some(cursor);
            progress.total_processed += record_count;
            progress.last_processed_time = Some(Utc::now());
        }

        Ok(CleanupStepResult {
            step_name: "增量过期分片清理".to_string(),
            step_description: format!("增量清理超过 {} 小时的过期分片，游标: {:?}", config.time_window_hours, cursor),
            deleted_count,
            freed_space,
            errors,
            duration_ms: start_time.elapsed().as_millis() as u64,
        })
    }

    /// 增量清理回收站过期文件
    async fn cleanup_expired_recycle_files_incremental(
        &self,
        progress: &mut CleanupProgress,
        config: &MassiveCleanupConfig,
    ) -> Result<CleanupStepResult, AppError> {
        let start_time = Instant::now();
        let mut deleted_count = 0u64;
        let mut freed_space = 0u64;
        let mut errors = Vec::new();

        let expiry_time = Utc::now() - Duration::days(30); // 默认30天

        let mut cursor = config.incremental_cursor.unwrap_or(0);
        loop {
            if start_time.elapsed().as_secs() > config.max_processing_time_seconds {
                break;
            }

            let files = sqlx::query_as::<_, FileModel>(
                "SELECT id, name, extension, size, mime_type, data, hash_blake3, created_at, updated_at, deleted, deleted_at, owner_id, extra_info FROM file WHERE deleted = 2 AND deleted_at < ? AND id > ? ORDER BY id LIMIT ?"
            )
            .bind(expiry_time)
            .bind(cursor)
            .bind(config.batch_size as i32)
            .fetch_all(&self.pool)
            .await?;

            if files.is_empty() {
                break;
            }

            let file_count = files.len() as u64;
            for file_record in &files {
                if let Err(e) = self.delete_expired_recycle_file(file_record).await {
                    errors.push(format!("删除回收站文件失败 {}: {}", file_record.id, e));
                } else {
                    deleted_count += 1;
                    freed_space += file_record.size;
                    cursor = file_record.id as i64;
                }
            }

            progress.last_processed_id = Some(cursor);
            progress.total_processed += file_count;
            progress.last_processed_time = Some(Utc::now());
        }

        Ok(CleanupStepResult {
            step_name: "增量回收站过期文件清理".to_string(),
            step_description: "增量清理回收站中过期的文件".to_string(),
            deleted_count,
            freed_space,
            errors,
            duration_ms: start_time.elapsed().as_millis() as u64,
        })
    }

    /// 增量清理永久删除文件记录
    async fn cleanup_permanently_deleted_files_incremental(
        &self,
        progress: &mut CleanupProgress,
        config: &MassiveCleanupConfig,
    ) -> Result<CleanupStepResult, AppError> {
        let start_time = Instant::now();
        let mut deleted_count = 0u64;
        let mut errors = Vec::new();

        let mut cursor = config.incremental_cursor.unwrap_or(0);
        loop {
            if start_time.elapsed().as_secs() > config.max_processing_time_seconds {
                break;
            }

            let files = sqlx::query_as::<_, FileModel>(
                "SELECT id, name, extension, size, mime_type, data, hash_blake3, created_at, updated_at, deleted, deleted_at, owner_id, extra_info FROM file WHERE deleted = 0 AND id > ? ORDER BY id LIMIT ?"
            )
            .bind(cursor)
            .bind(config.batch_size as i32)
            .fetch_all(&self.pool)
            .await?;

            if files.is_empty() {
                break;
            }

            let file_count = files.len() as u64;
            for file_record in &files {
                if let Err(e) = self.delete_permanently_deleted_file_record(file_record).await {
                    errors.push(format!("删除文件记录失败 {}: {}", file_record.id, e));
                } else {
                    deleted_count += 1;
                    cursor = file_record.id as i64;
                }
            }

            progress.last_processed_id = Some(cursor);
            progress.total_processed += file_count;
            progress.last_processed_time = Some(Utc::now());
        }

        Ok(CleanupStepResult {
            step_name: "增量永久删除文件记录清理".to_string(),
            step_description: "增量清理数据库中标记为已删除的文件记录".to_string(),
            deleted_count,
            freed_space: 0,
            errors,
            duration_ms: start_time.elapsed().as_millis() as u64,
        })
    }

    /// 删除过期分片记录和文件
    async fn delete_expired_chunk_record(&self, record: &FileChunkTempModel) -> Result<(), AppError> {
        // 删除物理文件
        if let Err(e) = fs::remove_file(&record.file_path).await {
            tracing::warn!("删除过期分片文件失败 {}: {}", record.file_path, e);
        }

        // 删除数据库记录
        sqlx::query("DELETE FROM file_chunk_temp WHERE id = ?")
            .bind(record.id)
            .execute(&self.pool)
            .await?;

        Ok(())
    }

    /// 删除过期回收站文件
    async fn delete_expired_recycle_file(&self, file_record: &FileModel) -> Result<(), AppError> {
        if let Some(complete_path) = &file_record.data().complete_path {
            let file_path = PathBuf::from(complete_path);

            if fs::metadata(&file_path).await.is_ok() {
                fs::remove_file(&file_path).await?;
            }
        }

        // 更新数据库记录为永久删除
        sqlx::query("UPDATE file SET deleted = 0 WHERE id = ?")
            .bind(file_record.id)
            .execute(&self.pool)
            .await?;

        Ok(())
    }

    /// 加载或创建清理进度
    async fn load_or_create_progress(&self, cleanup_type: &str) -> Result<CleanupProgress, AppError> {
        // 这里应该从数据库加载进度，如果不存在则创建新的
        // 由于我们还没有实现数据库表，这里先返回一个新的进度对象
        Ok(CleanupProgress {
            cleanup_type: cleanup_type.to_string(),
            last_processed_id: None,
            last_processed_time: None,
            total_processed: 0,
            status: "running".to_string(),
            error_message: None,
            updated_at: Utc::now(),
        })
    }

    /// 保存清理进度
    async fn save_progress(&self, progress: &CleanupProgress) -> Result<(), AppError> {
        // 这里应该保存进度到数据库
        // 由于我们还没有实现数据库表，这里先记录日志
        tracing::info!("清理进度已更新: {:?}", progress);
        Ok(())
    }

    /// 执行可监控的海量清理（支持进度报告和中断）
    pub async fn perform_monitored_massive_cleanup(
        &self,
        config: &MassiveCleanupConfig,
        interrupt_signal: InterruptSignal,
        progress_sender: Option<ProgressSender>,
    ) -> Result<CleanupStats, AppError> {
        let start_time = Instant::now();
        let mut stats = CleanupStats {
            deleted_files: 0,
            deleted_chunks: 0,
            freed_space: 0,
            errors: Vec::new(),
            steps: Vec::new(),
        };

        let total_steps = 4; // 四个清理步骤
        let mut current_step = 0;

        tracing::info!("开始可监控的海量文件清理，总步骤: {}", total_steps);

        // 发送初始进度报告
        self.send_progress_report(
            &progress_sender,
            "massive_cleanup".to_string(),
            total_steps,
            current_step,
            "初始化清理".to_string(),
            0,
            None,
            0,
            0,
            start_time.elapsed().as_secs(),
            None,
            "running".to_string(),
            true,
        ).await;

        // 检查中断信号
        if interrupt_signal.load(Ordering::Relaxed) {
            return Err(AppError::BadRequest("清理被用户中断".to_string()));
        }

        // 1. 清理过期分片
        current_step += 1;
        self.send_progress_report(
            &progress_sender,
            "massive_cleanup".to_string(),
            total_steps,
            current_step,
            "清理过期分片".to_string(),
            0,
            None,
            0,
            0,
            start_time.elapsed().as_secs(),
            None,
            "running".to_string(),
            true,
        ).await;

        match self.cleanup_expired_chunks_massive_with_monitoring(config, &interrupt_signal, &progress_sender, start_time).await {
            Ok(step_stats) => {
                stats.deleted_chunks += step_stats.deleted_count;
                stats.freed_space += step_stats.freed_space;
                stats.steps.push(step_stats);
            }
            Err(e) => {
                stats.errors.push(format!("清理过期分片失败: {}", e));
            }
        }

        // 检查中断信号
        if interrupt_signal.load(Ordering::Relaxed) {
            self.send_progress_report(
                &progress_sender,
                "massive_cleanup".to_string(),
                total_steps,
                current_step,
                "清理被中断".to_string(),
                stats.deleted_chunks,
                None,
                stats.freed_space,
                stats.errors.len() as u32,
                start_time.elapsed().as_secs(),
                None,
                "interrupted".to_string(),
                false,
            ).await;
            return Err(AppError::BadRequest("清理被用户中断".to_string()));
        }

        // 2. 清理回收站过期文件
        current_step += 1;
        self.send_progress_report(
            &progress_sender,
            "massive_cleanup".to_string(),
            total_steps,
            current_step,
            "清理回收站过期文件".to_string(),
            0,
            None,
            0,
            0,
            start_time.elapsed().as_secs(),
            None,
            "running".to_string(),
            true,
        ).await;

        match self.cleanup_expired_recycle_files_massive_with_monitoring(config, &interrupt_signal, &progress_sender, start_time).await {
            Ok(step_stats) => {
                stats.deleted_files += step_stats.deleted_count;
                stats.freed_space += step_stats.freed_space;
                stats.steps.push(step_stats);
            }
            Err(e) => {
                stats.errors.push(format!("清理回收站过期文件失败: {}", e));
            }
        }

        // 检查中断信号
        if interrupt_signal.load(Ordering::Relaxed) {
            self.send_progress_report(
                &progress_sender,
                "massive_cleanup".to_string(),
                total_steps,
                current_step,
                "清理被中断".to_string(),
                stats.deleted_files,
                None,
                stats.freed_space,
                stats.errors.len() as u32,
                start_time.elapsed().as_secs(),
                None,
                "interrupted".to_string(),
                false,
            ).await;
            return Err(AppError::BadRequest("清理被用户中断".to_string()));
        }

        // 3. 清理永久删除文件记录
        current_step += 1;
        self.send_progress_report(
            &progress_sender,
            "massive_cleanup".to_string(),
            total_steps,
            current_step,
            "清理永久删除文件记录".to_string(),
            0,
            None,
            0,
            0,
            start_time.elapsed().as_secs(),
            None,
            "running".to_string(),
            true,
        ).await;

        match self.cleanup_permanently_deleted_files_massive_with_monitoring(config, &interrupt_signal, &progress_sender, start_time).await {
            Ok(step_stats) => {
                stats.deleted_files += step_stats.deleted_count;
                stats.steps.push(step_stats);
            }
            Err(e) => {
                stats.errors.push(format!("清理永久删除文件记录失败: {}", e));
            }
        }

        // 4. 清理孤立文件（可选，比较耗时）
        current_step += 1;
        self.send_progress_report(
            &progress_sender,
            "massive_cleanup".to_string(),
            total_steps,
            current_step,
            "清理孤立文件".to_string(),
            0,
            None,
            0,
            0,
            start_time.elapsed().as_secs(),
            None,
            "running".to_string(),
            true,
        ).await;

        match self.cleanup_orphaned_physical_files_with_monitoring(config, &interrupt_signal, &progress_sender, start_time).await {
            Ok(step_stats) => {
                stats.deleted_files += step_stats.deleted_count;
                stats.freed_space += step_stats.freed_space;
                stats.steps.push(step_stats);
            }
            Err(e) => {
                stats.errors.push(format!("清理孤立文件失败: {}", e));
            }
        }

        // 发送完成报告
        self.send_progress_report(
            &progress_sender,
            "massive_cleanup".to_string(),
            total_steps,
            total_steps,
            "清理完成".to_string(),
            stats.deleted_files + stats.deleted_chunks,
            None,
            stats.freed_space,
            stats.errors.len() as u32,
            start_time.elapsed().as_secs(),
            Some(0),
            "completed".to_string(),
            false,
        ).await;

        tracing::info!(
            "可监控的海量文件清理完成，总计删除文件: {}, 删除分片: {}, 释放空间: {} bytes，耗时: {}秒",
            stats.deleted_files,
            stats.deleted_chunks,
            stats.freed_space,
            start_time.elapsed().as_secs()
        );

        Ok(stats)
    }

    /// 发送进度报告
    #[allow(clippy::too_many_arguments)]
    async fn send_progress_report(
        &self,
        progress_sender: &Option<ProgressSender>,
        cleanup_type: String,
        total_steps: u32,
        current_step: u32,
        step_name: String,
        processed_count: u64,
        total_estimated: Option<u64>,
        space_freed: u64,
        errors_count: u32,
        elapsed_seconds: u64,
        estimated_remaining_seconds: Option<u64>,
        status: String,
        can_interrupt: bool,
    ) {
        if let Some(sender) = progress_sender {
            let report = CleanupProgressReport {
                cleanup_type,
                total_steps,
                current_step,
                step_name,
                processed_count,
                total_estimated,
                space_freed,
                errors_count,
                elapsed_seconds,
                estimated_remaining_seconds,
                status,
                can_interrupt,
            };

            let _ = sender.send(report);
        }
    }

    /// 带监控的分批清理过期分片
    async fn cleanup_expired_chunks_massive_with_monitoring(
        &self,
        config: &MassiveCleanupConfig,
        interrupt_signal: &InterruptSignal,
        progress_sender: &Option<ProgressSender>,
        start_time: Instant,
    ) -> Result<CleanupStepResult, AppError> {
        let step_start_time = Instant::now();
        let mut deleted_count = 0u64;
        let mut freed_space = 0u64;
        let mut errors = Vec::new();

        let expiry_time = Utc::now() - Duration::hours(config.time_window_hours);
        let mut offset = 0u64;

        loop {
            // 检查中断信号
            if interrupt_signal.load(Ordering::Relaxed) {
                break;
            }

            // 检查超时
            if start_time.elapsed().as_secs() > config.max_processing_time_seconds {
                break;
            }

            let records = sqlx::query_as::<_, FileChunkTempModel>(
                "SELECT id, upload_id, chunk_index, uuid_filename, file_path, size, hash_blake3, created_at FROM file_chunk_temp WHERE created_at < ? ORDER BY id LIMIT ? OFFSET ?"
            )
            .bind(expiry_time)
            .bind(config.batch_size as i32)
            .bind(offset as i64)
            .fetch_all(&self.pool)
            .await?;

            if records.is_empty() {
                break;
            }

            // 并发处理这一批记录
            let batch_results = self.process_chunk_batch(&records, config.concurrency).await;

            for result in batch_results {
                match result {
                    Ok((count, space)) => {
                        deleted_count += count;
                        freed_space += space;
                    }
                    Err(e) => {
                        errors.push(format!("批量处理错误: {}", e));
                    }
                }
            }

            offset += config.batch_size;

            // 发送进度更新
            self.send_progress_report(
                progress_sender,
                "expired_chunks".to_string(),
                1,
                1,
                "清理过期分片".to_string(),
                deleted_count,
                None,
                freed_space,
                errors.len() as u32,
                step_start_time.elapsed().as_secs(),
                None,
                "running".to_string(),
                true,
            ).await;
        }

        Ok(CleanupStepResult {
            step_name: "过期分片清理(监控版)".to_string(),
            step_description: format!("清理超过 {} 小时的过期分片", config.time_window_hours),
            deleted_count,
            freed_space,
            errors,
            duration_ms: step_start_time.elapsed().as_millis() as u64,
        })
    }

    /// 带监控的分批清理回收站过期文件
    async fn cleanup_expired_recycle_files_massive_with_monitoring(
        &self,
        config: &MassiveCleanupConfig,
        _interrupt_signal: &InterruptSignal,
        _progress_sender: &Option<ProgressSender>,
        _start_time: Instant,
    ) -> Result<CleanupStepResult, AppError> {
        // 实现类似上面的监控版本
        // 这里为了简化，我直接调用现有的方法，但可以扩展为带监控的版本
        self.cleanup_expired_recycle_files_massive(config).await
    }

    /// 带监控的分批清理永久删除文件记录
    async fn cleanup_permanently_deleted_files_massive_with_monitoring(
        &self,
        config: &MassiveCleanupConfig,
        _interrupt_signal: &InterruptSignal,
        _progress_sender: &Option<ProgressSender>,
        _start_time: Instant,
    ) -> Result<CleanupStepResult, AppError> {
        // 实现类似上面的监控版本
        self.cleanup_permanently_deleted_files_massive(config).await
    }

    /// 带监控的清理孤立文件
    async fn cleanup_orphaned_physical_files_with_monitoring(
        &self,
        config: &MassiveCleanupConfig,
        _interrupt_signal: &InterruptSignal,
        _progress_sender: &Option<ProgressSender>,
        _start_time: Instant,
    ) -> Result<CleanupStepResult, AppError> {
        // 转换配置类型并调用现有的方法
        let cleanup_config = CleanupConfig {
            recycle_bin_retention_days: 30, // 默认值
            chunk_temp_retention_hours: config.time_window_hours,
            dry_run: false,
            batch_size: config.batch_size,
        };

        match self.cleanup_orphaned_physical_files(&cleanup_config).await {
            Ok((deleted_count, freed_space)) => Ok(CleanupStepResult {
                step_name: "孤立文件清理(监控版)".to_string(),
                step_description: "清理硬盘上没有对应数据库记录的文件".to_string(),
                deleted_count,
                freed_space,
                errors: Vec::new(),
                duration_ms: 0, // 这里可以添加实际的计时
            }),
            Err(e) => Err(e),
        }
    }

    /// 执行优化的文件系统扫描（针对海量文件系统）
    async fn perform_optimized_filesystem_scan(
        &self,
        media_dir: &PathBuf,
        valid_file_paths: &HashSet<String>,
        config: &CleanupConfig,
        use_sampling: bool,
        total_deleted: &mut u64,
        total_space: &mut u64,
    ) -> Result<(), AppError> {
        // 策略1: 基于时间的分层扫描
        // 只扫描最近N个月的目录，跳过更早的目录（如果启用采样模式）
        let current_year = Utc::now().format("%Y").to_string();
        let _current_month_for_sampling = Utc::now().format("%m").to_string();

        // 获取所有年份目录
        let mut year_dirs = Vec::new();
        match fs::read_dir(media_dir).await {
            Ok(mut entries) => {
                while let Ok(Some(entry)) = entries.next_entry().await {
                    let path = entry.path();
                    if path.is_dir() {
                        if let Some(dir_name) = path.file_name() {
                            let dir_name_str = dir_name.to_string_lossy();
                            // 检查是否是年份目录（4位数字）
                            if dir_name_str.len() == 4 && dir_name_str.chars().all(|c| c.is_numeric()) {
                                year_dirs.push((path.clone(), dir_name_str.to_string()));
                            }
                        }
                    }
                }
            }
            Err(e) => {
                tracing::warn!("读取Media目录失败: {}", e);
                return Ok(());
            }
        }

        // 按年份排序，从最新开始扫描
        year_dirs.sort_by(|a, b| b.1.cmp(&a.1));

        for (year_dir, year) in year_dirs {
            // 如果启用采样模式，只扫描最近2年的目录
            if use_sampling && year < (current_year.parse::<i32>().unwrap_or(2024) - 2).to_string() {
                tracing::debug!("采样模式：跳过年份目录 {}", year);
                continue;
            }

            // 扫描这个年份下的月份目录
            self.scan_year_directory_optimized(
                &year_dir,
                &year,
                valid_file_paths,
                config,
                use_sampling,
                total_deleted,
                total_space,
            ).await?;
        }

        Ok(())
    }

    /// 优化的年份目录扫描
    #[allow(clippy::too_many_arguments)]
    async fn scan_year_directory_optimized(
        &self,
        year_dir: &PathBuf,
        year: &str,
        valid_file_paths: &HashSet<String>,
        config: &CleanupConfig,
        use_sampling: bool,
        total_deleted: &mut u64,
        total_space: &mut u64,
    ) -> Result<(), AppError> {
        let current_year = Utc::now().format("%Y").to_string();
        let _current_month_for_sampling = Utc::now().format("%m").to_string();

        // 获取所有月份目录
        let mut month_dirs = Vec::new();
        match fs::read_dir(year_dir).await {
            Ok(mut entries) => {
                while let Ok(Some(entry)) = entries.next_entry().await {
                    let path = entry.path();
                    if path.is_dir() {
                        if let Some(dir_name) = path.file_name() {
                            let dir_name_str = dir_name.to_string_lossy();
                            // 检查是否是月份目录（2位数字）
                            if dir_name_str.len() == 2 && dir_name_str.chars().all(|c| c.is_numeric()) {
                                month_dirs.push((path.clone(), dir_name_str.to_string()));
                            }
                        }
                    }
                }
            }
            Err(e) => {
                tracing::warn!("读取年份目录 {} 失败: {}", year_dir.display(), e);
                return Ok(());
            }
        }

        // 按月份排序，从最新开始扫描
        month_dirs.sort_by(|a, b| b.1.cmp(&a.1));

        for (month_dir, month) in month_dirs {
            // 如果是当前年份且启用采样，只扫描最近3个月
            if use_sampling && year == current_year {
                let month_num = month.parse::<u32>().unwrap_or(0);
                let current_month_num = _current_month_for_sampling.parse::<u32>().unwrap_or(12);

                if current_month_num.saturating_sub(month_num) > 3 {
                    tracing::debug!("采样模式：跳过月份目录 {}/{}", year, month);
                    continue;
                }
            }

            // 扫描这个月份下的日期目录
            self.scan_month_directory_optimized(
                &month_dir,
                &format!("{}/{}", year, month),
                valid_file_paths,
                config,
                total_deleted,
                total_space,
            ).await?;
        }

        Ok(())
    }

    /// 优化的月份目录扫描
    async fn scan_month_directory_optimized(
        &self,
        month_dir: &PathBuf,
        month_path: &str,
        valid_file_paths: &HashSet<String>,
        config: &CleanupConfig,
        total_deleted: &mut u64,
        total_space: &mut u64,
    ) -> Result<(), AppError> {
        // 获取所有日期目录
        let mut date_dirs = Vec::new();
        match fs::read_dir(month_dir).await {
            Ok(mut entries) => {
                while let Ok(Some(entry)) = entries.next_entry().await {
                    let path = entry.path();
                    if path.is_dir() {
                        if let Some(dir_name) = path.file_name() {
                            let dir_name_str = dir_name.to_string_lossy();
                            // 检查是否是日期目录（2位数字）
                            if dir_name_str.len() == 2 && dir_name_str.chars().all(|c| c.is_numeric()) {
                                date_dirs.push((path.clone(), dir_name_str.to_string()));
                            }
                        }
                    }
                }
            }
            Err(e) => {
                tracing::warn!("读取月份目录 {} 失败: {}", month_dir.display(), e);
                return Ok(());
            }
        }

        // 按日期排序，从最新开始扫描
        date_dirs.sort_by(|a, b| b.1.cmp(&a.1));

        // 串行扫描日期目录（避免并发问题）
        for (date_dir, date) in date_dirs {
            let date_path = format!("{}/{}", month_path, date);
            if let Err(e) = self.scan_date_directory_optimized(
                &date_dir,
                &date_path,
                valid_file_paths,
                config,
                total_deleted,
                total_space,
            ).await {
                tracing::warn!("扫描日期目录 {} 失败: {}", date_path, e);
            }
        }

        Ok(())
    }

    /// 优化的日期目录扫描
    async fn scan_date_directory_optimized(
        &self,
        date_dir: &PathBuf,
        _date_path: &str,
        valid_file_paths: &HashSet<String>,
        config: &CleanupConfig,
        total_deleted: &mut u64,
        total_space: &mut u64,
    ) -> Result<(), AppError> {
        // 直接扫描日期目录下的所有文件（不递归）
        match fs::read_dir(date_dir).await {
            Ok(mut entries) => {
                while let Ok(Some(entry)) = entries.next_entry().await {
                    let path = entry.path();

                    if path.is_file() {
                        let path_str = path.to_string_lossy().to_string();

                        // 检查这个文件是否在有效文件列表中
                        if !valid_file_paths.contains(&path_str) {
                            self.handle_orphaned_file(&path, &path_str, config, total_deleted, total_space).await?;
                        }
                    }
                    // 忽略子目录（文件存储结构不应该有子目录）
                }
            }
            Err(e) => {
                tracing::warn!("读取日期目录 {} 失败: {}", date_dir.display(), e);
            }
        }

        Ok(())
    }

    /// 孤立文件清理安全检查
    async fn perform_orphaned_file_safety_checks(
        &self,
        valid_paths: &HashSet<String>,
        _valid_hashes: &HashSet<String>,
        recent_files: i32,
    ) -> Result<SafetyCheckResult, AppError> {
        let mut issues = Vec::new();

        // 检查1: 有效路径数量是否合理
        if valid_paths.is_empty() {
            issues.push("没有找到任何有效的文件路径".to_string());
        } else if valid_paths.len() < 100 {
            issues.push(format!("有效文件路径过少 ({})，可能存在查询问题", valid_paths.len()));
        }

        // 检查2: 最近删除的文件过多
        if recent_files > 1000 {
            issues.push(format!("最近24小时内删除的文件过多 ({})，建议等待更长时间再清理", recent_files));
        }

        // 检查3: 验证数据库连接状态
        match sqlx::query("SELECT COUNT(*) as cnt FROM file WHERE deleted IN (1, 2)")
            .fetch_one(&self.pool)
            .await
        {
            Ok(_) => {} // 连接正常
            Err(e) => {
                issues.push(format!("数据库连接异常: {}", e));
            }
        }

        // 检查4: 文件系统权限检查
        let media_dir = PathBuf::from("Media");
        if let Ok(metadata) = fs::metadata(&media_dir).await {
            if !metadata.is_dir() {
                issues.push("Media路径不是目录".to_string());
            }
        } else {
            issues.push("无法访问Media目录".to_string());
        }

        let can_proceed = issues.is_empty();
        let reason = if can_proceed {
            "所有安全检查通过".to_string()
        } else {
            format!("发现 {} 个安全问题: {}", issues.len(), issues.join("; "))
        };

        Ok(SafetyCheckResult {
            can_proceed,
            reason,
            issues,
        })
    }

    /// 标准化文件路径（处理不同格式的路径）
    fn normalize_file_path(&self, path: &str) -> String {
        // 统一路径分隔符
        let normalized = path.replace("\\", "/");

        // 移除重复的路径分隔符
        let mut result = String::new();
        let mut prev_char = '\0';

        for ch in normalized.chars() {
            if !(ch == '/' && prev_char == '/') {
                result.push(ch);
            }
            prev_char = ch;
        }

        // 确保路径格式一致
        if result.starts_with("./") {
            result = result[2..].to_string();
        }

        result
    }

    /// 安全的文件系统扫描（带多重验证）
    #[allow(clippy::too_many_arguments)]
    async fn perform_safe_filesystem_scan(
        &self,
        media_dir: &PathBuf,
        valid_file_paths: &HashSet<String>,
        valid_file_hashes: &HashSet<String>,
        config: &CleanupConfig,
        use_sampling: bool,
        total_deleted: &mut u64,
        total_space: &mut u64,
    ) -> Result<(), AppError> {
        // 策略1: 基于时间的分层扫描
        // 只扫描最近N个月的目录，跳过更早的目录（如果启用采样模式）
        let current_year = Utc::now().format("%Y").to_string();
        let _current_month_for_sampling = Utc::now().format("%m").to_string();

        // 获取所有年份目录
        let mut year_dirs = Vec::new();
        match fs::read_dir(media_dir).await {
            Ok(mut entries) => {
                while let Ok(Some(entry)) = entries.next_entry().await {
                    let path = entry.path();
                    if path.is_dir() {
                        if let Some(dir_name) = path.file_name() {
                            let dir_name_str = dir_name.to_string_lossy();
                            // 检查是否是年份目录（4位数字）
                            if dir_name_str.len() == 4 && dir_name_str.chars().all(|c| c.is_numeric()) {
                                year_dirs.push((path.clone(), dir_name_str.to_string()));
                            }
                        }
                    }
                }
            }
            Err(e) => {
                tracing::warn!("读取Media目录失败: {}", e);
                return Ok(());
            }
        }

        // 按年份排序，从最新开始扫描
        year_dirs.sort_by(|a, b| b.1.cmp(&a.1));

        for (year_dir, year) in year_dirs {
            // 如果启用采样模式，只扫描最近2年的目录
            if use_sampling && year < (current_year.parse::<i32>().unwrap_or(2024) - 2).to_string() {
                tracing::debug!("采样模式：跳过年份目录 {}", year);
                continue;
            }

            // 扫描这个年份下的月份目录
            self.scan_year_directory_safe(
                &year_dir,
                &year,
                valid_file_paths,
                valid_file_hashes,
                config,
                use_sampling,
                total_deleted,
                total_space,
            ).await?;
        }

        Ok(())
    }

    /// 安全的年份目录扫描
    #[allow(clippy::too_many_arguments)]
    async fn scan_year_directory_safe(
        &self,
        year_dir: &PathBuf,
        year: &str,
        valid_file_paths: &HashSet<String>,
        valid_file_hashes: &HashSet<String>,
        config: &CleanupConfig,
        use_sampling: bool,
        total_deleted: &mut u64,
        total_space: &mut u64,
    ) -> Result<(), AppError> {
        let current_year = Utc::now().format("%Y").to_string();
        let _current_month_for_sampling = Utc::now().format("%m").to_string();

        // 获取所有月份目录
        let mut month_dirs = Vec::new();
        match fs::read_dir(year_dir).await {
            Ok(mut entries) => {
                while let Ok(Some(entry)) = entries.next_entry().await {
                    let path = entry.path();
                    if path.is_dir() {
                        if let Some(dir_name) = path.file_name() {
                            let dir_name_str = dir_name.to_string_lossy();
                            // 检查是否是月份目录（2位数字）
                            if dir_name_str.len() == 2 && dir_name_str.chars().all(|c| c.is_numeric()) {
                                month_dirs.push((path.clone(), dir_name_str.to_string()));
                            }
                        }
                    }
                }
            }
            Err(e) => {
                tracing::warn!("读取年份目录 {} 失败: {}", year_dir.display(), e);
                return Ok(());
            }
        }

        // 按月份排序，从最新开始扫描
        month_dirs.sort_by(|a, b| b.1.cmp(&a.1));

        for (month_dir, month) in month_dirs {
            // 如果是当前年份且启用采样，只扫描最近3个月
            if use_sampling && year == current_year {
                let month_num = month.parse::<u32>().unwrap_or(0);
                let current_month_num = _current_month_for_sampling.parse::<u32>().unwrap_or(12);

                if current_month_num.saturating_sub(month_num) > 3 {
                    tracing::debug!("采样模式：跳过月份目录 {}/{}", year, month);
                    continue;
                }
            }

            // 扫描这个月份下的日期目录
            self.scan_month_directory_safe(
                &month_dir,
                &format!("{}/{}", year, month),
                valid_file_paths,
                valid_file_hashes,
                config,
                total_deleted,
                total_space,
            ).await?;
        }

        Ok(())
    }

    /// 安全的月份目录扫描
    #[allow(clippy::too_many_arguments)]
    async fn scan_month_directory_safe(
        &self,
        month_dir: &PathBuf,
        month_path: &str,
        valid_file_paths: &HashSet<String>,
        valid_file_hashes: &HashSet<String>,
        config: &CleanupConfig,
        total_deleted: &mut u64,
        total_space: &mut u64,
    ) -> Result<(), AppError> {
        // 获取所有日期目录
        let mut date_dirs = Vec::new();
        match fs::read_dir(month_dir).await {
            Ok(mut entries) => {
                while let Ok(Some(entry)) = entries.next_entry().await {
                    let path = entry.path();
                    if path.is_dir() {
                        if let Some(dir_name) = path.file_name() {
                            let dir_name_str = dir_name.to_string_lossy();
                            // 检查是否是日期目录（2位数字）
                            if dir_name_str.len() == 2 && dir_name_str.chars().all(|c| c.is_numeric()) {
                                date_dirs.push((path.clone(), dir_name_str.to_string()));
                            }
                        }
                    }
                }
            }
            Err(e) => {
                tracing::warn!("读取月份目录 {} 失败: {}", month_dir.display(), e);
                return Ok(());
            }
        }

        // 按日期排序，从最新开始扫描
        date_dirs.sort_by(|a, b| b.1.cmp(&a.1));

        // 串行扫描日期目录（安全起见，避免并发问题）
        for (date_dir, date) in date_dirs {
            let date_path = format!("{}/{}", month_path, date);
            if let Err(e) = self.scan_date_directory_safe(
                &date_dir,
                &date_path,
                valid_file_paths,
                valid_file_hashes,
                config,
                total_deleted,
                total_space,
            ).await {
                tracing::warn!("扫描日期目录 {} 失败: {}", date_path, e);
            }
        }

        Ok(())
    }

    /// 安全的日期目录扫描（带多重验证）
    #[allow(clippy::too_many_arguments)]
    async fn scan_date_directory_safe(
        &self,
        date_dir: &PathBuf,
        _date_path: &str,
        valid_file_paths: &HashSet<String>,
        valid_file_hashes: &HashSet<String>,
        config: &CleanupConfig,
        total_deleted: &mut u64,
        total_space: &mut u64,
    ) -> Result<(), AppError> {
        // 直接扫描日期目录下的所有文件（不递归）
        match fs::read_dir(date_dir).await {
            Ok(mut entries) => {
                while let Ok(Some(entry)) = entries.next_entry().await {
                    let path = entry.path();

                    if path.is_file() {
                        let path_str = path.to_string_lossy().to_string();

                        // 多重验证：只有在所有检查都通过时才删除
                        if self.is_safe_to_delete_orphaned_file(
                            &path,
                            &path_str,
                            valid_file_paths,
                            valid_file_hashes,
                        ).await? {
                            self.handle_orphaned_file_safe(&path, &path_str, config, total_deleted, total_space).await?;
                        }
                    }
                    // 忽略子目录（文件存储结构不应该有子目录）
                }
            }
            Err(e) => {
                tracing::warn!("读取日期目录 {} 失败: {}", date_dir.display(), e);
            }
        }

        Ok(())
    }

    /// 判断是否安全删除孤立文件（多重验证）
    async fn is_safe_to_delete_orphaned_file(
        &self,
        path: &PathBuf,
        path_str: &str,
        valid_file_paths: &HashSet<String>,
        _valid_file_hashes: &HashSet<String>,
    ) -> Result<bool, AppError> {
        // 验证1: 路径不在有效路径集合中
        let normalized_path = self.normalize_file_path(path_str);
        if valid_file_paths.contains(&normalized_path) {
            return Ok(false); // 路径有效，不删除
        }

        // 验证2: 文件名格式检查（确保是数据块文件）
        if let Some(filename) = path.file_name() {
            let filename_str = filename.to_string_lossy();

            // 检查是否是UUID格式的数据块文件
            if !self.is_chunk_file_format(&filename_str) {
                return Ok(false); // 不是数据块文件，不删除
            }
        }

        // 验证3: 文件年龄检查（只删除足够老的文件）
        if let Ok(metadata) = fs::metadata(path).await {
            if let Ok(modified) = metadata.modified() {
                let file_age_hours = (Utc::now() - chrono::DateTime::<chrono::Utc>::from(modified)).num_hours();
                if file_age_hours < 48 { // 文件必须超过48小时
                    return Ok(false); // 文件太新，不删除
                }
            }
        }

        // 验证4: 文件大小检查（避免删除重要的小文件）
        if let Ok(metadata) = fs::metadata(path).await {
            let file_size = metadata.len();
            if file_size < 1024 { // 小于1KB的文件可能很重要
                return Ok(false); // 文件太小，不删除
            }
        }

        // 验证5: 最后一次确认数据库中确实没有记录
        // 这里可以添加额外的数据库查询来双重确认

        Ok(true) // 所有验证通过，可以安全删除
    }

    /// 检查是否是数据块文件格式
    fn is_chunk_file_format(&self, filename: &str) -> bool {
        // UUID格式检查：xxxxxxxx-xxxx-xxxx-xxxx-xxxxxxxxxxxx
        if filename.len() < 32 {
            return false;
        }

        // 检查是否包含连字符且格式正确
        let parts: Vec<&str> = filename.split('-').collect();
        if parts.len() != 5 {
            return false;
        }

        // 检查各部分长度
        if parts[0].len() != 8 || parts[1].len() != 4 || parts[2].len() != 4 ||
           parts[3].len() != 4 || parts[4].len() != 12 {
            return false;
        }

        // 检查是否只包含十六进制字符
        let hex_chars: std::collections::HashSet<char> = "0123456789abcdefABCDEF-".chars().collect();
        filename.chars().all(|c| hex_chars.contains(&c))
    }

    /// 安全的孤立文件处理
    async fn handle_orphaned_file_safe(
        &self,
        path: &PathBuf,
        path_str: &str,
        config: &CleanupConfig,
        total_deleted: &mut u64,
        total_space: &mut u64,
    ) -> Result<(), AppError> {
        if !config.dry_run {
            // 最后一次安全检查：尝试获取文件锁
            match fs::File::open(path).await {
                Ok(file) => {
                    // 文件可以打开，检查是否被锁定
                    drop(file); // 释放文件句柄

                    // 再次尝试删除
                    match fs::remove_file(&path).await {
                        Ok(_) => {
                            // 获取文件大小（在删除前获取）
                            if let Ok(metadata) = fs::metadata(&path).await {
                                *total_space += metadata.len();
                            }
                            *total_deleted += 1;
                            tracing::info!("安全删除孤立文件: {}", path_str);
                        }
                        Err(e) => {
                            tracing::warn!("删除孤立文件失败 {}: {}", path_str, e);
                        }
                    }
                }
                Err(e) => {
                    tracing::warn!("无法访问孤立文件 {} (可能被锁定): {}", path_str, e);
                }
            }
        } else {
            // 干运行模式：只统计
            if let Ok(metadata) = fs::metadata(&path).await {
                *total_space += metadata.len();
            }
            *total_deleted += 1;
            tracing::info!("[DRY RUN] 发现可安全删除的孤立文件: {}", path_str);
        }

        Ok(())
    }
}

/// 安全检查结果
#[derive(Debug)]
struct SafetyCheckResult {
    can_proceed: bool,
    reason: String,
    #[allow(dead_code)]
    issues: Vec<String>,
}
