use crate::error::AppError;
use crate::models::file_acl::{ActiveModel as AclActiveModel, Entity as AclEntity, Model as AclModel, Column, ResourceType, GranteeType};
use sea_orm::{prelude::*, DatabaseConnection, Set, QueryFilter, QueryOrder};
use chrono::Utc;
use serde::{Deserialize, Serialize};

#[derive(Clone)]
pub struct AclService {
    pub db: DatabaseConnection,
}

impl AclService {
    pub fn new(db: DatabaseConnection) -> Self {
        Self { db }
    }

    /// 授予权限
    #[allow(clippy::too_many_arguments)]
    pub async fn grant_permission(
        &self,
        resource_type: ResourceType,
        resource_id: u64,
        grantee_type: GranteeType,
        grantee_id: Option<u64>,
        permissions: serde_json::Value,
        granted_by: u64,
        expires_at: Option<DateTimeUtc>,
    ) -> Result<AclModel, AppError> {
        // 检查授权者是否有权限
        self.check_grant_permission(&resource_type, resource_id, granted_by).await?;

        let acl = AclActiveModel {
            resource_type: Set(resource_type),
            resource_id: Set(resource_id),
            grantee_type: Set(grantee_type),
            grantee_id: Set(grantee_id),
            permissions: Set(permissions),
            granted_by: Set(granted_by),
            expires_at: Set(expires_at),
            created_at: Set(Utc::now()),
            updated_at: Set(Utc::now()),
            ..Default::default()
        };

        let acl = AclEntity::insert(acl)
            .exec_with_returning(&self.db)
            .await?;

        Ok(acl)
    }

    /// 撤销权限
    pub async fn revoke_permission(
        &self,
        resource_type: ResourceType,
        resource_id: u64,
        grantee_type: GranteeType,
        grantee_id: Option<u64>,
        revoked_by: u64,
    ) -> Result<(), AppError> {
        // 检查撤销者是否有权限
        self.check_grant_permission(&resource_type, resource_id, revoked_by).await?;

        AclEntity::delete_many()
            .filter(Column::ResourceType.eq(resource_type.clone()))
            .filter(Column::ResourceId.eq(resource_id))
            .filter(Column::GranteeType.eq(grantee_type))
            .filter(Column::GranteeId.eq(grantee_id))
            .exec(&self.db)
            .await?;

        Ok(())
    }

    /// 获取资源的权限列表
    pub async fn get_resource_permissions(
        &self,
        resource_type: ResourceType,
        resource_id: u64,
        user_id: u64,
    ) -> Result<Vec<AclModel>, AppError> {
        // 检查用户是否有权限查看权限列表
        self.check_grant_permission(&resource_type, resource_id, user_id).await?;

        let permissions = AclEntity::find()
            .filter(Column::ResourceType.eq(resource_type.clone()))
            .filter(Column::ResourceId.eq(resource_id))
            .filter(Column::ExpiresAt.gt(Utc::now()).or(Column::ExpiresAt.is_null()))
            .order_by(Column::CreatedAt, sea_orm::Order::Asc)
            .all(&self.db)
            .await?;

        Ok(permissions)
    }

    /// 检查用户对资源的权限
    pub async fn check_user_permission(
        &self,
        resource_type: ResourceType,
        resource_id: u64,
        user_id: u64,
        required_permission: &str,
    ) -> Result<bool, AppError> {
        // 检查是否是所有者
        if self.is_resource_owner(&resource_type, resource_id, user_id).await? {
            return Ok(true);
        }

        // 检查是否有直接权限
        let direct_permissions = AclEntity::find()
            .filter(Column::ResourceType.eq(resource_type.clone()))
            .filter(Column::ResourceId.eq(resource_id))
            .filter(Column::GranteeType.eq(GranteeType::User))
            .filter(Column::GranteeId.eq(user_id))
            .filter(Column::ExpiresAt.gt(Utc::now()).or(Column::ExpiresAt.is_null()))
            .all(&self.db)
            .await?;

        for perm in direct_permissions {
            if self.has_permission(&perm.permissions, required_permission) {
                return Ok(true);
            }
        }

        // 检查组权限
        let group_permissions = AclEntity::find()
            .filter(Column::ResourceType.eq(resource_type.clone()))
            .filter(Column::ResourceId.eq(resource_id))
            .filter(Column::GranteeType.eq(GranteeType::Group))
            .filter(Column::ExpiresAt.gt(Utc::now()).or(Column::ExpiresAt.is_null()))
            .all(&self.db)
            .await?;

        for perm in group_permissions {
            if let Some(group_id) = perm.grantee_id {
                if self.is_user_in_group(user_id, group_id).await? {
                    if self.has_permission(&perm.permissions, required_permission) {
                        return Ok(true);
                    }
                }
            }
        }

        // 检查公共权限
        let public_permissions = AclEntity::find()
            .filter(Column::ResourceType.eq(resource_type.clone()))
            .filter(Column::ResourceId.eq(resource_id))
            .filter(Column::GranteeType.eq(GranteeType::Public))
            .filter(Column::ExpiresAt.gt(Utc::now()).or(Column::ExpiresAt.is_null()))
            .all(&self.db)
            .await?;

        for perm in public_permissions {
            if self.has_permission(&perm.permissions, required_permission) {
                return Ok(true);
            }
        }

        Ok(false)
    }

