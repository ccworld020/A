use serde::Serialize;

#[derive(Serialize)]
pub struct ApiResponse<T> {
    pub code: u16,
    pub msg: String,
    pub data: T,
}

impl<T> ApiResponse<T> {
    pub fn success(data: T) -> Self {
        Self {
            code: 0,
            msg: "success".to_string(),
            data,
        }
    }
}

#[derive(Serialize)]
pub struct PageResponse<T> {
    pub items: Vec<T>,
    pub total: u64,
    pub page: u64,
    pub page_size: u64,
    pub total_pages: u64,
}

impl<T> PageResponse<T> {
    pub fn new(items: Vec<T>, total: u64, page: u64, page_size: u64) -> Self {
        #[allow(
            clippy::cast_precision_loss,
            clippy::cast_sign_loss,
            clippy::cast_possible_truncation
        )]
        let total_pages = (total as f64 / page_size as f64).ceil() as u64;
        Self {
            items,
            total,
            page,
            page_size,
            total_pages,
        }
    }
}

/// 文件统计信息
#[derive(Serialize)]
pub struct FileStatsResponse {
    pub total_files: u64,
    pub video_files: u64,
    pub image_files: u64,
    pub other_files: u64,
    pub total_size: u64,
}

/// 分类统计信息
#[derive(Serialize)]
pub struct CategoryStatsResponse {
    pub category_id: u64,
    pub category_name: String,
    pub total_files: u64,
    pub video_files: u64,
    pub image_files: u64,
    pub other_files: u64,
    pub total_size: u64,
}

/// 整体统计响应
#[derive(Serialize)]
pub struct OverallStatsResponse {
    pub overall: FileStatsResponse,
    pub by_category: Vec<CategoryStatsResponse>,
}
