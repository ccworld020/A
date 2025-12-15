use actix_web::{web, HttpRequest, HttpResponse, Result};
use serde_json::json;

use crate::models::file_acl::{ResourceType, GranteeType};
use crate::services::acl_service::{AclService, GrantPermissionRequest, UpdatePermissionRequest, PermissionCheckRequest};
use crate::dto::response::ApiResponse;
use crate::middleware::auth::get_authenticated_user;

/// 授予权限
/// POST /api/v1/acl/grant
pub async fn grant_permission(
    req: web::Json<GrantPermissionRequest>,
    state: web::Data<crate::AppState>,
    http_req: HttpRequest,
) -> Result<HttpResponse> {
    let user = get_authenticated_user(&http_req)?.0;
    let acl_service = AclService::new(state.db.clone());

    let acl = acl_service
        .grant_permission(
            req.resource_type.clone(),
            req.resource_id,
            req.grantee_type.clone(),
            req.grantee_id,
            req.permissions.clone(),
            user.id,
            req.expires_at,
        )
        .await?;

    // 记录操作日志
    let audit_service = crate::services::audit_service::AuditService::new(state.db.clone());
    let client_ip = http_req.peer_addr().map(|addr| addr.ip());
    let (file_id, folder_id) = match req.resource_type {
        ResourceType::File => (Some(req.resource_id), None),
        ResourceType::Folder => (None, Some(req.resource_id)),
        ResourceType::Tag => (Some(req.resource_id), None), // 标签可以关联到文件
        ResourceType::Category => (Some(req.resource_id), None), // 分类可以关联到文件
    };

    audit_service
        .log_operation(
            crate::models::file_operation_log::Operation::GrantPermission,
            file_id,
            folder_id,
            Some(user.id),
            req.grantee_id,
            client_ip,
            http_req
                .headers()
                .get("User-Agent")
                .and_then(|h| h.to_str().ok())
                .map(|s| s.to_string()),
            None,
            None,
            Some(json!({
                "resource_type": format!("{:?}", req.resource_type),
                "resource_id": req.resource_id,
                "grantee_type": format!("{:?}", req.grantee_type),
                "grantee_id": req.grantee_id,
                "permissions": req.permissions
            })),
        )
        .await
        .ok();

    Ok(HttpResponse::Created().json(ApiResponse::success(acl)))
}

/// 撤销权限
/// DELETE /api/v1/acl/revoke/{resource_type}/{resource_id}/{grantee_type}/{grantee_id}
pub async fn revoke_permission(
    path: web::Path<(String, u64, String, Option<u64>)>,
    state: web::Data<crate::AppState>,
    http_req: HttpRequest,
) -> Result<HttpResponse> {
    let user = get_authenticated_user(&http_req)?.0;
    let (resource_type_str, resource_id, grantee_type_str, grantee_id) = path.into_inner();

    let resource_type = match resource_type_str.as_str() {
        "file" => ResourceType::File,
        "folder" => ResourceType::Folder,
        "tag" => ResourceType::Tag,
        "category" => ResourceType::Category,
        _ => return Err(actix_web::error::ErrorBadRequest("Invalid resource type")),
    };

    let grantee_type = match grantee_type_str.as_str() {
        "user" => GranteeType::User,
        "group" => GranteeType::Group,
        "public" => GranteeType::Public,
        _ => return Err(actix_web::error::ErrorBadRequest("Invalid grantee type")),
    };

    let acl_service = AclService::new(state.db.clone());

    acl_service
        .revoke_permission(resource_type.clone(), resource_id, grantee_type.clone(), grantee_id, user.id)
        .await?;

    // 记录操作日志
    let audit_service = crate::services::audit_service::AuditService::new(state.db.clone());
    let client_ip = http_req.peer_addr().map(|addr| addr.ip());
    audit_service
        .log_operation(
            crate::models::file_operation_log::Operation::RevokePermission,
            Some(resource_id), // 根据resource_type调整
            None,
            Some(user.id),
            grantee_id,
            client_ip,
            http_req
                .headers()
                .get("User-Agent")
                .and_then(|h| h.to_str().ok())
                .map(|s| s.to_string()),
            None,
            None,
            Some(json!({
                "resource_type": resource_type,
                "resource_id": resource_id,
                "grantee_type": grantee_type,
                "grantee_id": grantee_id
            })),
        )
        .await
        .ok();

    Ok(HttpResponse::Ok().json(ApiResponse::success(())))
}

/// 获取资源的权限列表
/// GET /api/v1/acl/{resource_type}/{resource_id}
pub async fn get_resource_permissions(
    path: web::Path<(String, u64)>,
    state: web::Data<crate::AppState>,
    http_req: HttpRequest,
) -> Result<HttpResponse> {
    let user = get_authenticated_user(&http_req)?.0;
    let (resource_type_str, resource_id) = path.into_inner();

    let resource_type = match resource_type_str.as_str() {
        "file" => ResourceType::File,
        "folder" => ResourceType::Folder,
        "tag" => ResourceType::Tag,
        "category" => ResourceType::Category,
        _ => return Err(actix_web::error::ErrorBadRequest("Invalid resource type")),
    };

    let acl_service = AclService::new(state.db.clone());

    let permissions = acl_service
        .get_resource_permissions(resource_type, resource_id, user.id)
        .await?;

    Ok(HttpResponse::Ok().json(ApiResponse::success(permissions)))
}

