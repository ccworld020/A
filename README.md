# 用户管理系统 API 文档

基于 Rust + Actix-web + SeaORM + MySQL 开发的高并发、安全的用户管理系统。

## 功能特性

- ✅ 用户注册、登录、刷新令牌、退出登录
- ✅ JWT 认证（Access Token + Refresh Token）
- ✅ 用户信息管理（查看、修改个人信息、修改密码）
- ✅ 管理员用户管理（列表、详情、修改、删除）
- ✅ 基于角色的权限控制（RBAC）
- ✅ 密码哈希（Argon2）
- ✅ 请求验证（Validator）
- ✅ 统一错误处理
- ✅ 分页查询
- ✅ 防止用户名枚举
- ✅ SQL 注入防护
- ✅ CORS 支持

## 技术栈

- **Web 框架**: Actix-web 4
- **ORM**: SeaORM 0.12
- **数据库**: MySQL
- **密码哈希**: Argon2
- **JWT**: jsonwebtoken
- **验证**: validator
- **错误处理**: thiserror
- **日志**: tracing

## 快速开始

### 1. 环境要求

- Rust 1.70+
- MySQL 8.0+
- Cargo

### 2. 数据库设置

首先创建数据库并执行 SQL 脚本：

```sql
CREATE DATABASE your_database_name CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci;

USE your_database_name;

CREATE TABLE `user` (
  `id` bigint unsigned NOT NULL AUTO_INCREMENT COMMENT '用户ID，主键',
  `username` varchar(50) COLLATE utf8mb4_unicode_ci NOT NULL COMMENT '用户名，唯一标识',
  `email` varchar(255) COLLATE utf8mb4_unicode_ci DEFAULT NULL COMMENT '邮箱地址',
  `phone` varchar(20) COLLATE utf8mb4_unicode_ci DEFAULT NULL COMMENT '手机号码',
  `password_hash` varchar(255) COLLATE utf8mb4_unicode_ci NOT NULL COMMENT '密码哈希值（使用argon2）',
  `nick_name` varchar(100) CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci DEFAULT NULL COMMENT '用户昵称',
  `avatar` varchar(1024) COLLATE utf8mb4_unicode_ci DEFAULT NULL COMMENT '头像URL路径',
  `role` enum('admin','user','guest') COLLATE utf8mb4_unicode_ci NOT NULL DEFAULT 'user',
  `status` enum('active','inactive','banned') COLLATE utf8mb4_unicode_ci NOT NULL DEFAULT 'active',
  `last_login` datetime DEFAULT NULL COMMENT '最后登录时间',
  `created_at` datetime NOT NULL DEFAULT CURRENT_TIMESTAMP,
  `updated_at` datetime NOT NULL DEFAULT CURRENT_TIMESTAMP ON UPDATE CURRENT_TIMESTAMP,
  `extra_info` json DEFAULT NULL COMMENT '扩展信息（JSON格式）',
  PRIMARY KEY (`id`),
  UNIQUE KEY `uk_username` (`username`),
  UNIQUE KEY `uk_email` (`email`),
  UNIQUE KEY `uk_phone` (`phone`),
  KEY `idx_role_status` (`role`,`status`),
  KEY `idx_last_login` (`last_login`),
  KEY `idx_created_at` (`created_at`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;
```

### 3. 配置文件设置

创建 `config.toml` 文件并修改配置：

```toml
[database]
host = "127.0.0.1"
port = 3306
username = "root"
password = "your_password"
database = "your_database_name"

[jwt]
secret = "your-secret-key-change-in-production-minimum-32-characters"
access_exp = 86400
refresh_exp = 604800

[server]
host = "0.0.0.0"
port = 8080
```

**注意**: `config.toml` 文件包含敏感信息，建议添加到 `.gitignore`，不要提交到版本控制系统。

### 4. 运行项目

```bash
# 编译并运行
cargo run

# 或使用 release 模式（推荐生产环境）
cargo run --release
```

服务器默认运行在 `http://0.0.0.0:8080`（可在 config.toml 中配置）

## API 文档

所有 API 路径前缀为 `/api/v1`

### 统一响应格式

**成功响应**:
```json
{
  "code": 0,
  "msg": "success",
  "data": { ... }
}
```

**错误响应**:
```json
{
  "code": 400,
  "msg": "错误信息",
  "data": null
}
```

### 认证相关 API

#### 1. 用户注册

**POST** `/api/v1/auth/register`

**请求体**:
```json
{
  "username": "testuser",
  "password": "password123",
  "email": "test@example.com",
  "phone": "13800138000",
  "nick_name": "测试用户"
}
```

**字段说明**:
- `username` (必填): 用户名，3-50 字符，唯一
- `password` (必填): 密码，8-100 字符
- `email` (可选): 邮箱地址，格式验证
- `phone` (可选): 手机号码
- `nick_name` (可选): 昵称，最多 100 字符

**响应示例**:
```json
{
  "code": 0,
  "msg": "success",
  "data": {
    "id": 1,
    "username": "testuser",
    "email": "test@example.com",
    "phone": "13800138000",
    "nick_name": "测试用户",
    "avatar": null,
    "role": "user",
    "status": "active",
    "last_login": null,
    "created_at": "2024-01-01T10:00:00Z",
    "updated_at": "2024-01-01T10:00:00Z",
    "extra_info": null
  }
}
```

**Postman 调用方法**:
1. 方法选择: `POST`
2. URL: `http://localhost:8080/api/v1/auth/register`
3. Headers: `Content-Type: application/json`
4. Body (raw JSON):
```json
{
  "username": "testuser",
  "password": "password123",
  "email": "test@example.com",
  "phone": "13800138000",
  "nick_name": "测试用户"
}
```

#### 2. 用户登录

**POST** `/api/v1/auth/login`

**请求体**:
```json
{
  "username_or_email": "testuser",
  "password": "password123"
}
```

**字段说明**:
- `username_or_email` (必填): 用户名或邮箱
- `password` (必填): 密码

**响应示例**:
```json
{
  "code": 0,
  "msg": "success",
  "data": {
    "access_token": "eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9...",
    "refresh_token": "eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9...",
    "token_type": "Bearer",
    "expires_in": 86400
  }
}
```

**Postman 调用方法**:
1. 方法选择: `POST`
2. URL: `http://localhost:8080/api/v1/auth/login`
3. Headers: `Content-Type: application/json`
4. Body (raw JSON):
```json
{
  "username_or_email": "testuser",
  "password": "password123"
}
```

#### 3. 刷新 Access Token

**POST** `/api/v1/auth/refresh`

**请求体**:
```json
{
  "refresh_token": "eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9..."
}
```

**响应**: 同登录接口，返回新的 access_token 和 refresh_token

**Postman 调用方法**:
1. 方法选择: `POST`
2. URL: `http://localhost:8080/api/v1/auth/refresh`
3. Headers: `Content-Type: application/json`
4. Body (raw JSON):
```json
{
  "refresh_token": "eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9..."
}
```

#### 4. 用户退出

**POST** `/api/v1/auth/logout`

**请求头**:
```
Authorization: Bearer <access_token>
```

**响应**:
```json
{
  "code": 0,
  "msg": "success",
  "data": null
}
```

