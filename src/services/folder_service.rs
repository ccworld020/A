use crate::error::AppError;
use crate::models::file_folder::{ActiveModel as FolderActiveModel, Entity as FolderEntity, Model as FolderModel, Column};
use sea_orm::{prelude::*, DatabaseConnection, Set, QueryFilter, QueryOrder};
use chrono::Utc;
use serde::{Deserialize, Serialize};

#[derive(Clone)]
pub struct FolderService {
    pub db: DatabaseConnection,
}

impl FolderService {
    pub fn new(db: DatabaseConnection) -> Self {
        Self { db }
    }

    /// 创建文件夹
    pub async fn create_folder(
        &self,
        name: String,
        parent_id: Option<u64>,
        owner_id: u64,
        color: Option<String>,
        icon: Option<String>,
    ) -> Result<FolderModel, AppError> {
        // 验证父文件夹存在且用户有权限
        if let Some(pid) = parent_id {
            self.check_folder_access(pid, owner_id).await?;
        }

        // 计算层级和路径
        let (level, path) = if let Some(pid) = parent_id {
            let parent = FolderEntity::find_by_id(pid)
                .one(&self.db)
                .await?
                .ok_or_else(|| AppError::NotFound("Parent folder not found".to_string()))?;
            (parent.level + 1, format!("{}/{}", parent.path, name))
        } else {
            (1, format!("/{}", name))
        };

        let folder = FolderActiveModel {
            name: Set(name),
            parent_id: Set(parent_id),
            owner_id: Set(owner_id),
            path: Set(path),
            level: Set(level),
            is_shared: Set(false),
            share_token: Set(None),
            share_expires: Set(None),
            color: Set(color),
            icon: Set(icon),
            sort_order: Set(0),
            created_at: Set(Utc::now()),
            updated_at: Set(Utc::now()),
            deleted_at: Set(None),
            ..Default::default()
        };

        let folder = FolderEntity::insert(folder)
            .exec_with_returning(&self.db)
            .await?;

        Ok(folder)
    }

    /// 获取用户的文件夹列表
    pub async fn list_user_folders(
        &self,
        user_id: u64,
        parent_id: Option<u64>,
    ) -> Result<Vec<FolderModel>, AppError> {
        let mut query = FolderEntity::find()
            .filter(Column::OwnerId.eq(user_id))
            .filter(Column::DeletedAt.is_null());

        if let Some(pid) = parent_id {
            query = query.filter(Column::ParentId.eq(pid));
        } else {
            query = query.filter(Column::ParentId.is_null());
        }

        let folders = query
            .order_by(Column::SortOrder, sea_orm::Order::Asc)
            .order_by(Column::Name, sea_orm::Order::Asc)
            .all(&self.db)
            .await?;

        Ok(folders)
    }

    /// 获取文件夹详情
    pub async fn get_folder(&self, folder_id: u64, user_id: u64) -> Result<FolderModel, AppError> {
        let folder = FolderEntity::find_by_id(folder_id)
            .filter(Column::DeletedAt.is_null())
            .one(&self.db)
            .await?
            .ok_or_else(|| AppError::NotFound("Folder not found".to_string()))?;

        // 检查权限
        if folder.owner_id != user_id {
            return Err(AppError::Forbidden("Access denied".to_string()));
        }

        Ok(folder)
    }

    /// 更新文件夹
    pub async fn update_folder(
        &self,
        folder_id: u64,
        user_id: u64,
        name: Option<String>,
        color: Option<String>,
        icon: Option<String>,
        sort_order: Option<i32>,
    ) -> Result<FolderModel, AppError> {
        let folder = FolderEntity::find_by_id(folder_id)
            .filter(Column::OwnerId.eq(user_id))
            .filter(Column::DeletedAt.is_null())
            .one(&self.db)
            .await?
            .ok_or_else(|| AppError::NotFound("Folder not found".to_string()))?;

        let mut folder: FolderActiveModel = folder.into();

        if let Some(n) = name {
            folder.name = Set(n);
        }
        if let Some(c) = color {
            folder.color = Set(Some(c));
        }
        if let Some(i) = icon {
            folder.icon = Set(Some(i));
        }
        if let Some(s) = sort_order {
            folder.sort_order = Set(s);
        }
        folder.updated_at = Set(Utc::now());

        let folder = FolderEntity::update(folder)
            .exec(&self.db)
            .await?;

        Ok(folder)
    }

