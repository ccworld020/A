use sea_orm::entity::prelude::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel, Serialize, Deserialize)]
#[sea_orm(table_name = "file_user")]
pub struct Model {
    #[sea_orm(primary_key)]
    pub id: u64,
    pub file_id: u64,
    pub user_id: u64,
    pub user_role: UserRole,
    pub added_by: Option<u64>,
    pub added_at: DateTimeUtc,
    pub is_deleted: i8, // 0=正常, 1=回收站, 2=永久删除
    pub deleted_at: Option<DateTimeUtc>,
    pub deleted_reason: Option<String>,
    pub permanently_deleted_at: Option<DateTimeUtc>,
    pub permissions: Option<Json>,
}

#[derive(Debug, Clone, PartialEq, Eq, EnumIter, DeriveActiveEnum, Serialize, Deserialize)]
#[sea_orm(rs_type = "String", db_type = "Enum", enum_name = "user_role")]
pub enum UserRole {
    #[sea_orm(string_value = "owner")]
    Owner,
    #[sea_orm(string_value = "uploader")]
    Uploader,
    #[sea_orm(string_value = "editor")]
    Editor,
    #[sea_orm(string_value = "viewer")]
    Viewer,
}

#[derive(Copy, Clone, Debug, EnumIter)]
pub enum Relation {}

impl RelationTrait for Relation {
    fn def(&self) -> RelationDef {
        panic!("file_user relations are not implemented due to mixed SQLx/SeaORM usage")
    }
}

// 暂时移除Related实现，因为file模型使用sqlx而不是sea-orm
// impl Related<super::file::Entity> for Entity {
//     fn to() -> RelationDef {
//         Relation::File.def()
//     }
// }

// impl Related<super::user::Entity> for Entity {
//     fn to() -> RelationDef {
//         Relation::User.def()
//     }
// }

impl ActiveModelBehavior for ActiveModel {}
