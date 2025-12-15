use crate::error::AppError;
use crate::models::file_operation_log::{ActiveModel as LogActiveModel, Entity as LogEntity, Model as LogModel, Column, Operation};
use sea_orm::{prelude::*, DatabaseConnection, Set, QuerySelect, QueryFilter, QueryOrder};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use std::net::IpAddr;

#[derive(Clone)]
pub struct AuditService {
    pub db: DatabaseConnection,
}

impl AuditService {
    pub fn new(db: DatabaseConnection) -> Self {
        Self { db }
    }

    /// 记录操作日志
    #[allow(clippy::too_many_arguments)]
    pub async fn log_operation(
        &self,
        operation: Operation,
        file_id: Option<u64>,
        folder_id: Option<u64>,
        operator_id: Option<u64>,
        target_user_id: Option<u64>,
        ip_address: Option<IpAddr>,
        user_agent: Option<String>,
        session_id: Option<String>,
        device_info: Option<serde_json::Value>,
        details: Option<serde_json::Value>,
    ) -> Result<LogModel, AppError> {
        let log = LogActiveModel {
            file_id: Set(file_id),
            folder_id: Set(folder_id),
            operation: Set(operation),
            operator_id: Set(operator_id),
            target_user_id: Set(target_user_id),
            ip_address: Set(ip_address.map(|ip| ip.to_string())),
            user_agent: Set(user_agent),
            session_id: Set(session_id),
            device_info: Set(device_info),
            details: Set(details),
            created_at: Set(Utc::now()),
            ..Default::default()
        };

        let log = LogEntity::insert(log)
            .exec_with_returning(&self.db)
            .await?;

        Ok(log)
    }

    /// 获取操作日志列表
    #[allow(clippy::too_many_arguments)]
    pub async fn get_operation_logs(
        &self,
        file_id: Option<u64>,
        folder_id: Option<u64>,
        operator_id: Option<u64>,
        operation: Option<Operation>,
        start_time: Option<DateTimeUtc>,
        end_time: Option<DateTimeUtc>,
        offset: u64,
        limit: u64,
    ) -> Result<(Vec<LogModel>, u64), AppError> {
        let mut query = LogEntity::find();
        let mut count_query = LogEntity::find();

        if let Some(fid) = file_id {
            query = query.filter(Column::FileId.eq(fid));
            count_query = count_query.filter(Column::FileId.eq(fid));
        }

        if let Some(fid) = folder_id {
            query = query.filter(Column::FolderId.eq(fid));
            count_query = count_query.filter(Column::FolderId.eq(fid));
        }

        if let Some(oid) = operator_id {
            query = query.filter(Column::OperatorId.eq(oid));
            count_query = count_query.filter(Column::OperatorId.eq(oid));
        }

        if let Some(op) = operation {
            query = query.filter(Column::Operation.eq(op.clone()));
            count_query = count_query.filter(Column::Operation.eq(op));
        }

        if let Some(start) = start_time {
            query = query.filter(Column::CreatedAt.gte(start));
            count_query = count_query.filter(Column::CreatedAt.gte(start));
        }

        if let Some(end) = end_time {
            query = query.filter(Column::CreatedAt.lte(end));
            count_query = count_query.filter(Column::CreatedAt.lte(end));
        }

        let total = count_query.count(&self.db).await?;
        let logs = query
            .order_by_desc(Column::CreatedAt)
            .offset(offset)
            .limit(limit)
            .all(&self.db)
            .await?;

        Ok((logs, total))
    }

    /// 获取用户的操作日志
    pub async fn get_user_operation_logs(
        &self,
        user_id: u64,
        operation: Option<Operation>,
        start_time: Option<DateTimeUtc>,
        end_time: Option<DateTimeUtc>,
        page: u32,
        page_size: u32,
    ) -> Result<(Vec<LogModel>, u64), AppError> {
        let offset = (page - 1) * page_size;
        self.get_operation_logs(
            None,
            None,
            Some(user_id),
            operation,
            start_time,
            end_time,
            offset as u64,
            page_size as u64,
        ).await
    }

    /// 获取文件的操作日志
    pub async fn get_file_operation_logs(
        &self,
        file_id: u64,
        operation: Option<Operation>,
        start_time: Option<DateTimeUtc>,
        end_time: Option<DateTimeUtc>,
        page: u32,
        page_size: u32,
    ) -> Result<(Vec<LogModel>, u64), AppError> {
        let offset = (page - 1) * page_size;
        self.get_operation_logs(
            Some(file_id),
            None,
            None,
            operation,
            start_time,
            end_time,
            offset as u64,
            page_size as u64,
        ).await
    }

    /// 获取文件夹的操作日志
    pub async fn get_folder_operation_logs(
        &self,
        folder_id: u64,
        operation: Option<Operation>,
        start_time: Option<DateTimeUtc>,
        end_time: Option<DateTimeUtc>,
        page: u32,
        page_size: u32,
    ) -> Result<(Vec<LogModel>, u64), AppError> {
        let offset = (page - 1) * page_size;
        self.get_operation_logs(
            None,
            Some(folder_id),
            None,
            operation,
            start_time,
            end_time,
            offset as u64,
            page_size as u64,
        ).await
    }

