-- ============================================================================
-- Rust文件管理系统数据库初始化脚本
-- 数据库名: CCBooks
-- 执行方式: mysql -u root -p < DDL.SQL
-- 或者: mysql -u root -p -e "source DDL.SQL"
-- ============================================================================
-- 注意事项:
-- 1. 需要MySQL 8.0+版本支持
-- 2. 需要相应的数据库用户权限
-- 3. 脚本包含数据库创建、外键约束和初始化数据
-- 4. 可以重复执行（使用IF NOT EXISTS和INSERT IGNORE）
-- ============================================================================

-- 设置字符集和SQL模式
SET NAMES utf8mb4;
SET FOREIGN_KEY_CHECKS = 0;

-- 创建数据库（如果不存在）
CREATE DATABASE IF NOT EXISTS `CCBooks` CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci;

-- 使用数据库
USE `CCBooks`;

-- ============================================================================
-- 基础表（无外键依赖，按创建顺序排列）
-- ============================================================================

-- 用户表（最基础的表，其他表都依赖它）
CREATE TABLE IF NOT EXISTS `user` (
  `id` bigint unsigned NOT NULL AUTO_INCREMENT COMMENT '用户ID，主键',
  `username` varchar(50) COLLATE utf8mb4_unicode_ci NOT NULL COMMENT '用户名，唯一标识',
  `email` varchar(255) COLLATE utf8mb4_unicode_ci DEFAULT NULL COMMENT '邮箱地址',
  `phone` varchar(20) COLLATE utf8mb4_unicode_ci DEFAULT NULL COMMENT '手机号码',
  `password_hash` varchar(255) COLLATE utf8mb4_unicode_ci NOT NULL COMMENT '密码哈希值（使用Argon2）',
  `nick_name` varchar(100) COLLATE utf8mb4_unicode_ci DEFAULT NULL COMMENT '用户昵称',
  `avatar` varchar(1024) COLLATE utf8mb4_unicode_ci DEFAULT NULL COMMENT '头像URL路径',
  `role` enum('super_admin','admin','moderator','user','guest') COLLATE utf8mb4_unicode_ci NOT NULL DEFAULT 'user' COMMENT '用户角色：super_admin-超级管理员，admin-管理员，moderator-版主，user-普通用户，guest-访客',
  `status` enum('active','inactive','banned','pending_verification','suspended') COLLATE utf8mb4_unicode_ci NOT NULL DEFAULT 'active' COMMENT '用户状态：active-活跃，inactive-未激活，banned-已封禁，pending_verification-待验证，suspended-暂停',
  `email_verified` tinyint(1) NOT NULL DEFAULT '0' COMMENT '邮箱是否已验证：0-未验证，1-已验证',
  `phone_verified` tinyint(1) NOT NULL DEFAULT '0' COMMENT '手机号是否已验证：0-未验证，1-已验证',
  `login_attempts` int unsigned NOT NULL DEFAULT '0' COMMENT '连续登录失败次数',
  `locked_until` datetime DEFAULT NULL COMMENT '账户锁定到期时间',
  `last_login` datetime DEFAULT NULL COMMENT '最后登录时间',
  `last_login_ip` varchar(45) COLLATE utf8mb4_unicode_ci DEFAULT NULL COMMENT '最后登录IP',
  `password_changed_at` datetime DEFAULT NULL COMMENT '密码最后修改时间',
  `password_reset_token` varchar(255) COLLATE utf8mb4_unicode_ci DEFAULT NULL COMMENT '密码重置令牌',
  `password_reset_expires` datetime DEFAULT NULL COMMENT '密码重置令牌过期时间',
  `two_factor_enabled` tinyint(1) NOT NULL DEFAULT '0' COMMENT '是否启用两步验证',
  `two_factor_secret` varchar(255) COLLATE utf8mb4_unicode_ci DEFAULT NULL COMMENT '两步验证密钥',
  `preferences` json DEFAULT NULL COMMENT '用户偏好设置（JSON格式）',
  `storage_quota` bigint unsigned DEFAULT '1073741824' COMMENT '存储配额（字节，默认1GB）',
  `storage_used` bigint unsigned DEFAULT '0' COMMENT '已使用存储空间（字节）',
  `created_at` datetime NOT NULL DEFAULT CURRENT_TIMESTAMP COMMENT '创建时间',
  `updated_at` datetime NOT NULL DEFAULT CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP COMMENT '更新时间',
  `deleted_at` datetime DEFAULT NULL COMMENT '软删除时间',
  `extra_info` json DEFAULT NULL COMMENT '扩展信息（JSON格式）',
  PRIMARY KEY (`id`),
  UNIQUE KEY `uk_username` (`username`),
  UNIQUE KEY `uk_email` (`email`),
  UNIQUE KEY `uk_phone` (`phone`),
  UNIQUE KEY `uk_password_reset_token` (`password_reset_token`),
  KEY `idx_role_status` (`role`,`status`) COMMENT '角色和状态复合索引，用于权限查询',
  KEY `idx_status` (`status`) COMMENT '状态索引',
  KEY `idx_email_verified` (`email_verified`) COMMENT '邮箱验证状态索引',
  KEY `idx_phone_verified` (`phone_verified`) COMMENT '手机号验证状态索引',
  KEY `idx_last_login` (`last_login`) COMMENT '最后登录时间索引，用于活跃用户查询',
  KEY `idx_created_at` (`created_at`) COMMENT '创建时间索引，用于用户统计',
  KEY `idx_locked_until` (`locked_until`) COMMENT '账户锁定到期时间索引',
  KEY `idx_password_reset_expires` (`password_reset_expires`) COMMENT '密码重置过期时间索引'
) ENGINE=InnoDB AUTO_INCREMENT=13 DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci COMMENT='用户表';

