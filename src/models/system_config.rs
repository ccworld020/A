use sea_orm::entity::prelude::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel, Serialize, Deserialize)]
#[sea_orm(table_name = "system_config")]
#[allow(dead_code)]
pub struct Model {
    #[sea_orm(primary_key)]
    pub id: u64,
    pub config_key: String,
    pub config_value: Json,
    pub description: Option<String>,
    pub config_type: ConfigType,
    pub is_public: bool,
    pub updated_by: Option<u64>,
    pub created_at: DateTimeUtc,
    pub updated_at: DateTimeUtc,
}

#[derive(Debug, Clone, PartialEq, Eq, EnumIter, DeriveActiveEnum, Serialize, Deserialize)]
#[sea_orm(rs_type = "String", db_type = "Enum", enum_name = "config_type")]
#[allow(dead_code)]
pub enum ConfigType {
    #[sea_orm(string_value = "system")]
    System,
    #[sea_orm(string_value = "user_default")]
    UserDefault,
    #[sea_orm(string_value = "group_default")]
    GroupDefault,
    #[sea_orm(string_value = "feature_flag")]
    FeatureFlag,
}

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
#[allow(dead_code)]
pub enum Relation {
    #[sea_orm(
        belongs_to = "super::user::Entity",
        from = "Column::UpdatedBy",
        to = "super::user::Column::Id"
    )]
    Updater,
}

impl Related<super::user::Entity> for Entity {
    fn to() -> RelationDef {
        Relation::Updater.def()
    }
}

impl ActiveModelBehavior for ActiveModel {}
