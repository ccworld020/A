--Mysql配置信息：服务器地址：127.0.0.1 端口：3306 用户名：root 密码：Cheng00..123!@# 数据库：ALL

-- `ALL`.file definition

CREATE TABLE `file` (
  `id` bigint unsigned NOT NULL AUTO_INCREMENT COMMENT '文件ID，主键',
  `name` varchar(255) COLLATE utf8mb4_unicode_ci NOT NULL COMMENT '文件名',
  `extension` varchar(20) COLLATE utf8mb4_unicode_ci DEFAULT NULL COMMENT '文件扩展名',
  `size` bigint unsigned DEFAULT '0' COMMENT '文件大小（字节）',
  `mime_type` varchar(100) COLLATE utf8mb4_unicode_ci DEFAULT NULL COMMENT 'MIME类型',
  `data` json NOT NULL COMMENT '文件存储路径',
  `hash_md5` char(32) COLLATE utf8mb4_unicode_ci NOT NULL COMMENT 'MD5哈希值，用于文件去重',
  `hash_blake3` char(64) DEFAULT NULL COMMENT 'BLAKE3（64 hex）',
  `created_at` datetime NOT NULL DEFAULT CURRENT_TIMESTAMP COMMENT '创建时间',
  `updated_at` datetime NOT NULL DEFAULT CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP COMMENT '更新时间',
  `deleted` tinyint unsigned NOT NULL DEFAULT '1' COMMENT '删除状态：1-文件存在，2-文件删除（最终回收站），0-永久删除（本地文件已删除）',
  `deleted_at` datetime DEFAULT NULL COMMENT '删除时间',
  `owner_id` bigint unsigned NOT NULL COMMENT '文件所有者ID',
  `extra_info` json DEFAULT NULL COMMENT '扩展信息（JSON格式）',
  PRIMARY KEY (`id`),
  UNIQUE KEY `uk_hash_md5` (`hash_md5`) COMMENT 'MD5哈希唯一索引，防止重复文件',
  KEY `idx_owner_id` (`owner_id`) COMMENT '所有者索引，用于查询用户文件',
  KEY `idx_owner_deleted` (`owner_id`,`deleted`,`created_at`) COMMENT '所有者、删除状态和时间复合索引，用于查询用户文件列表',
  KEY `idx_deleted_at` (`deleted`,`deleted_at`) COMMENT '删除状态和时间索引，用于软删除查询和清理',
  KEY `idx_created_at` (`created_at`) COMMENT '创建时间索引，用于时间排序',
  KEY `idx_name` (`name`(191)) COMMENT '文件名索引（前缀索引），用于搜索（VARCHAR(255)超过191字符限制）',
  KEY `idx_extension` (`extension`) COMMENT '扩展名索引，用于文件类型筛选',
  CONSTRAINT `fk_file_owner` FOREIGN KEY (`owner_id`) REFERENCES `user` (`id`) ON DELETE CASCADE ON UPDATE CASCADE
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci COMMENT='文件表';


-- `ALL`.file_tag definition

CREATE TABLE `file_tag` (
  `id` bigint unsigned NOT NULL AUTO_INCREMENT COMMENT '标签ID，主键',
  `name` varchar(100) COLLATE utf8mb4_unicode_ci NOT NULL COMMENT '标签名称',
  `color` varchar(7) COLLATE utf8mb4_unicode_ci DEFAULT NULL COMMENT '标签颜色（十六进制，如#FF5733）',
  `owner_id` bigint unsigned NOT NULL COMMENT '标签所有者ID',
  `created_at` datetime NOT NULL DEFAULT CURRENT_TIMESTAMP COMMENT '创建时间',
  `updated_at` datetime NOT NULL DEFAULT CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP COMMENT '更新时间',
  PRIMARY KEY (`id`),
  UNIQUE KEY `uk_owner_name` (`owner_id`,`name`) COMMENT '用户标签名称唯一约束，同一用户下标签名称不能重复',
  KEY `idx_owner_id` (`owner_id`) COMMENT '所有者索引，用于查询用户的标签列表',
  KEY `idx_owner_created` (`owner_id`,`created_at`) COMMENT '所有者和创建时间复合索引，用于查询用户标签列表',
  CONSTRAINT `fk_tag_owner` FOREIGN KEY (`owner_id`) REFERENCES `user` (`id`) ON DELETE CASCADE ON UPDATE CASCADE
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci COMMENT='标签表';


-- `ALL`.file_category definition

CREATE TABLE `file_category` (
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
  KEY `idx_sort_order` (`sort_order`) COMMENT '排序索引',
  CONSTRAINT `fk_category_owner` FOREIGN KEY (`owner_id`) REFERENCES `user` (`id`) ON DELETE CASCADE ON UPDATE CASCADE,
  CONSTRAINT `fk_category_parent` FOREIGN KEY (`parent_id`) REFERENCES `file_category` (`id`) ON DELETE SET NULL ON UPDATE CASCADE
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci COMMENT='文件分类表';


-- `ALL`.file_tag_relation definition

CREATE TABLE `file_tag_relation` (
  `id` bigint unsigned NOT NULL AUTO_INCREMENT COMMENT '关联ID，主键',
  `file_id` bigint unsigned NOT NULL COMMENT '文件ID',
  `tag_id` bigint unsigned NOT NULL COMMENT '标签ID',
  `created_at` datetime NOT NULL DEFAULT CURRENT_TIMESTAMP COMMENT '创建时间',
  PRIMARY KEY (`id`),
  UNIQUE KEY `uk_file_tag` (`file_id`,`tag_id`) COMMENT '文件标签唯一约束，防止重复关联',
  KEY `idx_file_id` (`file_id`) COMMENT '文件ID索引，用于查询文件的所有标签',
  KEY `idx_tag_id` (`tag_id`) COMMENT '标签ID索引，用于查询标签下的所有文件',
  CONSTRAINT `fk_file_tag_file` FOREIGN KEY (`file_id`) REFERENCES `file` (`id`) ON DELETE CASCADE ON UPDATE CASCADE,
  CONSTRAINT `fk_file_tag_tag` FOREIGN KEY (`tag_id`) REFERENCES `file_tag` (`id`) ON DELETE CASCADE ON UPDATE CASCADE
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci COMMENT='文件标签关联表';


-- `ALL`.file_category_relation definition

CREATE TABLE `file_category_relation` (
  `id` bigint unsigned NOT NULL AUTO_INCREMENT COMMENT '关联ID，主键',
  `file_id` bigint unsigned NOT NULL COMMENT '文件ID',
  `category_id` bigint unsigned NOT NULL COMMENT '分类ID',
  `created_at` datetime NOT NULL DEFAULT CURRENT_TIMESTAMP COMMENT '关联创建时间',
  PRIMARY KEY (`id`),
  UNIQUE KEY `uk_file_category` (`file_id`,`category_id`) COMMENT '文件分类唯一约束，防止重复关联',
  KEY `idx_file_id` (`file_id`) COMMENT '文件ID索引，用于查询文件的所有分类',
  KEY `idx_category_id` (`category_id`) COMMENT '分类ID索引，用于查询分类下的所有文件',
  CONSTRAINT `fk_file_category_relation_category` FOREIGN KEY (`category_id`) REFERENCES `file_category` (`id`) ON DELETE CASCADE ON UPDATE CASCADE,
  CONSTRAINT `fk_file_category_relation_file` FOREIGN KEY (`file_id`) REFERENCES `file` (`id`) ON DELETE CASCADE ON UPDATE CASCADE
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci COMMENT='文件分类关联表';


-- `ALL`.file_favorite definition

CREATE TABLE `file_favorite` (
  `id` bigint unsigned NOT NULL AUTO_INCREMENT COMMENT '收藏ID，主键',
  `file_id` bigint unsigned NOT NULL COMMENT '文件ID',
  `user_id` bigint unsigned NOT NULL COMMENT '用户ID',
  `created_at` datetime NOT NULL DEFAULT CURRENT_TIMESTAMP COMMENT '收藏时间',
  PRIMARY KEY (`id`),
  UNIQUE KEY `uk_file_user` (`file_id`,`user_id`) COMMENT '文件用户唯一约束，防止重复收藏',
  KEY `idx_user_created` (`user_id`,`created_at`) COMMENT '用户ID和时间复合索引，用于查询用户的收藏列表',
  CONSTRAINT `fk_favorite_file` FOREIGN KEY (`file_id`) REFERENCES `file` (`id`) ON DELETE CASCADE ON UPDATE CASCADE,
  CONSTRAINT `fk_favorite_user` FOREIGN KEY (`user_id`) REFERENCES `user` (`id`) ON DELETE CASCADE ON UPDATE CASCADE
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci COMMENT='文件收藏表';


-- `ALL`.file_operation_log definition

CREATE TABLE `file_operation_log` (
  `id` bigint unsigned NOT NULL AUTO_INCREMENT COMMENT '日志ID，主键',
  `file_id` bigint unsigned NOT NULL COMMENT '文件ID',
  `operation` enum('upload','delete','modify','favorite','share','move','download','view','restore','permanent_delete_from_user_recycle_bin','permanent_delete') COLLATE utf8mb4_unicode_ci NOT NULL COMMENT '操作类型',
  `operator_id` bigint unsigned DEFAULT NULL COMMENT '操作者ID，NULL表示系统操作',
  `ip_address` varchar(45) COLLATE utf8mb4_unicode_ci DEFAULT NULL COMMENT '操作者IP地址（支持IPv6）',
  `user_agent` varchar(512) COLLATE utf8mb4_unicode_ci DEFAULT NULL COMMENT '用户代理信息',
  `details` json DEFAULT NULL COMMENT '操作详情（JSON格式）',
  `created_at` datetime NOT NULL DEFAULT CURRENT_TIMESTAMP COMMENT '操作时间',
  PRIMARY KEY (`id`),
  KEY `idx_file_created` (`file_id`,`created_at`) COMMENT '文件ID和时间复合索引，用于查询文件操作历史',
  KEY `idx_operator_created` (`operator_id`,`created_at`) COMMENT '操作者ID和时间复合索引，用于查询用户操作记录',
  KEY `idx_operation_created` (`operation`,`created_at`) COMMENT '操作类型和时间复合索引，用于统计分析',
  KEY `idx_created_at` (`created_at`) COMMENT '操作时间索引，用于时间范围查询',
  CONSTRAINT `fk_log_file` FOREIGN KEY (`file_id`) REFERENCES `file` (`id`) ON DELETE CASCADE ON UPDATE CASCADE,
  CONSTRAINT `fk_log_operator` FOREIGN KEY (`operator_id`) REFERENCES `user` (`id`) ON DELETE SET NULL ON UPDATE CASCADE
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci COMMENT='文件操作日志表';

-- `ALL`.`user` definition

CREATE TABLE `user` (
  `id` bigint unsigned NOT NULL AUTO_INCREMENT COMMENT '用户ID，主键',
  `username` varchar(50) COLLATE utf8mb4_unicode_ci NOT NULL COMMENT '用户名，唯一标识',
  `email` varchar(255) COLLATE utf8mb4_unicode_ci DEFAULT NULL COMMENT '邮箱地址',
  `phone` varchar(20) COLLATE utf8mb4_unicode_ci DEFAULT NULL COMMENT '手机号码',
  `password_hash` varchar(255) COLLATE utf8mb4_unicode_ci NOT NULL COMMENT '密码哈希值（建议使用bcrypt/argon2）',
  `nick_name` varchar(100) CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci DEFAULT NULL COMMENT '用户全名',
  `avatar` varchar(1024) COLLATE utf8mb4_unicode_ci DEFAULT NULL COMMENT '头像URL路径',
  `role` enum('admin','user','guest') COLLATE utf8mb4_unicode_ci NOT NULL DEFAULT 'user' COMMENT '用户角色：admin-管理员，user-普通用户，guest-访客',
  `status` enum('active','inactive','banned') COLLATE utf8mb4_unicode_ci NOT NULL DEFAULT 'active' COMMENT '用户状态：active-活跃，inactive-未激活，banned-已封禁',
  `last_login` datetime DEFAULT NULL COMMENT '最后登录时间',
  `created_at` datetime NOT NULL DEFAULT CURRENT_TIMESTAMP COMMENT '创建时间',
  `updated_at` datetime NOT NULL DEFAULT CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP COMMENT '更新时间',
  `extra_info` json DEFAULT NULL COMMENT '扩展信息（JSON格式）',
  PRIMARY KEY (`id`),
  UNIQUE KEY `uk_username` (`username`),
  UNIQUE KEY `uk_email` (`email`),
  UNIQUE KEY `uk_phone` (`phone`),
  KEY `idx_role_status` (`role`,`status`) COMMENT '角色和状态复合索引，用于权限查询',
  KEY `idx_last_login` (`last_login`) COMMENT '最后登录时间索引，用于活跃用户查询',
  KEY `idx_created_at` (`created_at`) COMMENT '创建时间索引，用于用户统计'
) ENGINE=InnoDB AUTO_INCREMENT=13 DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci COMMENT='用户表';

-- `ALL`.file_chunk_temp definition
-- 用于持久化分片上传状态的临时表

CREATE TABLE IF NOT EXISTS `file_chunk_temp` (
  `id` bigint unsigned NOT NULL AUTO_INCREMENT COMMENT '临时记录ID，主键',
  `upload_id` varchar(36) COLLATE utf8mb4_unicode_ci NOT NULL COMMENT '上传ID（UUID）',
  `chunk_index` int unsigned NOT NULL COMMENT '分片索引',
  `uuid_filename` varchar(36) COLLATE utf8mb4_unicode_ci NOT NULL COMMENT '分片UUID文件名',
  `file_path` varchar(1024) COLLATE utf8mb4_unicode_ci NOT NULL COMMENT '分片文件完整路径',
  `size` bigint unsigned NOT NULL DEFAULT '0' COMMENT '分片大小（字节）',
  `hash_md5` char(32) COLLATE utf8mb4_unicode_ci NOT NULL COMMENT '文件MD5哈希值',
  `created_at` datetime NOT NULL DEFAULT CURRENT_TIMESTAMP COMMENT '创建时间',
  PRIMARY KEY (`id`),
  UNIQUE KEY `uk_upload_chunk` (`upload_id`, `chunk_index`) COMMENT '上传ID和分片索引唯一约束',
  KEY `idx_upload_id` (`upload_id`) COMMENT '上传ID索引，用于查询上传的所有分片',
  KEY `idx_hash_md5` (`hash_md5`) COMMENT 'MD5哈希索引，用于秒传检查',
  KEY `idx_created_at` (`created_at`) COMMENT '创建时间索引，用于清理过期数据'
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci COMMENT='文件分片临时表';
