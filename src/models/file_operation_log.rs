use sea_orm::entity::prelude::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel, Serialize, Deserialize)]
#[sea_orm(table_name = "file_operation_log")]
pub struct Model {
    #[sea_orm(primary_key)]
    pub id: u64,
    pub file_id: Option<u64>,
    pub folder_id: Option<u64>,
    pub operation: Operation,
    pub operator_id: Option<u64>,
    pub target_user_id: Option<u64>,
    pub ip_address: Option<String>,
    pub user_agent: Option<String>,
    pub session_id: Option<String>,
    pub device_info: Option<Json>,
    pub details: Option<Json>,
    pub created_at: DateTimeUtc,
}

#[derive(Debug, Clone, PartialEq, Eq, EnumIter, DeriveActiveEnum, Serialize, Deserialize)]
#[sea_orm(rs_type = "String", db_type = "Enum", enum_name = "operation")]
#[allow(clippy::enum_variant_names)]
pub enum Operation {
    #[sea_orm(string_value = "upload")]
    Upload,
    #[sea_orm(string_value = "delete")]
    Delete,
    #[sea_orm(string_value = "modify")]
    Modify,
    #[sea_orm(string_value = "favorite")]
    Favorite,
    #[sea_orm(string_value = "share")]
    Share,
    #[sea_orm(string_value = "move")]
    Move,
    #[sea_orm(string_value = "download")]
    Download,
    #[sea_orm(string_value = "view")]
    View,
    #[sea_orm(string_value = "restore")]
    Restore,
    #[sea_orm(string_value = "permanent_delete")]
    PermanentDelete,
    #[sea_orm(string_value = "rename")]
    Rename,
    #[sea_orm(string_value = "copy")]
    Copy,
    #[sea_orm(string_value = "create_folder")]
    CreateFolder,
    #[sea_orm(string_value = "delete_folder")]
    DeleteFolder,
    #[sea_orm(string_value = "share_folder")]
    ShareFolder,
    #[sea_orm(string_value = "unshare")]
    Unshare,
    #[sea_orm(string_value = "grant_permission")]
    GrantPermission,
    #[sea_orm(string_value = "revoke_permission")]
    RevokePermission,
    #[sea_orm(string_value = "login")]
    Login,
    #[sea_orm(string_value = "logout")]
    Logout,
    #[sea_orm(string_value = "password_change")]
    PasswordChange,
    #[sea_orm(string_value = "profile_update")]
    ProfileUpdate,
    #[sea_orm(string_value = "bulk_operation")]
    BulkOperation,
    #[sea_orm(string_value = "delete_to_recycle_bin")]
    DeleteToRecycleBin,
    #[sea_orm(string_value = "permanent_delete_from_recycle_bin")]
    PermanentDeleteFromRecycleBin,
    #[sea_orm(string_value = "global_file_deletion")]
    GlobalFileDeletion,
}

#[derive(Copy, Clone, Debug, EnumIter)]
pub enum Relation {
    File,
    Folder,
    Operator,
    TargetUser,
}

// Note: file_operation_log uses SeaORM but file model uses SQLx, so we skip full RelationTrait implementation
impl sea_orm::RelationTrait for Relation {
    fn def(&self) -> sea_orm::RelationDef {
        panic!("file_operation_log relations are not fully implemented due to mixed SQLx/SeaORM usage")
    }
}

impl ActiveModelBehavior for ActiveModel {}
