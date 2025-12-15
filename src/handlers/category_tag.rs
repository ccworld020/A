use actix_web::{HttpRequest, HttpResponse, web};
use serde::{Deserialize, Serialize};
use sqlx::{FromRow, Row};
use validator::Validate;

use crate::dto::response::ApiResponse;
use crate::error::{AppError, Result};
use crate::middleware::auth::get_authenticated_user;
use crate::models::file::File as FileModel;
use crate::state::AppState;

// ========== 分类相关 ==========

#[derive(Debug, Deserialize, Validate)]
pub struct CreateCategoryRequest {
    #[validate(length(
        min = 1,
        max = 255,
        message = "Category name must be between 1 and 255 characters"
    ))]
    pub name: String,
    pub parent_id: Option<u64>,
    #[validate(length(max = 1000, message = "Description must be less than 1000 characters"))]
    pub description: Option<String>,
    pub sort_order: Option<u32>,
}

#[derive(Debug, Deserialize, Validate)]
pub struct UpdateCategoryRequest {
    #[validate(length(
        min = 1,
        max = 255,
        message = "Category name must be between 1 and 255 characters"
    ))]
    pub name: Option<String>,
    pub parent_id: Option<u64>,
    #[validate(length(max = 1000, message = "Description must be less than 1000 characters"))]
    pub description: Option<String>,
    pub sort_order: Option<u32>,
}

#[derive(Debug, Serialize, FromRow)]
pub struct CategoryResponse {
    pub id: u64,
    pub name: String,
    pub parent_id: Option<u64>,
    pub description: Option<String>,
    pub sort_order: u32,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Serialize)]
pub struct CategoryWithStatsResponse {
    pub id: u64,
    pub name: String,
    pub parent_id: Option<u64>,
    pub description: Option<String>,
    pub sort_order: u32,
    pub created_at: String,
    pub updated_at: String,
    pub video_count: u64,
    pub image_count: u64,
    pub other_count: u64,
    pub total_count: u64,
    pub total_size: u64,
}

/// 获取所有分类
pub async fn list_categories(
    state: web::Data<AppState>,
    http_req: HttpRequest,
) -> Result<HttpResponse> {
    let user_id = get_authenticated_user(&http_req)?.0.id;

    let categories: Vec<CategoryResponse> = sqlx::query_as(
        r"
        SELECT id, name, parent_id, description, sort_order,
               DATE_FORMAT(created_at, '%Y-%m-%dT%H:%i:%sZ') as created_at,
               DATE_FORMAT(updated_at, '%Y-%m-%dT%H:%i:%sZ') as updated_at
        FROM file_category
        WHERE owner_id = ?
        ORDER BY sort_order ASC, created_at ASC
        ",
    )
    .bind(user_id)
    .fetch_all(&state.sqlx_pool)
    .await?;

    Ok(HttpResponse::Ok().json(ApiResponse::success(categories)))
}

