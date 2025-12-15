use actix_web::{HttpRequest, HttpResponse, web};
use sea_orm::{EntityTrait, Set};
use validator::Validate;

use crate::{
    dto::{
        auth::ChangePasswordRequest,
        response::ApiResponse,
        user::{UpdateMeRequest, UserResponse},
    },
    error::{AppError, Result},
    middleware::auth::get_authenticated_user,
    models::user::{ActiveModel, Entity as UserEntity},
    state::AppState,
    utils::{hash_password, verify_password},
};

pub async fn get_me(req: HttpRequest) -> Result<HttpResponse> {
    let user = get_authenticated_user(&req)?;
    let response = UserResponse {
        id: user.0.id,
        username: user.0.username.clone(),
        email: user.0.email.clone(),
        phone: user.0.phone.clone(),
        nick_name: user.0.nick_name.clone(),
        avatar: user.0.avatar.clone(),
        role: user.0.role.to_string(),
        status: user.0.status.to_string(),
        email_verified: user.0.email_verified,
        phone_verified: user.0.phone_verified,
        login_attempts: user.0.login_attempts,
        locked_until: user.0.locked_until,
        last_login: user.0.last_login,
        last_login_ip: user.0.last_login_ip.clone(),
        password_changed_at: user.0.password_changed_at,
        two_factor_enabled: user.0.two_factor_enabled,
        preferences: user.0.preferences.clone(),
        storage_quota: user.0.storage_quota,
        storage_used: user.0.storage_used,
        created_at: user.0.created_at,
        updated_at: user.0.updated_at,
        extra_info: user.0.extra_info.clone(),
    };

    Ok(HttpResponse::Ok().json(ApiResponse::success(response)))
}

pub async fn update_me(
    state: web::Data<AppState>,
    req: HttpRequest,
    body: web::Json<UpdateMeRequest>,
) -> Result<HttpResponse> {
    let user = get_authenticated_user(&req)?.clone();
    body.validate()
        .map_err(|e| AppError::Validation(e.to_string()))?;

    let user_id = user.0.id;
    let mut user_active: ActiveModel = user.0.into();

    if let Some(nick_name) = body.nick_name.clone() {
        user_active.nick_name = Set(Some(nick_name));
    }

    if let Some(avatar) = body.avatar.clone() {
        user_active.avatar = Set(Some(avatar));
    }

    if let Some(extra_info) = body.extra_info.clone() {
        user_active.extra_info = Set(Some(extra_info));
    }

    UserEntity::update(user_active).exec(&state.db).await?;

    // Fetch updated user
    let updated_user = UserEntity::find_by_id(user_id)
        .one(&state.db)
        .await?
        .ok_or_else(|| AppError::NotFound("User not found".to_string()))?;

    let response = UserResponse {
        id: updated_user.id,
        username: updated_user.username,
        email: updated_user.email,
        phone: updated_user.phone,
        nick_name: updated_user.nick_name,
        avatar: updated_user.avatar,
        role: updated_user.role.to_string(),
        status: updated_user.status.to_string(),
        email_verified: updated_user.email_verified,
        phone_verified: updated_user.phone_verified,
        login_attempts: updated_user.login_attempts,
        locked_until: updated_user.locked_until,
        last_login: updated_user.last_login,
        last_login_ip: updated_user.last_login_ip,
        password_changed_at: updated_user.password_changed_at,
        two_factor_enabled: updated_user.two_factor_enabled,
        preferences: updated_user.preferences,
        storage_quota: updated_user.storage_quota,
        storage_used: updated_user.storage_used,
        created_at: updated_user.created_at,
        updated_at: updated_user.updated_at,
        extra_info: updated_user.extra_info,
    };

    Ok(HttpResponse::Ok().json(ApiResponse::success(response)))
}

pub async fn change_password(
    state: web::Data<AppState>,
    req: HttpRequest,
    body: web::Json<ChangePasswordRequest>,
) -> Result<HttpResponse> {
    let user = get_authenticated_user(&req)?.clone();

    body.validate()
        .map_err(|e| AppError::Validation(e.to_string()))?;

    // Verify old password
    if !verify_password(&body.old_password, &user.0.password_hash)
        .map_err(|_| AppError::Password("Failed to verify password".to_string()))?
    {
        return Err(AppError::Password("Invalid old password".to_string()));
    }

    // Hash new password
    let new_password_hash = hash_password(&body.new_password)
        .map_err(|e| AppError::Password(format!("Failed to hash password: {e}")))?;

    // Update password
    let mut user_active: ActiveModel = user.0.into();
    user_active.password_hash = Set(new_password_hash);
    UserEntity::update(user_active).exec(&state.db).await?;

    Ok(HttpResponse::Ok().json(ApiResponse::success(())))
}
