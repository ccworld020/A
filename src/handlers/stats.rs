use actix_web::{web, HttpRequest, HttpResponse, HttpMessage};
use serde::Deserialize;
use sqlx::Row;

use crate::dto::response::{ApiResponse, CategoryStatsResponse, FileStatsResponse, OverallStatsResponse};
use crate::error::{AppError, Result};
use crate::middleware::auth::AuthenticatedUser;
use crate::state::AppState;

#[derive(Debug, Deserialize)]
pub struct StatsQuery {
    /// 是否按分类细化统计（默认为true）
    #[serde(default = "default_include_categories")]
    pub include_categories: bool,
}

fn default_include_categories() -> bool {
    true
}

/// 获取文件统计信息
pub async fn get_file_stats(
    query: web::Query<StatsQuery>,
    state: web::Data<AppState>,
    http_req: HttpRequest,
) -> Result<HttpResponse> {
    let user_id = {
        let extensions = http_req.extensions();
        let user = extensions
            .get::<AuthenticatedUser>()
            .ok_or_else(|| AppError::Auth("Authentication required".to_string()))?;
        user.0.id
    };

    // 获取统计数据（私有）
    let stats = get_stats_internal(&state, Some(user_id), query.include_categories).await?;
    Ok(HttpResponse::Ok().json(ApiResponse::success(stats)))
}

/// 获取公开文件统计信息（不需要认证）
pub async fn get_file_stats_public(
    query: web::Query<StatsQuery>,
    state: web::Data<AppState>,
) -> Result<HttpResponse> {
    // 获取统计数据（公开）
    let stats = get_stats_internal(&state, None, query.include_categories).await?;
    Ok(HttpResponse::Ok().json(ApiResponse::success(stats)))
}