**Postman 调用方法**:
1. 方法选择: `POST`
2. URL: `http://localhost:8080/api/v1/auth/logout`
3. Headers:
   - `Content-Type: application/json`
   - `Authorization: Bearer <your_access_token>`

### 用户相关 API

所有用户相关 API 都需要在请求头中携带 Access Token。

**请求头格式**:
```
Authorization: Bearer <access_token>
```

#### 1. 获取当前用户信息

**GET** `/api/v1/users/me`

**响应示例**:
```json
{
  "code": 0,
  "msg": "success",
  "data": {
    "id": 1,
    "username": "testuser",
    "email": "test@example.com",
    "phone": "13800138000",
    "nick_name": "测试用户",
    "avatar": "https://example.com/avatar.jpg",
    "role": "user",
    "status": "active",
    "last_login": "2024-01-01T12:00:00Z",
    "created_at": "2024-01-01T10:00:00Z",
    "updated_at": "2024-01-01T12:00:00Z",
    "extra_info": {
      "bio": "这是我的简介"
    }
  }
}
```

**Postman 调用方法**:
1. 方法选择: `GET`
2. URL: `http://localhost:8080/api/v1/users/me`
3. Headers:
   - `Authorization: Bearer <your_access_token>`

#### 2. 修改个人信息

**PATCH** `/api/v1/users/me`

**请求体**:
```json
{
  "nick_name": "新昵称",
  "avatar": "https://example.com/new-avatar.jpg",
  "extra_info": {
    "bio": "更新后的简介"
  }
}
```

**字段说明**:
- `nick_name` (可选): 昵称，最多 100 字符
- `avatar` (可选): 头像URL，必须是有效的URL格式
- `extra_info` (可选): 扩展信息，JSON格式

**注意**: 不能修改 `username`、`email`、`phone`、`role`、`status`

**Postman 调用方法**:
1. 方法选择: `PATCH`
2. URL: `http://localhost:8080/api/v1/users/me`
3. Headers:
   - `Content-Type: application/json`
   - `Authorization: Bearer <your_access_token>`
4. Body (raw JSON):
```json
{
  "nick_name": "新昵称",
  "avatar": "https://example.com/new-avatar.jpg",
  "extra_info": {
    "bio": "更新后的简介"
  }
}
```

#### 3. 修改密码

**PATCH** `/api/v1/users/me/password`

**请求体**:
```json
{
  "old_password": "oldpassword123",
  "new_password": "newpassword123"
}
```

**字段说明**:
- `old_password` (必填): 旧密码
- `new_password` (必填): 新密码，8-100 字符

**响应**:
```json
{
  "code": 0,
  "msg": "success",
  "data": null
}
```

**Postman 调用方法**:
1. 方法选择: `PATCH`
2. URL: `http://localhost:8080/api/v1/users/me/password`
3. Headers:
   - `Content-Type: application/json`
   - `Authorization: Bearer <your_access_token>`
4. Body (raw JSON):
```json
{
  "old_password": "oldpassword123",
  "new_password": "newpassword123"
}
```

### 管理员 API

所有管理员 API 都需要：
1. 有效的 Access Token
2. 用户角色为 `admin`

#### 1. 获取用户列表（分页）

**GET** `/api/v1/admin/users?page=1&page_size=20&username=test&role=user&status=active`

**查询参数**:
- `page` (可选): 页码，默认 1，最小 1
- `page_size` (可选): 每页数量，默认 20，范围 1-100
- `username` (可选): 用户名过滤（模糊匹配）
- `email` (可选): 邮箱过滤（模糊匹配）
- `phone` (可选): 手机号过滤（模糊匹配）
- `role` (可选): 角色过滤 (`admin`, `user`, `guest`)
- `status` (可选): 状态过滤 (`active`, `inactive`, `banned`)

**响应示例**:
```json
{
  "code": 0,
  "msg": "success",
  "data": {
    "items": [
      {
        "id": 1,
        "username": "testuser",
        "email": "test@example.com",
        "phone": "13800138000",
        "nick_name": "测试用户",
        "avatar": null,
        "role": "user",
        "status": "active",
        "last_login": "2024-01-01T12:00:00Z",
        "created_at": "2024-01-01T10:00:00Z",
        "updated_at": "2024-01-01T12:00:00Z",
        "extra_info": null
      }
    ],
    "total": 100,
    "page": 1,
    "page_size": 20,
    "total_pages": 5
  }
}
```

**Postman 调用方法**:
1. 方法选择: `GET`
2. URL: `http://localhost:8080/api/v1/admin/users?page=1&page_size=20&username=test&role=user&status=active`
3. Headers:
   - `Authorization: Bearer <your_admin_access_token>`

#### 2. 获取用户详情

**GET** `/api/v1/admin/users/{id}`

**路径参数**:
- `id`: 用户 ID

**响应示例**: 同获取当前用户信息接口

**Postman 调用方法**:
1. 方法选择: `GET`
2. URL: `http://localhost:8080/api/v1/admin/users/1`
3. Headers:
   - `Authorization: Bearer <your_admin_access_token>`

#### 3. 修改用户信息

**PATCH** `/api/v1/admin/users/{id}`

**路径参数**:
- `id`: 用户 ID

**请求体**:
```json
{
  "email": "newemail@example.com",
  "phone": "13900139000",
  "nick_name": "新昵称",
  "avatar": "https://example.com/avatar.jpg",
  "role": "admin",
  "status": "active",
  "extra_info": {
    "note": "管理员备注"
  }
}
```

**字段说明**:
- `email` (可选): 邮箱地址，格式验证
- `phone` (可选): 手机号码
- `nick_name` (可选): 昵称，最多 100 字符
- `avatar` (可选): 头像URL，必须是有效的URL格式
- `role` (可选): 角色 (`admin`, `user`, `guest`)
- `status` (可选): 状态 (`active`, `inactive`, `banned`)
- `extra_info` (可选): 扩展信息，JSON格式

**注意**: 管理员可以修改所有字段，包括 `role` 和 `status`，但不能修改 `username`

**Postman 调用方法**:
1. 方法选择: `PATCH`
2. URL: `http://localhost:8080/api/v1/admin/users/1`
3. Headers:
   - `Content-Type: application/json`
   - `Authorization: Bearer <your_admin_access_token>`
4. Body (raw JSON):
```json
{
  "email": "newemail@example.com",
  "phone": "13900139000",
  "nick_name": "新昵称",
  "avatar": "https://example.com/avatar.jpg",
  "role": "admin",
  "status": "active",
  "extra_info": {
    "note": "管理员备注"
  }
}
```

#### 4. 删除用户（软删除）

**DELETE** `/api/v1/admin/users/{id}`

**路径参数**:
- `id`: 用户 ID

**说明**: 实际是将用户状态设置为 `banned`，不会真正删除数据

**响应**:
```json
{
  "code": 0,
  "msg": "success",
  "data": null
}
```

**Postman 调用方法**:
1. 方法选择: `DELETE`
2. URL: `http://localhost:8080/api/v1/admin/users/1`
3. Headers:
   - `Authorization: Bearer <your_admin_access_token>`

### 统计 API

#### 1. 获取文件统计信息（私有）

**GET** `/api/v1/stats?include_categories=true`

**Headers:**
```
Authorization: Bearer {access_token}
```