/// 检查用户权限
/// POST /api/v1/acl/check/{resource_type}/{resource_id}
pub async fn check_user_permission(
    path: web::Path<(String, u64)>,
    req: web::Json<PermissionCheckRequest>,
    state: web::Data<crate::AppState>,
    http_req: HttpRequest,
) -> Result<HttpResponse> {
    let user = get_authenticated_user(&http_req)?.0;
    let (resource_type_str, resource_id) = path.into_inner();

    let resource_type = match resource_type_str.as_str() {
        "file" => ResourceType::File,
        "folder" => ResourceType::Folder,
        "tag" => ResourceType::Tag,
        "category" => ResourceType::Category,
        _ => return Err(actix_web::error::ErrorBadRequest("Invalid resource type")),
    };

    let acl_service = AclService::new(state.db.clone());

    let has_permission = acl_service
        .check_user_permission(resource_type, resource_id, user.id, &req.required_permission)
        .await?;

    Ok(HttpResponse::Ok().json(ApiResponse::success(json!({
        "has_permission": has_permission
    }))))
}

/// 获取用户的权限列表
/// GET /api/v1/acl/user
pub async fn get_user_permissions(
    query: web::Query<std::collections::HashMap<String, String>>,
    state: web::Data<crate::AppState>,
    http_req: HttpRequest,
) -> Result<HttpResponse> {
    let user = get_authenticated_user(&http_req)?.0;
    let acl_service = AclService::new(state.db.clone());

    let resource_type = query
        .get("resource_type")
        .and_then(|s| match s.as_str() {
            "file" => Some(ResourceType::File),
            "folder" => Some(ResourceType::Folder),
            "tag" => Some(ResourceType::Tag),
            "category" => Some(ResourceType::Category),
            _ => None,
        });

    let permissions = acl_service
        .get_user_permissions(user.id, resource_type)
        .await?;

    Ok(HttpResponse::Ok().json(ApiResponse::success(permissions)))
}

/// 更新权限
/// PUT /api/v1/acl/{acl_id}
pub async fn update_permission(
    path: web::Path<u64>,
    req: web::Json<UpdatePermissionRequest>,
    state: web::Data<crate::AppState>,
    http_req: HttpRequest,
) -> Result<HttpResponse> {
    let user = get_authenticated_user(&http_req)?.0;
    let acl_id = path.into_inner();
    let acl_service = AclService::new(state.db.clone());

    let acl = acl_service
        .update_permission(acl_id, req.permissions.clone(), user.id, req.expires_at)
        .await?;

    // 记录操作日志
    let audit_service = crate::services::audit_service::AuditService::new(state.db.clone());
    let client_ip = http_req.peer_addr().map(|addr| addr.ip());
    audit_service
        .log_operation(
            crate::models::file_operation_log::Operation::Modify,
            Some(acl.resource_id), // 根据resource_type调整
            None,
            Some(user.id),
            acl.grantee_id,
            client_ip,
            http_req
                .headers()
                .get("User-Agent")
                .and_then(|h| h.to_str().ok())
                .map(|s| s.to_string()),
            None,
            None,
            Some(json!({
                "acl_id": acl_id,
                "permissions": req.permissions
            })),
        )
        .await
        .ok();

    Ok(HttpResponse::Ok().json(ApiResponse::success(acl)))
}

/// 清理过期权限
/// POST /api/v1/acl/cleanup
pub async fn cleanup_expired_permissions(
    state: web::Data<crate::AppState>,
    http_req: HttpRequest,
) -> Result<HttpResponse> {
    let user = get_authenticated_user(&http_req)?.0;
    // TODO: 检查管理员权限

    let acl_service = AclService::new(state.db.clone());

    let deleted_count = acl_service
        .cleanup_expired_permissions()
        .await?;

    // 记录操作日志
    let audit_service = crate::services::audit_service::AuditService::new(state.db.clone());
    let client_ip = http_req.peer_addr().map(|addr| addr.ip());
    audit_service
        .log_operation(
            crate::models::file_operation_log::Operation::BulkOperation,
            None,
            None,
            Some(user.id),
            None,
            client_ip,
            http_req
                .headers()
                .get("User-Agent")
                .and_then(|h| h.to_str().ok())
                .map(|s| s.to_string()),
            None,
            None,
            Some(json!({
                "action": "cleanup_expired_permissions",
                "deleted_count": deleted_count
            })),
        )
        .await
        .ok();

    Ok(HttpResponse::Ok().json(ApiResponse::success(json!({
        "deleted_count": deleted_count
    }))))
}