    /// 获取操作统计信息
    pub async fn get_operation_stats(
        &self,
        operator_id: Option<u64>,
        start_time: Option<DateTimeUtc>,
        end_time: Option<DateTimeUtc>,
    ) -> Result<OperationStats, AppError> {
        let mut query = LogEntity::find();

        if let Some(oid) = operator_id {
            query = query.filter(Column::OperatorId.eq(oid));
        }

        if let Some(start) = start_time {
            query = query.filter(Column::CreatedAt.gte(start));
        }

        if let Some(end) = end_time {
            query = query.filter(Column::CreatedAt.lte(end));
        }

        let logs = query.all(&self.db).await?;

        let mut stats = OperationStats::default();
        for log in logs {
            stats.total_operations += 1;
            match log.operation {
                Operation::Upload => stats.upload_count += 1,
                Operation::Delete => stats.delete_count += 1,
                Operation::Download => stats.download_count += 1,
                Operation::View => stats.view_count += 1,
                Operation::Share => stats.share_count += 1,
                Operation::Login => stats.login_count += 1,
                Operation::CreateFolder => stats.create_folder_count += 1,
                Operation::DeleteFolder => stats.delete_folder_count += 1,
                _ => stats.other_count += 1,
            }
        }

        Ok(stats)
    }

    /// 清理旧的操作日志
    pub async fn cleanup_old_logs(&self, days_to_keep: u32) -> Result<u32, AppError> {
        let cutoff_date = Utc::now() - chrono::Duration::days(days_to_keep as i64);

        let result = LogEntity::delete_many()
            .filter(Column::CreatedAt.lt(cutoff_date))
            .exec(&self.db)
            .await?;

        Ok(result.rows_affected as u32)
    }

    /// 搜索操作日志
    pub async fn search_operation_logs(
        &self,
        query: String,
        operator_id: Option<u64>,
        start_time: Option<DateTimeUtc>,
        end_time: Option<DateTimeUtc>,
        offset: u64,
        limit: u64,
    ) -> Result<(Vec<LogModel>, u64), AppError> {

        // 这里实现简单的搜索逻辑
        // 实际应用中可能需要更复杂的全文搜索
        let search_pattern = format!("%{}%", query);

        let mut query_builder = LogEntity::find();
        let mut count_query = LogEntity::find();

        // 在details字段中搜索
        // 注意：这是一个简化的实现，实际应用中可能需要更复杂的搜索逻辑
        query_builder = query_builder.filter(Column::Details.like(&search_pattern));
        count_query = count_query.filter(Column::Details.like(&search_pattern));

        if let Some(oid) = operator_id {
            query_builder = query_builder.filter(Column::OperatorId.eq(oid));
            count_query = count_query.filter(Column::OperatorId.eq(oid));
        }

        if let Some(start) = start_time {
            query_builder = query_builder.filter(Column::CreatedAt.gte(start));
            count_query = count_query.filter(Column::CreatedAt.gte(start));
        }

        if let Some(end) = end_time {
            query_builder = query_builder.filter(Column::CreatedAt.lte(end));
            count_query = count_query.filter(Column::CreatedAt.lte(end));
        }

        let total = count_query.count(&self.db).await?;
        let logs = query_builder
            .order_by_desc(Column::CreatedAt)
            .offset(offset)
            .limit(limit)
            .all(&self.db)
            .await?;

        Ok((logs, total))
    }
}

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct OperationStats {
    pub total_operations: u64,
    pub upload_count: u64,
    pub delete_count: u64,
    pub download_count: u64,
    pub view_count: u64,
    pub share_count: u64,
    pub login_count: u64,
    pub create_folder_count: u64,
    pub delete_folder_count: u64,
    pub other_count: u64,
}

#[derive(Debug, Serialize, Deserialize)]
#[allow(dead_code)]
pub struct LogOperationRequest {
    pub operation: Operation,
    pub file_id: Option<u64>,
    pub folder_id: Option<u64>,
    pub target_user_id: Option<u64>,
    pub ip_address: Option<String>,
    pub user_agent: Option<String>,
    pub session_id: Option<String>,
    pub device_info: Option<serde_json::Value>,
    pub details: Option<serde_json::Value>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct GetLogsRequest {
    pub file_id: Option<u64>,
    pub folder_id: Option<u64>,
    pub operator_id: Option<u64>,
    pub operation: Option<Operation>,
    pub start_time: Option<DateTimeUtc>,
    pub end_time: Option<DateTimeUtc>,
    pub page: Option<u32>,
    pub page_size: Option<u32>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct SearchLogsRequest {
    pub query: String,
    pub operator_id: Option<u64>,
    pub start_time: Option<DateTimeUtc>,
    pub end_time: Option<DateTimeUtc>,
    pub page: Option<u32>,
    pub page_size: Option<u32>,
}