**Query Parameters:**
- `include_categories` (可选): 是否包含分类细化统计，默认为true

**说明**: 获取当前登录用户的文件统计信息，包括整体统计和按分类的详细统计

**响应示例**:
```json
{
  "code": 0,
  "msg": "success",
  "data": {
    "overall": {
      "total_files": 1250,
      "video_files": 150,
      "image_files": 800,
      "other_files": 300,
      "total_size": 5242880000
    },
    "by_category": [
      {
        "category_id": 1,
        "category_name": "工作文档",
        "total_files": 300,
        "video_files": 50,
        "image_files": 200,
        "other_files": 50,
        "total_size": 1048576000
      }
    ]
  }
}
```

**字段说明**:
- `overall.total_files`: 总文件数
- `overall.video_files`: 视频文件数（MIME类型以`video/`开头）
- `overall.image_files`: 图片文件数（MIME类型以`image/`开头）
- `overall.other_files`: 其他文件数
- `overall.total_size`: 总文件大小（字节）
- `by_category`: 按分类统计的详细数据（当`include_categories=true`时）

**Postman 调用方法**:
1. 方法选择: `GET`
2. URL: `http://localhost:8080/api/v1/stats?include_categories=true`
3. Headers:
   - `Authorization: Bearer <your_access_token>`

#### 2. 获取文件统计信息（公开）

**GET** `/api/v1/public/stats?include_categories=true`

**Query Parameters:**
- `include_categories` (可选): 是否包含分类细化统计，默认为true

**说明**: 获取所有用户的文件统计信息，无需登录即可访问

**响应格式**: 同上

**Postman 调用方法**:
1. 方法选择: `GET`
2. URL: `http://localhost:8080/api/v1/public/stats?include_categories=true`

### 健康检查 API

#### 健康检查

**GET** `/health`

**响应**:
```
OK
```

**Postman 调用方法**:
1. 方法选择: `GET`
2. URL: `http://localhost:8080/health`

## 文件管理 API 文档

### 功能特性

- ✅ 分片上传（支持 10w+ 并发、百 GB 大文件）
- ✅ UUID v4 分片文件名
- ✅ 分片存储路径：`./Media/{yyyy}/{MM}/{dd}/{file_md5_32位小写}/{uuid_filename}`
- ✅ 顺序信息存储在 `file.data` JSON 字段中
- ✅ MD5 秒传
- ✅ 按 chunk_map 顺序合并文件
- ✅ 文件列表、详情、搜索、标签、分类
- ✅ 文件收藏、三级删除机制
- ✅ 操作日志记录

### 删除逻辑说明

系统采用三级删除机制，支持多用户共享文件的独立删除管理：

#### 删除状态值

- **数据库 `deleted` 字段**：
  - `1`: 文件存在
  - `2`: 文件删除（最终回收站，所有用户都已永久删除）
  - `0`: 永久删除（本地文件已删除）

- **用户在 `uploaders` 中的 `deleted` 字段**：
  - `1`: 文件存在（默认值）
  - `2`: 用户回收站（用户已删除，但文件仍在数据库中）
  - `0`: 用户永久删除（对用户来说永久删除，但文件仍在数据库中）

#### 删除流程

1. **上传文件**：数据库 `deleted` 默认为 `1`（文件存在）

2. **用户删除**（`DELETE /api/v1/files/{id}`）：
   - 用户在 `uploaders` 中的 `deleted` 设置为 `2`（用户回收站）
   - 数据库 `deleted` 保持为 `1`

3. **从用户回收站永久删除**（`DELETE /api/v1/files/{id}/permanent-from-user-bin`）：
   - 用户在 `uploaders` 中的 `deleted` 设置为 `0`（用户永久删除）
   - 如果所有用户在 `uploaders` 中的 `deleted` 都为 `0`，数据库 `deleted` 设置为 `2`（最终回收站）

4. **从最终回收站永久删除**（`DELETE /api/v1/files/{id}/permanent`）：
   - 删除本地文件系统中的所有分片文件
   - 数据库 `deleted` 设置为 `0`（永久删除）
   - 文件从最终回收站中消失，所有用户都不可恢复

5. **恢复文件**（`POST /api/v1/files/{id}/restore`）：
   - 用户在 `uploaders` 中的 `deleted` 设置为 `1`（文件存在）
   - 如果数据库 `deleted = 2`，且有用户恢复，则将 `deleted` 设为 `1`

#### 文件查询逻辑

- **正常文件列表**：数据库 `deleted = 1` 且用户在 `uploaders` 中 `deleted = 1` 或不存在
- **用户回收站**：数据库 `deleted = 1` 且用户在 `uploaders` 中 `deleted = 2`
- **最终回收站**：数据库 `deleted = 2`

### API 端点

#### 1. 初始化分片上传

**POST** `/api/v1/files/chunk/init`

**Headers:**
```
Authorization: Bearer {access_token}
Content-Type: application/json
```

**Request Body:**
```json
{
  "name": "large_file.zip",
  "size": 107374182400,
  "chunks": 1024,
  "hash_md5": "a1b2c3d4e5f67890a1b2c3d4e5f67890",
  "extra_info": {
    "description": "文件描述",
    "author": "作者名"
  }
}
```

**字段说明**:
- `name` (必填): 文件名，1-255 字符
- `size` (必填): 文件大小（字节），必须大于 0
- `chunks` (必填): 分片数量，范围 1-100000
- `hash_md5` (必填): 文件的 MD5 哈希值，必须是 32 位小写字符串
- `extra_info` (可选): 扩展信息（JSON格式），将在文件上传完成后保存到 `file` 表的 `extra_info` 字段

**Response:**
```json
{
  "code": 0,
  "msg": "success",
  "data": {
    "upload_id": "550e8400-e29b-41d4-a716-446655440000"
  }
}
```

**秒传响应:**
```json
{
  "code": 0,
  "msg": "success",
  "data": {
    "upload_id": "existing:123",
    "existing_file_id": 123
  }
}
```

**Postman 调用方法:**
1. 方法选择: `POST`
2. URL: `http://localhost:8080/api/v1/files/chunk/init`
3. Headers:
   - `Content-Type: application/json`
   - `Authorization: Bearer <your_access_token>`
4. Body (raw JSON):
```json
{
  "name": "large_file.zip",
  "size": 107374182400,
  "chunks": 1024,
  "hash_md5": "a1b2c3d4e5f67890a1b2c3d4e5f67890",
  "extra_info": {
    "description": "文件描述",
    "author": "作者名"
  }
}
```

#### 2. 上传单个分片

**POST** `/api/v1/files/chunk/upload`

**Headers:**
```
Authorization: Bearer {access_token}
Content-Type: multipart/form-data
```

**Form Data:**
- `upload_id`: 上传ID（从 init 接口获取）
- `chunk_index`: 分片索引（从 0 开始）
- `file`: 分片文件数据

**字段说明**:
- `upload_id` (必填): 上传ID（从 init 接口获取）
- `chunk_index` (必填): 分片索引（从 0 开始）
- `file` (必填): 分片文件数据

**Response:**
```json
{
  "code": 0,
  "msg": "success",
  "data": null
}
```