/// 获取所有分类（带文件统计）
pub async fn list_categories_with_stats(
    state: web::Data<AppState>,
    http_req: HttpRequest,
) -> Result<HttpResponse> {
    let user_id = get_authenticated_user(&http_req)?.0.id;

    // 查询分类及其文件统计
    let rows = sqlx::query(
        r"
        SELECT
            fc.id,
            fc.name,
            fc.parent_id,
            fc.description,
            fc.sort_order,
            DATE_FORMAT(fc.created_at, '%Y-%m-%dT%H:%i:%sZ') as created_at,
            DATE_FORMAT(fc.updated_at, '%Y-%m-%dT%H:%i:%sZ') as updated_at,
            CAST(COALESCE(SUM(CASE WHEN f.mime_type LIKE 'video/%' THEN 1 ELSE 0 END), 0) AS UNSIGNED) as video_count,
            CAST(COALESCE(SUM(CASE WHEN f.mime_type LIKE 'image/%' THEN 1 ELSE 0 END), 0) AS UNSIGNED) as image_count,
            CAST(COALESCE(SUM(CASE WHEN f.mime_type NOT LIKE 'video/%' AND f.mime_type NOT LIKE 'image/%' THEN 1 ELSE 0 END), 0) AS UNSIGNED) as other_count,
            CAST(COUNT(DISTINCT fcr.file_id) AS UNSIGNED) as total_count,
            CAST(COALESCE(SUM(f.size), 0) AS UNSIGNED) as total_size
        FROM file_category fc
        LEFT JOIN file_category_relation fcr ON fc.id = fcr.category_id
        LEFT JOIN file f ON fcr.file_id = f.id AND f.owner_id = ? AND f.deleted = 1
        WHERE fc.owner_id = ?
        GROUP BY fc.id, fc.name, fc.parent_id, fc.description, fc.sort_order, fc.created_at, fc.updated_at
        ORDER BY fc.sort_order ASC, fc.created_at ASC
        ",
    )
    .bind(user_id)
    .bind(user_id)
    .fetch_all(&state.sqlx_pool)
    .await?;

    let categories: std::result::Result<Vec<CategoryWithStatsResponse>, sqlx::Error> = rows
        .iter()
        .map(|row| {
            Ok(CategoryWithStatsResponse {
                id: row.try_get::<u64, _>(0)?,
                name: row.try_get::<String, _>(1)?,
                parent_id: row.try_get::<Option<u64>, _>(2)?,
                description: row.try_get::<Option<String>, _>(3)?,
                sort_order: row.try_get::<u32, _>(4)?,
                created_at: row.try_get::<String, _>(5)?,
                updated_at: row.try_get::<String, _>(6)?,
                video_count: row.try_get::<u64, _>(7)?,
                image_count: row.try_get::<u64, _>(8)?,
                other_count: row.try_get::<u64, _>(9)?,
                total_count: row.try_get::<u64, _>(10)?,
                total_size: row.try_get::<u64, _>(11)?,
            })
        })
        .collect();

    let categories = categories?;

    Ok(HttpResponse::Ok().json(ApiResponse::success(categories)))
}

/// 获取所有分类（带文件统计）- 公开接口，不需要认证
pub async fn list_categories_with_stats_public(state: web::Data<AppState>) -> Result<HttpResponse> {
    // 查询所有分类及其文件统计（不按用户过滤）
    let rows = sqlx::query(
        r"
        SELECT
            fc.id,
            fc.name,
            fc.parent_id,
            fc.description,
            fc.sort_order,
            DATE_FORMAT(fc.created_at, '%Y-%m-%dT%H:%i:%sZ') as created_at,
            DATE_FORMAT(fc.updated_at, '%Y-%m-%dT%H:%i:%sZ') as updated_at,
            CAST(COALESCE(SUM(CASE WHEN f.mime_type LIKE 'video/%' THEN 1 ELSE 0 END), 0) AS UNSIGNED) as video_count,
            CAST(COALESCE(SUM(CASE WHEN f.mime_type LIKE 'image/%' THEN 1 ELSE 0 END), 0) AS UNSIGNED) as image_count,
            CAST(COALESCE(SUM(CASE WHEN f.mime_type NOT LIKE 'video/%' AND f.mime_type NOT LIKE 'image/%' THEN 1 ELSE 0 END), 0) AS UNSIGNED) as other_count,
            CAST(COUNT(DISTINCT fcr.file_id) AS UNSIGNED) as total_count,
            CAST(COALESCE(SUM(f.size), 0) AS UNSIGNED) as total_size
        FROM file_category fc
        LEFT JOIN file_category_relation fcr ON fc.id = fcr.category_id
        LEFT JOIN file f ON fcr.file_id = f.id AND f.deleted = 1
        GROUP BY fc.id, fc.name, fc.parent_id, fc.description, fc.sort_order, fc.created_at, fc.updated_at
        ORDER BY fc.sort_order ASC, fc.created_at ASC
        ",
    )
    .fetch_all(&state.sqlx_pool)
    .await?;

    let categories: std::result::Result<Vec<CategoryWithStatsResponse>, sqlx::Error> = rows
        .iter()
        .map(|row| {
            Ok(CategoryWithStatsResponse {
                id: row.try_get::<u64, _>(0)?,
                name: row.try_get::<String, _>(1)?,
                parent_id: row.try_get::<Option<u64>, _>(2)?,
                description: row.try_get::<Option<String>, _>(3)?,
                sort_order: row.try_get::<u32, _>(4)?,
                created_at: row.try_get::<String, _>(5)?,
                updated_at: row.try_get::<String, _>(6)?,
                video_count: row.try_get::<u64, _>(7)?,
                image_count: row.try_get::<u64, _>(8)?,
                other_count: row.try_get::<u64, _>(9)?,
                total_count: row.try_get::<u64, _>(10)?,
                total_size: row.try_get::<u64, _>(11)?,
            })
        })
        .collect();

    let categories = categories?;

    Ok(HttpResponse::Ok().json(ApiResponse::success(categories)))
}

