use actix_web::{web, HttpRequest, HttpResponse, Result};
use chrono::Utc;

use crate::models::file_operation_log::Operation;
use crate::services::audit_service::{AuditService, GetLogsRequest, SearchLogsRequest};
use crate::dto::response::ApiResponse;
use crate::middleware::auth::get_authenticated_user;

/// 获取操作日志列表
/// GET /api/v1/audit/logs
pub async fn get_operation_logs(
    query: web::Query<GetLogsRequest>,
    state: web::Data<crate::AppState>,
    http_req: HttpRequest,
) -> Result<HttpResponse> {
    let _user = get_authenticated_user(&http_req)?.0;
    // TODO: 检查管理员权限或自己的日志权限

    let audit_service = AuditService::new(state.db.clone());

    let page = query.page.unwrap_or(1);
    let page_size = query.page_size.unwrap_or(20).min(100); // 最大100条

        let offset = (page - 1) * page_size;
        let (logs, total) = audit_service
            .get_operation_logs(
                query.file_id,
                query.folder_id,
                query.operator_id,
                query.operation.clone(),
                query.start_time,
                query.end_time,
                offset as u64,
                page_size as u64,
            )
            .await?;

    Ok(HttpResponse::Ok().json(ApiResponse::success(serde_json::json!({
        "logs": logs,
        "total": total,
        "page": page,
        "page_size": page_size
    }))))
}

/// 获取用户的操作日志
/// GET /api/v1/audit/user/{user_id}
pub async fn get_user_operation_logs(
    path: web::Path<u64>,
    query: web::Query<std::collections::HashMap<String, String>>,
    state: web::Data<crate::AppState>,
    http_req: HttpRequest,
) -> Result<HttpResponse> {
    let current_user = get_authenticated_user(&http_req)?.0;
    let target_user_id = path.into_inner();

    // 用户只能查看自己的日志，或管理员可以查看所有日志
    if current_user.id != target_user_id && !matches!(current_user.role, crate::models::user::Role::Admin | crate::models::user::Role::SuperAdmin) {
        return Err(actix_web::error::ErrorForbidden("Access denied"));
    }

    let audit_service = AuditService::new(state.db.clone());

    let operation = query
        .get("operation")
        .and_then(|s| match s.as_str() {
            "upload" => Some(Operation::Upload),
            "delete" => Some(Operation::Delete),
            "download" => Some(Operation::Download),
            "view" => Some(Operation::View),
            "share" => Some(Operation::Share),
            "login" => Some(Operation::Login),
            _ => None,
        });

    let start_time = query
        .get("start_time")
        .and_then(|s| chrono::DateTime::parse_from_rfc3339(s).ok())
        .map(|dt| dt.with_timezone(&Utc));

    let end_time = query
        .get("end_time")
        .and_then(|s| chrono::DateTime::parse_from_rfc3339(s).ok())
        .map(|dt| dt.with_timezone(&Utc));

    let page = query
        .get("page")
        .and_then(|s| s.parse::<u32>().ok())
        .unwrap_or(1);

    let page_size = query
        .get("page_size")
        .and_then(|s| s.parse::<u32>().ok())
        .unwrap_or(20)
        .min(100);

    let (logs, total) = audit_service
        .get_user_operation_logs(target_user_id, operation, start_time, end_time, page, page_size)
        .await?;

    Ok(HttpResponse::Ok().json(ApiResponse::success(serde_json::json!({
        "logs": logs,
        "total": total,
        "page": page,
        "page_size": page_size
    }))))
}

/// 获取文件的操作日志
/// GET /api/v1/audit/file/{file_id}
pub async fn get_file_operation_logs(
    path: web::Path<u64>,
    query: web::Query<std::collections::HashMap<String, String>>,
    state: web::Data<crate::AppState>,
    http_req: HttpRequest,
) -> Result<HttpResponse> {
    let _user = get_authenticated_user(&http_req)?.0;
    let file_id = path.into_inner();

    // TODO: 检查用户是否有权限查看该文件的日志

    let audit_service = AuditService::new(state.db.clone());

    let operation = query
        .get("operation")
        .and_then(|s| match s.as_str() {
            "upload" => Some(Operation::Upload),
            "delete" => Some(Operation::Delete),
            "download" => Some(Operation::Download),
            "view" => Some(Operation::View),
            "share" => Some(Operation::Share),
            _ => None,
        });

    let start_time = query
        .get("start_time")
        .and_then(|s| chrono::DateTime::parse_from_rfc3339(s).ok())
        .map(|dt| dt.with_timezone(&Utc));

    let end_time = query
        .get("end_time")
        .and_then(|s| chrono::DateTime::parse_from_rfc3339(s).ok())
        .map(|dt| dt.with_timezone(&Utc));

    let page = query
        .get("page")
        .and_then(|s| s.parse::<u32>().ok())
        .unwrap_or(1);

    let page_size = query
        .get("page_size")
        .and_then(|s| s.parse::<u32>().ok())
        .unwrap_or(20)
        .min(100);

    let (logs, total) = audit_service
        .get_file_operation_logs(file_id, operation, start_time, end_time, page, page_size)
        .await?;

    Ok(HttpResponse::Ok().json(ApiResponse::success(serde_json::json!({
        "logs": logs,
        "total": total,
        "page": page,
        "page_size": page_size
    }))))
}