**Postman 调用方法:**
1. 方法选择: `POST`
2. URL: `http://localhost:8080/api/v1/files/chunk/upload`
3. Headers:
   - `Authorization: Bearer <your_access_token>`
4. Body 选择 `form-data`
5. 添加字段：
   - `upload_id`: `text` 类型，值为从 init 接口获取的 upload_id
   - `chunk_index`: `text` 类型，值为分片索引（从 0 开始）
   - `file`: `file` 类型，选择要上传的分片文件

#### 3. 完成上传

**POST** `/api/v1/files/chunk/complete`

**Headers:**
```
Authorization: Bearer {access_token}
Content-Type: application/json
```

**Request Body:**
```json
{
  "upload_id": "550e8400-e29b-41d4-a716-446655440000",
  "category_ids": [1, 2],
  "tag_ids": [1, 2, 3],
  "extra_info": {
    "description": "文件描述",
    "author": "作者名"
  }
}
```

**字段说明**:
- `upload_id` (必填): 上传ID（从 init 接口获取）
- `category_ids` (可选): 分类ID数组，上传完成后自动关联到文件
- `tag_ids` (可选): 标签ID数组，上传完成后自动关联到文件
- `extra_info` (可选): 扩展信息（JSON格式），如果提供则覆盖初始化时设置的 `extra_info`

**Response:**
```json
{
  "code": 0,
  "msg": "success",
  "data": {
    "file_id": 123
  }
}
```

**Postman 调用方法:**
1. 方法选择: `POST`
2. URL: `http://localhost:8080/api/v1/files/chunk/complete`
3. Headers:
   - `Content-Type: application/json`
   - `Authorization: Bearer <your_access_token>`
4. Body (raw JSON):
```json
{
  "upload_id": "550e8400-e29b-41d4-a716-446655440000",
  "category_ids": [1, 2],
  "tag_ids": [1, 2, 3],
  "extra_info": {
    "description": "文件描述",
    "author": "作者名"
  }
}
```

#### 4. 获取上传状态

**GET** `/api/v1/files/chunk/status/{upload_id}`

**Headers:**
```
Authorization: Bearer {access_token}
```

**路径参数**:
- `upload_id`: 上传ID（从 init 接口获取）

**Response:**
```json
{
  "code": 0,
  "msg": "success",
  "data": {
    "uploaded_chunks": [0, 1, 2, 5, 10],
    "total_chunks": 1024,
    "is_complete": false
  }
}
```

**字段说明**:
- `uploaded_chunks`: 已上传的分片索引数组
- `total_chunks`: 总分片数
- `is_complete`: 是否已完成上传

**Postman 调用方法:**
1. 方法选择: `GET`
2. URL: `http://localhost:8080/api/v1/files/chunk/status/{upload_id}`
   - 将 `{upload_id}` 替换为实际的上传ID
3. Headers:
   - `Authorization: Bearer <your_access_token>`

#### 5. 下载文件

**GET** `/api/v1/files/download/{id}`

**Headers:**
```
Authorization: Bearer {access_token}
```

**路径参数**:
- `id`: 文件ID

**Response:** 文件流（二进制数据）

**Postman 调用方法:**
1. 方法选择: `GET`
2. URL: `http://localhost:8080/api/v1/files/download/{id}`
   - 将 `{id}` 替换为实际的文件ID
3. Headers:
   - `Authorization: Bearer <your_access_token>`
4. 注意: 在 Postman 中，响应会显示为二进制数据，可以点击 "Save Response" 保存文件

#### 6. 文件列表

**GET** `/api/v1/files?page=1&page_size=20&search=test&tag_id=1&category_id=2`

**Headers:**
```
Authorization: Bearer {access_token}
```

**Query Parameters:**
- `page` (可选): 页码，默认 1，最小 1
- `page_size` (可选): 每页数量，默认 20，范围 1-100
- `search` (可选): 搜索关键词（模糊匹配文件名）
- `tag_id` (可选): 标签ID（过滤指定标签的文件）
- `category_id` (可选): 分类ID（过滤指定分类的文件）
- `recycle_bin` (可选): 
  - `normal` 或不传：仅查看正常文件（数据库 `deleted = 1` 且用户在 `uploaders` 中 `deleted = 1` 或不存在）
  - `user_recycle_bin`: 查看用户回收站中文件（数据库 `deleted = 1` 且用户在 `uploaders` 中 `deleted = 2`）
  - `final_recycle_bin`: 查看最终回收站中文件（数据库 `deleted = 2`，所有用户都已永久删除）

**Response:**
```json
{
  "code": 0,
  "msg": "success",
  "data": {
    "files": [
      {
        "id": 123,
        "name": "test.zip",
        "extension": "zip",
        "size": 1024,
        "mime_type": "application/zip",
        "hash_md5": "a1b2c3d4e5f67890a1b2c3d4e5f67890",
        "created_at": "2025-01-01T00:00:00Z",
        "updated_at": "2025-01-01T00:00:00Z",
        "owner_id": 1,
        "thumbnail_uuid": "550e8400-e29b-41d4-a716-446655440000",
        "width": 1920,
        "height": 1080
      }
    ],
    "total": 100,
    "page": 1,
    "page_size": 20
  }
}
```

**Postman 调用方法:**
1. 方法选择: `GET`
2. URL: `http://localhost:8080/api/v1/files?page=1&page_size=20&search=test&tag_id=1&category_id=2`
3. Headers:
   - `Authorization: Bearer <your_access_token>`

#### 7. 获取文件详情

**GET** `/api/v1/files/{id}`

**Headers:**
```
Authorization: Bearer {access_token}
```

**路径参数**:
- `id`: 文件ID

**Response:**
```json
{
  "code": 0,
  "msg": "success",
  "data": {
    "id": 123,
    "name": "test.zip",
    "extension": "zip",
    "size": 1024,
    "mime_type": "application/zip",
    "data": {
      "storage": "local",
      "root": "Media/2025/01/01/a1b2c3d4e5f67890a1b2c3d4e5f67890",
      "md5": "a1b2c3d4e5f67890a1b2c3d4e5f67890",
      "chunks": 1024,
      "chunk_map": [
        {
          "index": 0,
          "uuid": "550e8400-e29b-41d4-a716-446655440000",
          "size": 5242880
        }
      ],
      "complete_path": "Media/2025/01/01/a1b2c3d4e5f67890a1b2c3d4e5f67890/complete"
    },
    "hash_md5": "a1b2c3d4e5f67890a1b2c3d4e5f67890",
    "created_at": "2025-01-01T00:00:00Z",
    "updated_at": "2025-01-01T00:00:00Z",
    "owner_id": 1
  }
}
```

**字段说明**:
- `id`: 文件ID
- `name`: 文件名
- `extension`: 文件扩展名
- `size`: 文件大小（字节）
- `mime_type`: MIME 类型
- `data`: 文件存储信息（包含分片信息）
  - `storage`: 存储类型（"local"）
  - `root`: 文件存储根路径
  - `md5`: 文件MD5值
  - `chunks`: 分片数量
  - `chunk_map`: 分片映射信息
  - `complete_path`: 完整文件路径（可选，通常为null）
  - `thumbnail_path`: 缩略图路径（可选，仅图片/视频文件）
  - `width`: 图片/视频宽度（可选，仅图片/视频文件）
  - `height`: 图片/视频高度（可选，仅图片/视频文件）
