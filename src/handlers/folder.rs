use actix_web::{web, HttpRequest, HttpResponse, Result};
use serde_json::json;

use crate::services::folder_service::{FolderService, CreateFolderRequest, UpdateFolderRequest, MoveFolderRequest, ShareFolderRequest};
use crate::dto::response::ApiResponse;
use crate::middleware::auth::get_authenticated_user;

/// 创建文件夹
/// POST /api/v1/folders
pub async fn create_folder(
    req: web::Json<CreateFolderRequest>,
    state: web::Data<crate::AppState>,
    http_req: HttpRequest,
) -> Result<HttpResponse> {
    let user = get_authenticated_user(&http_req)?.0;
    let folder_service = FolderService::new(state.db.clone());

    let folder = folder_service
        .create_folder(
            req.name.clone(),
            req.parent_id,
            user.id,
            req.color.clone(),
            req.icon.clone(),
        )
        .await?;

    // 记录操作日志
    let audit_service = crate::services::audit_service::AuditService::new(state.db.clone());
    let client_ip = http_req.peer_addr().map(|addr| addr.ip());
    audit_service
        .log_operation(
            crate::models::file_operation_log::Operation::CreateFolder,
            None,
            Some(folder.id),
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
                "folder_name": folder.name,
                "parent_id": folder.parent_id
            })),
        )
        .await
        .ok(); // 日志记录失败不影响主流程

    Ok(HttpResponse::Created().json(ApiResponse::success(folder)))
}

/// 获取用户的文件夹列表
/// GET /api/v1/folders
pub async fn list_folders(
    query: web::Query<std::collections::HashMap<String, String>>,
    state: web::Data<crate::AppState>,
    http_req: HttpRequest,
) -> Result<HttpResponse> {
    let user = get_authenticated_user(&http_req)?.0;
    let folder_service = FolderService::new(state.db.clone());

    let parent_id = query
        .get("parent_id")
        .and_then(|s| s.parse::<u64>().ok());

    let folders = folder_service
        .list_user_folders(user.id, parent_id)
        .await?;

    Ok(HttpResponse::Ok().json(ApiResponse::success(folders)))
}

/// 获取文件夹详情
/// GET /api/v1/folders/{id}
pub async fn get_folder(
    path: web::Path<u64>,
    state: web::Data<crate::AppState>,
    http_req: HttpRequest,
) -> Result<HttpResponse> {
    let user = get_authenticated_user(&http_req)?.0;
    let folder_id = path.into_inner();
    let folder_service = FolderService::new(state.db.clone());

    let folder = folder_service
        .get_folder(folder_id, user.id)
        .await?;

    Ok(HttpResponse::Ok().json(ApiResponse::success(folder)))
}

/// 更新文件夹
/// PUT /api/v1/folders/{id}
pub async fn update_folder(
    path: web::Path<u64>,
    req: web::Json<UpdateFolderRequest>,
    state: web::Data<crate::AppState>,
    http_req: HttpRequest,
) -> Result<HttpResponse> {
    let user = get_authenticated_user(&http_req)?.0;
    let folder_id = path.into_inner();
    let folder_service = FolderService::new(state.db.clone());

    let folder = folder_service
        .update_folder(
            folder_id,
            user.id,
            req.name.clone(),
            req.color.clone(),
            req.icon.clone(),
            req.sort_order,
        )
        .await?;

    // 记录操作日志
    let audit_service = crate::services::audit_service::AuditService::new(state.db.clone());
    let client_ip = http_req.peer_addr().map(|addr| addr.ip());
    audit_service
        .log_operation(
            crate::models::file_operation_log::Operation::Modify,
            None,
            Some(folder.id),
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
                "folder_name": folder.name,
                "changes": req
            })),
        )
        .await
        .ok();

    Ok(HttpResponse::Ok().json(ApiResponse::success(folder)))
}

