use sea_orm::entity::prelude::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel, Serialize, Deserialize)]
#[sea_orm(table_name = "file_acl")]
pub struct Model {
    #[sea_orm(primary_key)]
    pub id: u64,
    pub resource_type: ResourceType,
    pub resource_id: u64,
    pub grantee_type: GranteeType,
    pub grantee_id: Option<u64>,
    pub permissions: Json,
    pub granted_by: u64,
    pub expires_at: Option<DateTimeUtc>,
    pub created_at: DateTimeUtc,
    pub updated_at: DateTimeUtc,
}

#[derive(Debug, Clone, PartialEq, Eq, EnumIter, DeriveActiveEnum, Serialize, Deserialize)]
#[sea_orm(rs_type = "String", db_type = "Enum", enum_name = "resource_type")]
pub enum ResourceType {
    #[sea_orm(string_value = "file")]
    File,
    #[sea_orm(string_value = "folder")]
    Folder,
    #[sea_orm(string_value = "tag")]
    Tag,
    #[sea_orm(string_value = "category")]
    Category,
}

#[derive(Debug, Clone, PartialEq, Eq, EnumIter, DeriveActiveEnum, Serialize, Deserialize)]
#[sea_orm(rs_type = "String", db_type = "Enum", enum_name = "grantee_type")]
pub enum GranteeType {
    #[sea_orm(string_value = "user")]
    User,
    #[sea_orm(string_value = "group")]
    Group,
    #[sea_orm(string_value = "public")]
    Public,
}

#[derive(Copy, Clone, Debug, EnumIter)]
pub enum Relation {
    Granter,
}

impl sea_orm::RelationTrait for Relation {
    fn def(&self) -> sea_orm::RelationDef {
        match self {
            Self::Granter => Entity::belongs_to(super::user::Entity)
                .from(Column::GrantedBy)
                .to(super::user::Column::Id)
                .into(),
        }
    }
}

impl Related<super::user::Entity> for Entity {
    fn to() -> RelationDef {
        Relation::Granter.def()
    }
}

impl ActiveModelBehavior for ActiveModel {}