- `hash_md5`: 文件 MD5 哈希值
- `created_at`: 创建时间
- `updated_at`: 更新时间
- `owner_id`: 文件所有者ID
- `thumbnail_uuid`: 缩略图UUID（可选，仅当文件有缩略图时）
- `width`: 图片/视频宽度（可选，仅图片/视频文件）
- `height`: 图片/视频高度（可选，仅图片/视频文件）

**Postman 调用方法:**
1. 方法选择: `GET`
2. URL: `http://localhost:8080/api/v1/files/{id}`
   - 将 `{id}` 替换为实际的文件ID
3. Headers:
   - `Authorization: Bearer <your_access_token>`

#### 8. 收藏与取消收藏

**添加收藏**  
**POST** `/api/v1/files/{id}/favorite`

**Headers:**
```
Authorization: Bearer {access_token}
```

**路径参数**:
- `id`: 文件ID

**Response:**
```json
{
  "code": 0,
  "msg": "success",
  "data": null
}
```

**Postman 调用方法:**
1. 方法选择: `POST`
2. URL: `http://localhost:8080/api/v1/files/{id}/favorite`
   - 将 `{id}` 替换为实际的文件ID
3. Headers:
   - `Authorization: Bearer <your_access_token>`

**取消收藏**  
**DELETE** `/api/v1/files/{id}/favorite`

**Headers:**
```
Authorization: Bearer {access_token}
```

**Response:**
```json
{
  "code": 0,
  "msg": "success",
  "data": null
}
```

**Postman 调用方法:**
1. 方法选择: `DELETE`
2. URL: `http://localhost:8080/api/v1/files/{id}/favorite`
3. Headers:
   - `Authorization: Bearer <your_access_token>`

#### 9. 添加标签

**POST** `/api/v1/files/{id}/tags`

**Headers:**
```
Authorization: Bearer {access_token}
Content-Type: application/json
```

**路径参数**:
- `id`: 文件ID

**Request Body:**
```json
{
  "tag_ids": [1, 2, 3]
}
```

**字段说明**:
- `tag_ids` (必填): 标签ID数组

**Response:**
```json
{
  "code": 0,
  "msg": "success",
  "data": null
}
```

**Postman 调用方法:**
1. 方法选择: `POST`
2. URL: `http://localhost:8080/api/v1/files/{id}/tags`
   - 将 `{id}` 替换为实际的文件ID
3. Headers:
   - `Content-Type: application/json`
   - `Authorization: Bearer <your_access_token>`
4. Body (raw JSON):
```json
{
  "tag_ids": [1, 2, 3]
}
```

#### 10. 添加分类

**POST** `/api/v1/files/{id}/categories`

**Headers:**
```
Authorization: Bearer {access_token}
Content-Type: application/json
```

**路径参数**:
- `id`: 文件ID

**Request Body:**
```json
{
  "category_ids": [1, 2]
}
```

**字段说明**:
- `category_ids` (必填): 分类ID数组

**Response:**
```json
{
  "code": 0,
  "msg": "success",
  "data": null
}
```

**Postman 调用方法:**
1. 方法选择: `POST`
2. URL: `http://localhost:8080/api/v1/files/{id}/categories`
   - 将 `{id}` 替换为实际的文件ID
3. Headers:
   - `Content-Type: application/json`
   - `Authorization: Bearer <your_access_token>`
4. Body (raw JSON):
```json
{
  "category_ids": [1, 2]
}
```

#### 11. 更新文件信息

**PATCH** `/api/v1/files/{id}`

**Headers:**
```
Authorization: Bearer {access_token}
Content-Type: application/json
```

**路径参数**:
- `id`: 文件ID

**Request Body:**
```json
{
  "name": "new_file_name.zip",
  "extra_info": {
    "description": "更新后的文件描述",
    "author": "作者名"
  }
}
```

**字段说明**:
- `name` (可选): 文件名，1-255 字符
- `extra_info` (可选): 扩展信息（JSON格式）

**说明**: 只有文件所有者可以更新自己的文件信息

**Response:**
```json
{
  "code": 0,
  "msg": "success",
  "data": {
    "id": 123,
    "name": "new_file_name.zip",
    "extension": "zip",
    "size": 1024,
    "mime_type": "application/zip",
    "data": {
      "storage": "local",
      "root": "Media/2025/01/01/a1b2c3d4e5f67890a1b2c3d4e5f67890",
      "md5": "a1b2c3d4e5f67890a1b2c3d4e5f67890",
      "chunks": 1024,
      "chunk_map": [
        {
          "index": 0,
          "uuid": "550e8400-e29b-41d4-a716-446655440000",
          "size": 5242880
        }
      ],
      "complete_path": null,
      "thumbnail_path": "Media/thumbnails/2025/01/01/a1b2c3d4e5f67890a1b2c3d4e5f67890/550e8400-e29b-41d4-a716-446655440000.thumb",
      "width": 1920,
      "height": 1080
    },
    "hash_md5": "a1b2c3d4e5f67890a1b2c3d4e5f67890",
    "created_at": "2025-01-01T00:00:00Z",
    "updated_at": "2025-01-01T00:00:00Z",
    "owner_id": 1,
    "extra_info": {
      "description": "更新后的文件描述",
      "author": "作者名"
    }
  }
}
```

**Postman 调用方法:**
1. 方法选择: `PATCH`
2. URL: `http://localhost:8080/api/v1/files/{id}`
   - 将 `{id}` 替换为实际的文件ID
3. Headers:
   - `Content-Type: application/json`
   - `Authorization: Bearer <your_access_token>`
4. Body (raw JSON):
```json
{
  "name": "new_file_name.zip",
  "extra_info": {
    "description": "更新后的文件描述",
    "author": "作者名"
  }
}
```

#### 12. 生成文件缩略图

**POST** `/api/v1/files/{id}/thumbnail`

**Headers:**
```
Authorization: Bearer {access_token}
```

**路径参数**:
- `id`: 文件ID

**说明**: 
- 仅支持图片和视频文件
- 如果文件已有缩略图，直接返回现有缩略图UUID
- 生成的缩略图会加密存储，路径保存在文件的data字段中
- 缩略图最大尺寸为300x300像素，保持原始宽高比
- 视频缩略图从视频的1秒位置提取帧，需要系统安装ffmpeg

**Response:**
```json
{
  "code": 0,
  "msg": "success",
  "data": {
    "thumbnail_uuid": "550e8400-e29b-41d4-a716-446655440000"
  }
}
```

**字段说明**:
- `thumbnail_uuid`: 缩略图UUID（用于后续获取缩略图）

**Postman 调用方法:**
1. 方法选择: `POST`
2. URL: `http://localhost:8080/api/v1/files/{id}/thumbnail`
   - 将 `{id}` 替换为实际的文件ID
3. Headers:
   - `Authorization: Bearer <your_access_token>`

#### 13. 获取文件缩略图

**GET** `/api/v1/files/{id}/thumbnail`

**Headers:**
```
Authorization: Bearer {access_token}
```

**路径参数**:
- `id`: 文件ID

**说明**: 
- 返回解密后的缩略图图片（JPEG格式）
- 如果文件没有缩略图，返回404错误
- 需要文件访问权限