/// 创建分类
pub async fn create_category(
    state: web::Data<AppState>,
    req: web::Json<CreateCategoryRequest>,
    http_req: HttpRequest,
) -> Result<HttpResponse> {
    req.validate()
        .map_err(|e| AppError::Validation(e.to_string()))?;

    let user_id = get_authenticated_user(&http_req)?.0.id;

    // 检查父分类是否存在且属于当前用户
    if let Some(parent_id) = req.parent_id {
        let exists: bool = sqlx::query_scalar(
            "SELECT COUNT(*) > 0 FROM file_category WHERE id = ? AND owner_id = ?",
        )
        .bind(parent_id)
        .bind(user_id)
        .fetch_one(&state.sqlx_pool)
        .await?;

        if !exists {
            return Err(AppError::NotFound(format!(
                "Parent category with id {parent_id} not found or not owned by you"
            )));
        }
    }

    // 检查同一用户下同一父分类下是否已存在同名分类
    let exists: bool = sqlx::query_scalar(
        "SELECT COUNT(*) > 0 FROM file_category WHERE owner_id = ? AND parent_id <=> ? AND name = ?",
    )
    .bind(user_id)
    .bind(req.parent_id)
    .bind(&req.name)
    .fetch_one(&state.sqlx_pool)
    .await?;

    if exists {
        return Err(AppError::Validation(
            "Category name already exists in this parent category".to_string(),
        ));
    }

    let sort_order = req.sort_order.unwrap_or(0);

    let category_id = sqlx::query(
        r"
        INSERT INTO file_category (name, parent_id, owner_id, description, sort_order, created_at, updated_at)
        VALUES (?, ?, ?, ?, ?, NOW(), NOW())
        ",
    )
    .bind(&req.name)
    .bind(req.parent_id)
    .bind(user_id)
    .bind(&req.description)
    .bind(sort_order)
    .execute(&state.sqlx_pool)
    .await?
    .last_insert_id();

    Ok(
        HttpResponse::Ok().json(ApiResponse::success(serde_json::json!({
            "id": category_id
        }))),
    )
}