/// 删除文件夹
/// DELETE /api/v1/folders/{id}
pub async fn delete_folder(
    path: web::Path<u64>,
    state: web::Data<crate::AppState>,
    http_req: HttpRequest,
) -> Result<HttpResponse> {
    let user = get_authenticated_user(&http_req)?.0;
    let folder_id = path.into_inner();
    let folder_service = FolderService::new(state.db.clone());

    folder_service
        .delete_folder(folder_id, user.id)
        .await?;

    // 记录操作日志
    let audit_service = crate::services::audit_service::AuditService::new(state.db.clone());
    let client_ip = http_req.peer_addr().map(|addr| addr.ip());
    audit_service
        .log_operation(
            crate::models::file_operation_log::Operation::DeleteFolder,
            None,
            Some(folder_id),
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
                "folder_id": folder_id
            })),
        )
        .await
        .ok();

    Ok(HttpResponse::Ok().json(ApiResponse::success(())))
}

/// 移动文件夹
/// PUT /api/v1/folders/{id}/move
pub async fn move_folder(
    path: web::Path<u64>,
    req: web::Json<MoveFolderRequest>,
    state: web::Data<crate::AppState>,
    http_req: HttpRequest,
) -> Result<HttpResponse> {
    let user = get_authenticated_user(&http_req)?.0;
    let folder_id = path.into_inner();
    let folder_service = FolderService::new(state.db.clone());

    let folder = folder_service
        .move_folder(folder_id, user.id, req.new_parent_id)
        .await?;

    // 记录操作日志
    let audit_service = crate::services::audit_service::AuditService::new(state.db.clone());
    let client_ip = http_req.peer_addr().map(|addr| addr.ip());
    audit_service
        .log_operation(
            crate::models::file_operation_log::Operation::Move,
            None,
            Some(folder.id),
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
                "folder_id": folder.id,
                "new_parent_id": req.new_parent_id,
                "new_path": folder.path
            })),
        )
        .await
        .ok();

    Ok(HttpResponse::Ok().json(ApiResponse::success(folder)))
}

/// 分享文件夹
/// POST /api/v1/folders/{id}/share
pub async fn share_folder(
    path: web::Path<u64>,
    req: web::Json<ShareFolderRequest>,
    state: web::Data<crate::AppState>,
    http_req: HttpRequest,
) -> Result<HttpResponse> {
    let user = get_authenticated_user(&http_req)?.0;
    let folder_id = path.into_inner();
    let folder_service = FolderService::new(state.db.clone());

    let folder = folder_service
        .share_folder(folder_id, user.id, req.share_token.clone(), req.expires_at)
        .await?;

    // 记录操作日志
    let audit_service = crate::services::audit_service::AuditService::new(state.db.clone());
    let client_ip = http_req.peer_addr().map(|addr| addr.ip());
    audit_service
        .log_operation(
            crate::models::file_operation_log::Operation::Share,
            None,
            Some(folder.id),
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
                "folder_id": folder.id,
                "share_token": req.share_token,
                "expires_at": req.expires_at
            })),
        )
        .await
        .ok();

    Ok(HttpResponse::Ok().json(ApiResponse::success(folder)))
}

/// 取消分享文件夹
/// DELETE /api/v1/folders/{id}/share
pub async fn unshare_folder(
    path: web::Path<u64>,
    state: web::Data<crate::AppState>,
    http_req: HttpRequest,
) -> Result<HttpResponse> {
    let user = get_authenticated_user(&http_req)?.0;
    let folder_id = path.into_inner();
    let folder_service = FolderService::new(state.db.clone());

    let folder = folder_service
        .unshare_folder(folder_id, user.id)
        .await?;

    // 记录操作日志
    let audit_service = crate::services::audit_service::AuditService::new(state.db.clone());
    let client_ip = http_req.peer_addr().map(|addr| addr.ip());
    audit_service
        .log_operation(
            crate::models::file_operation_log::Operation::Unshare,
            None,
            Some(folder.id),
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
                "folder_id": folder.id
            })),
        )
        .await
        .ok();

    Ok(HttpResponse::Ok().json(ApiResponse::success(folder)))
}