**Response:** 图片流（二进制数据，Content-Type: image/jpeg）

**Postman 调用方法:**
1. 方法选择: `GET`
2. URL: `http://localhost:8080/api/v1/files/{id}/thumbnail`
   - 将 `{id}` 替换为实际的文件ID
3. Headers:
   - `Authorization: Bearer <your_access_token>`
4. 注意: 在 Postman 中，响应会显示为二进制数据，可以点击 "Save Response" 保存图片

#### 14. 生成 HLS 流文件

**POST** `/api/v1/files/{id}/hls`

**Headers:**
```
Authorization: Bearer {access_token}
```

**路径参数**:
- `id`: 文件ID

**说明**: 
- 仅支持视频文件
- 如果文件已有 HLS 流文件，直接返回现有 HLS 路径
- 使用 ffmpeg 生成 HLS 流文件，需要系统安装 ffmpeg
- HLS 文件存储在数据块目录下的 `hls` 目录中（`{data.root}/hls/`）
- 生成的 m3u8 文件会加密存储，路径保存在文件的 `data.hls_path` 字段中
- HLS 分段时长设置为 10 秒

**Response:**
```json
{
  "code": 0,
  "msg": "success",
  "data": {
    "hls_path": "Media/2025/01/01/a1b2c3d4e5f67890a1b2c3d4e5f67890/hls/playlist.m3u8.encrypted"
  }
}
```

**字段说明**:
- `hls_path`: HLS 文件路径（加密后的 m3u8 文件，相对于项目根目录）

**Postman 调用方法:**
1. 方法选择: `POST`
2. URL: `http://localhost:8080/api/v1/files/{id}/hls`
   - 将 `{id}` 替换为实际的文件ID
3. Headers:
   - `Authorization: Bearer <your_access_token>`

#### 15. 获取 HLS 播放 URL

**GET** `/api/v1/files/{id}/hls`

**Headers:**
```
Authorization: Bearer {access_token}
```

**路径参数**:
- `id`: 文件ID

**说明**: 
- 返回 HLS 文件路径，用于前端构建播放 URL
- 如果文件没有生成 HLS 流文件，返回404错误
- 需要文件访问权限

**Response:**
```json
{
  "code": 0,
  "msg": "success",
  "data": {
    "hls_path": "Media/2025/01/01/a1b2c3d4e5f67890a1b2c3d4e5f67890/hls/playlist.m3u8.encrypted"
  }
}
```

**字段说明**:
- `hls_path`: HLS 文件路径（加密后的 m3u8 文件，相对于项目根目录）

**Postman 调用方法:**
1. 方法选择: `GET`
2. URL: `http://localhost:8080/api/v1/files/{id}/hls`
   - 将 `{id}` 替换为实际的文件ID
3. Headers:
   - `Authorization: Bearer <your_access_token>`

#### 16. 获取解密后的 HLS m3u8 内容

**GET** `/api/v1/files/{id}/hls/m3u8`

**Headers:**
```
Authorization: Bearer {access_token}
```

**路径参数**:
- `id`: 文件ID

**说明**: 
- 返回解密后的 m3u8 文件内容（文本格式）
- 如果文件没有生成 HLS 流文件，返回404错误
- 需要文件访问权限
- m3u8 文件在存储时已加密，此接口会自动解密后返回

**Response:** m3u8 文件内容（文本数据，Content-Type: application/vnd.apple.mpegurl）

**响应示例**:
```
#EXTM3U
#EXT-X-VERSION:3
#EXT-X-TARGETDURATION:10
#EXTINF:10.0,
segment_000.ts
#EXTINF:10.0,
segment_001.ts
#EXT-X-ENDLIST
```

**Postman 调用方法:**
1. 方法选择: `GET`
2. URL: `http://localhost:8080/api/v1/files/{id}/hls/m3u8`
   - 将 `{id}` 替换为实际的文件ID
3. Headers:
   - `Authorization: Bearer <your_access_token>`
4. 注意: 在 Postman 中，响应会显示为文本数据

#### 17. 删除文件（移动到用户回收站）

**DELETE** `/api/v1/files/{id}`

**Headers:**
```
Authorization: Bearer {access_token}
```

**路径参数**:
- `id`: 文件ID

**说明**: 删除文件，将文件移动到用户回收站。在 `uploaders` 中标记该用户的 `deleted = 2`。当所有用户在 `uploaders` 中的 `deleted` 都为 0 时，数据库 `deleted` 会被设置为 2（最终回收站）。

**Response:**
```json
{
  "code": 0,
  "msg": "success",
  "data": null
}
```

**Postman 调用方法:**
1. 方法选择: `DELETE`
2. URL: `http://localhost:8080/api/v1/files/{id}`
   - 将 `{id}` 替换为实际的文件ID
3. Headers:
   - `Authorization: Bearer <your_access_token>`

#### 18. 恢复文件（从用户回收站恢复）

**POST** `/api/v1/files/{id}/restore`

**Headers:**
```
Authorization: Bearer {access_token}
```

**说明**: 从用户回收站恢复文件。在 `uploaders` 中标记该用户的 `deleted = 1`（文件存在）。如果数据库 `deleted = 2`（最终回收站），且有用户恢复，则将 `deleted` 设为 1。

**Response:**
```json
{
  "code": 0,
  "msg": "success",
  "data": null
}
```

**Postman 调用方法:**
1. 方法选择: `POST`
2. URL: `http://localhost:8080/api/v1/files/{id}/restore`
3. Headers:
   - `Authorization: Bearer <your_access_token>`

#### 19. 从用户回收站永久删除（对用户来说永久删除）

**DELETE** `/api/v1/files/{id}/permanent-from-user-bin`

**Headers:**
```
Authorization: Bearer {access_token}
```

**说明**: 从用户回收站永久删除文件（对用户来说永久删除，但文件仍在数据库中）。在 `uploaders` 中标记该用户的 `deleted = 0`。当所有用户在 `uploaders` 中的 `deleted` 都为 0 时，数据库 `deleted` 会被设置为 2（最终回收站）。

**Response:**
```json
{
  "code": 0,
  "msg": "success",
  "data": null
}
```

**Postman 调用方法:**
1. 方法选择: `DELETE`
2. URL: `http://localhost:8080/api/v1/files/{id}/permanent-from-user-bin`
   - 将 `{id}` 替换为实际的文件ID
3. Headers:
   - `Authorization: Bearer <your_access_token>`

#### 20. 永久删除文件（从最终回收站删除，删除本地文件）

**DELETE** `/api/v1/files/{id}/permanent`

**Headers:**
```
Authorization: Bearer {access_token}
```

**说明**: 仅当文件位于最终回收站（数据库 `deleted = 2`）时才可执行永久删除。操作会删除本地文件系统中的所有分片文件，并将数据库 `deleted` 设置为 0。文件从最终回收站中消失，所有用户都不可恢复。

**Response:**
```json
{
  "code": 0,
  "msg": "success",
  "data": null
}
```

**Postman 调用方法:**
1. 方法选择: `DELETE`
2. URL: `http://localhost:8080/api/v1/files/{id}/permanent`
3. Headers:
   - `Authorization: Bearer <your_access_token>`

## 分类和标签管理 API 文档

