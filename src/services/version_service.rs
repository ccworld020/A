use crate::error::AppError;
use crate::models::file_version::{ActiveModel as VersionActiveModel, Entity as VersionEntity, Model as VersionModel, Column};
use sea_orm::{prelude::*, DatabaseConnection, Set, QuerySelect, QueryFilter, QueryOrder};
use chrono::Utc;
use serde::{Deserialize, Serialize};

#[derive(Clone)]
pub struct VersionService {
    pub db: DatabaseConnection,
}

impl VersionService {
    pub fn new(db: DatabaseConnection) -> Self {
        Self { db }
    }

    /// 创建新版本
    #[allow(clippy::too_many_arguments)]
    pub async fn create_version(
        &self,
        file_id: u64,
        name: String,
        size: u64,
        hash_blake3: String,
        storage_path: String,
        change_reason: Option<String>,
        created_by: u64,
    ) -> Result<VersionModel, AppError> {
        // 获取当前最新版本号
        let latest_version = VersionEntity::find()
            .filter(Column::FileId.eq(file_id))
            .order_by_desc(Column::VersionNumber)
            .one(&self.db)
            .await?;

        let version_number = latest_version.map(|v| v.version_number + 1).unwrap_or(1);

        let version = VersionActiveModel {
            file_id: Set(file_id),
            version_number: Set(version_number),
            name: Set(name),
            size: Set(size),
            hash_blake3: Set(hash_blake3),
            storage_path: Set(storage_path),
            change_reason: Set(change_reason),
            created_by: Set(created_by),
            created_at: Set(Utc::now()),
            ..Default::default()
        };

        let version = VersionEntity::insert(version)
            .exec_with_returning(&self.db)
            .await?;

        Ok(version)
    }

    /// 获取文件的版本列表
    pub async fn list_file_versions(
        &self,
        file_id: u64,
        user_id: u64,
    ) -> Result<Vec<VersionModel>, AppError> {
        // 检查用户是否有权限访问该文件
        self.check_file_access(file_id, user_id).await?;

        let versions = VersionEntity::find()
            .filter(Column::FileId.eq(file_id))
            .order_by_desc(Column::VersionNumber)
            .all(&self.db)
            .await?;

        Ok(versions)
    }

    /// 获取特定版本详情
    pub async fn get_version(&self, version_id: u64, user_id: u64) -> Result<VersionModel, AppError> {
        let version = VersionEntity::find_by_id(version_id)
            .one(&self.db)
            .await?
            .ok_or_else(|| AppError::NotFound("Version not found".to_string()))?;

        // 检查用户是否有权限访问该文件的版本
        self.check_file_access(version.file_id, user_id).await?;

        Ok(version)
    }

    /// 恢复到指定版本
    pub async fn restore_version(
        &self,
        version_id: u64,
        user_id: u64,
    ) -> Result<VersionModel, AppError> {
        let version = VersionEntity::find_by_id(version_id)
            .one(&self.db)
            .await?
            .ok_or_else(|| AppError::NotFound("Version not found".to_string()))?;

        // 检查用户是否有权限访问该文件
        self.check_file_access(version.file_id, user_id).await?;

        // 创建一个新的当前版本，基于选定的历史版本
        let new_version = self.create_version(
            version.file_id,
            format!("Restored from version {}", version.version_number),
            version.size,
            version.hash_blake3.clone(),
            version.storage_path.clone(),
            Some("Restored from previous version".to_string()),
            user_id,
        ).await?;

        Ok(new_version)
    }

    /// 删除指定版本
    pub async fn delete_version(&self, version_id: u64, user_id: u64) -> Result<(), AppError> {
        let version = VersionEntity::find_by_id(version_id)
            .one(&self.db)
            .await?
            .ok_or_else(|| AppError::NotFound("Version not found".to_string()))?;

        // 检查用户是否有权限访问该文件
        self.check_file_access(version.file_id, user_id).await?;

        // 不允许删除最新版本
        let latest_version = VersionEntity::find()
            .filter(Column::FileId.eq(version.file_id))
            .order_by_desc(Column::VersionNumber)
            .one(&self.db)
            .await?
            .ok_or_else(|| AppError::NotFound("No versions found".to_string()))?;

        if version.version_number == latest_version.version_number {
            return Err(AppError::Validation("Cannot delete the latest version".to_string()));
        }

        // 删除版本记录
        VersionEntity::delete_by_id(version_id)
            .exec(&self.db)
            .await?;

        // TODO: 删除物理文件

        Ok(())
    }

    /// 清理旧版本（保留最新的N个版本）
    pub async fn cleanup_old_versions(
        &self,
        file_id: u64,
        keep_versions: u32,
        user_id: u64,
    ) -> Result<u32, AppError> {
        // 检查用户是否有权限访问该文件
        self.check_file_access(file_id, user_id).await?;

        // 获取要删除的版本
        let versions_to_delete = VersionEntity::find()
            .filter(Column::FileId.eq(file_id))
            .order_by_desc(Column::VersionNumber)
            .offset(keep_versions as u64)
            .all(&self.db)
            .await?;

        let delete_count = versions_to_delete.len() as u32;

        // 删除版本记录
        for version in versions_to_delete {
            VersionEntity::delete_by_id(version.id)
                .exec(&self.db)
                .await?;
            // TODO: 删除物理文件
        }

        Ok(delete_count)
    }

    /// 获取版本统计信息
    pub async fn get_version_stats(&self, file_id: u64, user_id: u64) -> Result<VersionStats, AppError> {
        // 检查用户是否有权限访问该文件
        self.check_file_access(file_id, user_id).await?;

        let total_versions = VersionEntity::find()
            .filter(Column::FileId.eq(file_id))
            .count(&self.db)
            .await?;

        let latest_version = VersionEntity::find()
            .filter(Column::FileId.eq(file_id))
            .order_by_desc(Column::VersionNumber)
            .one(&self.db)
            .await?;

        let total_size: i64 = VersionEntity::find()
            .filter(Column::FileId.eq(file_id))
            .select_only()
            .column_as(Column::Size.sum(), "total_size")
            .into_tuple()
            .one(&self.db)
            .await?
            .unwrap_or(0);

        Ok(VersionStats {
            total_versions: total_versions as u32,
            latest_version_number: latest_version.map(|v| v.version_number).unwrap_or(0),
            total_size: total_size as u64,
        })
    }

    /// 检查用户对文件的访问权限
    async fn check_file_access(&self, _file_id: u64, _user_id: u64) -> Result<(), AppError> {
        // 这里应该检查用户是否是文件的所有者或协作者
        // 暂时只检查是否是文件的所有者
        // TODO: 这里需要通过sqlx查询文件表，暂时跳过检查
        let file_exists = true; // 暂时假设文件存在

        if !file_exists {
            return Err(AppError::NotFound("File not found".to_string()));
        }

        // TODO: 实现完整的权限检查
        Ok(())
    }
}

#[derive(Debug, Serialize, Deserialize)]
pub struct VersionStats {
    pub total_versions: u32,
    pub latest_version_number: u32,
    pub total_size: u64,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct CreateVersionRequest {
    pub name: String,
    pub size: u64,
    pub hash_blake3: String,
    pub storage_path: String,
    pub change_reason: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct CleanupVersionsRequest {
    pub keep_versions: u32,
}