/// 更新分类
pub async fn update_category(
    state: web::Data<AppState>,
    path: web::Path<u64>,
    req: web::Json<UpdateCategoryRequest>,
    http_req: HttpRequest,
) -> Result<HttpResponse> {
    let category_id = path.into_inner();
    req.validate()
        .map_err(|e| AppError::Validation(e.to_string()))?;

    let user_id = get_authenticated_user(&http_req)?.0.id;

    // 检查分类是否存在且属于当前用户
    let exists: bool =
        sqlx::query_scalar("SELECT COUNT(*) > 0 FROM file_category WHERE id = ? AND owner_id = ?")
            .bind(category_id)
            .bind(user_id)
            .fetch_one(&state.sqlx_pool)
            .await?;

    if !exists {
        return Err(AppError::NotFound(format!(
            "Category with id {category_id} not found or not owned by you"
        )));
    }

    // 检查父分类是否存在且属于当前用户（如果提供）
    if let Some(parent_id) = req.parent_id {
        if parent_id == category_id {
            return Err(AppError::Validation(
                "Category cannot be its own parent".to_string(),
            ));
        }
        let exists: bool = sqlx::query_scalar(
            "SELECT COUNT(*) > 0 FROM file_category WHERE id = ? AND owner_id = ?",
        )
        .bind(parent_id)
        .bind(user_id)
        .fetch_one(&state.sqlx_pool)
        .await?;

        if !exists {
            return Err(AppError::NotFound(format!(
                "Parent category with id {parent_id} not found or not owned by you"
            )));
        }
    }

    // 如果更新名称，检查是否与同一用户下同一父分类下的其他分类重名
    if let Some(ref name) = req.name {
        let exists: bool = sqlx::query_scalar(
            "SELECT COUNT(*) > 0 FROM file_category WHERE owner_id = ? AND parent_id <=> ? AND name = ? AND id != ?",
        )
        .bind(user_id)
        .bind(req.parent_id)
        .bind(name)
        .bind(category_id)
        .fetch_one(&state.sqlx_pool)
        .await?;

        if exists {
            return Err(AppError::Validation(
                "Category name already exists in this parent category".to_string(),
            ));
        }
    }

    // 更新分类（使用COALESCE处理可选字段）
    // 注意：parent_id需要特殊处理，因为None表示不更新，只有当parent_id是Some时才更新
    if req.parent_id.is_some() {
        sqlx::query(
            r"
            UPDATE file_category 
            SET name = COALESCE(?, name),
                parent_id = ?,
                description = COALESCE(?, description),
                sort_order = COALESCE(?, sort_order),
                updated_at = NOW()
            WHERE id = ? AND owner_id = ?
            ",
        )
        .bind(&req.name)
        .bind(req.parent_id)
        .bind(&req.description)
        .bind(req.sort_order)
        .bind(category_id)
        .bind(user_id)
        .execute(&state.sqlx_pool)
        .await?;
    } else {
        sqlx::query(
            r"
            UPDATE file_category 
            SET name = COALESCE(?, name),
                description = COALESCE(?, description),
                sort_order = COALESCE(?, sort_order),
                updated_at = NOW()
            WHERE id = ? AND owner_id = ?
            ",
        )
        .bind(&req.name)
        .bind(&req.description)
        .bind(req.sort_order)
        .bind(category_id)
        .bind(user_id)
        .execute(&state.sqlx_pool)
        .await?;
    }

    Ok(HttpResponse::Ok().json(ApiResponse::success(())))
}

/// 删除分类
pub async fn delete_category(
    state: web::Data<AppState>,
    path: web::Path<u64>,
    http_req: HttpRequest,
) -> Result<HttpResponse> {
    let category_id = path.into_inner();

    let user_id = get_authenticated_user(&http_req)?.0.id;

    // 检查分类是否存在且属于当前用户
    let exists: bool =
        sqlx::query_scalar("SELECT COUNT(*) > 0 FROM file_category WHERE id = ? AND owner_id = ?")
            .bind(category_id)
            .bind(user_id)
            .fetch_one(&state.sqlx_pool)
            .await?;

    if !exists {
        return Err(AppError::NotFound(format!(
            "Category with id {category_id} not found or not owned by you"
        )));
    }

    // 检查是否有子分类（只检查当前用户的子分类）
    let has_children: bool = sqlx::query_scalar(
        "SELECT COUNT(*) > 0 FROM file_category WHERE parent_id = ? AND owner_id = ?",
    )
    .bind(category_id)
    .bind(user_id)
    .fetch_one(&state.sqlx_pool)
    .await?;

    if has_children {
        return Err(AppError::BadRequest(
            "Cannot delete category with child categories".to_string(),
        ));
    }

    // 删除分类（同时会删除关联关系，因为外键约束）
    sqlx::query("DELETE FROM file_category WHERE id = ? AND owner_id = ?")
        .bind(category_id)
        .bind(user_id)
        .execute(&state.sqlx_pool)
        .await?;

    Ok(HttpResponse::Ok().json(ApiResponse::success(())))
}

