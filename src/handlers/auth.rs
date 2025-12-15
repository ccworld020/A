use actix_web::{HttpResponse, web};
use chrono::Utc;
use sea_orm::{ColumnTrait, EntityTrait, QueryFilter};
use validator::Validate;

use crate::{
    dto::{
        auth::{AuthResponse, LoginRequest, RefreshTokenRequest, RegisterRequest},
        response::ApiResponse,
    },
    error::{AppError, Result},
    models::user::{ActiveModel, Entity as UserEntity, Status},
    state::AppState,
    utils::{hash_password, verify_password},
};

/// Check if a username already exists in the database
async fn check_username_exists(
    db: &sea_orm::DatabaseConnection,
    username: &str,
) -> crate::error::Result<bool> {
    let exists = UserEntity::find()
        .filter(crate::models::user::Column::Username.eq(username))
        .one(db)
        .await?
        .is_some();
    Ok(exists)
}

/// Check if an email already exists in the database
async fn check_email_exists(
    db: &sea_orm::DatabaseConnection,
    email: &str,
) -> crate::error::Result<bool> {
    let exists = UserEntity::find()
        .filter(crate::models::user::Column::Email.eq(email))
        .one(db)
        .await?
        .is_some();
    Ok(exists)
}

/// Check if a phone number already exists in the database
async fn check_phone_exists(
    db: &sea_orm::DatabaseConnection,
    phone: &str,
) -> crate::error::Result<bool> {
    let exists = UserEntity::find()
        .filter(crate::models::user::Column::Phone.eq(phone))
        .one(db)
        .await?
        .is_some();
    Ok(exists)
}

pub async fn register(
    state: web::Data<AppState>,
    req: web::Json<RegisterRequest>,
) -> Result<HttpResponse> {
    req.validate()
        .map_err(|e| AppError::Validation(e.to_string()))?;

    // Check if username already exists
    if check_username_exists(&state.db, &req.username).await? {
        // Prevent username enumeration - return generic error
        return Err(AppError::Auth("Registration failed".to_string()));
    }

    // Check email if provided
    if let Some(ref email) = req.email
        && check_email_exists(&state.db, email).await? {
            return Err(AppError::Auth("Registration failed".to_string()));
        }

    // Check phone if provided
    if let Some(ref phone) = req.phone
        && check_phone_exists(&state.db, phone).await? {
            return Err(AppError::Auth("Registration failed".to_string()));
        }

    let password_hash = hash_password(&req.password)
        .map_err(|e| AppError::Password(format!("Failed to hash password: {}", e)))?;

    let user = ActiveModel {
        username: sea_orm::Set(req.username.clone()),
        email: sea_orm::Set(req.email.clone()),
        phone: sea_orm::Set(req.phone.clone()),
        password_hash: sea_orm::Set(password_hash),
        nick_name: sea_orm::Set(req.nick_name.clone()),
        avatar: sea_orm::Set(None),
        role: sea_orm::Set(crate::models::user::Role::User),
        status: sea_orm::Set(Status::Active),
        last_login: sea_orm::Set(None),
        created_at: sea_orm::Set(Utc::now()),
        updated_at: sea_orm::Set(Utc::now()),
        extra_info: sea_orm::Set(None),
        ..Default::default()
    };

    let user = UserEntity::insert(user)
        .exec_with_returning(&state.db)
        .await?;

    Ok(HttpResponse::Ok().json(ApiResponse::success(user)))
}

pub async fn login(
    state: web::Data<AppState>,
    req: web::Json<LoginRequest>,
) -> Result<HttpResponse> {
    req.validate()
        .map_err(|e| AppError::Validation(e.to_string()))?;

    // Find user by username or email
    let user = UserEntity::find()
        .filter(
            crate::models::user::Column::Username
                .eq(&req.username_or_email)
                .or(crate::models::user::Column::Email.eq(&req.username_or_email)),
        )
        .one(&state.db)
        .await?;

    // Prevent username enumeration - always return same error message
    let user = user.ok_or_else(|| AppError::Auth("Invalid credentials".to_string()))?;

    // Verify password
    let is_password_valid = verify_password(&req.password, &user.password_hash)
        .map_err(|_| AppError::Auth("Invalid credentials".to_string()))?;

    if !is_password_valid {
        return Err(AppError::Auth("Invalid credentials".to_string()));
    }

    // Check if user is active
    if user.status != Status::Active {
        return Err(AppError::Auth("Invalid credentials".to_string()));
    }

    // Update last_login
    let mut user_active: ActiveModel = user.clone().into();
    user_active.last_login = sea_orm::Set(Some(Utc::now()));
    UserEntity::update(user_active).exec(&state.db).await?;

    // Generate tokens
    let access_token = state
        .jwt_service
        .generate_access_token(user.id, user.username.clone(), user.role.to_string())
        .map_err(AppError::Jwt)?;

    let refresh_token = state
        .jwt_service
        .generate_refresh_token(user.id, user.username.clone(), user.role.to_string())
        .map_err(AppError::Jwt)?;

    let response = AuthResponse {
        access_token,
        refresh_token,
        token_type: "Bearer".to_string(),
        expires_in: state.config.jwt_access_exp(),
    };

    Ok(HttpResponse::Ok().json(ApiResponse::success(response)))
}

pub async fn refresh(
    state: web::Data<AppState>,
    req: web::Json<RefreshTokenRequest>,
) -> Result<HttpResponse> {
    req.validate()
        .map_err(|e| AppError::Validation(e.to_string()))?;

    let claims = state
        .jwt_service
        .verify_refresh_token(&req.refresh_token)
        .map_err(|_| AppError::Auth("Invalid refresh token".to_string()))?;

    let user = UserEntity::find_by_id(claims.sub)
        .filter(crate::models::user::Column::Status.eq(Status::Active))
        .one(&state.db)
        .await?
        .ok_or_else(|| AppError::Auth("User not found or inactive".to_string()))?;

    let access_token = state
        .jwt_service
        .generate_access_token(user.id, user.username.clone(), user.role.to_string())
        .map_err(AppError::Jwt)?;

    let refresh_token = state
        .jwt_service
        .generate_refresh_token(user.id, user.username.clone(), user.role.to_string())
        .map_err(AppError::Jwt)?;

    let response = AuthResponse {
        access_token,
        refresh_token,
        token_type: "Bearer".to_string(),
        expires_in: state.config.jwt_access_exp(),
    };

    Ok(HttpResponse::Ok().json(ApiResponse::success(response)))
}

pub async fn logout() -> Result<HttpResponse> {
    // In a production system, you might want to blacklist the token
    // For now, we just return success
    Ok(HttpResponse::Ok().json(ApiResponse::success(())))
}
