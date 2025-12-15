use sea_orm::entity::prelude::*;
use sea_orm::{RelationTrait, RelationDef};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel, Serialize, Deserialize)]
#[sea_orm(table_name = "file_version")]
pub struct Model {
    #[sea_orm(primary_key)]
    pub id: u64,
    pub file_id: u64,
    pub version_number: u32,
    pub name: String,
    pub size: u64,
    pub hash_blake3: String,
    pub storage_path: String,
    pub change_reason: Option<String>,
    pub created_by: u64,
    pub created_at: DateTimeUtc,
}

#[derive(Copy, Clone, Debug, EnumIter)]
pub enum Relation {
    Creator,
}

impl sea_orm::RelationTrait for Relation {
    fn def(&self) -> sea_orm::RelationDef {
        match self {
            Self::Creator => Entity::belongs_to(super::user::Entity)
                .from(Column::CreatedBy)
                .to(super::user::Column::Id)
                .into(),
        }
    }
}

impl Related<super::user::Entity> for Entity {
    fn to() -> RelationDef {
        Relation::Creator.def()
    }
}

impl ActiveModelBehavior for ActiveModel {}