// ========== 标签相关 ==========

#[derive(Debug, Deserialize, Validate)]
pub struct CreateTagRequest {
    #[validate(length(
        min = 1,
        max = 100,
        message = "Tag name must be between 1 and 100 characters"
    ))]
    pub name: String,
    #[validate(length(
        max = 7,
        message = "Color must be a valid hex color (max 7 characters)"
    ))]
    pub color: Option<String>,
}

#[derive(Debug, Deserialize, Validate)]
pub struct UpdateTagRequest {
    #[validate(length(
        min = 1,
        max = 100,
        message = "Tag name must be between 1 and 100 characters"
    ))]
    pub name: Option<String>,
    #[validate(length(
        max = 7,
        message = "Color must be a valid hex color (max 7 characters)"
    ))]
    pub color: Option<String>,
}

#[derive(Debug, Serialize, FromRow)]
pub struct TagResponse {
    pub id: u64,
    pub name: String,
    pub color: Option<String>,
    pub created_at: String,
}

#[derive(Debug, Serialize)]
pub struct TagWithStatsResponse {
    pub id: u64,
    pub name: String,
    pub color: Option<String>,
    pub created_at: String,
    pub video_count: u64,
    pub image_count: u64,
    pub other_count: u64,
    pub total_count: u64,
    pub total_size: u64,
}

/// 获取所有标签
pub async fn list_tags(state: web::Data<AppState>, http_req: HttpRequest) -> Result<HttpResponse> {
    let user_id = get_authenticated_user(&http_req)?.0.id;

    let tags: Vec<TagResponse> = sqlx::query_as(
        r"
        SELECT id, name, color,
               DATE_FORMAT(created_at, '%Y-%m-%dT%H:%i:%sZ') as created_at
        FROM file_tag
        WHERE owner_id = ?
        ORDER BY created_at DESC
        ",
    )
    .bind(user_id)
    .fetch_all(&state.sqlx_pool)
    .await?;

    Ok(HttpResponse::Ok().json(ApiResponse::success(tags)))
}

/// 获取所有标签（带文件统计）
pub async fn list_tags_with_stats(
    state: web::Data<AppState>,
    http_req: HttpRequest,
) -> Result<HttpResponse> {
    let user_id = get_authenticated_user(&http_req)?.0.id;

    // 查询标签及其文件统计
    let rows = sqlx::query(
        r"
        SELECT
            ft.id,
            ft.name,
            ft.color,
            DATE_FORMAT(ft.created_at, '%Y-%m-%dT%H:%i:%sZ') as created_at,
            CAST(COALESCE(SUM(CASE WHEN f.mime_type LIKE 'video/%' THEN 1 ELSE 0 END), 0) AS UNSIGNED) as video_count,
            CAST(COALESCE(SUM(CASE WHEN f.mime_type LIKE 'image/%' THEN 1 ELSE 0 END), 0) AS UNSIGNED) as image_count,
            CAST(COALESCE(SUM(CASE WHEN f.mime_type NOT LIKE 'video/%' AND f.mime_type NOT LIKE 'image/%' THEN 1 ELSE 0 END), 0) AS UNSIGNED) as other_count,
            CAST(COUNT(DISTINCT ftr.file_id) AS UNSIGNED) as total_count,
            CAST(COALESCE(SUM(f.size), 0) AS UNSIGNED) as total_size
        FROM file_tag ft
        LEFT JOIN file_tag_relation ftr ON ft.id = ftr.tag_id
        LEFT JOIN file f ON ftr.file_id = f.id AND f.owner_id = ? AND f.deleted = 1
        WHERE ft.owner_id = ?
        GROUP BY ft.id, ft.name, ft.color, ft.created_at
        ORDER BY ft.created_at DESC
        ",
    )
    .bind(user_id)
    .bind(user_id)
    .fetch_all(&state.sqlx_pool)
    .await?;

    let tags: std::result::Result<Vec<TagWithStatsResponse>, sqlx::Error> = rows
        .iter()
        .map(|row| {
            Ok(TagWithStatsResponse {
                id: row.try_get::<u64, _>(0)?,
                name: row.try_get::<String, _>(1)?,
                color: row.try_get::<Option<String>, _>(2)?,
                created_at: row.try_get::<String, _>(3)?,
                video_count: row.try_get::<u64, _>(4)?,
                image_count: row.try_get::<u64, _>(5)?,
                other_count: row.try_get::<u64, _>(6)?,
                total_count: row.try_get::<u64, _>(7)?,
                total_size: row.try_get::<u64, _>(8)?,
            })
        })
        .collect();

    let tags = tags?;

    Ok(HttpResponse::Ok().json(ApiResponse::success(tags)))
}

