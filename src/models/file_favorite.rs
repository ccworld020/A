use sea_orm::entity::prelude::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel, Serialize, Deserialize)]
#[sea_orm(table_name = "file_favorite")]
pub struct Model {
    #[sea_orm(primary_key)]
    pub id: u64,
    pub file_id: u64,
    pub user_id: u64,
    pub created_at: DateTimeUtc,
}

#[derive(Copy, Clone, Debug, EnumIter)]
pub enum Relation {}

impl RelationTrait for Relation {
    fn def(&self) -> RelationDef {
        panic!("file_favorite relations are not implemented due to mixed SQLx/SeaORM usage")
    }
}

impl ActiveModelBehavior for ActiveModel {}