/// 获取文件夹的操作日志
/// GET /api/v1/audit/folder/{folder_id}
pub async fn get_folder_operation_logs(
    path: web::Path<u64>,
    query: web::Query<std::collections::HashMap<String, String>>,
    state: web::Data<crate::AppState>,
    http_req: HttpRequest,
) -> Result<HttpResponse> {
    let _user = get_authenticated_user(&http_req)?.0;
    let folder_id = path.into_inner();

    // TODO: 检查用户是否有权限查看该文件夹的日志

    let audit_service = AuditService::new(state.db.clone());

    let operation = query
        .get("operation")
        .and_then(|s| match s.as_str() {
            "create_folder" => Some(Operation::CreateFolder),
            "delete_folder" => Some(Operation::DeleteFolder),
            "share" => Some(Operation::Share),
            _ => None,
        });

    let start_time = query
        .get("start_time")
        .and_then(|s| chrono::DateTime::parse_from_rfc3339(s).ok())
        .map(|dt| dt.with_timezone(&Utc));

    let end_time = query
        .get("end_time")
        .and_then(|s| chrono::DateTime::parse_from_rfc3339(s).ok())
        .map(|dt| dt.with_timezone(&Utc));

    let page = query
        .get("page")
        .and_then(|s| s.parse::<u32>().ok())
        .unwrap_or(1);

    let page_size = query
        .get("page_size")
        .and_then(|s| s.parse::<u32>().ok())
        .unwrap_or(20)
        .min(100);

    let (logs, total) = audit_service
        .get_folder_operation_logs(folder_id, operation, start_time, end_time, page, page_size)
        .await?;

    Ok(HttpResponse::Ok().json(ApiResponse::success(serde_json::json!({
        "logs": logs,
        "total": total,
        "page": page,
        "page_size": page_size
    }))))
}

/// 获取操作统计信息
/// GET /api/v1/audit/stats
pub async fn get_operation_stats(
    query: web::Query<std::collections::HashMap<String, String>>,
    state: web::Data<crate::AppState>,
    http_req: HttpRequest,
) -> Result<HttpResponse> {
    let _user = get_authenticated_user(&http_req)?.0;
    // TODO: 检查管理员权限

    let audit_service = AuditService::new(state.db.clone());

    let operator_id = query
        .get("operator_id")
        .and_then(|s| s.parse::<u64>().ok());

    let start_time = query
        .get("start_time")
        .and_then(|s| chrono::DateTime::parse_from_rfc3339(s).ok())
        .map(|dt| dt.with_timezone(&Utc));

    let end_time = query
        .get("end_time")
        .and_then(|s| chrono::DateTime::parse_from_rfc3339(s).ok())
        .map(|dt| dt.with_timezone(&Utc));

    let stats = audit_service
        .get_operation_stats(operator_id, start_time, end_time)
        .await?;

    Ok(HttpResponse::Ok().json(ApiResponse::success(stats)))
}

/// 搜索操作日志
/// POST /api/v1/audit/search
pub async fn search_operation_logs(
    req: web::Json<SearchLogsRequest>,
    state: web::Data<crate::AppState>,
    http_req: HttpRequest,
) -> Result<HttpResponse> {
    let _user = get_authenticated_user(&http_req)?.0;
    // TODO: 检查管理员权限

    let audit_service = AuditService::new(state.db.clone());

    let page = req.page.unwrap_or(1);
    let page_size = req.page_size.unwrap_or(20).min(100);

    let offset = (page - 1) * page_size;
    let (logs, total) = audit_service
        .search_operation_logs(
            req.query.clone(),
            req.operator_id,
            req.start_time,
            req.end_time,
            offset as u64,
            page_size as u64,
        )
        .await?;

    Ok(HttpResponse::Ok().json(ApiResponse::success(serde_json::json!({
        "logs": logs,
        "total": total,
        "page": page,
        "page_size": page_size
    }))))
}

/// 清理旧的操作日志
/// POST /api/v1/audit/cleanup
pub async fn cleanup_old_logs(
    req: web::Json<serde_json::Value>,
    state: web::Data<crate::AppState>,
    http_req: HttpRequest,
) -> Result<HttpResponse> {
    let _user = get_authenticated_user(&http_req)?.0;
    // TODO: 检查管理员权限

    let days_to_keep = req
        .get("days_to_keep")
        .and_then(|v| v.as_u64())
        .unwrap_or(90) as u32;

    let audit_service = AuditService::new(state.db.clone());

    let deleted_count = audit_service
        .cleanup_old_logs(days_to_keep)
        .await?;

    Ok(HttpResponse::Ok().json(ApiResponse::success(serde_json::json!({
        "deleted_count": deleted_count,
        "days_to_keep": days_to_keep
    }))))
}