/// 获取所有标签（带文件统计）- 公开接口，不需要认证
pub async fn list_tags_with_stats_public(state: web::Data<AppState>) -> Result<HttpResponse> {
    // 查询所有标签及其文件统计（不按用户过滤）
    let rows = sqlx::query(
        r"
        SELECT
            ft.id,
            ft.name,
            ft.color,
            DATE_FORMAT(ft.created_at, '%Y-%m-%dT%H:%i:%sZ') as created_at,
            CAST(COALESCE(SUM(CASE WHEN f.mime_type LIKE 'video/%' THEN 1 ELSE 0 END), 0) AS UNSIGNED) as video_count,
            CAST(COALESCE(SUM(CASE WHEN f.mime_type LIKE 'image/%' THEN 1 ELSE 0 END), 0) AS UNSIGNED) as image_count,
            CAST(COALESCE(SUM(CASE WHEN f.mime_type NOT LIKE 'video/%' AND f.mime_type NOT LIKE 'image/%' THEN 1 ELSE 0 END), 0) AS UNSIGNED) as other_count,
            CAST(COUNT(DISTINCT ftr.file_id) AS UNSIGNED) as total_count,
            CAST(COALESCE(SUM(f.size), 0) AS UNSIGNED) as total_size
        FROM file_tag ft
        LEFT JOIN file_tag_relation ftr ON ft.id = ftr.tag_id
        LEFT JOIN file f ON ftr.file_id = f.id AND f.deleted = 1
        GROUP BY ft.id, ft.name, ft.color, ft.created_at
        ORDER BY ft.created_at DESC
        ",
    )
    .fetch_all(&state.sqlx_pool)
    .await?;

    let tags: std::result::Result<Vec<TagWithStatsResponse>, sqlx::Error> = rows
        .iter()
        .map(|row| {
            Ok(TagWithStatsResponse {
                id: row.try_get::<u64, _>(0)?,
                name: row.try_get::<String, _>(1)?,
                color: row.try_get::<Option<String>, _>(2)?,
                created_at: row.try_get::<String, _>(3)?,
                video_count: row.try_get::<u64, _>(4)?,
                image_count: row.try_get::<u64, _>(5)?,
                other_count: row.try_get::<u64, _>(6)?,
                total_count: row.try_get::<u64, _>(7)?,
                total_size: row.try_get::<u64, _>(8)?,
            })
        })
        .collect();

    let tags = tags?;

    Ok(HttpResponse::Ok().json(ApiResponse::success(tags)))
}