    /// 获取用户的资源权限
    pub async fn get_user_permissions(
        &self,
        user_id: u64,
        resource_type: Option<ResourceType>,
    ) -> Result<Vec<AclModel>, AppError> {
        let mut query = AclEntity::find()
            .filter(Column::ExpiresAt.gt(Utc::now()).or(Column::ExpiresAt.is_null()));

        if let Some(rt) = resource_type {
            query = query.filter(Column::ResourceType.eq(rt));
        }

        // 用户的直接权限
        let direct_permissions = query.clone()
            .filter(Column::GranteeType.eq(GranteeType::User))
            .filter(Column::GranteeId.eq(user_id))
            .all(&self.db)
            .await?;

        // 用户所在组的权限
        let group_permissions = query
            .filter(Column::GranteeType.eq(GranteeType::Group))
            .all(&self.db)
            .await?;

        let mut user_group_permissions = Vec::new();
        for perm in group_permissions {
            if let Some(group_id) = perm.grantee_id {
                if self.is_user_in_group(user_id, group_id).await? {
                    user_group_permissions.push(perm);
                }
            }
        }

        // 合并权限
        let mut all_permissions = direct_permissions;
        all_permissions.extend(user_group_permissions);

        // 去重（如果同一个资源有多个权限，取权限最高的）
        // TODO: 实现权限合并逻辑

        Ok(all_permissions)
    }

    /// 更新权限
    pub async fn update_permission(
        &self,
        acl_id: u64,
        permissions: serde_json::Value,
        updated_by: u64,
        expires_at: Option<DateTimeUtc>,
    ) -> Result<AclModel, AppError> {
        let acl = AclEntity::find_by_id(acl_id)
            .one(&self.db)
            .await?
            .ok_or_else(|| AppError::NotFound("ACL not found".to_string()))?;

        // 检查更新者是否有权限
        self.check_grant_permission(&acl.resource_type, acl.resource_id, updated_by).await?;

        let mut acl: AclActiveModel = acl.into();
        acl.permissions = Set(permissions);
        acl.expires_at = Set(expires_at);
        acl.updated_at = Set(Utc::now());

        let acl = AclEntity::update(acl)
            .exec(&self.db)
            .await?;

        Ok(acl)
    }

    /// 清理过期权限
    pub async fn cleanup_expired_permissions(&self) -> Result<u32, AppError> {
        let result = AclEntity::delete_many()
            .filter(Column::ExpiresAt.lt(Utc::now()))
            .exec(&self.db)
            .await?;

        Ok(result.rows_affected as u32)
    }

    /// 检查用户是否有授予权限的权限
    async fn check_grant_permission(
        &self,
        resource_type: &ResourceType,
        resource_id: u64,
        user_id: u64,
    ) -> Result<(), AppError> {
        match resource_type {
            ResourceType::File => {
                // TODO: 检查文件的所有者（需要通过sqlx查询）
                Ok(())
            }
            ResourceType::Folder => {
                // 检查是否是文件夹的所有者
                use crate::models::file_folder::Entity as FolderEntity;
                let folder = FolderEntity::find_by_id(resource_id)
                    .one(&self.db)
                    .await?;
                if let Some(folder) = folder {
                    if folder.owner_id == user_id {
                        Ok(())
                    } else {
                        Err(AppError::Forbidden("Access denied".to_string()))
                    }
                } else {
                    Err(AppError::NotFound("Folder not found".to_string()))
                }
            }
            ResourceType::Tag | ResourceType::Category => {
                // 标签和分类的权限管理比较简单，暂时允许所有用户
                Ok(())
            }
        }
    }

    /// 检查用户是否是资源的所有者
    async fn is_resource_owner(
        &self,
        resource_type: &ResourceType,
        resource_id: u64,
        user_id: u64,
    ) -> Result<bool, AppError> {
        match resource_type {
            ResourceType::File => {
                // TODO: 实现文件所有者检查
                Ok(false)
            }
            ResourceType::Folder => {
                use crate::models::file_folder::Entity as FolderEntity;
                let folder = FolderEntity::find_by_id(resource_id)
                    .one(&self.db)
                    .await?;
                Ok(folder.map(|f| f.owner_id == user_id).unwrap_or(false))
            }
            ResourceType::Tag | ResourceType::Category => {
                // 标签和分类通常没有所有者概念
                Ok(false)
            }
        }
    }

    /// 检查用户是否在指定组中
    async fn is_user_in_group(&self, user_id: u64, group_id: u64) -> Result<bool, AppError> {
        use crate::models::user_group_member::Entity as MemberEntity;
        let count = MemberEntity::find()
            .filter(crate::models::user_group_member::Column::UserId.eq(user_id))
            .filter(crate::models::user_group_member::Column::GroupId.eq(group_id))
            .count(&self.db)
            .await?;
        Ok(count > 0)
    }

    /// 检查权限对象是否包含指定权限
    fn has_permission(&self, permissions: &serde_json::Value, required_permission: &str) -> bool {
        if let Some(perm_array) = permissions.as_array() {
            perm_array.iter().any(|p| {
                p.as_str().map(|s| s == required_permission).unwrap_or(false)
            })
        } else if let Some(perm_str) = permissions.as_str() {
            perm_str == required_permission
        } else {
            false
        }
    }
}

#[derive(Debug, Serialize, Deserialize)]
pub struct GrantPermissionRequest {
    pub resource_type: ResourceType,
    pub resource_id: u64,
    pub grantee_type: GranteeType,
    pub grantee_id: Option<u64>,
    pub permissions: serde_json::Value,
    pub expires_at: Option<DateTimeUtc>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct UpdatePermissionRequest {
    pub permissions: serde_json::Value,
    pub expires_at: Option<DateTimeUtc>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct PermissionCheckRequest {
    pub required_permission: String,
}