### 分类管理 API

所有分类管理 API 都需要在请求头中携带 Access Token。

**请求头格式**:
```
Authorization: Bearer <access_token>
```

#### 1. 获取所有分类

**GET** `/api/v1/categories`

**响应示例**:
```json
{
  "code": 0,
  "msg": "success",
  "data": [
    {
      "id": 1,
      "name": "文档",
      "parent_id": null,
      "description": "文档分类",
      "sort_order": 0,
      "created_at": "2025-01-01T00:00:00Z",
      "updated_at": "2025-01-01T00:00:00Z"
    }
  ]
}
```

**Postman 调用方法**:
1. 方法选择: `GET`
2. URL: `http://localhost:8080/api/v1/categories`
3. Headers:
   - `Authorization: Bearer <your_access_token>`

#### 2. 获取所有分类（带文件统计）

**GET** `/api/v1/categories/with-stats`

**说明**: 获取所有分类及其文件统计信息（视频、图片、其他文件数量）

**响应示例**:
```json
{
  "code": 0,
  "msg": "success",
  "data": [
    {
      "id": 1,
      "name": "文档",
      "parent_id": null,
      "description": "文档分类",
      "sort_order": 0,
      "created_at": "2025-01-01T00:00:00Z",
      "updated_at": "2025-01-01T00:00:00Z",
      "video_count": 5,
      "image_count": 10,
      "other_count": 3,
      "total_count": 18
    }
  ]
}
```

**字段说明**:
- `video_count`: 该分类下的视频文件数量
- `image_count`: 该分类下的图片文件数量
- `other_count`: 该分类下的其他类型文件数量
- `total_count`: 该分类下的总文件数量

**Postman 调用方法**:
1. 方法选择: `GET`
2. URL: `http://localhost:8080/api/v1/categories/with-stats`
3. Headers:
   - `Authorization: Bearer <your_access_token>`

#### 3. 创建分类

**POST** `/api/v1/categories`

**请求体**:
```json
{
  "name": "文档",
  "parent_id": null,
  "description": "文档分类",
  "sort_order": 0
}
```

**字段说明**:
- `name` (必填): 分类名称，1-255 字符
- `parent_id` (可选): 父分类ID，用于创建子分类
- `description` (可选): 分类描述，最多 1000 字符
- `sort_order` (可选): 排序顺序，默认为 0

**响应示例**:
```json
{
  "code": 0,
  "msg": "success",
  "data": { "id": 1 }
}
```

**Postman 调用方法**:
1. 方法选择: `POST`
2. URL: `http://localhost:8080/api/v1/categories`
3. Headers:
   - `Content-Type: application/json`
   - `Authorization: Bearer <your_access_token>`
4. Body (raw JSON):
```json
{
  "name": "文档",
  "parent_id": null,
  "description": "文档分类",
  "sort_order": 0
}
```

#### 4. 更新分类

**PATCH** `/api/v1/categories/{id}`

**路径参数**:
- `id`: 分类ID

**请求体**:
```json
{
  "name": "更新后的分类名",
  "parent_id": null,
  "description": "更新后的描述",
  "sort_order": 1
}
```

**字段说明**:
- `name` (可选): 分类名称，1-255 字符
- `parent_id` (可选): 父分类ID
- `description` (可选): 分类描述，最多 1000 字符
- `sort_order` (可选): 排序顺序

**响应示例**:
```json
{
  "code": 0,
  "msg": "success",
  "data": null
}
```

**Postman 调用方法**:
1. 方法选择: `PATCH`
2. URL: `http://localhost:8080/api/v1/categories/{id}`
   - 将 `{id}` 替换为实际的分类ID
3. Headers:
   - `Content-Type: application/json`
   - `Authorization: Bearer <your_access_token>`
4. Body (raw JSON):
```json
{
  "name": "更新后的分类名",
  "parent_id": null,
  "description": "更新后的描述",
  "sort_order": 1
}
```

#### 5. 删除分类

**DELETE** `/api/v1/categories/{id}`

**路径参数**:
- `id`: 分类ID

**说明**: 只能删除没有子分类的分类

**响应示例**:
```json
{
  "code": 0,
  "msg": "success",
  "data": null
}
```

**Postman 调用方法**:
1. 方法选择: `DELETE`
2. URL: `http://localhost:8080/api/v1/categories/{id}`
   - 将 `{id}` 替换为实际的分类ID
3. Headers:
   - `Authorization: Bearer <your_access_token>`

### 标签管理 API

所有标签管理 API 都需要在请求头中携带 Access Token。

**请求头格式**:
```
Authorization: Bearer <access_token>
```

#### 1. 获取所有标签

**GET** `/api/v1/tags`

**响应示例**:
```json
{
  "code": 0,
  "msg": "success",
  "data": [
    {
      "id": 1,
      "name": "重要",
      "color": "#FF0000",
      "created_at": "2025-01-01T00:00:00Z"
    }
  ]
}
```

**Postman 调用方法**:
1. 方法选择: `GET`
2. URL: `http://localhost:8080/api/v1/tags`
3. Headers:
   - `Authorization: Bearer <your_access_token>`

#### 2. 获取所有标签（带文件统计）

**GET** `/api/v1/tags/with-stats`

**说明**: 获取所有标签及其文件统计信息（视频、图片、其他文件数量）

**响应示例**:
```json
{
  "code": 0,
  "msg": "success",
  "data": [
    {
      "id": 1,
      "name": "重要",
      "color": "#FF0000",
      "created_at": "2025-01-01T00:00:00Z",
      "video_count": 2,
      "image_count": 8,
      "other_count": 1,
      "total_count": 11
    }
  ]
}
```

**字段说明**:
- `video_count`: 该标签下的视频文件数量
- `image_count`: 该标签下的图片文件数量
- `other_count`: 该标签下的其他类型文件数量
- `total_count`: 该标签下的总文件数量

**Postman 调用方法**:
1. 方法选择: `GET`
2. URL: `http://localhost:8080/api/v1/tags/with-stats`
3. Headers:
   - `Authorization: Bearer <your_access_token>`

#### 3. 创建标签

**POST** `/api/v1/tags`

**请求体**:
```json
{
  "name": "重要",
  "color": "#FF0000"
}
```

**字段说明**:
- `name` (必填): 标签名称，1-100 字符，唯一
- `color` (可选): 标签颜色（十六进制格式），最多 7 字符

**响应示例**:
```json
{
  "code": 0,
  "msg": "success",
  "data": { "id": 1 }
}
```

**Postman 调用方法**:
1. 方法选择: `POST`
2. URL: `http://localhost:8080/api/v1/tags`
3. Headers:
   - `Content-Type: application/json`
   - `Authorization: Bearer <your_access_token>`
4. Body (raw JSON):
```json
{
  "name": "重要",
  "color": "#FF0000"
}
```

#### 4. 更新标签

**PATCH** `/api/v1/tags/{id}`

**路径参数**:
- `id`: 标签ID

**请求体**:
```json
{
  "name": "更新后的标签名",
  "color": "#00FF00"
}
```

**字段说明**:
- `name` (可选): 标签名称，1-100 字符
- `color` (可选): 标签颜色（十六进制格式），最多 7 字符