/// 获取标签下的文件列表 - 公开接口，不需要认证
pub async fn list_tag_files_public(
    path: web::Path<u64>,
    query: web::Query<std::collections::HashMap<String, String>>,
    state: web::Data<AppState>,
) -> Result<HttpResponse> {
    use crate::handlers::file::FileResponse;

    let tag_id = path.into_inner();

    // 解析查询参数
    let page = query
        .get("page")
        .and_then(|s| s.parse::<u32>().ok())
        .unwrap_or(1)
        .max(1);
    let page_size = query
        .get("page_size")
        .and_then(|s| s.parse::<u32>().ok())
        .unwrap_or(50)
        .clamp(1, 1000);

    // 查询标签下的文件
    let offset = (page - 1) * page_size;

    let files: Vec<FileModel> = sqlx::query_as(
        r"
        SELECT DISTINCT f.id, f.name, f.extension, f.size, f.mime_type, f.data(), f.hash_blake3, 
               f.created_at, f.updated_at, f.deleted, f.deleted_at, f.owner_id, 
               COALESCE(f.extra_info, CAST('{}' AS JSON)) as extra_info
        FROM file f
        INNER JOIN file_tag_relation ftr ON f.id = ftr.file_id
        WHERE ftr.tag_id = ? AND f.deleted = 1
        ORDER BY f.created_at DESC
        LIMIT ? OFFSET ?
        ",
    )
    .bind(tag_id)
    .bind(i64::from(page_size))
    .bind(i64::from(offset))
    .fetch_all(&state.sqlx_pool)
    .await?;

    // 获取总数
    let total: i64 = sqlx::query_scalar(
        "SELECT COUNT(DISTINCT f.id) FROM file f INNER JOIN file_tag_relation ftr ON f.id = ftr.file_id WHERE ftr.tag_id = ? AND f.deleted = 1",
    )
    .bind(tag_id)
    .fetch_one(&state.sqlx_pool)
    .await?;

    // 转换为 FileResponse
    let file_responses: Vec<FileResponse> = files
        .into_iter()
        .map(|f| {
            // 从data中提取thumbnail_path，并提取UUID
            let thumbnail_uuid = f.data().thumbnail_path.as_ref().and_then(|path| {
                // 从路径中提取UUID（路径格式：Media/thumbnails/.../{uuid}.thumb）
                std::path::Path::new(path)
                    .file_name()
                    .and_then(|n| n.to_str())
                    .and_then(|name| name.strip_suffix(".thumb"))
                    .map(|s| s.to_string())
            });

            // 先获取data()的结果，避免所有权问题
            let file_data = f.data();
            FileResponse {
                id: f.id,
                name: f.name,
                original_name: f.original_name,
                extension: f.extension,
                size: f.size,
                mime_type: f.mime_type,
                hash_blake3: f.hash_blake3,
                hash_md5: f.hash_md5,
                chunk_count: f.chunk_count,
                chunk_size: f.chunk_size,
                thumbnail_path: f.thumbnail_path,
                preview_status: f.preview_status,
                width: file_data.width,
                height: file_data.height,
                duration: f.duration,
                pages: f.pages,
                encoding: f.encoding,
                compression: f.compression,
                quality: f.quality,
                is_public: f.is_public,
                share_token: f.share_token,
                share_expires: f.share_expires.map(|dt| dt.to_rfc3339()),
                download_count: f.download_count,
                view_count: f.view_count,
                version: f.version,
                parent_version_id: f.parent_version_id,
                status: f.status.clone(),
                folder_id: f.folder_id,
                created_at: f.created_at.to_rfc3339(),
                updated_at: f.updated_at.to_rfc3339(),
                accessed_at: f.accessed_at.map(|dt| dt.to_rfc3339()),
                thumbnail_uuid,
                is_favorite: None,
                categories: None, // 分类相关的API可能不需要返回分类信息
                extra_info: f.extra_info.clone(),
                ..Default::default() // 填补其他默认字段
            }
        })
        .collect();

    Ok(
        HttpResponse::Ok().json(ApiResponse::success(serde_json::json!({
            "files": file_responses,
            "total": total as u64,
            "page": page,
            "page_size": page_size
        }))),
    )
}

/// 创建标签
pub async fn create_tag(
    state: web::Data<AppState>,
    req: web::Json<CreateTagRequest>,
    http_req: HttpRequest,
) -> Result<HttpResponse> {
    req.validate()
        .map_err(|e| AppError::Validation(e.to_string()))?;

    let user_id = get_authenticated_user(&http_req)?.0.id;

    // 检查同一用户下标签名是否已存在
    let exists: bool =
        sqlx::query_scalar("SELECT COUNT(*) > 0 FROM file_tag WHERE owner_id = ? AND name = ?")
            .bind(user_id)
            .bind(&req.name)
            .fetch_one(&state.sqlx_pool)
            .await?;

    if exists {
        return Err(AppError::Validation("Tag name already exists".to_string()));
    }

    let tag_id = sqlx::query(
        r"
        INSERT INTO file_tag (name, color, owner_id, created_at, updated_at)
        VALUES (?, ?, ?, NOW(), NOW())
        ",
    )
    .bind(&req.name)
    .bind(&req.color)
    .bind(user_id)
    .execute(&state.sqlx_pool)
    .await?
    .last_insert_id();

    Ok(
        HttpResponse::Ok().json(ApiResponse::success(serde_json::json!({
            "id": tag_id
        }))),
    )
}