/// 内部统计函数
/// user_id: Some(user_id) 表示私有统计，None 表示公开统计
async fn get_stats_internal(
    state: &AppState,
    user_id: Option<u64>,
    include_categories: bool,
) -> Result<OverallStatsResponse> {
    // 构建整体统计SQL
    let overall_sql = if user_id.is_some() {
        r"
        SELECT
            CAST(COUNT(*) AS UNSIGNED) as total_files,
            CAST(COALESCE(SUM(CASE WHEN f.mime_type LIKE 'video/%' THEN 1 ELSE 0 END), 0) AS UNSIGNED) as video_files,
            CAST(COALESCE(SUM(CASE WHEN f.mime_type LIKE 'image/%' THEN 1 ELSE 0 END), 0) AS UNSIGNED) as image_files,
            CAST(COALESCE(SUM(CASE WHEN f.mime_type NOT LIKE 'video/%' AND f.mime_type NOT LIKE 'image/%' THEN 1 ELSE 0 END), 0) AS UNSIGNED) as other_files,
            CAST(COALESCE(SUM(f.size), 0) AS UNSIGNED) as total_size
        FROM file f
        WHERE f.owner_id = ? AND f.deleted = 1
        "
    } else {
        r"
        SELECT
            CAST(COUNT(*) AS UNSIGNED) as total_files,
            CAST(COALESCE(SUM(CASE WHEN f.mime_type LIKE 'video/%' THEN 1 ELSE 0 END), 0) AS UNSIGNED) as video_files,
            CAST(COALESCE(SUM(CASE WHEN f.mime_type LIKE 'image/%' THEN 1 ELSE 0 END), 0) AS UNSIGNED) as image_files,
            CAST(COALESCE(SUM(CASE WHEN f.mime_type NOT LIKE 'video/%' AND f.mime_type NOT LIKE 'image/%' THEN 1 ELSE 0 END), 0) AS UNSIGNED) as other_files,
            CAST(COALESCE(SUM(f.size), 0) AS UNSIGNED) as total_size
        FROM file f
        WHERE f.deleted = 1
        "
    };

    let mut overall_query = sqlx::query(overall_sql);
    if let Some(uid) = user_id {
        overall_query = overall_query.bind(uid);
    }

    let overall_row = overall_query.fetch_one(&state.sqlx_pool).await?;
    let overall = FileStatsResponse {
        total_files: overall_row.try_get::<u64, _>(0)?,
        video_files: overall_row.try_get::<u64, _>(1)?,
        image_files: overall_row.try_get::<u64, _>(2)?,
        other_files: overall_row.try_get::<u64, _>(3)?,
        total_size: overall_row.try_get::<u64, _>(4)?,
    };

    let by_category = if include_categories {
        // 构建分类统计SQL
        let category_sql = if user_id.is_some() {
            r"
            SELECT
                fc.id as category_id,
                fc.name as category_name,
                CAST(COUNT(DISTINCT fcr.file_id) AS UNSIGNED) as total_files,
                CAST(COALESCE(SUM(CASE WHEN f.mime_type LIKE 'video/%' THEN 1 ELSE 0 END), 0) AS UNSIGNED) as video_files,
                CAST(COALESCE(SUM(CASE WHEN f.mime_type LIKE 'image/%' THEN 1 ELSE 0 END), 0) AS UNSIGNED) as image_files,
                CAST(COALESCE(SUM(CASE WHEN f.mime_type NOT LIKE 'video/%' AND f.mime_type NOT LIKE 'image/%' THEN 1 ELSE 0 END), 0) AS UNSIGNED) as other_files,
                CAST(COALESCE(SUM(f.size), 0) AS UNSIGNED) as total_size
            FROM file_category fc
            LEFT JOIN file_category_relation fcr ON fc.id = fcr.category_id
            LEFT JOIN file f ON fcr.file_id = f.id AND f.owner_id = ? AND f.deleted = 1
            WHERE fc.owner_id = ?
            GROUP BY fc.id, fc.name
            ORDER BY fc.sort_order ASC, fc.created_at ASC
            "
        } else {
            r"
            SELECT
                fc.id as category_id,
                fc.name as category_name,
                CAST(COUNT(DISTINCT fcr.file_id) AS UNSIGNED) as total_files,
                CAST(COALESCE(SUM(CASE WHEN f.mime_type LIKE 'video/%' THEN 1 ELSE 0 END), 0) AS UNSIGNED) as video_files,
                CAST(COALESCE(SUM(CASE WHEN f.mime_type LIKE 'image/%' THEN 1 ELSE 0 END), 0) AS UNSIGNED) as image_files,
                CAST(COALESCE(SUM(CASE WHEN f.mime_type NOT LIKE 'video/%' AND f.mime_type NOT LIKE 'image/%' THEN 1 ELSE 0 END), 0) AS UNSIGNED) as other_files,
                CAST(COALESCE(SUM(f.size), 0) AS UNSIGNED) as total_size
            FROM file_category fc
            LEFT JOIN file_category_relation fcr ON fc.id = fcr.category_id
            LEFT JOIN file f ON fcr.file_id = f.id AND f.deleted = 1
            GROUP BY fc.id, fc.name
            ORDER BY fc.sort_order ASC, fc.created_at ASC
            "
        };

        let mut category_query = sqlx::query(category_sql);
        if let Some(uid) = user_id {
            category_query = category_query.bind(uid).bind(uid);
        }

        let category_rows = category_query.fetch_all(&state.sqlx_pool).await?;
        category_rows
            .iter()
            .map(|row| {
                Ok(CategoryStatsResponse {
                    category_id: row.try_get::<u64, _>(0)?,
                    category_name: row.try_get::<String, _>(1)?,
                    total_files: row.try_get::<u64, _>(2)?,
                    video_files: row.try_get::<u64, _>(3)?,
                    image_files: row.try_get::<u64, _>(4)?,
                    other_files: row.try_get::<u64, _>(5)?,
                    total_size: row.try_get::<u64, _>(6)?,
                })
            })
            .collect::<std::result::Result<Vec<_>, sqlx::Error>>()?
    } else {
        Vec::new()
    };

    Ok(OverallStatsResponse {
        overall,
        by_category,
    })
}