    /// 删除文件夹
    pub async fn delete_folder(&self, folder_id: u64, user_id: u64) -> Result<(), AppError> {
        let folder = FolderEntity::find_by_id(folder_id)
            .filter(Column::OwnerId.eq(user_id))
            .filter(Column::DeletedAt.is_null())
            .one(&self.db)
            .await?
            .ok_or_else(|| AppError::NotFound("Folder not found".to_string()))?;

        // 检查文件夹是否为空（没有子文件夹和文件）
        let has_subfolders = FolderEntity::find()
            .filter(Column::ParentId.eq(folder_id))
            .filter(Column::DeletedAt.is_null())
            .count(&self.db)
            .await? > 0;

        if has_subfolders {
            return Err(AppError::Validation("Cannot delete folder with subfolders".to_string()));
        }

        // 检查是否有文件在该文件夹中
        // TODO: 这里需要通过sqlx查询文件表，暂时跳过检查
        let has_files = false;

        if has_files {
            return Err(AppError::Validation("Cannot delete folder with files".to_string()));
        }

        let mut folder: FolderActiveModel = folder.into();
        folder.deleted_at = Set(Some(Utc::now()));

        FolderEntity::update(folder).exec(&self.db).await?;

        Ok(())
    }

    /// 移动文件夹
    pub async fn move_folder(
        &self,
        folder_id: u64,
        user_id: u64,
        new_parent_id: Option<u64>,
    ) -> Result<FolderModel, AppError> {
        let folder = FolderEntity::find_by_id(folder_id)
            .filter(Column::OwnerId.eq(user_id))
            .filter(Column::DeletedAt.is_null())
            .one(&self.db)
            .await?
            .ok_or_else(|| AppError::NotFound("Folder not found".to_string()))?;

        // 防止将文件夹移动到自己内部
        if let Some(pid) = new_parent_id {
            if pid == folder_id {
                return Err(AppError::Validation("Cannot move folder into itself".to_string()));
            }
            self.check_folder_access(pid, user_id).await?;
        }

        // 计算新的层级和路径
        let (new_level, new_path) = if let Some(pid) = new_parent_id {
            let parent = FolderEntity::find_by_id(pid)
                .one(&self.db)
                .await?
                .ok_or_else(|| AppError::NotFound("Parent folder not found".to_string()))?;
            (parent.level + 1, format!("{}/{}", parent.path, folder.name))
        } else {
            (1, format!("/{}", folder.name))
        };

        let mut folder: FolderActiveModel = folder.into();
        folder.parent_id = Set(new_parent_id);
        folder.path = Set(new_path);
        folder.level = Set(new_level);
        folder.updated_at = Set(Utc::now());

        let folder = FolderEntity::update(folder)
            .exec(&self.db)
            .await?;

        // TODO: 更新所有子文件夹的路径和层级

        Ok(folder)
    }

    /// 分享文件夹
    pub async fn share_folder(
        &self,
        folder_id: u64,
        user_id: u64,
        share_token: String,
        expires_at: Option<DateTimeUtc>,
    ) -> Result<FolderModel, AppError> {
        let folder = FolderEntity::find_by_id(folder_id)
            .filter(Column::OwnerId.eq(user_id))
            .filter(Column::DeletedAt.is_null())
            .one(&self.db)
            .await?
            .ok_or_else(|| AppError::NotFound("Folder not found".to_string()))?;

        let mut folder: FolderActiveModel = folder.into();
        folder.is_shared = Set(true);
        folder.share_token = Set(Some(share_token));
        folder.share_expires = Set(expires_at);
        folder.updated_at = Set(Utc::now());

        let folder = FolderEntity::update(folder)
            .exec(&self.db)
            .await?;

        Ok(folder)
    }

    /// 取消分享文件夹
    pub async fn unshare_folder(&self, folder_id: u64, user_id: u64) -> Result<FolderModel, AppError> {
        let folder = FolderEntity::find_by_id(folder_id)
            .filter(Column::OwnerId.eq(user_id))
            .filter(Column::DeletedAt.is_null())
            .one(&self.db)
            .await?
            .ok_or_else(|| AppError::NotFound("Folder not found".to_string()))?;

        let mut folder: FolderActiveModel = folder.into();
        folder.is_shared = Set(false);
        folder.share_token = Set(None);
        folder.share_expires = Set(None);
        folder.updated_at = Set(Utc::now());

        let folder = FolderEntity::update(folder)
            .exec(&self.db)
            .await?;

        Ok(folder)
    }

    /// 检查用户对文件夹的访问权限
    async fn check_folder_access(&self, folder_id: u64, user_id: u64) -> Result<(), AppError> {
        let folder = FolderEntity::find_by_id(folder_id)
            .filter(Column::DeletedAt.is_null())
            .one(&self.db)
            .await?
            .ok_or_else(|| AppError::NotFound("Folder not found".to_string()))?;

        if folder.owner_id != user_id {
            return Err(AppError::Forbidden("Access denied".to_string()));
        }

        Ok(())
    }
}

#[derive(Debug, Serialize, Deserialize)]
pub struct CreateFolderRequest {
    pub name: String,
    pub parent_id: Option<u64>,
    pub color: Option<String>,
    pub icon: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct UpdateFolderRequest {
    pub name: Option<String>,
    pub color: Option<String>,
    pub icon: Option<String>,
    pub sort_order: Option<i32>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct MoveFolderRequest {
    pub new_parent_id: Option<u64>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct ShareFolderRequest {
    pub share_token: String,
    pub expires_at: Option<DateTimeUtc>,
}