/// 更新标签
pub async fn update_tag(
    state: web::Data<AppState>,
    path: web::Path<u64>,
    req: web::Json<UpdateTagRequest>,
    http_req: HttpRequest,
) -> Result<HttpResponse> {
    let tag_id = path.into_inner();
    req.validate()
        .map_err(|e| AppError::Validation(e.to_string()))?;

    let user_id = get_authenticated_user(&http_req)?.0.id;

    // 检查标签是否存在且属于当前用户
    let exists: bool =
        sqlx::query_scalar("SELECT COUNT(*) > 0 FROM file_tag WHERE id = ? AND owner_id = ?")
            .bind(tag_id)
            .bind(user_id)
            .fetch_one(&state.sqlx_pool)
            .await?;

    if !exists {
        return Err(AppError::NotFound(format!(
            "Tag with id {tag_id} not found or not owned by you"
        )));
    }

    // 如果更新名称，检查是否与同一用户下的其他标签重名
    if let Some(ref name) = req.name {
        let exists: bool = sqlx::query_scalar(
            "SELECT COUNT(*) > 0 FROM file_tag WHERE owner_id = ? AND name = ? AND id != ?",
        )
        .bind(user_id)
        .bind(name)
        .bind(tag_id)
        .fetch_one(&state.sqlx_pool)
        .await?;

        if exists {
            return Err(AppError::Validation("Tag name already exists".to_string()));
        }
    }

    // 更新标签
    if let Some(ref name) = req.name {
        sqlx::query(
            r"
            UPDATE file_tag 
            SET name = ?, 
                color = COALESCE(?, color),
                updated_at = NOW()
            WHERE id = ? AND owner_id = ?
            ",
        )
        .bind(name)
        .bind(&req.color)
        .bind(tag_id)
        .bind(user_id)
        .execute(&state.sqlx_pool)
        .await?;
    } else if req.color.is_some() {
        sqlx::query(
            r"
            UPDATE file_tag 
            SET color = ?,
                updated_at = NOW()
            WHERE id = ? AND owner_id = ?
            ",
        )
        .bind(&req.color)
        .bind(tag_id)
        .bind(user_id)
        .execute(&state.sqlx_pool)
        .await?;
    }

    Ok(HttpResponse::Ok().json(ApiResponse::success(())))
}

/// 删除标签
pub async fn delete_tag(
    state: web::Data<AppState>,
    path: web::Path<u64>,
    http_req: HttpRequest,
) -> Result<HttpResponse> {
    let tag_id = path.into_inner();

    let user_id = get_authenticated_user(&http_req)?.0.id;

    // 检查标签是否存在且属于当前用户
    let exists: bool =
        sqlx::query_scalar("SELECT COUNT(*) > 0 FROM file_tag WHERE id = ? AND owner_id = ?")
            .bind(tag_id)
            .bind(user_id)
            .fetch_one(&state.sqlx_pool)
            .await?;

    if !exists {
        return Err(AppError::NotFound(format!(
            "Tag with id {tag_id} not found or not owned by you"
        )));
    }

    // 删除标签（关联关系会自动删除，因为外键约束）
    sqlx::query("DELETE FROM file_tag WHERE id = ? AND owner_id = ?")
        .bind(tag_id)
        .bind(user_id)
        .execute(&state.sqlx_pool)
        .await?;

    Ok(HttpResponse::Ok().json(ApiResponse::success(())))
}