**响应示例**:
```json
{
  "code": 0,
  "msg": "success",
  "data": null
}
```

**Postman 调用方法**:
1. 方法选择: `PATCH`
2. URL: `http://localhost:8080/api/v1/tags/{id}`
   - 将 `{id}` 替换为实际的标签ID
3. Headers:
   - `Content-Type: application/json`
   - `Authorization: Bearer <your_access_token>`
4. Body (raw JSON):
```json
{
  "name": "更新后的标签名",
  "color": "#00FF00"
}
```

#### 5. 删除标签

**DELETE** `/api/v1/tags/{id}`

**路径参数**:
- `id`: 标签ID

**响应示例**:
```json
{
  "code": 0,
  "msg": "success",
  "data": null
}
```

**Postman 调用方法**:
1. 方法选择: `DELETE`
2. URL: `http://localhost:8080/api/v1/tags/{id}`
   - 将 `{id}` 替换为实际的标签ID
3. Headers:
   - `Authorization: Bearer <your_access_token>`

### 数据库表结构

执行 `file_chunk_temp.sql` 创建临时分片表：

```sql
CREATE TABLE IF NOT EXISTS `file_chunk_temp` (
  `id` bigint unsigned NOT NULL AUTO_INCREMENT,
  `upload_id` varchar(36) NOT NULL,
  `chunk_index` int unsigned NOT NULL,
  `uuid_filename` varchar(36) NOT NULL,
  `file_path` varchar(1024) NOT NULL,
  `size` bigint unsigned NOT NULL DEFAULT '0',
  `hash_md5` char(32) NOT NULL,
  `created_at` datetime NOT NULL DEFAULT CURRENT_TIMESTAMP,
  PRIMARY KEY (`id`),
  UNIQUE KEY `uk_upload_chunk` (`upload_id`, `chunk_index`),
  KEY `idx_upload_id` (`upload_id`),
  KEY `idx_hash_md5` (`hash_md5`),
  KEY `idx_created_at` (`created_at`)
) ENGINE=InnoDB DEFAULT CHARSET=utf8mb4 COLLATE=utf8mb4_unicode_ci;
```

### 使用示例

#### JavaScript/TypeScript 客户端示例

```javascript
// 1. 初始化上传
const initResponse = await fetch('http://localhost:8080/api/v1/files/chunk/init', {
  method: 'POST',
  headers: {
    'Authorization': `Bearer ${token}`,
    'Content-Type': 'application/json'
  },
  body: JSON.stringify({
    name: 'large_file.zip',
    size: 107374182400,
    chunks: 1024,
    hash_md5: 'a1b2c3d4e5f67890a1b2c3d4e5f67890'
  })
});
const { data: { upload_id } } = await initResponse.json();

// 2. 上传分片
const formData = new FormData();
formData.append('upload_id', upload_id);
formData.append('chunk_index', '0');
formData.append('file', chunkBlob);

await fetch('http://localhost:8080/api/v1/files/chunk/upload', {
  method: 'POST',
  headers: {
    'Authorization': `Bearer ${token}`
  },
  body: formData
});

// 3. 完成上传
await fetch('http://localhost:8080/api/v1/files/chunk/complete', {
  method: 'POST',
  headers: {
    'Authorization': `Bearer ${token}`,
    'Content-Type': 'application/json'
  },
  body: JSON.stringify({ upload_id })
});
```

### 性能特性

- **高并发**: 使用 DashMap 实现线程安全的分片管理，支持 10w+ 并发上传
- **大文件支持**: 使用异步 IO 和流式处理，支持百 GB 级别大文件
- **零拷贝**: 使用 BufWriter 和异步流，减少内存拷贝
- **MD5 秒传**: 通过 hash_md5 唯一索引实现秒传功能

## 错误码说明

- `0`: 成功
- `400`: 请求参数错误（验证失败）
- `401`: 未认证或 token 无效
- `403`: 权限不足（需要管理员权限）
- `404`: 资源不存在
- `500`: 服务器内部错误

## 安全特性

1. **密码安全**: 使用 Argon2 进行密码哈希，绝不返回明文密码
2. **防止用户名枚举**: 注册和登录失败时返回统一的错误信息
3. **JWT 认证**: Access Token 24 小时有效期，Refresh Token 7 天有效期
4. **输入验证**: 所有输入都经过 validator 严格校验
5. **SQL 注入防护**: 使用 SeaORM 参数绑定，防止 SQL 注入
6. **权限控制**: 基于角色的访问控制（RBAC）
7. **CORS 支持**: 支持跨域请求

## 性能优化

1. **数据库索引**: 合理使用已有索引（`idx_role_status`、`idx_created_at` 等）
2. **分页查询**: 使用 SeaORM 的 limit/offset 进行分页
3. **连接池**: SeaORM 自动管理数据库连接池
4. **异步处理**: 使用 Actix-web 的异步特性提高并发性能

## Postman 集合示例

### 创建 Postman Collection

1. 打开 Postman，创建新的 Collection，命名为 "用户管理系统 API"

2. 创建环境变量（Environment）:
   - `base_url`: `http://localhost:8080`
   - `access_token`: (登录后自动设置)
   - `refresh_token`: (登录后自动设置)

3. 设置 Collection 级别的变量:
   - 在 Collection 的 Variables 标签页添加:
     - `base_url`: `http://localhost:8080`

4. 创建请求示例:

**注册用户**:
- Method: `POST`
- URL: `{{base_url}}/api/v1/auth/register`
- Headers: `Content-Type: application/json`
- Body (raw JSON):
```json
{
  "username": "testuser",
  "password": "password123",
  "email": "test@example.com",
  "nick_name": "测试用户"
}
```

**登录**:
- Method: `POST`
- URL: `{{base_url}}/api/v1/auth/login`
- Headers: `Content-Type: application/json`
- Body (raw JSON):
```json
{
  "username_or_email": "testuser",
  "password": "password123"
}
```
- Tests (在登录成功后自动保存 token):
```javascript
if (pm.response.code === 200) {
    var jsonData = pm.response.json();
    pm.environment.set("access_token", jsonData.data.access_token);
    pm.environment.set("refresh_token", jsonData.data.refresh_token);
}
```

**获取当前用户信息**:
- Method: `GET`
- URL: `{{base_url}}/api/v1/users/me`
- Headers: `Authorization: Bearer {{access_token}}`

**刷新 Token**:
- Method: `POST`
- URL: `{{base_url}}/api/v1/auth/refresh`
- Headers: `Content-Type: application/json`
- Body (raw JSON):
```json
{
  "refresh_token": "{{refresh_token}}"
}
```
- Tests:
```javascript
if (pm.response.code === 200) {
    var jsonData = pm.response.json();
    pm.environment.set("access_token", jsonData.data.access_token);
    pm.environment.set("refresh_token", jsonData.data.refresh_token);
}
```

## 开发建议

### Rate Limiting

建议在生产环境中添加速率限制中间件，防止暴力破解和DDoS攻击。

### Token 黑名单

对于 logout 功能，可以在生产环境中实现 token 黑名单机制，使用 Redis 存储已失效的 token。

### 日志记录

项目已集成 tracing，建议在生产环境中配置日志级别和输出格式。

### 数据库备份

定期备份数据库，确保数据安全。

## 许可证

MIT License