-- 用户组表（用于更细粒度的权限控制）
CREATE TABLE IF NOT EXISTS `user_group` (
  `id` bigint unsigned NOT NULL AUTO_INCREMENT COMMENT '用户组ID，主键',
  `name` varchar(100) COLLATE utf8mb4_unicode_ci NOT NULL COMMENT '组名',
  `description` text COLLATE utf8mb4_unicode_ci COMMENT '组描述',
  `permissions` json NOT NULL COMMENT '组权限配置（JSON格式）',
  `max_storage` bigint unsigned DEFAULT NULL COMMENT '组最大存储空间（字节）',
  `max_file_size` bigint unsigned DEFAULT NULL COMMENT '组最大单文件大小（字节）',
  `created_at` datetime NOT NULL DEFAULT CURRENT_TIMESTAMP COMMENT '创建时间',
  `updated_at` datetime NOT NULL DEFAULT CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP COMMENT '更新时间',
  PRIMARY KEY (`id`),
  UNIQUE KEY `uk_name` (`name`),
  KEY `idx_created_at` (`created_at`) COMMENT '创建时间索引'
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci COMMENT='用户组表';

-- 用户组成员表
CREATE TABLE IF NOT EXISTS `user_group_member` (
  `id` bigint unsigned NOT NULL AUTO_INCREMENT COMMENT '成员ID，主键',
  `user_id` bigint unsigned NOT NULL COMMENT '用户ID',
  `group_id` bigint unsigned NOT NULL COMMENT '组ID',
  `role_in_group` enum('owner','admin','member') COLLATE utf8mb4_unicode_ci NOT NULL DEFAULT 'member' COMMENT '在组内的角色',
  `joined_at` datetime NOT NULL DEFAULT CURRENT_TIMESTAMP COMMENT '加入时间',
  PRIMARY KEY (`id`),
  UNIQUE KEY `uk_user_group` (`user_id`,`group_id`),
  KEY `idx_user_id` (`user_id`) COMMENT '用户ID索引',
  KEY `idx_group_id` (`group_id`) COMMENT '组ID索引',
  KEY `idx_role_in_group` (`role_in_group`) COMMENT '组内角色索引'
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci COMMENT='用户组成员表';

-- 文件分片临时表（独立表，无外键依赖）
CREATE TABLE IF NOT EXISTS `file_chunk_temp` (
  `id` bigint unsigned NOT NULL AUTO_INCREMENT COMMENT '临时记录ID，主键',
  `upload_id` varchar(36) COLLATE utf8mb4_unicode_ci NOT NULL COMMENT '上传ID（UUID）',
  `chunk_index` int unsigned NOT NULL COMMENT '分片索引',
  `uuid_filename` varchar(36) COLLATE utf8mb4_unicode_ci NOT NULL COMMENT '分片UUID文件名',
  `file_path` varchar(1024) COLLATE utf8mb4_unicode_ci NOT NULL COMMENT '分片文件完整路径',
  `size` bigint unsigned NOT NULL DEFAULT '0' COMMENT '分片大小（字节）',
  `hash_blake3` char(64) COLLATE utf8mb4_unicode_ci NOT NULL COMMENT '文件Blake3哈希值',
  `created_at` datetime NOT NULL DEFAULT CURRENT_TIMESTAMP COMMENT '创建时间',
  PRIMARY KEY (`id`),
  UNIQUE KEY `uk_upload_chunk` (`upload_id`, `chunk_index`) COMMENT '上传ID和分片索引唯一约束',
  KEY `idx_upload_id` (`upload_id`) COMMENT '上传ID索引，用于查询上传的所有分片',
  KEY `idx_hash_blake3` (`hash_blake3`) COMMENT 'Blake3哈希索引，用于秒传检查',
  KEY `idx_created_at` (`created_at`) COMMENT '创建时间索引，用于清理过期数据'
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci COMMENT='文件分片临时表';

-- ============================================================================
-- 业务表（有外键依赖，按依赖顺序创建）
-- ============================================================================

-- 文件表（依赖user表）
CREATE TABLE IF NOT EXISTS `file` (
  `id` bigint unsigned NOT NULL AUTO_INCREMENT COMMENT '文件ID，主键',
  `name` varchar(255) COLLATE utf8mb4_unicode_ci NOT NULL COMMENT '原始文件名',
  `original_name` varchar(255) COLLATE utf8mb4_unicode_ci DEFAULT NULL COMMENT '上传时的原始文件名',
  `extension` varchar(20) COLLATE utf8mb4_unicode_ci DEFAULT NULL COMMENT '文件扩展名',
  `size` bigint unsigned DEFAULT '0' COMMENT '文件大小（字节）',
  `mime_type` varchar(100) COLLATE utf8mb4_unicode_ci DEFAULT NULL COMMENT 'MIME类型',
  `hash_blake3` char(64) COLLATE utf8mb4_unicode_ci NOT NULL COMMENT 'Blake3哈希值，用于文件去重和完整性校验',
  `hash_md5` char(32) COLLATE utf8mb4_unicode_ci DEFAULT NULL COMMENT 'MD5哈希值，兼容性支持',
  `chunk_count` int unsigned NOT NULL COMMENT '分片数量',
  `chunk_size` int unsigned NOT NULL COMMENT '分片大小（字节）',
  `chunk_order` json NOT NULL COMMENT '分片顺序映射（乱序存储的索引映射）',
  `thumbnail_path` varchar(1024) COLLATE utf8mb4_unicode_ci DEFAULT NULL COMMENT '缩略图存储路径',
  `hls_path` varchar(1024) COLLATE utf8mb4_unicode_ci DEFAULT NULL COMMENT 'HLS流媒体存储路径',
  `hls_status` enum('pending','processing','completed','failed') COLLATE utf8mb4_unicode_ci DEFAULT 'pending' COMMENT 'HLS生成状态',
  `preview_status` enum('pending','processing','completed','failed') COLLATE utf8mb4_unicode_ci DEFAULT 'pending' COMMENT '预览生成状态',
  `width` int unsigned DEFAULT NULL COMMENT '图片/视频宽度',
  `height` int unsigned DEFAULT NULL COMMENT '图片/视频高度',
  `duration` int unsigned DEFAULT NULL COMMENT '视频/音频时长（秒）',
  `pages` int unsigned DEFAULT NULL COMMENT 'PDF/文档页数',
  `encoding` varchar(50) COLLATE utf8mb4_unicode_ci DEFAULT NULL COMMENT '文件编码（如UTF-8）',
  `compression` varchar(50) COLLATE utf8mb4_unicode_ci DEFAULT NULL COMMENT '压缩格式',
  `quality` int unsigned DEFAULT NULL COMMENT '质量分数（0-100）',
  `is_public` tinyint(1) NOT NULL DEFAULT '0' COMMENT '是否公开分享：0-私有，1-公开',
  `share_token` varchar(255) COLLATE utf8mb4_unicode_ci DEFAULT NULL COMMENT '公开分享令牌',
  `share_expires` datetime DEFAULT NULL COMMENT '分享过期时间',
  `download_count` bigint unsigned DEFAULT '0' COMMENT '下载次数',
  `view_count` bigint unsigned DEFAULT '0' COMMENT '查看次数',
  `version` int unsigned NOT NULL DEFAULT '1' COMMENT '文件版本号',
  `parent_version_id` bigint unsigned DEFAULT NULL COMMENT '父版本文件ID',
  `status` enum('uploading','processing','completed','failed','corrupted') COLLATE utf8mb4_unicode_ci NOT NULL DEFAULT 'uploading' COMMENT '文件状态',
  `deleted` tinyint unsigned NOT NULL DEFAULT '0' COMMENT '删除状态：0-正常，1-已删除（回收站），2-永久删除',
  `deleted_at` datetime DEFAULT NULL COMMENT '删除时间',
  `expires_at` datetime DEFAULT NULL COMMENT '文件过期时间',
  `folder_id` bigint unsigned DEFAULT NULL COMMENT '所属文件夹ID',
  `global_status` enum('active','deleted','corrupted') NOT NULL DEFAULT 'active' COMMENT '文件全局状态',
  `delete_count` int unsigned NOT NULL DEFAULT '0' COMMENT '删除此文件的用户数量',
  `created_at` datetime NOT NULL DEFAULT CURRENT_TIMESTAMP COMMENT '创建时间',
  `updated_at` datetime NOT NULL DEFAULT CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP COMMENT '更新时间',
  `accessed_at` datetime DEFAULT NULL COMMENT '最后访问时间',
  `extra_info` json DEFAULT NULL COMMENT '扩展信息（JSON格式）',
  PRIMARY KEY (`id`),
  UNIQUE KEY `uk_hash_blake3` (`hash_blake3`) COMMENT 'Blake3哈希唯一索引，防止重复文件',
  UNIQUE KEY `uk_share_token` (`share_token`) COMMENT '分享令牌唯一索引',
  KEY `idx_global_status` (`global_status`) COMMENT '全局状态索引',
  KEY `idx_created_at` (`created_at`) COMMENT '创建时间索引',
  KEY `idx_folder_id` (`folder_id`) COMMENT '文件夹索引',
  KEY `idx_deleted_at` (`deleted`,`deleted_at`) COMMENT '删除状态和时间索引',
  KEY `idx_status` (`status`) COMMENT '文件状态索引',
  KEY `idx_is_public` (`is_public`) COMMENT '公开状态索引',
  KEY `idx_share_expires` (`share_expires`) COMMENT '分享过期时间索引',
  KEY `idx_expires_at` (`expires_at`) COMMENT '文件过期时间索引',
  KEY `idx_created_at` (`created_at`) COMMENT '创建时间索引',
  KEY `idx_updated_at` (`updated_at`) COMMENT '更新时间索引',
  KEY `idx_accessed_at` (`accessed_at`) COMMENT '访问时间索引',
  KEY `idx_mime_type` (`mime_type`) COMMENT 'MIME类型索引',
  KEY `idx_extension` (`extension`) COMMENT '扩展名索引',
  KEY `idx_size_range` (`size`) COMMENT '文件大小索引，用于范围查询',
  KEY `idx_name` (`name`(191)) COMMENT '文件名索引（前缀索引）',
  KEY `idx_hash_md5` (`hash_md5`) COMMENT 'MD5哈希索引，兼容性支持',
  KEY `idx_download_count` (`download_count`) COMMENT '下载次数索引',
  KEY `idx_view_count` (`view_count`) COMMENT '查看次数索引',
  KEY `idx_folder_deleted` (`folder_id`,`deleted`) COMMENT '文件夹删除状态复合索引'
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci COMMENT='文件表';

-- 文件夹表（文件系统的目录结构）
CREATE TABLE IF NOT EXISTS `file_folder` (
  `id` bigint unsigned NOT NULL AUTO_INCREMENT COMMENT '文件夹ID，主键',
  `name` varchar(255) COLLATE utf8mb4_unicode_ci NOT NULL COMMENT '文件夹名称',
  `parent_id` bigint unsigned DEFAULT NULL COMMENT '父文件夹ID，NULL表示根目录',
  `owner_id` bigint unsigned NOT NULL COMMENT '所有者ID',
  `path` varchar(2048) COLLATE utf8mb4_unicode_ci NOT NULL COMMENT '完整路径',
  `level` int unsigned NOT NULL DEFAULT '1' COMMENT '目录层级',
  `is_shared` tinyint(1) NOT NULL DEFAULT '0' COMMENT '是否共享文件夹',
  `share_token` varchar(255) COLLATE utf8mb4_unicode_ci DEFAULT NULL COMMENT '共享令牌',
  `share_expires` datetime DEFAULT NULL COMMENT '共享过期时间',
  `color` varchar(7) COLLATE utf8mb4_unicode_ci DEFAULT NULL COMMENT '文件夹颜色标识',
  `icon` varchar(100) COLLATE utf8mb4_unicode_ci DEFAULT NULL COMMENT '文件夹图标',
  `sort_order` int DEFAULT '0' COMMENT '排序顺序',
  `created_at` datetime NOT NULL DEFAULT CURRENT_TIMESTAMP COMMENT '创建时间',
  `updated_at` datetime NOT NULL DEFAULT CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP COMMENT '更新时间',
  `deleted_at` datetime DEFAULT NULL COMMENT '软删除时间',
  PRIMARY KEY (`id`),
  UNIQUE KEY `uk_owner_parent_name` (`owner_id`,`parent_id`,`name`) COMMENT '同一用户同一父目录下文件夹名唯一',
  UNIQUE KEY `uk_share_token` (`share_token`) COMMENT '共享令牌唯一',
  KEY `idx_owner_id` (`owner_id`) COMMENT '所有者索引',
  KEY `idx_parent_id` (`parent_id`) COMMENT '父文件夹索引',
  KEY `idx_path` (`path`(255)) COMMENT '路径前缀索引',
  KEY `idx_is_shared` (`is_shared`) COMMENT '共享状态索引',
  KEY `idx_share_expires` (`share_expires`) COMMENT '共享过期时间索引',
  KEY `idx_created_at` (`created_at`) COMMENT '创建时间索引'
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci COMMENT='文件夹表';

-- 文件版本表（支持文件版本控制）
CREATE TABLE IF NOT EXISTS `file_version` (
  `id` bigint unsigned NOT NULL AUTO_INCREMENT COMMENT '版本ID，主键',
  `file_id` bigint unsigned NOT NULL COMMENT '原始文件ID',
  `version_number` int unsigned NOT NULL COMMENT '版本号',
  `name` varchar(255) COLLATE utf8mb4_unicode_ci NOT NULL COMMENT '版本文件名',
  `size` bigint unsigned NOT NULL COMMENT '版本文件大小',
  `hash_blake3` char(64) COLLATE utf8mb4_unicode_ci NOT NULL COMMENT '版本文件哈希',
  `storage_path` varchar(1024) COLLATE utf8mb4_unicode_ci NOT NULL COMMENT '存储路径',
  `change_reason` text COLLATE utf8mb4_unicode_ci COMMENT '版本变更原因',
  `created_by` bigint unsigned NOT NULL COMMENT '创建者ID',
  `created_at` datetime NOT NULL DEFAULT CURRENT_TIMESTAMP COMMENT '创建时间',
  PRIMARY KEY (`id`),
  UNIQUE KEY `uk_file_version` (`file_id`,`version_number`) COMMENT '文件版本唯一约束',
  KEY `idx_file_id` (`file_id`) COMMENT '文件ID索引',
  KEY `idx_created_by` (`created_by`) COMMENT '创建者索引',
  KEY `idx_created_at` (`created_at`) COMMENT '创建时间索引'
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci COMMENT='文件版本表';

-- 文件访问控制列表(ACL)
CREATE TABLE IF NOT EXISTS `file_acl` (
  `id` bigint unsigned NOT NULL AUTO_INCREMENT COMMENT 'ACL ID，主键',
  `resource_type` enum('file','folder','tag','category') COLLATE utf8mb4_unicode_ci NOT NULL COMMENT '资源类型',
  `resource_id` bigint unsigned NOT NULL COMMENT '资源ID',
  `grantee_type` enum('user','group','public') COLLATE utf8mb4_unicode_ci NOT NULL COMMENT '被授权者类型',
  `grantee_id` bigint unsigned DEFAULT NULL COMMENT '被授权者ID（用户或组ID）',
  `permissions` json NOT NULL COMMENT '权限配置（JSON格式：read, write, delete, share等）',
  `granted_by` bigint unsigned NOT NULL COMMENT '授权者ID',
  `expires_at` datetime DEFAULT NULL COMMENT '权限过期时间',
  `created_at` datetime NOT NULL DEFAULT CURRENT_TIMESTAMP COMMENT '创建时间',
  `updated_at` datetime NOT NULL DEFAULT CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP COMMENT '更新时间',
  PRIMARY KEY (`id`),
  UNIQUE KEY `uk_resource_grantee` (`resource_type`,`resource_id`,`grantee_type`,`grantee_id`) COMMENT '资源-被授权者唯一约束',
  KEY `idx_resource` (`resource_type`,`resource_id`) COMMENT '资源索引',
  KEY `idx_grantee` (`grantee_type`,`grantee_id`) COMMENT '被授权者索引',
  KEY `idx_granted_by` (`granted_by`) COMMENT '授权者索引',
  KEY `idx_expires_at` (`expires_at`) COMMENT '过期时间索引'
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci COMMENT='文件访问控制列表';

-- 文件标签表（依赖user表）
CREATE TABLE IF NOT EXISTS `file_tag` (
  `id` bigint unsigned NOT NULL AUTO_INCREMENT COMMENT '标签ID，主键',
  `name` varchar(100) COLLATE utf8mb4_unicode_ci NOT NULL COMMENT '标签名称',
  `color` varchar(7) COLLATE utf8mb4_unicode_ci DEFAULT NULL COMMENT '标签颜色（十六进制，如#FF5733）',
  `owner_id` bigint unsigned NOT NULL COMMENT '标签所有者ID',
  `created_at` datetime NOT NULL DEFAULT CURRENT_TIMESTAMP COMMENT '创建时间',
  `updated_at` datetime NOT NULL DEFAULT CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP COMMENT '更新时间',
  PRIMARY KEY (`id`),
  UNIQUE KEY `uk_owner_name` (`owner_id`,`name`) COMMENT '用户标签名称唯一约束，同一用户下标签名称不能重复',
  KEY `idx_owner_id` (`owner_id`) COMMENT '所有者索引，用于查询用户的标签列表',
  KEY `idx_owner_created` (`owner_id`,`created_at`) COMMENT '所有者和创建时间复合索引，用于查询用户标签列表'
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci COMMENT='标签表';

-- 文件分类表（依赖user表，可自引用）
CREATE TABLE IF NOT EXISTS `file_category` (
  `id` bigint unsigned NOT NULL AUTO_INCREMENT COMMENT '分类ID，主键',
  `name` varchar(255) COLLATE utf8mb4_unicode_ci NOT NULL COMMENT '分类名称',
  `parent_id` bigint unsigned DEFAULT NULL COMMENT '父分类ID，NULL表示顶级分类',
  `owner_id` bigint unsigned NOT NULL COMMENT '分类所有者ID',
  `description` text COLLATE utf8mb4_unicode_ci COMMENT '分类描述',
  `sort_order` int unsigned DEFAULT '0' COMMENT '排序顺序，数字越小越靠前',
  `created_at` datetime NOT NULL DEFAULT CURRENT_TIMESTAMP COMMENT '创建时间',
  `updated_at` datetime NOT NULL DEFAULT CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP COMMENT '更新时间',
  PRIMARY KEY (`id`),
  UNIQUE KEY `uk_owner_parent_name` (`owner_id`,`parent_id`,`name`) COMMENT '用户父分类名称唯一约束，同一用户下同一父分类下分类名称不能重复',
  KEY `idx_owner_id` (`owner_id`) COMMENT '所有者索引，用于查询用户的分类列表',
  KEY `idx_parent_id` (`parent_id`) COMMENT '父分类索引，用于查询子分类',
  KEY `idx_owner_parent_sort` (`owner_id`,`parent_id`,`sort_order`) COMMENT '所有者、父分类和排序复合索引，用于查询用户同级分类',
  KEY `idx_owner_created` (`owner_id`,`created_at`) COMMENT '所有者和创建时间复合索引，用于查询用户分类列表',
  KEY `idx_sort_order` (`sort_order`) COMMENT '排序索引'
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci COMMENT='文件分类表';

-- ============================================================================
-- 关联表（依赖多个表）
-- ============================================================================

-- 文件标签关联表（依赖file和file_tag表）
CREATE TABLE IF NOT EXISTS `file_tag_relation` (
  `id` bigint unsigned NOT NULL AUTO_INCREMENT COMMENT '关联ID，主键',
  `file_id` bigint unsigned NOT NULL COMMENT '文件ID',
  `tag_id` bigint unsigned NOT NULL COMMENT '标签ID',
  `created_at` datetime NOT NULL DEFAULT CURRENT_TIMESTAMP COMMENT '创建时间',
  PRIMARY KEY (`id`),
  UNIQUE KEY `uk_file_tag` (`file_id`,`tag_id`) COMMENT '文件标签唯一约束，防止重复关联',
  KEY `idx_file_id` (`file_id`) COMMENT '文件ID索引，用于查询文件的所有标签',
  KEY `idx_tag_id` (`tag_id`) COMMENT '标签ID索引，用于查询标签下的所有文件'
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci COMMENT='文件标签关联表';

-- 文件分类关联表（依赖file和file_category表）
CREATE TABLE IF NOT EXISTS `file_category_relation` (
  `id` bigint unsigned NOT NULL AUTO_INCREMENT COMMENT '关联ID，主键',
  `file_id` bigint unsigned NOT NULL COMMENT '文件ID',
  `category_id` bigint unsigned NOT NULL COMMENT '分类ID',
  `created_at` datetime NOT NULL DEFAULT CURRENT_TIMESTAMP COMMENT '关联创建时间',
  PRIMARY KEY (`id`),
  UNIQUE KEY `uk_file_category` (`file_id`,`category_id`) COMMENT '文件分类唯一约束，防止重复关联',
  KEY `idx_file_id` (`file_id`) COMMENT '文件ID索引，用于查询文件的所有分类',
  KEY `idx_category_id` (`category_id`) COMMENT '分类ID索引，用于查询分类下的所有文件'
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci COMMENT='文件分类关联表';

-- 文件收藏表（依赖file和user表）
CREATE TABLE IF NOT EXISTS `file_favorite` (
  `id` bigint unsigned NOT NULL AUTO_INCREMENT COMMENT '收藏ID，主键',
  `file_id` bigint unsigned NOT NULL COMMENT '文件ID',
  `user_id` bigint unsigned NOT NULL COMMENT '用户ID',
  `created_at` datetime NOT NULL DEFAULT CURRENT_TIMESTAMP COMMENT '收藏时间',
  PRIMARY KEY (`id`),
  UNIQUE KEY `uk_file_user` (`file_id`,`user_id`) COMMENT '文件用户唯一约束，防止重复收藏',
  KEY `idx_user_created` (`user_id`,`created_at`) COMMENT '用户ID和时间复合索引，用于查询用户的收藏列表'
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci COMMENT='文件收藏表';

-- 用户文件关系表（多用户文件共享的核心表）
CREATE TABLE IF NOT EXISTS `file_user` (
  `id` bigint unsigned NOT NULL AUTO_INCREMENT COMMENT '关系ID，主键',
  `file_id` bigint unsigned NOT NULL COMMENT '文件ID',
  `user_id` bigint unsigned NOT NULL COMMENT '用户ID',
  `user_role` enum('owner','uploader','editor','viewer') NOT NULL DEFAULT 'viewer' COMMENT '用户在文件中的角色',
  `added_by` bigint unsigned DEFAULT NULL COMMENT '添加者ID',
  `added_at` datetime NOT NULL DEFAULT CURRENT_TIMESTAMP COMMENT '添加时间',
  `is_deleted` tinyint(1) NOT NULL DEFAULT '0' COMMENT '用户删除状态：0-未删除，1-回收站，2-永久删除(不再显示)',
  `deleted_at` datetime DEFAULT NULL COMMENT '用户删除时间',
  `deleted_reason` varchar(255) COLLATE utf8mb4_unicode_ci DEFAULT NULL COMMENT '删除原因',
  `permanently_deleted_at` datetime DEFAULT NULL COMMENT '用户永久删除时间',
  `permissions` json DEFAULT NULL COMMENT '用户对文件的具体权限',
  PRIMARY KEY (`id`),
  UNIQUE KEY `uk_file_user` (`file_id`,`user_id`) COMMENT '文件用户唯一关系',
  KEY `idx_file_id` (`file_id`) COMMENT '文件ID索引',
  KEY `idx_user_id` (`user_id`) COMMENT '用户ID索引',
  KEY `idx_user_deleted` (`user_id`,`is_deleted`) COMMENT '用户删除状态索引',
  KEY `idx_file_deleted` (`file_id`,`is_deleted`) COMMENT '文件删除状态索引'
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci COMMENT='用户文件关系表';

-- 文件操作日志表（依赖file和user表）
CREATE TABLE IF NOT EXISTS `file_operation_log` (
  `id` bigint unsigned NOT NULL AUTO_INCREMENT COMMENT '日志ID，主键',
  `file_id` bigint unsigned DEFAULT NULL COMMENT '文件ID',
  `folder_id` bigint unsigned DEFAULT NULL COMMENT '文件夹ID',
  `operation` enum('upload','delete','modify','favorite','share','move','download','view','restore','permanent_delete','rename','copy','create_folder','delete_folder','share_folder','unshare','grant_permission','revoke_permission','login','logout','password_change','profile_update','bulk_operation') COLLATE utf8mb4_unicode_ci NOT NULL COMMENT '操作类型',
  `operator_id` bigint unsigned DEFAULT NULL COMMENT '操作者ID，NULL表示系统操作',
  `target_user_id` bigint unsigned DEFAULT NULL COMMENT '操作目标用户ID（用于管理员操作）',
  `ip_address` varchar(45) COLLATE utf8mb4_unicode_ci DEFAULT NULL COMMENT '操作者IP地址（支持IPv6）',
  `user_agent` varchar(512) COLLATE utf8mb4_unicode_ci DEFAULT NULL COMMENT '用户代理信息',
  `session_id` varchar(255) COLLATE utf8mb4_unicode_ci DEFAULT NULL COMMENT '会话ID',
  `device_info` json DEFAULT NULL COMMENT '设备信息（JSON格式）',
  `location` json DEFAULT NULL COMMENT '地理位置信息（JSON格式）',
  `old_value` json DEFAULT NULL COMMENT '操作前的值',
  `new_value` json DEFAULT NULL COMMENT '操作后的值',
  `details` json DEFAULT NULL COMMENT '操作详情（JSON格式）',
  `status` enum('success','failed','partial_success') COLLATE utf8mb4_unicode_ci NOT NULL DEFAULT 'success' COMMENT '操作状态',
  `error_message` text COLLATE utf8mb4_unicode_ci COMMENT '错误信息',
  `processing_time_ms` int unsigned DEFAULT NULL COMMENT '处理耗时（毫秒）',
  `created_at` datetime NOT NULL DEFAULT CURRENT_TIMESTAMP COMMENT '操作时间',
  PRIMARY KEY (`id`),
  KEY `idx_file_created` (`file_id`,`created_at`) COMMENT '文件ID和时间复合索引',
  KEY `idx_folder_created` (`folder_id`,`created_at`) COMMENT '文件夹ID和时间复合索引',
  KEY `idx_operator_created` (`operator_id`,`created_at`) COMMENT '操作者ID和时间复合索引',
  KEY `idx_operation_created` (`operation`,`created_at`) COMMENT '操作类型和时间复合索引',
  KEY `idx_target_user_created` (`target_user_id`,`created_at`) COMMENT '目标用户和时间复合索引',
  KEY `idx_ip_created` (`ip_address`,`created_at`) COMMENT 'IP和时间复合索引',
  KEY `idx_session_created` (`session_id`,`created_at`) COMMENT '会话和时间复合索引',
  KEY `idx_status_created` (`status`,`created_at`) COMMENT '状态和时间复合索引',
  KEY `idx_created_at` (`created_at`) COMMENT '时间索引，用于范围查询'
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci COMMENT='文件操作日志表';

-- 用户登录日志表
CREATE TABLE IF NOT EXISTS `user_login_log` (
  `id` bigint unsigned NOT NULL AUTO_INCREMENT COMMENT '登录日志ID，主键',
  `user_id` bigint unsigned NOT NULL COMMENT '用户ID',
  `login_type` enum('password','two_factor','remember_me','api_token','oauth') COLLATE utf8mb4_unicode_ci NOT NULL COMMENT '登录方式',
  `login_result` enum('success','failed','blocked','expired') COLLATE utf8mb4_unicode_ci NOT NULL COMMENT '登录结果',
  `ip_address` varchar(45) COLLATE utf8mb4_unicode_ci DEFAULT NULL COMMENT '登录IP',
  `user_agent` varchar(512) COLLATE utf8mb4_unicode_ci DEFAULT NULL COMMENT '用户代理',
  `device_info` json DEFAULT NULL COMMENT '设备信息',
  `location` json DEFAULT NULL COMMENT '地理位置',
  `failure_reason` varchar(255) COLLATE utf8mb4_unicode_ci DEFAULT NULL COMMENT '失败原因',
  `session_id` varchar(255) COLLATE utf8mb4_unicode_ci DEFAULT NULL COMMENT '会话ID',
  `created_at` datetime NOT NULL DEFAULT CURRENT_TIMESTAMP COMMENT '登录时间',
  PRIMARY KEY (`id`),
  KEY `idx_user_created` (`user_id`,`created_at`) COMMENT '用户和时间复合索引',
  KEY `idx_ip_created` (`ip_address`,`created_at`) COMMENT 'IP和时间复合索引',
  KEY `idx_login_result_created` (`login_result`,`created_at`) COMMENT '登录结果和时间复合索引',
  KEY `idx_session_created` (`session_id`,`created_at`) COMMENT '会话和时间复合索引',
  KEY `idx_created_at` (`created_at`) COMMENT '时间索引'
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci COMMENT='用户登录日志表';

-- 系统配置表
CREATE TABLE IF NOT EXISTS `system_config` (
  `id` bigint unsigned NOT NULL AUTO_INCREMENT COMMENT '配置ID，主键',
  `config_key` varchar(255) COLLATE utf8mb4_unicode_ci NOT NULL COMMENT '配置键',
  `config_value` json NOT NULL COMMENT '配置值（JSON格式）',
  `description` text COLLATE utf8mb4_unicode_ci COMMENT '配置描述',
  `config_type` enum('system','user_default','group_default','feature_flag') COLLATE utf8mb4_unicode_ci NOT NULL DEFAULT 'system' COMMENT '配置类型',
  `is_public` tinyint(1) NOT NULL DEFAULT '0' COMMENT '是否公开配置',
  `updated_by` bigint unsigned DEFAULT NULL COMMENT '最后更新者ID',
  `created_at` datetime NOT NULL DEFAULT CURRENT_TIMESTAMP COMMENT '创建时间',
  `updated_at` datetime NOT NULL DEFAULT CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP COMMENT '更新时间',
  PRIMARY KEY (`id`),
  UNIQUE KEY `uk_config_key` (`config_key`),
  KEY `idx_config_type` (`config_type`) COMMENT '配置类型索引',
  KEY `idx_is_public` (`is_public`) COMMENT '公开状态索引',
  KEY `idx_updated_by` (`updated_by`) COMMENT '更新者索引'
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci COMMENT='系统配置表';

-- 文件回收站表
CREATE TABLE IF NOT EXISTS `file_recycle_bin` (
  `id` bigint unsigned NOT NULL AUTO_INCREMENT COMMENT '回收站记录ID，主键',
  `file_id` bigint unsigned NOT NULL COMMENT '原始文件ID',
  `owner_id` bigint unsigned NOT NULL COMMENT '文件所有者ID',
  `original_path` varchar(1024) COLLATE utf8mb4_unicode_ci NOT NULL COMMENT '原始路径',
  `file_name` varchar(255) COLLATE utf8mb4_unicode_ci NOT NULL COMMENT '文件名',
  `file_size` bigint unsigned NOT NULL COMMENT '文件大小',
  `deleted_reason` varchar(255) COLLATE utf8mb4_unicode_ci DEFAULT NULL COMMENT '删除原因',
  `auto_delete_at` datetime DEFAULT NULL COMMENT '自动永久删除时间',
  `restore_token` varchar(255) COLLATE utf8mb4_unicode_ci DEFAULT NULL COMMENT '恢复令牌',
  `created_at` datetime NOT NULL DEFAULT CURRENT_TIMESTAMP COMMENT '删除时间',
  PRIMARY KEY (`id`),
  UNIQUE KEY `uk_file_id` (`file_id`) COMMENT '文件ID唯一约束',
  UNIQUE KEY `uk_restore_token` (`restore_token`) COMMENT '恢复令牌唯一',
  KEY `idx_owner_created` (`owner_id`,`created_at`) COMMENT '所有者和删除时间复合索引',
  KEY `idx_auto_delete_at` (`auto_delete_at`) COMMENT '自动删除时间索引',
  KEY `idx_created_at` (`created_at`) COMMENT '删除时间索引'
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci COMMENT='文件回收站表';

-- ============================================================================
-- 外键约束（在所有表创建完成后添加）
-- ============================================================================

-- 用户组成员表外键
ALTER TABLE `user_group_member` ADD CONSTRAINT `fk_user_group_member_user` FOREIGN KEY (`user_id`) REFERENCES `user` (`id`) ON DELETE CASCADE ON UPDATE CASCADE;
ALTER TABLE `user_group_member` ADD CONSTRAINT `fk_user_group_member_group` FOREIGN KEY (`group_id`) REFERENCES `user_group` (`id`) ON DELETE CASCADE ON UPDATE CASCADE;

-- 文件表外键（文件本身不再有owner_id，通过file_user表管理）
ALTER TABLE `file` ADD CONSTRAINT `fk_file_folder` FOREIGN KEY (`folder_id`) REFERENCES `file_folder` (`id`) ON DELETE SET NULL ON UPDATE CASCADE;

-- 用户文件关系表外键
ALTER TABLE `file_user` ADD CONSTRAINT `fk_file_user_file` FOREIGN KEY (`file_id`) REFERENCES `file` (`id`) ON DELETE CASCADE ON UPDATE CASCADE;
ALTER TABLE `file_user` ADD CONSTRAINT `fk_file_user_user` FOREIGN KEY (`user_id`) REFERENCES `user` (`id`) ON DELETE CASCADE ON UPDATE CASCADE;
ALTER TABLE `file_user` ADD CONSTRAINT `fk_file_user_added_by` FOREIGN KEY (`added_by`) REFERENCES `user` (`id`) ON DELETE SET NULL ON UPDATE CASCADE;

-- 文件夹表外键
ALTER TABLE `file_folder` ADD CONSTRAINT `fk_folder_owner` FOREIGN KEY (`owner_id`) REFERENCES `user` (`id`) ON DELETE CASCADE ON UPDATE CASCADE;
ALTER TABLE `file_folder` ADD CONSTRAINT `fk_folder_parent` FOREIGN KEY (`parent_id`) REFERENCES `file_folder` (`id`) ON DELETE CASCADE ON UPDATE CASCADE;

-- 文件版本表外键
ALTER TABLE `file_version` ADD CONSTRAINT `fk_file_version_file` FOREIGN KEY (`file_id`) REFERENCES `file` (`id`) ON DELETE CASCADE ON UPDATE CASCADE;
ALTER TABLE `file_version` ADD CONSTRAINT `fk_file_version_creator` FOREIGN KEY (`created_by`) REFERENCES `user` (`id`) ON DELETE CASCADE ON UPDATE CASCADE;

-- 文件ACL表外键
ALTER TABLE `file_acl` ADD CONSTRAINT `fk_file_acl_granted_by` FOREIGN KEY (`granted_by`) REFERENCES `user` (`id`) ON DELETE CASCADE ON UPDATE CASCADE;

-- 标签表外键
ALTER TABLE `file_tag` ADD CONSTRAINT `fk_tag_owner` FOREIGN KEY (`owner_id`) REFERENCES `user` (`id`) ON DELETE CASCADE ON UPDATE CASCADE;

-- 分类表外键
ALTER TABLE `file_category` ADD CONSTRAINT `fk_category_owner` FOREIGN KEY (`owner_id`) REFERENCES `user` (`id`) ON DELETE CASCADE ON UPDATE CASCADE;
ALTER TABLE `file_category` ADD CONSTRAINT `fk_category_parent` FOREIGN KEY (`parent_id`) REFERENCES `file_category` (`id`) ON DELETE SET NULL ON UPDATE CASCADE;

-- 关联表外键
ALTER TABLE `file_tag_relation` ADD CONSTRAINT `fk_file_tag_file` FOREIGN KEY (`file_id`) REFERENCES `file` (`id`) ON DELETE CASCADE ON UPDATE CASCADE;
ALTER TABLE `file_tag_relation` ADD CONSTRAINT `fk_file_tag_tag` FOREIGN KEY (`tag_id`) REFERENCES `file_tag` (`id`) ON DELETE CASCADE ON UPDATE CASCADE;

ALTER TABLE `file_category_relation` ADD CONSTRAINT `fk_file_category_relation_file` FOREIGN KEY (`file_id`) REFERENCES `file` (`id`) ON DELETE CASCADE ON UPDATE CASCADE;
ALTER TABLE `file_category_relation` ADD CONSTRAINT `fk_file_category_relation_category` FOREIGN KEY (`category_id`) REFERENCES `file_category` (`id`) ON DELETE CASCADE ON UPDATE CASCADE;

-- 收藏表外键
ALTER TABLE `file_favorite` ADD CONSTRAINT `fk_favorite_file` FOREIGN KEY (`file_id`) REFERENCES `file` (`id`) ON DELETE CASCADE ON UPDATE CASCADE;
ALTER TABLE `file_favorite` ADD CONSTRAINT `fk_favorite_user` FOREIGN KEY (`user_id`) REFERENCES `user` (`id`) ON DELETE CASCADE ON UPDATE CASCADE;

-- 操作日志表外键
ALTER TABLE `file_operation_log` ADD CONSTRAINT `fk_log_file` FOREIGN KEY (`file_id`) REFERENCES `file` (`id`) ON DELETE CASCADE ON UPDATE CASCADE;
ALTER TABLE `file_operation_log` ADD CONSTRAINT `fk_log_folder` FOREIGN KEY (`folder_id`) REFERENCES `file_folder` (`id`) ON DELETE CASCADE ON UPDATE CASCADE;
ALTER TABLE `file_operation_log` ADD CONSTRAINT `fk_log_operator` FOREIGN KEY (`operator_id`) REFERENCES `user` (`id`) ON DELETE SET NULL ON UPDATE CASCADE;
ALTER TABLE `file_operation_log` ADD CONSTRAINT `fk_log_target_user` FOREIGN KEY (`target_user_id`) REFERENCES `user` (`id`) ON DELETE CASCADE ON UPDATE CASCADE;

-- 登录日志表外键
ALTER TABLE `user_login_log` ADD CONSTRAINT `fk_login_log_user` FOREIGN KEY (`user_id`) REFERENCES `user` (`id`) ON DELETE CASCADE ON UPDATE CASCADE;

-- 系统配置表外键
ALTER TABLE `system_config` ADD CONSTRAINT `fk_system_config_updater` FOREIGN KEY (`updated_by`) REFERENCES `user` (`id`) ON DELETE SET NULL ON UPDATE CASCADE;

-- 回收站表外键
ALTER TABLE `file_recycle_bin` ADD CONSTRAINT `fk_recycle_bin_file` FOREIGN KEY (`file_id`) REFERENCES `file` (`id`) ON DELETE CASCADE ON UPDATE CASCADE;
ALTER TABLE `file_recycle_bin` ADD CONSTRAINT `fk_recycle_bin_owner` FOREIGN KEY (`owner_id`) REFERENCES `user` (`id`) ON DELETE CASCADE ON UPDATE CASCADE;

-- ============================================================================
-- 海量文件系统优化索引和表结构
-- ============================================================================

-- 为file表添加海量清理优化索引
-- 注意：这些索引对于海量数据清理很重要
-- 如果您的MySQL版本不支持，请注释掉下面三行或手动创建：
-- CREATE INDEX idx_massive_cleanup ON file (deleted, id) COMMENT '海量清理专用索引，按删除状态和ID排序分页';
-- CREATE INDEX idx_massive_deleted_at ON file (deleted, deleted_at, id) COMMENT '海量清理过期文件索引，按删除时间分页';
-- CREATE INDEX idx_massive_chunk_cleanup ON file_chunk_temp (created_at, id) COMMENT '海量分片清理索引，按时间和ID排序分页';

-- 创建清理进度跟踪表（用于增量清理）
CREATE TABLE IF NOT EXISTS `cleanup_progress` (
  `id` bigint unsigned NOT NULL AUTO_INCREMENT COMMENT '进度ID，主键',
  `cleanup_type` enum('expired_chunks','recycle_bin','permanent_delete','orphaned_files') COLLATE utf8mb4_unicode_ci NOT NULL COMMENT '清理类型',
  `last_processed_id` bigint unsigned DEFAULT NULL COMMENT '最后处理的记录ID',
  `last_processed_time` datetime DEFAULT NULL COMMENT '最后处理的时间',
  `total_processed` bigint unsigned DEFAULT '0' COMMENT '已处理的总数',
  `status` enum('running','completed','paused','failed') COLLATE utf8mb4_unicode_ci NOT NULL DEFAULT 'running' COMMENT '清理状态',
  `error_message` text COLLATE utf8mb4_unicode_ci COMMENT '错误信息',
  `created_at` datetime NOT NULL DEFAULT CURRENT_TIMESTAMP COMMENT '创建时间',
  `updated_at` datetime NOT NULL DEFAULT CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP COMMENT '更新时间',
  PRIMARY KEY (`id`),
  UNIQUE KEY `uk_cleanup_type` (`cleanup_type`) COMMENT '清理类型唯一约束',
  KEY `idx_status` (`status`) COMMENT '状态索引',
  KEY `idx_updated_at` (`updated_at`) COMMENT '更新时间索引'
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci COMMENT='清理进度跟踪表';

-- 创建清理统计表（用于监控清理效果）
CREATE TABLE IF NOT EXISTS `cleanup_stats` (
  `id` bigint unsigned NOT NULL AUTO_INCREMENT COMMENT '统计ID，主键',
  `cleanup_type` enum('expired_chunks','recycle_bin','permanent_delete','orphaned_files','full_cleanup') COLLATE utf8mb4_unicode_ci NOT NULL COMMENT '清理类型',
  `start_time` datetime NOT NULL COMMENT '清理开始时间',
  `end_time` datetime DEFAULT NULL COMMENT '清理结束时间',
  `duration_seconds` bigint unsigned DEFAULT NULL COMMENT '清理耗时（秒）',
  `files_processed` bigint unsigned DEFAULT '0' COMMENT '处理的文件数',
  `chunks_processed` bigint unsigned DEFAULT '0' COMMENT '处理的块数',
  `space_freed_bytes` bigint unsigned DEFAULT '0' COMMENT '释放的空间（字节）',
  `errors_count` int unsigned DEFAULT '0' COMMENT '错误数量',
  `status` enum('running','completed','failed','interrupted') COLLATE utf8mb4_unicode_ci NOT NULL DEFAULT 'running' COMMENT '清理状态',
  `config` json DEFAULT NULL COMMENT '清理配置（JSON格式）',
  `details` json DEFAULT NULL COMMENT '详细结果（JSON格式）',
  `created_at` datetime NOT NULL DEFAULT CURRENT_TIMESTAMP COMMENT '创建时间',
  PRIMARY KEY (`id`),
  KEY `idx_cleanup_type_time` (`cleanup_type`, `start_time`) COMMENT '清理类型和时间复合索引',
  KEY `idx_status` (`status`) COMMENT '状态索引',
  KEY `idx_created_at` (`created_at`) COMMENT '创建时间索引'
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci COMMENT='清理统计表';

-- ============================================================================
-- 初始化数据（可选）
-- ============================================================================

-- 插入默认用户组
INSERT IGNORE INTO `user_group` (`id`, `name`, `description`, `permissions`, `max_storage`, `max_file_size`) VALUES
(1, '超级管理员', '系统超级管理员组，具有所有权限', '{"all": true}', NULL, NULL),
(2, '管理员', '系统管理员组，具有大部分管理权限', '{"admin": true, "user_manage": true, "file_manage": true}', NULL, NULL),
(3, '普通用户', '普通用户组，具有基本文件操作权限', '{"file_upload": true, "file_download": true, "file_share": true}', 1073741824, 104857600),
(4, '访客', '访客组，仅具有查看权限', '{"file_view": true}', 0, 0);

-- 插入默认管理员用户（密码：admin123，使用Argon2哈希）
-- 注意：实际部署时请修改密码
INSERT IGNORE INTO `user` (`id`, `username`, `email`, `password_hash`, `nick_name`, `role`, `status`, `email_verified`, `storage_quota`) VALUES
(1, 'admin', 'admin@ccbooks.com', '$argon2id$v=19$m=65536,t=3,p=4$abcdefghijk$lmnopqrstuvwxyz1234567890', '系统管理员', 'super_admin', 'active', 1, NULL);

-- 将管理员加入超级管理员组
INSERT IGNORE INTO `user_group_member` (`user_id`, `group_id`, `role_in_group`) VALUES
(1, 1, 'owner');

-- 创建根文件夹
INSERT IGNORE INTO `file_folder` (`id`, `name`, `parent_id`, `owner_id`, `path`, `level`) VALUES
(1, '根目录', NULL, 1, '/', 1);

-- 初始化系统配置
INSERT IGNORE INTO `system_config` (`config_key`, `config_value`, `description`, `config_type`, `is_public`) VALUES
('system.max_file_size', '104857600', '系统最大文件大小（字节）', 'system', 1),
('system.default_storage_quota', '1073741824', '默认用户存储配额（字节）', 'system', 1),
('system.session_timeout', '3600', '会话超时时间（秒）', 'system', 0),
('system.enable_file_sharing', 'true', '是否启用文件分享功能', 'system', 1),
('system.enable_user_registration', 'true', '是否允许用户注册', 'system', 1),
('system.enable_two_factor_auth', 'false', '是否启用两步验证', 'system', 1),
('system.file_retention_days', '30', '回收站文件保留天数', 'system', 1),
('system.thumbnail_max_width', '300', '缩略图最大宽度', 'system', 1),
('system.thumbnail_max_height', '300', '缩略图最大高度', 'system', 1);

-- ============================================================================
-- 完成设置
-- ============================================================================

-- 恢复外键检查
SET FOREIGN_KEY_CHECKS = 1;

-- 显示创建结果和表统计
SELECT
    'Database CCBooks and all tables created successfully!' as status,
    (SELECT COUNT(*) FROM information_schema.tables WHERE table_schema = 'CCBooks') as total_tables,
    (SELECT COUNT(*) FROM `user`) as total_users,
    (SELECT COUNT(*) FROM `user_group`) as total_groups,
    (SELECT COUNT(*) FROM `system_config`) as total_configs;

-- 显示所有表及其行数统计
SELECT
    table_name,
    table_rows as estimated_rows,
    data_length as data_size_bytes,
    index_length as index_size_bytes,
    (data_length + index_length) as total_size_bytes
FROM information_schema.tables
WHERE table_schema = 'CCBooks'
ORDER BY table_name;