use sea_orm::entity::prelude::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, DeriveEntityModel, Serialize, Deserialize)]
#[sea_orm(table_name = "user_login_log")]
#[allow(dead_code)]
pub struct Model {
    #[sea_orm(primary_key)]
    pub id: u64,
    pub user_id: u64,
    pub login_type: LoginType,
    pub login_result: LoginResult,
    pub ip_address: Option<String>,
    pub user_agent: Option<String>,
    pub device_info: Option<Json>,
    pub location: Option<Json>,
    pub failure_reason: Option<String>,
    pub session_id: Option<String>,
    pub created_at: DateTimeUtc,
}

#[derive(Debug, Clone, PartialEq, Eq, EnumIter, DeriveActiveEnum, Serialize, Deserialize)]
#[sea_orm(rs_type = "String", db_type = "Enum", enum_name = "login_type")]
#[allow(dead_code)]
pub enum LoginType {
    #[sea_orm(string_value = "password")]
    Password,
    #[sea_orm(string_value = "two_factor")]
    TwoFactor,
    #[sea_orm(string_value = "remember_me")]
    RememberMe,
    #[sea_orm(string_value = "api_token")]
    ApiToken,
    #[sea_orm(string_value = "oauth")]
    Oauth,
}

#[derive(Debug, Clone, PartialEq, Eq, EnumIter, DeriveActiveEnum, Serialize, Deserialize)]
#[sea_orm(rs_type = "String", db_type = "Enum", enum_name = "login_result")]
#[allow(dead_code)]
pub enum LoginResult {
    #[sea_orm(string_value = "success")]
    Success,
    #[sea_orm(string_value = "failed")]
    Failed,
    #[sea_orm(string_value = "blocked")]
    Blocked,
    #[sea_orm(string_value = "expired")]
    Expired,
}

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
#[allow(dead_code)]
pub enum Relation {
    #[sea_orm(
        belongs_to = "super::user::Entity",
        from = "Column::UserId",
        to = "super::user::Column::Id"
    )]
    User,
}

impl Related<super::user::Entity> for Entity {
    fn to() -> RelationDef {
        Relation::User.def()
    }
}

impl ActiveModelBehavior for ActiveModel {}
