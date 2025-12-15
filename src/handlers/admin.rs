use actix_web::{HttpRequest, HttpResponse, web};
use sea_orm::{
    ColumnTrait, EntityTrait, PaginatorTrait, QueryFilter, QueryOrder, QuerySelect, Set,
};
use validator::Validate;

use crate::{
    dto::{
        response::{ApiResponse, PageResponse},
        user::{AdminUpdateUserRequest, PageQuery, UserFilter, UserResponse},
    },
    error::{AppError, Result},
    models::user::{ActiveModel, Entity as UserEntity, Status},
    state::AppState,
};

pub async fn list_users(
    state: web::Data<AppState>,
    _req: HttpRequest,
    page_query: web::Query<PageQuery>,
    filter: web::Query<UserFilter>,
) -> Result<HttpResponse> {
    // 参数 _req 保留用于未来扩展（如记录操作日志）
    page_query
        .validate()
        .map_err(|e| AppError::Validation(e.to_string()))?;

    let mut query = UserEntity::find();

    // Apply filters
    if let Some(ref username) = filter.username {
        query = query.filter(crate::models::user::Column::Username.contains(username));
    }

    if let Some(ref email) = filter.email {
        query = query.filter(crate::models::user::Column::Email.contains(email));
    }

    if let Some(ref phone) = filter.phone {
        query = query.filter(crate::models::user::Column::Phone.contains(phone));
    }

    if let Some(ref role) = filter.role {
        query = query.filter(crate::models::user::Column::Role.eq(role.clone()));
    }

    if let Some(ref status) = filter.status {
        query = query.filter(crate::models::user::Column::Status.eq(status.clone()));
    }

    // Order by created_at desc (using index)
    query = query.order_by_desc(crate::models::user::Column::CreatedAt);

    // Get total count
    let total = query.clone().count(&state.db).await?;

    // Apply pagination
    let page = page_query.page.max(1);
    let page_size = page_query.page_size.clamp(1, 1000);
    let offset = (page - 1) * page_size;

    let users = query.offset(offset).limit(page_size).all(&state.db).await?;

    let items: Vec<UserResponse> = users
        .into_iter()
        .map(|u| UserResponse {
            id: u.id,
            username: u.username,
            email: u.email,
            phone: u.phone,
            nick_name: u.nick_name,
            avatar: u.avatar,
            role: u.role.to_string(),
            status: u.status.to_string(),
            email_verified: u.email_verified,
            phone_verified: u.phone_verified,
            login_attempts: u.login_attempts,
            locked_until: u.locked_until,
            last_login: u.last_login,
            last_login_ip: u.last_login_ip,
            password_changed_at: u.password_changed_at,
            two_factor_enabled: u.two_factor_enabled,
            preferences: u.preferences,
            storage_quota: u.storage_quota,
            storage_used: u.storage_used,
            created_at: u.created_at,
            updated_at: u.updated_at,
            extra_info: u.extra_info,
        })
        .collect();

    let response = PageResponse::new(items, total, page, page_size);

    Ok(HttpResponse::Ok().json(ApiResponse::success(response)))
}

pub async fn get_user(
    state: web::Data<AppState>,
    _req: HttpRequest,
    path: web::Path<u64>,
) -> Result<HttpResponse> {
    let id = path.into_inner();
    let user = UserEntity::find_by_id(id)
        .one(&state.db)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("User with id {id} not found")))?;

    let response = UserResponse {
        id: user.id,
        username: user.username,
        email: user.email,
        phone: user.phone,
        nick_name: user.nick_name,
        avatar: user.avatar,
        role: user.role.to_string(),
        status: user.status.to_string(),
        email_verified: user.email_verified,
        phone_verified: user.phone_verified,
        login_attempts: user.login_attempts,
        locked_until: user.locked_until,
        last_login: user.last_login,
        last_login_ip: user.last_login_ip,
        password_changed_at: user.password_changed_at,
        two_factor_enabled: user.two_factor_enabled,
        preferences: user.preferences,
        storage_quota: user.storage_quota,
        storage_used: user.storage_used,
        created_at: user.created_at,
        updated_at: user.updated_at,
        extra_info: user.extra_info,
    };

    Ok(HttpResponse::Ok().json(ApiResponse::success(response)))
}

pub async fn update_user(
    state: web::Data<AppState>,
    _req: HttpRequest,
    path: web::Path<u64>,
    body: web::Json<AdminUpdateUserRequest>,
) -> Result<HttpResponse> {
    let id = path.into_inner();
    body.validate()
        .map_err(|e| AppError::Validation(e.to_string()))?;

    let user = UserEntity::find_by_id(id)
        .one(&state.db)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("User with id {id} not found")))?;

    let mut user_active: ActiveModel = user.into();

    if let Some(email) = body.email.clone() {
        // Check if email is already taken by another user
        let existing = UserEntity::find()
            .filter(crate::models::user::Column::Email.eq(&email))
            .filter(crate::models::user::Column::Id.ne(id))
            .one(&state.db)
            .await?;

        if existing.is_some() {
            return Err(AppError::Validation("Email already exists".to_string()));
        }

        user_active.email = Set(Some(email));
    }

    if let Some(phone) = body.phone.clone() {
        // Check if phone is already taken by another user
        let existing = UserEntity::find()
            .filter(crate::models::user::Column::Phone.eq(&phone))
            .filter(crate::models::user::Column::Id.ne(id))
            .one(&state.db)
            .await?;

        if existing.is_some() {
            return Err(AppError::Validation("Phone already exists".to_string()));
        }

        user_active.phone = Set(Some(phone));
    }

    if let Some(nick_name) = body.nick_name.clone() {
        user_active.nick_name = Set(Some(nick_name));
    }

    if let Some(avatar) = body.avatar.clone() {
        user_active.avatar = Set(Some(avatar));
    }

    if let Some(role) = body.role.clone() {
        user_active.role = Set(role);
    }

    if let Some(status) = body.status.clone() {
        user_active.status = Set(status);
    }

    if let Some(extra_info) = body.extra_info.clone() {
        user_active.extra_info = Set(Some(extra_info));
    }

    UserEntity::update(user_active).exec(&state.db).await?;

    // Fetch updated user
    let updated_user = UserEntity::find_by_id(id)
        .one(&state.db)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("User with id {id} not found")))?;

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

pub async fn delete_user(
    state: web::Data<AppState>,
    _req: HttpRequest,
    path: web::Path<u64>,
) -> Result<HttpResponse> {
    let id = path.into_inner();
    let user = UserEntity::find_by_id(id)
        .one(&state.db)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("User with id {id} not found")))?;

    // Soft delete by setting status to banned
    let mut user_active: ActiveModel = user.into();
    user_active.status = Set(Status::Banned);
    UserEntity::update(user_active).exec(&state.db).await?;

    Ok(HttpResponse::Ok().json(ApiResponse::success(())))
}
