use actix_web::{web, HttpRequest, HttpResponse, Result};
use serde_json::json;

use crate::services::version_service::{VersionService, CreateVersionRequest, CleanupVersionsRequest};
use crate::dto::response::ApiResponse;
use crate::middleware::auth::get_authenticated_user;

/// 创建新版本
/// POST /api/v1/files/{file_id}/versions
pub async fn create_version(
    path: web::Path<u64>,
    req: web::Json<CreateVersionRequest>,
    state: web::Data<crate::AppState>,
    http_req: HttpRequest,
) -> Result<HttpResponse> {
    let user = get_authenticated_user(&http_req)?.0;
    let file_id = path.into_inner();
    let version_service = VersionService::new(state.db.clone());

    let version = version_service
        .create_version(
            file_id,
            req.name.clone(),
            req.size,
            req.hash_blake3.clone(),
            req.storage_path.clone(),
            req.change_reason.clone(),
            user.id,
        )
        .await?;

    // 记录操作日志
    let audit_service = crate::services::audit_service::AuditService::new(state.db.clone());
    let client_ip = http_req.peer_addr().map(|addr| addr.ip());
    audit_service
        .log_operation(
            crate::models::file_operation_log::Operation::Modify,
            Some(file_id),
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
                "version_number": version.version_number,
                "change_reason": req.change_reason
            })),
        )
        .await
        .ok();

    Ok(HttpResponse::Created().json(ApiResponse::success(version)))
}

/// 获取文件的版本列表
/// GET /api/v1/files/{file_id}/versions
pub async fn list_file_versions(
    path: web::Path<u64>,
    state: web::Data<crate::AppState>,
    http_req: HttpRequest,
) -> Result<HttpResponse> {
    let user = get_authenticated_user(&http_req)?.0;
    let file_id = path.into_inner();
    let version_service = VersionService::new(state.db.clone());

    let versions = version_service
        .list_file_versions(file_id, user.id)
        .await?;

    Ok(HttpResponse::Ok().json(ApiResponse::success(versions)))
}

/// 获取版本详情
/// GET /api/v1/versions/{version_id}
pub async fn get_version(
    path: web::Path<u64>,
    state: web::Data<crate::AppState>,
    http_req: HttpRequest,
) -> Result<HttpResponse> {
    let user = get_authenticated_user(&http_req)?.0;
    let version_id = path.into_inner();
    let version_service = VersionService::new(state.db.clone());

    let version = version_service
        .get_version(version_id, user.id)
        .await?;

    Ok(HttpResponse::Ok().json(ApiResponse::success(version)))
}

/// 恢复到指定版本
/// POST /api/v1/versions/{version_id}/restore
pub async fn restore_version(
    path: web::Path<u64>,
    state: web::Data<crate::AppState>,
    http_req: HttpRequest,
) -> Result<HttpResponse> {
    let user = get_authenticated_user(&http_req)?.0;
    let version_id = path.into_inner();
    let version_service = VersionService::new(state.db.clone());

    let new_version = version_service
        .restore_version(version_id, user.id)
        .await?;

    // 记录操作日志
    let audit_service = crate::services::audit_service::AuditService::new(state.db.clone());
    let client_ip = http_req.peer_addr().map(|addr| addr.ip());
    audit_service
        .log_operation(
            crate::models::file_operation_log::Operation::Restore,
            Some(new_version.file_id),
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
                "restored_from_version": version_id,
                "new_version_number": new_version.version_number
            })),
        )
        .await
        .ok();

    Ok(HttpResponse::Ok().json(ApiResponse::success(new_version)))
}

/// 删除指定版本
/// DELETE /api/v1/versions/{version_id}
pub async fn delete_version(
    path: web::Path<u64>,
    state: web::Data<crate::AppState>,
    http_req: HttpRequest,
) -> Result<HttpResponse> {
    let user = get_authenticated_user(&http_req)?.0;
    let version_id = path.into_inner();
    let version_service = VersionService::new(state.db.clone());

    version_service
        .delete_version(version_id, user.id)
        .await?;

    // 记录操作日志
    let audit_service = crate::services::audit_service::AuditService::new(state.db.clone());
    let client_ip = http_req.peer_addr().map(|addr| addr.ip());
    audit_service
        .log_operation(
            crate::models::file_operation_log::Operation::PermanentDelete,
            None, // 这里应该获取文件ID，但为了简化暂时设为None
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
                "deleted_version_id": version_id
            })),
        )
        .await
        .ok();

    Ok(HttpResponse::Ok().json(ApiResponse::success(())))
}

/// 清理旧版本
/// POST /api/v1/files/{file_id}/versions/cleanup
pub async fn cleanup_versions(
    path: web::Path<u64>,
    req: web::Json<CleanupVersionsRequest>,
    state: web::Data<crate::AppState>,
    http_req: HttpRequest,
) -> Result<HttpResponse> {
    let user = get_authenticated_user(&http_req)?.0;
    let file_id = path.into_inner();
    let version_service = VersionService::new(state.db.clone());

    let deleted_count = version_service
        .cleanup_old_versions(file_id, req.keep_versions, user.id)
        .await?;

    // 记录操作日志
    let audit_service = crate::services::audit_service::AuditService::new(state.db.clone());
    let client_ip = http_req.peer_addr().map(|addr| addr.ip());
    audit_service
        .log_operation(
            crate::models::file_operation_log::Operation::BulkOperation,
            Some(file_id),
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
                "action": "cleanup_versions",
                "keep_versions": req.keep_versions,
                "deleted_count": deleted_count
            })),
        )
        .await
        .ok();

    Ok(HttpResponse::Ok().json(ApiResponse::success(json!({
        "deleted_count": deleted_count
    }))))
}

/// 获取版本统计信息
/// GET /api/v1/files/{file_id}/versions/stats
pub async fn get_version_stats(
    path: web::Path<u64>,
    state: web::Data<crate::AppState>,
    http_req: HttpRequest,
) -> Result<HttpResponse> {
    let user = get_authenticated_user(&http_req)?.0;
    let file_id = path.into_inner();
    let version_service = VersionService::new(state.db.clone());

    let stats = version_service
        .get_version_stats(file_id, user.id)
        .await?;

    Ok(HttpResponse::Ok().json(ApiResponse::success(stats)))
}
