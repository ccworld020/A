use sea_orm::entity::prelude::*;
use sea_orm::{RelationTrait, RelationDef};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel, Serialize, Deserialize)]
#[sea_orm(table_name = "file_recycle_bin")]
#[allow(dead_code)]
pub struct Model {
    #[sea_orm(primary_key)]
    pub id: u64,
    pub file_id: u64,
    pub owner_id: u64,
    pub original_path: String,
    pub file_name: String,
    pub file_size: u64,
    pub deleted_reason: Option<String>,
    pub auto_delete_at: Option<DateTimeUtc>,
    pub restore_token: Option<String>,
    pub created_at: DateTimeUtc,
}

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
#[allow(dead_code)]
pub enum Relation {
    // 暂时移除与 file 实体的关系，因为 file 使用 sqlx 而非 SeaORM
    // File,
    #[sea_orm(
        belongs_to = "super::user::Entity",
        from = "Column::OwnerId",
        to = "super::user::Column::Id"
    )]
    Owner,
}

impl Related<super::user::Entity> for Entity {
    fn to() -> RelationDef {
        Relation::Owner.def()
    }
}

impl ActiveModelBehavior for ActiveModel {}
