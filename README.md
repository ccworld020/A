# Rust 文件管理系统 API

基于 Rust + Actix-web + SeaORM + MySQL 开发的高性能、安全的企业级文件管理系统。支持分片上传、HLS流媒体、批量下载、用户权限管理等完整功能，提供现代化的文件生命周期管理解决方案。

## 🎯 核心特性

### 🚀 高性能架构
- **异步处理**: 基于 Tokio 的异步运行时，支持高并发请求
- **零拷贝上传**: 分片上传结合内存映射，减少内存拷贝开销
- **智能缓存**: Blake3秒传机制，避免重复文件上传
- **流式处理**: 支持百GB级别大文件的高效处理

### 🔐 安全与权限
- **JWT认证**: 双token机制（Access Token + Refresh Token）
- **RBAC权限**: 基于角色的访问控制（用户/管理员）
- **文件名清理**: 防止路径遍历攻击
- **SQL注入防护**: 参数化查询，杜绝注入风险
- **密码安全**: Argon2哈希算法，保护用户凭据

### 📁 智能文件管理
- **分片上传**: 支持断点续传，完美处理大文件
- **多级回收站**: 三级删除机制，防止误删数据
- **批量操作**: ZIP压缩下载，按目录结构组织文件
- **多媒体支持**: 自动生成缩略图和HLS流媒体
- **标签分类**: 灵活的文件组织和管理方式
- **文件夹管理**: 层级文件夹结构，支持创建、移动、重命名、分享
- **版本控制**: 文件版本历史管理，支持版本恢复和清理
- **访问控制**: 细粒度权限系统，支持用户、组、公开权限
- **操作审计**: 完整的操作日志记录和审计跟踪

### 🎨 现代化体验
- **RESTful API**: 遵循REST设计原则的标准接口
- **统一响应**: 规范化的JSON响应格式
- **详细文档**: 完整的API文档和使用示例
- **Docker支持**: 一键部署，生产环境就绪

## 🛠️ 技术架构

### 核心框架
- **Web框架**: Actix-web 4.9 - 高性能异步Web框架
- **ORM**: SeaORM 1.1 + SQLx - 混合ORM架构，支持复杂查询和原生SQL
- **数据库**: MySQL 8.0+ - 支持高并发连接池和事务
- **运行时**: Tokio 1.0 - 异步运行时

### 安全组件
- **认证**: jsonwebtoken 9.3 - JWT令牌处理
- **密码**: argon2 0.5 - 密码哈希算法
- **验证**: validator 0.19 - 请求数据验证
- **加密**: aes-gcm 0.10 - 缩略图加密存储

### 多媒体处理
- **图像**: image 0.25 - 缩略图生成
- **视频**: ffmpeg - HLS流媒体和视频缩略图
- **压缩**: zip 2.2 - 批量下载压缩

### 工具库
- **异步**: futures-util 0.3 - 异步工具函数
- **序列化**: serde + serde_json - 数据序列化
- **日志**: tracing + tracing-subscriber - 结构化日志
- **并发**: dashmap 6.1 - 线程安全内存管理
- **UUID**: uuid 1.11 - 唯一标识符生成
- **哈希**: blake3 1.5 - 文件哈希计算

### 开发工具
- **错误处理**: thiserror 1.0 - 错误类型定义
- **配置**: toml 0.8 - 配置文件解析
- **系统**: num_cpus 1.16 - CPU核心数检测
- **MIME**: mime_guess 2.0 - 文件类型检测

## 🚀 快速开始

### 📋 系统要求

- **Rust**: 1.75+ (推荐使用 rustup 安装)
- **MySQL**: 8.0+
- **FFmpeg**: 用于视频处理 (可选)
- **Docker**: 用于容器化部署 (推荐)

### 📦 安装依赖

```bash
# Ubuntu/Debian
sudo apt update && sudo apt install -y ffmpeg mysql-server

# macOS
brew install ffmpeg mysql

# Windows (使用 Chocolatey)
choco install ffmpeg mysql
```

### 🗄️ 数据库初始化

```bash
# 创建数据库
mysql -u root -p -e "CREATE DATABASE file_manager CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci;"

# 导入表结构
mysql -u root -p file_manager < DDL.SQL
```

### ⚙️ 配置文件

创建 `config.toml` 配置文件：

```toml
[database]
host = "127.0.0.1"
port = 3306
username = "root"
password = "your_password"
database = "file_manager"

[jwt]
secret = "your-super-secret-jwt-key-minimum-32-characters"
access_exp = 86400    # 24小时
refresh_exp = 604800  # 7天

[server]
host = "0.0.0.0"
port = 8080
worker_threads = 0    # 0表示自动检测CPU核心数

[thumbnail]
encryption_key = "N7xQ2sP9vYwA4tKfH3uD8mR6cJ1L0bZq"
```

> **安全提醒**: 生产环境请修改JWT密钥和缩略图加密密钥，配置文件包含敏感信息请勿提交到版本控制

### ▶️ 启动服务

```bash
# 开发模式
cargo run

# 生产模式 (推荐)
cargo run --release
```

服务启动后访问: `http://localhost:8080`

### 🐳 Docker 部署

#### 使用 Docker Compose

```bash
# 克隆项目
git clone <repository-url>
cd rust-file-manager

# 启动服务
docker-compose up -d

# 查看日志
docker-compose logs -f

# 停止服务
docker-compose down
```

## 📚 API 概览

### 🔗 基础信息
- **Base URL**: `http://localhost:8080/api/v1`
- **认证**: JWT Bearer Token
- **数据格式**: JSON

### 📤 响应格式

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

**常见错误码**:
- `400`: 请求参数错误
- `401`: 未认证或令牌过期
- `403`: 权限不足
- `404`: 资源不存在
- `409`: 资源冲突 (如用户名已存在)
- `422`: 数据验证失败
- `500`: 服务器内部错误

**认证错误处理**:
当Access Token过期时，API会返回401错误。此时需要使用Refresh Token获取新的Access Token：

```javascript
// 自动刷新token的示例
async function apiRequest(url, options = {}) {
  let response = await fetch(url, options);

  if (response.status === 401) {
    // 尝试刷新token
    const refreshResponse = await fetch('/api/v1/auth/refresh', {
      method: 'POST',
      headers: {
        'Authorization': `Bearer ${refreshToken}`
      }
    });

    if (refreshResponse.ok) {
      const data = await refreshResponse.json();
      localStorage.setItem('accessToken', data.data.access_token);
      // 重试原始请求
      options.headers = {
        ...options.headers,
        'Authorization': `Bearer ${localStorage.getItem('accessToken')}`
      };
      response = await fetch(url, options);
    }
  }

  return response;
}
```

### 🔑 认证方式
```
Authorization: Bearer <access_token>
```

### 🚀 快速导航

| 功能模块 | 接口数量 | 主要接口 |
|---------|---------|---------|
| 🔐 **认证接口** | 4个 | `POST /api/v1/auth/register`, `POST /api/v1/auth/login` |
| 👤 **用户管理** | 3个 | `GET /api/v1/users/me`, `PATCH /api/v1/users/me` |
| 👑 **管理员接口** | 4个 | `GET /api/v1/admin/users`, `PATCH /api/v1/admin/users/{id}` |
| 📁 **文件管理** | 23个 | `POST /api/v1/files/chunk/init`, `GET /api/v1/files` |
| 📂 **文件夹管理** | 7个 | `POST /api/v1/folders`, `GET /api/v1/folders` |
| 📝 **版本控制** | 7个 | `POST /api/v1/files/{file_id}/versions`, `POST /api/v1/versions/{id}/restore` |
| 🔒 **访问控制** | 7个 | `POST /api/v1/acl/grant`, `GET /api/v1/acl/{type}/{id}` |
| 📋 **操作审计** | 7个 | `GET /api/v1/audit/logs`, `GET /api/v1/audit/stats` |
| 🏷️ **分类标签** | 9个 | `GET /api/v1/categories`, `GET /api/v1/tags` |
| 📊 **统计信息** | 2个 | `GET /api/v1/stats`, `GET /api/v1/public/stats` |
| 🧹 **系统清理** | 10个 | `POST /api/v1/admin/cleanup/selective` (API) |
| 🌐 **公开接口** | 7个 | `GET /api/v1/public/stats`, `GET /api/v1/public/files` |
| 🏥 **系统接口** | 1个 | `GET /api/v1/health` |

### 📋 详细接口列表

#### 🔐 认证接口
- `POST /api/v1/auth/register` - 用户注册
- `POST /api/v1/auth/login` - 用户登录
- `POST /api/v1/auth/refresh` - 刷新令牌
- `POST /api/v1/auth/logout` - 用户登出

#### 👤 用户管理
- `GET /api/v1/users/me` - 获取个人信息
- `PATCH /api/v1/users/me` - 更新个人信息
- `PATCH /api/v1/users/me/password` - 修改密码

#### 👑 管理员接口
- `GET /api/v1/admin/users` - 用户列表
- `GET /api/v1/admin/users/{id}` - 用户详情
- `PATCH /api/v1/admin/users/{id}` - 修改用户
- `DELETE /api/v1/admin/users/{id}` - 删除用户

#### 📁 文件管理 (24个接口)
- `POST /api/v1/files/chunk/init` - 初始化分片上传
- `POST /api/v1/files/chunk/upload` - 上传分片
- `POST /api/v1/files/chunk/complete` - 完成上传
- `GET /api/v1/files/chunk/status/{upload_id}` - 上传状态
- `GET /api/v1/files` - 文件列表
- `GET /api/v1/files/all` - 获取所有文件 (管理员)
- `GET /api/v1/files/{id}` - 文件详情
- `PATCH /api/v1/files/{id}` - 更新文件
- `DELETE /api/v1/files/{id}` - 删除文件 (移至回收站)
- `POST /api/v1/files/{id}/restore` - 恢复文件
- `DELETE /api/v1/files/{id}/permanent` - 永久删除文件
- `DELETE /api/v1/files/{id}/permanent-from-user-bin` - 从用户回收站永久删除
- `GET /api/v1/files/download/{id}` - 下载文件
- `GET /api/v1/files/bulk-download` - 批量下载
- `POST /api/v1/files/{id}/favorite` - 添加收藏
- `DELETE /api/v1/files/{id}/favorite` - 取消收藏
- `POST /api/v1/files/{id}/thumbnail` - 生成缩略图
- `GET /api/v1/files/{id}/thumbnail` - 获取缩略图
- `POST /api/v1/files/{id}/hls` - 生成HLS流媒体
- `GET /api/v1/files/{id}/hls` - 获取HLS播放地址
- `GET /api/v1/files/{id}/hls/m3u8` - 获取HLS M3U8文件
- `POST /api/v1/files/{id}/tags` - 添加标签
- `POST /api/v1/files/{id}/categories` - 添加分类
- `GET /api/v1/hls/{file_path}` - HLS文件服务 (需要认证)

#### 📂 文件夹管理 (7个接口)
- `POST /api/v1/folders` - 创建文件夹
- `GET /api/v1/folders` - 获取用户文件夹列表
- `GET /api/v1/folders/{id}` - 获取文件夹详情
- `PUT /api/v1/folders/{id}` - 更新文件夹
- `DELETE /api/v1/folders/{id}` - 删除文件夹
- `PUT /api/v1/folders/{id}/move` - 移动文件夹
- `POST /api/v1/folders/{id}/share` - 分享文件夹
- `DELETE /api/v1/folders/{id}/share` - 取消分享文件夹

#### 📝 版本控制 (7个接口)
- `POST /api/v1/files/{file_id}/versions` - 创建新版本
- `GET /api/v1/files/{file_id}/versions` - 获取文件版本列表
- `GET /api/v1/versions/{version_id}` - 获取版本详情
- `POST /api/v1/versions/{version_id}/restore` - 恢复到指定版本
- `DELETE /api/v1/versions/{version_id}` - 删除指定版本
- `POST /api/v1/files/{file_id}/versions/cleanup` - 清理旧版本
- `GET /api/v1/files/{file_id}/versions/stats` - 获取版本统计
- `POST /api/v1/files/{file_id}/versions/cleanup` - 清理旧版本
- `GET /api/v1/files/{file_id}/versions/stats` - 获取版本统计

#### 🔒 访问控制 (7个接口)
- `POST /api/v1/acl/grant` - 授予权限
- `DELETE /api/v1/acl/revoke/{resource_type}/{resource_id}/{grantee_type}/{grantee_id}` - 撤销权限
- `GET /api/v1/acl/{resource_type}/{resource_id}` - 获取资源权限列表
- `POST /api/v1/acl/check/{resource_type}/{resource_id}` - 检查用户权限
- `GET /api/v1/acl/user` - 获取用户权限列表
- `PUT /api/v1/acl/{acl_id}` - 更新权限
- `POST /api/v1/acl/cleanup` - 清理过期权限

#### 📋 操作审计 (7个接口)
- `GET /api/v1/audit/logs` - 获取操作日志列表
- `GET /api/v1/audit/user/{user_id}` - 获取用户操作日志
- `GET /api/v1/audit/file/{file_id}` - 获取文件操作日志
- `GET /api/v1/audit/folder/{folder_id}` - 获取文件夹操作日志
- `GET /api/v1/audit/stats` - 获取操作统计
- `POST /api/v1/audit/search` - 搜索操作日志
- `POST /api/v1/audit/cleanup` - 清理旧日志

#### 🏷️ 分类和标签管理 (9个接口)
- `GET /api/v1/categories` - 分类列表
- `GET /api/v1/categories/with-stats` - 分类列表 (带统计)
- `POST /api/v1/categories` - 创建分类
- `PATCH /api/v1/categories/{id}` - 更新分类
- `DELETE /api/v1/categories/{id}` - 删除分类
- `GET /api/v1/tags` - 标签列表
- `GET /api/v1/tags/with-stats` - 标签列表 (带统计)
- `POST /api/v1/tags` - 创建标签
- `PATCH /api/v1/tags/{id}` - 更新标签
- `DELETE /api/v1/tags/{id}` - 删除标签

#### 📊 统计信息
- `GET /api/v1/stats` - 用户统计
- `GET /api/v1/public/stats` - 公开统计

#### 🧹 系统清理 (管理员专用，10个接口)
> **注意**: 前端清理页面已删除，但后端API仍然可用，可通过API直接调用或集成到其他系统中。

- `POST /api/v1/admin/cleanup` - 执行通用清理
- `GET /api/v1/admin/cleanup/scan` - 扫描需要清理的文件
- `GET /api/v1/admin/cleanup/config` - 获取清理配置建议
- `POST /api/v1/admin/cleanup/selective` - 执行选择性清理
- `POST /api/v1/admin/cleanup/massive` - 执行海量清理 (高性能模式)
- `POST /api/v1/admin/cleanup/orphaned-files` - 清理孤立文件
- `GET /api/v1/admin/cleanup/orphaned-files/scan` - 扫描孤立文件
- `GET /api/v1/admin/cleanup/history` - 获取清理历史记录
- `GET /api/v1/admin/cleanup/stats` - 获取清理统计信息
- `POST /api/v1/admin/test/blake3` - 测试Blake3哈希一致性

#### 🌐 公开接口 (无需认证，7个接口)
- `GET /api/v1/public/stats` - 公开统计
- `GET /api/v1/public/categories/with-stats` - 公开分类 (带统计)
- `GET /api/v1/public/tags/with-stats` - 公开标签 (带统计)
- `GET /api/v1/public/tags/{id}/files` - 公开标签文件
- `GET /api/v1/public/files` - 公开文件列表
- `GET /api/v1/public/files/{id}/thumbnail` - 公开缩略图
- `GET /api/v1/public/files/download/{id}` - 公开文件下载

#### 🏥 系统接口
- `GET /api/v1/health` - 健康检查

### 📖 详细API文档

#### 🔐 认证接口

##### 用户注册
```http
POST /api/v1/auth/register
Content-Type: application/json

{
  "username": "string (必填)",
  "password": "string (必填，6-32字符)",
  "email": "string (必填)",
  "nick_name": "string (可选)"
}
```

##### 用户登录
```http
POST /api/v1/auth/login
Content-Type: application/json

{
  "username_or_email": "string (必填)",
  "password": "string (必填)"
}
```

响应:
```json
{
  "code": 0,
  "msg": "success",
  "data": {
    "access_token": "string",
    "refresh_token": "string",
    "user": {
      "id": 1,
      "username": "string",
      "email": "string",
      "nick_name": "string",
      "role": "user|admin"
    }
  }
}
```

##### 刷新令牌
```http
POST /api/v1/auth/refresh
Authorization: Bearer <refresh_token>
```

##### 用户登出
```http
POST /api/v1/auth/logout
Authorization: Bearer <access_token>
```

#### 👤 用户管理

##### 获取个人信息
```http
GET /api/v1/users/me
Authorization: Bearer <access_token>
```

##### 更新个人信息
```http
PATCH /api/v1/users/me
Authorization: Bearer <access_token>
Content-Type: application/json

{
  "nick_name": "string (可选)",
  "email": "string (可选)"
}
```

##### 修改密码
```http
PATCH /api/v1/users/me/password
Authorization: Bearer <access_token>
Content-Type: application/json

{
  "old_password": "string (必填)",
  "new_password": "string (必填，6-32字符)"
}
```

#### 👑 管理员接口

##### 用户列表
```http
GET /api/v1/admin/users?page=1&page_size=20
Authorization: Bearer <access_token> (需要管理员权限)
```

##### 用户详情
```http
GET /api/v1/admin/users/{id}
Authorization: Bearer <access_token> (需要管理员权限)
```

##### 修改用户
```http
PATCH /api/v1/admin/users/{id}
Authorization: Bearer <access_token> (需要管理员权限)
Content-Type: application/json

{
  "nick_name": "string (可选)",
  "email": "string (可选)",
  "role": "user|admin (可选)",
  "status": "active|inactive (可选)"
}
```

##### 删除用户
```http
DELETE /api/v1/admin/users/{id}
Authorization: Bearer <access_token> (需要管理员权限)
```

#### 📁 文件管理

##### 初始化分片上传
```http
POST /api/v1/files/chunk/init
Authorization: Bearer <access_token>
Content-Type: application/json

{
  "name": "string (必填，文件名，1-255字符)",
  "size": "number (必填，文件总大小，字节)",
  "chunks": "number (必填，分片数量，1-100000)",
  "hash_blake3": "string (必填，Blake3哈希，64字符)",
  "extra_info": "object (可选，扩展信息JSON)"
}
```

**响应示例**:
```json
{
  "code": 0,
  "msg": "success",
  "data": {
    "upload_id": "uuid-string",
    "second_transmission": false,
    "total_chunks": 10,
    "chunk_size": 4194304
  }
}
```

**秒传响应示例**:
```json
{
  "code": 0,
  "msg": "success",
  "data": {
    "upload_id": "uuid-string",
    "second_transmission": true,
    "file_id": 123,
    "file_name": "existing_file.jpg",
    "file_size": 1048576,
    "mime_type": "image/jpeg"
  }
}
```

##### 上传分片
```http
POST /api/v1/files/chunk/upload
Authorization: Bearer <access_token>
Content-Type: multipart/form-data

upload_id: string (必填，上传ID)
chunk_index: number (必填，分片索引，从0开始)
file: binary (必填，分片文件数据)
```

##### 完成上传
```http
POST /api/v1/files/chunk/complete
Authorization: Bearer <access_token>
Content-Type: application/json

{
  "upload_id": "string (必填)"
}
```

##### 获取上传状态
```http
GET /api/v1/files/chunk/status/{upload_id}
Authorization: Bearer <access_token>
```

##### 文件列表
```http
GET /api/v1/files?page=1&page_size=20&search=&category_id=&tag_id=&sort=time_desc
Authorization: Bearer <access_token>

查询参数:
- page: number (页码，默认1)
- page_size: number (每页数量，默认20)
- search: string (搜索关键词)
- category_id: number (分类ID)
- tag_id: number (标签ID)
- sort: string (排序方式: time_desc, time_asc, name_asc, name_desc, size_desc, size_asc)
```

##### 文件详情
```http
GET /api/v1/files/{id}
Authorization: Bearer <access_token>
```

##### 更新文件
```http
PATCH /api/v1/files/{id}
Authorization: Bearer <access_token>
Content-Type: application/json

{
  "name": "string (可选)",
  "description": "string (可选)"
}
```

##### 删除文件 (移至回收站)
```http
DELETE /api/v1/files/{id}
Authorization: Bearer <access_token>
```

##### 下载文件
```http
GET /api/v1/files/download/{id}
Authorization: Bearer <access_token>
```

##### 批量下载
```http
GET /api/v1/files/bulk-download?ids=1,2,3&format=zip
Authorization: Bearer <access_token>

查询参数:
- ids: string (文件ID列表，用逗号分隔)
- format: string (下载格式: zip)
```

##### 获取缩略图
```http
GET /api/v1/files/{id}/thumbnail
Authorization: Bearer <access_token>
```

##### 生成HLS流媒体
```http
POST /api/v1/files/{id}/hls
Authorization: Bearer <access_token>
```

##### 获取HLS播放地址
```http
GET /api/v1/files/{id}/hls
Authorization: Bearer <access_token>
```

##### 添加收藏
```http
POST /api/v1/files/{id}/favorite
Authorization: Bearer <access_token>
```

##### 取消收藏
```http
DELETE /api/v1/files/{id}/favorite
Authorization: Bearer <access_token>
```

##### 添加标签
```http
POST /api/v1/files/{id}/tags
Authorization: Bearer <access_token>
Content-Type: application/json

{
  "tag_ids": "number[] (必填)"
}
```

##### 添加分类
```http
POST /api/v1/files/{id}/categories
Authorization: Bearer <access_token>
Content-Type: application/json

{
  "category_ids": "number[] (必填)"
}
```

#### 📂 文件夹管理

##### 创建文件夹
```http
POST /api/v1/folders
Authorization: Bearer <access_token>
Content-Type: application/json

{
  "name": "string (必填)",
  "parent_id": "number (可选，父文件夹ID)",
  "color": "string (可选，十六进制颜色)",
  "icon": "string (可选，图标名称)"
}
```

##### 获取文件夹列表
```http
GET /api/v1/folders?parent_id=1
Authorization: Bearer <access_token>

查询参数:
- parent_id: number (可选，父文件夹ID，不传则获取根目录)
```

##### 获取文件夹详情
```http
GET /api/v1/folders/{id}
Authorization: Bearer <access_token>
```

##### 更新文件夹
```http
PUT /api/v1/folders/{id}
Authorization: Bearer <access_token>
Content-Type: application/json

{
  "name": "string (可选)",
  "color": "string (可选)",
  "icon": "string (可选)",
  "sort_order": "number (可选)"
}
```

##### 删除文件夹
```http
DELETE /api/v1/folders/{id}
Authorization: Bearer <access_token>
```

##### 移动文件夹
```http
PUT /api/v1/folders/{id}/move
Authorization: Bearer <access_token>
Content-Type: application/json

{
  "new_parent_id": "number (可选，新父文件夹ID，为null则移至根目录)"
}
```

##### 分享文件夹
```http
POST /api/v1/folders/{id}/share
Authorization: Bearer <access_token>
Content-Type: application/json

{
  "share_token": "string (必填，分享令牌)",
  "expires_at": "string (可选，过期时间，ISO 8601格式)"
}
```

#### 📝 版本控制

##### 创建新版本
```http
POST /api/v1/files/{file_id}/versions
Authorization: Bearer <access_token>
Content-Type: application/json

{
  "name": "string (必填，版本名称)",
  "size": "number (必填，文件大小)",
  "hash_blake3": "string (必填，Blake3哈希)",
  "storage_path": "string (必填，存储路径)",
  "change_reason": "string (可选，变更原因)"
}
```

##### 获取文件版本列表
```http
GET /api/v1/files/{file_id}/versions
Authorization: Bearer <access_token>
```

##### 获取版本详情
```http
GET /api/v1/versions/{version_id}
Authorization: Bearer <access_token>
```

##### 恢复到指定版本
```http
POST /api/v1/versions/{version_id}/restore
Authorization: Bearer <access_token>
```

##### 删除版本
```http
DELETE /api/v1/versions/{version_id}
Authorization: Bearer <access_token>
```

##### 清理旧版本
```http
POST /api/v1/files/{file_id}/versions/cleanup
Authorization: Bearer <access_token>
Content-Type: application/json

{
  "keep_versions": "number (必填，保留版本数量)"
}
```

##### 获取版本统计
```http
GET /api/v1/files/{file_id}/versions/stats
Authorization: Bearer <access_token>
```

#### 🔒 访问控制

##### 授予权限
```http
POST /api/v1/acl/grant
Authorization: Bearer <access_token>
Content-Type: application/json

{
  "resource_type": "file|folder (必填)",
  "resource_id": "number (必填)",
  "grantee_type": "user|group|public (必填)",
  "grantee_id": "number (可选，当grantee_type为user或group时必填)",
  "permissions": "object (必填，权限对象，如 {\"read\": true, \"write\": false})",
  "expires_at": "string (可选，过期时间)"
}
```

##### 撤销权限
```http
DELETE /api/v1/acl/revoke/{resource_type}/{resource_id}/{grantee_type}/{grantee_id}
Authorization: Bearer <access_token>
```

##### 获取资源权限列表
```http
GET /api/v1/acl/{resource_type}/{resource_id}
Authorization: Bearer <access_token>
```

##### 检查用户权限
```http
POST /api/v1/acl/check/{resource_type}/{resource_id}
Authorization: Bearer <access_token>
Content-Type: application/json

{
  "required_permission": "string (必填，需要检查的权限)"
}
```

##### 获取用户权限列表
```http
GET /api/v1/acl/user?resource_type=file
Authorization: Bearer <access_token>

查询参数:
- resource_type: string (可选，资源类型过滤)
```

##### 更新权限
```http
PUT /api/v1/acl/{acl_id}
Authorization: Bearer <access_token>
Content-Type: application/json

{
  "permissions": "object (必填)",
  "expires_at": "string (可选)"
}
```

##### 清理过期权限
```http
POST /api/v1/acl/cleanup
Authorization: Bearer <access_token> (需要管理员权限)
```

#### 📋 操作审计

##### 获取操作日志列表
```http
GET /api/v1/audit/logs?page=1&page_size=20&operation=upload&start_time=2024-01-01T00:00:00Z
Authorization: Bearer <access_token> (需要管理员权限)

查询参数:
- page: number (页码，默认1)
- page_size: number (每页数量，默认20)
- file_id: number (文件ID过滤)
- folder_id: number (文件夹ID过滤)
- operator_id: number (操作者ID过滤)
- operation: string (操作类型过滤)
- start_time: string (开始时间过滤)
- end_time: string (结束时间过滤)
```

##### 获取用户操作日志
```http
GET /api/v1/audit/user/{user_id}?page=1&page_size=20
Authorization: Bearer <access_token> (管理员或用户本人)

查询参数:
- page: number (页码)
- page_size: number (每页数量)
- operation: string (操作类型过滤)
- start_time: string (开始时间)
- end_time: string (结束时间)
```

##### 获取文件操作日志
```http
GET /api/v1/audit/file/{file_id}?page=1&page_size=20
Authorization: Bearer <access_token> (需要文件访问权限)

查询参数:
- page: number (页码)
- page_size: number (每页数量)
- operation: string (操作类型过滤)
- start_time: string (开始时间)
- end_time: string (结束时间)
```

##### 获取文件夹操作日志
```http
GET /api/v1/audit/folder/{folder_id}?page=1&page_size=20
Authorization: Bearer <access_token> (需要文件夹访问权限)

查询参数:
- page: number (页码)
- page_size: number (每页数量)
- operation: string (操作类型过滤)
- start_time: string (开始时间)
- end_time: string (结束时间)
```

##### 获取操作统计
```http
GET /api/v1/audit/stats?operator_id=1&start_time=2024-01-01T00:00:00Z
Authorization: Bearer <access_token> (需要管理员权限)

查询参数:
- operator_id: number (操作者ID过滤)
- start_time: string (开始时间)
- end_time: string (结束时间)
```

##### 搜索操作日志
```http
POST /api/v1/audit/search
Authorization: Bearer <access_token> (需要管理员权限)
Content-Type: application/json

{
  "query": "string (必填，搜索关键词)",
  "operator_id": "number (可选)",
  "start_time": "string (可选)",
  "end_time": "string (可选)",
  "page": "number (可选，默认1)",
  "page_size": "number (可选，默认20)"
}
```

##### 清理旧日志
```http
POST /api/v1/audit/cleanup
Authorization: Bearer <access_token> (需要管理员权限)
Content-Type: application/json

{
  "days_to_keep": "number (可选，默认90天)"
}
```

#### 🏷️ 分类和标签管理

##### 分类列表
```http
GET /api/v1/categories
Authorization: Bearer <access_token>
```

##### 创建分类
```http
POST /api/v1/categories
Authorization: Bearer <access_token>
Content-Type: application/json

{
  "name": "string (必填)",
  "description": "string (可选)",
  "color": "string (可选，十六进制颜色)"
}
```

##### 更新分类
```http
PATCH /api/v1/categories/{id}
Authorization: Bearer <access_token>
Content-Type: application/json

{
  "name": "string (可选)",
  "description": "string (可选)",
  "color": "string (可选)"
}
```

##### 删除分类
```http
DELETE /api/v1/categories/{id}
Authorization: Bearer <access_token>
```

##### 标签列表
```http
GET /api/v1/tags
Authorization: Bearer <access_token>
```

##### 创建标签
```http
POST /api/v1/tags
Authorization: Bearer <access_token>
Content-Type: application/json

{
  "name": "string (必填)",
  "description": "string (可选)",
  "color": "string (可选，十六进制颜色)"
}
```

##### 更新标签
```http
PATCH /api/v1/tags/{id}
Authorization: Bearer <access_token>
Content-Type: application/json

{
  "name": "string (可选)",
  "description": "string (可选)",
  "color": "string (可选)"
}
```

##### 删除标签
```http
DELETE /api/v1/tags/{id}
Authorization: Bearer <access_token>
```

#### 📊 统计信息

##### 用户统计
```http
GET /api/v1/stats
Authorization: Bearer <access_token>
```

响应:
```json
{
  "code": 0,
  "msg": "success",
  "data": {
    "total_files": 100,
    "total_size": 1073741824,
    "total_favorites": 20,
    "recent_uploads": 5,
    "categories_count": 8,
    "tags_count": 15
  }
}
```

##### 公开统计
```http
GET /api/v1/public/stats
```

#### 🧹 系统清理 (管理员专用)

##### 扫描清理候选
```http
GET /api/v1/admin/cleanup/scan
Authorization: Bearer <access_token> (需要管理员权限)
```

##### 执行通用清理
```http
POST /api/v1/admin/cleanup
Authorization: Bearer <access_token> (需要管理员权限)
Content-Type: application/json

{
  "recycle_bin_retention_days": 30,
  "chunk_temp_retention_hours": 24,
  "dry_run": true,
  "batch_size": 100
}
```

##### 执行选择性清理
```http
POST /api/v1/admin/cleanup/selective
Authorization: Bearer <access_token> (需要管理员权限)
Content-Type: application/json

{
  "cleanup_types": ["expired_chunks", "recycle_bin", "orphaned_files"],
  "recycle_bin_retention_days": 30,
  "chunk_temp_retention_hours": 24,
  "dry_run": true,
  "batch_size": 100,
  "massive_mode": true
}
```

清理类型说明:
- `expired_chunks`: 清理过期分片文件
- `recycle_bin`: 清理回收站过期文件
- `orphaned_files`: 清理孤立文件
- `permanent_records`: 清理永久删除记录

##### 清理孤立文件
```http
POST /api/v1/admin/cleanup/orphaned-files
Authorization: Bearer <access_token> (需要管理员权限)
```

##### 扫描孤立文件
```http
GET /api/v1/admin/cleanup/orphaned-files/scan
Authorization: Bearer <access_token> (需要管理员权限)
```

##### 获取清理配置
```http
GET /api/v1/admin/cleanup/config
Authorization: Bearer <access_token> (需要管理员权限)
```

##### 获取清理历史
```http
GET /api/v1/admin/cleanup/history?page=1&page_size=20
Authorization: Bearer <access_token> (需要管理员权限)

查询参数:
- page: number (页码，默认1)
- page_size: number (每页数量，默认20)
```

##### 获取清理统计
```http
GET /api/v1/admin/cleanup/stats
Authorization: Bearer <access_token> (需要管理员权限)
```

##### Blake3一致性测试
```http
POST /api/v1/admin/test/blake3
Authorization: Bearer <access_token> (需要管理员权限)
Content-Type: application/json

{
  "data": "base64_encoded_file_data"
}
```

#### 🌐 公开接口 (无需认证)

##### 公开统计信息
```http
GET /api/v1/public/stats
```

##### 公开分类列表 (带统计)
```http
GET /api/v1/public/categories/with-stats
```

##### 公开标签列表 (带统计)
```http
GET /api/v1/public/tags/with-stats
```

##### 公开标签文件
```http
GET /api/v1/public/tags/{id}/files?page=1&page_size=20
```

##### 公开文件列表
```http
GET /api/v1/public/files?page=1&page_size=20&search=&category_id=&tag_id=
```

##### 公开缩略图
```http
GET /api/v1/public/files/{id}/thumbnail
```

##### 公开文件下载
```http
GET /api/v1/public/files/download/{id}
```

#### 🏥 系统接口

##### 健康检查
```http
GET /api/v1/health
```

响应: `OK`

### 💡 使用示例

#### 注册用户
```bash
curl -X POST http://localhost:8080/api/v1/auth/register \
  -H "Content-Type: application/json" \
  -d '{
        "username": "testuser",
    "password": "password123",
        "email": "test@example.com",
    "nick_name": "测试用户"
  }'
```

#### 用户登录
```bash
curl -X POST http://localhost:8080/api/v1/auth/login \
  -H "Content-Type: application/json" \
  -d '{
    "username_or_email": "testuser",
    "password": "password123"
  }'
```

#### 上传文件
```bash
# 1. 初始化上传
curl -X POST http://localhost:8080/api/v1/files/chunk/init \
  -H "Authorization: Bearer YOUR_TOKEN" \
  -H "Content-Type: application/json" \
  -d '{
      "name": "document.pdf",
    "size": 1048576,
        "chunks": 1,
    "hash_blake3": "your_file_hash"
  }'

# 2. 上传分片 (使用返回的 upload_id)
curl -X POST http://localhost:8080/api/v1/files/chunk/upload \
  -H "Authorization: Bearer YOUR_TOKEN" \
  -F "upload_id=YOUR_UPLOAD_ID" \
  -F "chunk_index=0" \
  -F "file=@document.pdf"

# 3. 完成上传
curl -X POST http://localhost:8080/api/v1/files/chunk/complete \
  -H "Authorization: Bearer YOUR_TOKEN" \
  -H "Content-Type: application/json" \
  -d '{"upload_id": "YOUR_UPLOAD_ID"}'
```

#### 获取文件列表
```bash
curl -X GET "http://localhost:8080/api/v1/files?page=1&page_size=20&sort=time_desc" \
  -H "Authorization: Bearer YOUR_TOKEN"
```

#### 扫描清理候选
```bash
curl -X GET "http://localhost:8080/api/v1/admin/cleanup/scan" \
  -H "Authorization: Bearer YOUR_ADMIN_TOKEN"
```

#### 执行选择性清理 (清理过期分片和回收站文件)
```bash
curl -X POST "http://localhost:8080/api/v1/admin/cleanup/selective" \
  -H "Authorization: Bearer YOUR_ADMIN_TOKEN" \
  -H "Content-Type: application/json" \
  -d '{
    "cleanup_types": ["expired_chunks", "recycle_bin"],
    "recycle_bin_retention_days": 30,
    "chunk_temp_retention_hours": 24,
    "dry_run": true,
    "batch_size": 100,
    "massive_mode": true
  }'
```

#### 清理孤立文件
```bash
curl -X POST "http://localhost:8080/api/v1/admin/cleanup/orphaned-files" \
  -H "Authorization: Bearer YOUR_ADMIN_TOKEN"
```

#### 获取清理历史
```bash
curl -X GET "http://localhost:8080/api/v1/admin/cleanup/history?page=1&page_size=10" \
  -H "Authorization: Bearer YOUR_ADMIN_TOKEN"
```

#### Blake3一致性测试
```bash
# 1. 将文件转换为base64
base64_data=$(base64 -w 0 test_file.txt)

# 2. 发送测试请求
curl -X POST "http://localhost:8080/api/v1/admin/test/blake3" \
  -H "Authorization: Bearer YOUR_ADMIN_TOKEN" \
  -H "Content-Type: application/json" \
  -d "{\"data\": \"$base64_data\"}"
```

#### 创建和管理文件夹
```bash
# 创建根目录文件夹
curl -X POST http://localhost:8080/api/v1/folders \
  -H "Authorization: Bearer YOUR_TOKEN" \
  -H "Content-Type: application/json" \
  -d '{
    "name": "我的文档",
    "color": "#4CAF50",
    "icon": "folder"
  }'

# 获取文件夹列表
curl -X GET "http://localhost:8080/api/v1/folders" \
  -H "Authorization: Bearer YOUR_TOKEN"

# 在文件夹中创建子文件夹
curl -X POST http://localhost:8080/api/v1/folders \
  -H "Authorization: Bearer YOUR_TOKEN" \
  -H "Content-Type: application/json" \
  -d '{
    "name": "工作资料",
    "parent_id": 1
  }'

# 移动文件夹
curl -X PUT http://localhost:8080/api/v1/folders/2/move \
  -H "Authorization: Bearer YOUR_TOKEN" \
  -H "Content-Type: application/json" \
  -d '{"new_parent_id": null}'
```

#### 版本控制管理
```bash
# 为文件创建新版本
curl -X POST http://localhost:8080/api/v1/files/1/versions \
  -H "Authorization: Bearer YOUR_TOKEN" \
  -H "Content-Type: application/json" \
  -d '{
    "name": "v2.0",
    "size": 2048000,
    "hash_blake3": "your_new_hash",
    "storage_path": "/uploads/file_v2.pdf",
    "change_reason": "更新了内容格式"
  }'

# 获取文件版本列表
curl -X GET http://localhost:8080/api/v1/files/1/versions \
  -H "Authorization: Bearer YOUR_TOKEN"

# 恢复到指定版本
curl -X POST http://localhost:8080/api/v1/versions/5/restore \
  -H "Authorization: Bearer YOUR_TOKEN"

# 清理旧版本（保留最新的3个版本）
curl -X POST http://localhost:8080/api/v1/files/1/versions/cleanup \
  -H "Authorization: Bearer YOUR_TOKEN" \
  -H "Content-Type: application/json" \
  -d '{"keep_versions": 3}'
```

#### 访问控制管理
```bash
# 授予用户文件读取权限
curl -X POST http://localhost:8080/api/v1/acl/grant \
  -H "Authorization: Bearer YOUR_TOKEN" \
  -H "Content-Type: application/json" \
  -d '{
    "resource_type": "file",
    "resource_id": 1,
    "grantee_type": "user",
    "grantee_id": 2,
    "permissions": {"read": true, "write": false},
    "expires_at": "2024-12-31T23:59:59Z"
  }'

# 检查用户权限
curl -X POST http://localhost:8080/api/v1/acl/check/file/1 \
  -H "Authorization: Bearer YOUR_TOKEN" \
  -H "Content-Type: application/json" \
  -d '{"required_permission": "read"}'

# 获取资源权限列表
curl -X GET http://localhost:8080/api/v1/acl/file/1 \
  -H "Authorization: Bearer YOUR_TOKEN"

# 撤销权限
curl -X DELETE http://localhost:8080/api/v1/acl/revoke/file/1/user/2 \
  -H "Authorization: Bearer YOUR_TOKEN"
```

#### 操作审计查询
```bash
# 获取操作日志列表
curl -X GET "http://localhost:8080/api/v1/audit/logs?page=1&page_size=20&operation=upload" \
  -H "Authorization: Bearer YOUR_ADMIN_TOKEN"

# 获取特定用户的操作日志
curl -X GET "http://localhost:8080/api/v1/audit/user/2?page=1&page_size=10" \
  -H "Authorization: Bearer YOUR_ADMIN_TOKEN"

# 获取文件的操作历史
curl -X GET "http://localhost:8080/api/v1/audit/file/1?page=1&page_size=10" \
  -H "Authorization: Bearer YOUR_TOKEN"

# 搜索操作日志
curl -X POST http://localhost:8080/api/v1/audit/search \
  -H "Authorization: Bearer YOUR_ADMIN_TOKEN" \
  -H "Content-Type: application/json" \
  -d '{
    "query": "document.pdf",
    "start_time": "2024-01-01T00:00:00Z",
    "page": 1,
    "page_size": 20
  }'

# 获取操作统计
curl -X GET "http://localhost:8080/api/v1/audit/stats?start_time=2024-01-01T00:00:00Z" \
  -H "Authorization: Bearer YOUR_ADMIN_TOKEN"

# 清理90天前的旧日志
curl -X POST http://localhost:8080/api/v1/audit/cleanup \
  -H "Authorization: Bearer YOUR_ADMIN_TOKEN" \
  -H "Content-Type: application/json" \
  -d '{"days_to_keep": 90}'
```

## 🔧 部署和运维

### 🐳 生产环境部署

#### Docker Compose 配置
```yaml
version: '3.8'
services:
  file-manager:
    image: your-registry/file-manager:latest
    ports:
      - "8080:8080"
    environment:
      - RUST_LOG=info
    volumes:
      - ./config.toml:/app/config.toml:ro
      - ./uploads:/app/uploads
      - ./thumbnails:/app/thumbnails
    depends_on:
      - mysql
    restart: unless-stopped

  mysql:
    image: mysql:8.0
    environment:
      MYSQL_ROOT_PASSWORD: your_secure_password
      MYSQL_DATABASE: file_manager
    volumes:
      - mysql_data:/var/lib/mysql
      - ./DDL.SQL:/docker-entrypoint-initdb.d/init.sql
    ports:
      - "3306:3306"
    restart: unless-stopped

volumes:
  mysql_data:
```

#### 反向代理配置 (Nginx)
```nginx
upstream file_manager {
    server 127.0.0.1:8080;
}

server {
    listen 80;
    server_name your-domain.com;

    # 静态文件缓存
    location /css/ {
        expires 1y;
        add_header Cache-Control "public, immutable";
    }

    location /js/ {
        expires 1y;
        add_header Cache-Control "public, immutable";
    }

    # 大文件上传
    client_max_body_size 1G;

    # API代理
    location /api/ {
        proxy_pass http://file_manager;
        proxy_set_header Host $host;
        proxy_set_header X-Real-IP $remote_addr;
        proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for;
        proxy_set_header X-Forwarded-Proto $scheme;
    }

    # HLS流媒体
    location /hls/ {
        proxy_pass http://file_manager;
        proxy_set_header Host $host;
        proxy_buffering off;
        add_header Cache-Control no-cache;
    }

    # 静态文件服务
    location / {
        proxy_pass http://file_manager;
        expires 1h;
    }
}
```

### 📊 监控和日志

#### 健康检查
```bash
# 基本健康检查
curl -f http://localhost:8080/api/v1/health

# 详细状态检查
curl -H "Authorization: Bearer ADMIN_TOKEN" \
     http://localhost:8080/api/v1/admin/cleanup/stats
```

#### 日志配置
```toml
# config.toml 中的日志配置
[logging]
level = "info"
file = "logs/file_manager.log"
max_size = 100  # MB
max_files = 5
```

#### 性能监控指标
- **响应时间**: API响应时间监控
- **错误率**: 各接口错误率统计
- **资源使用**: CPU、内存、磁盘使用率
- **文件统计**: 上传量、下载量、存储空间使用

### 🔒 安全配置

#### HTTPS 配置
```nginx
server {
    listen 443 ssl http2;
    server_name your-domain.com;

    ssl_certificate /path/to/cert.pem;
    ssl_certificate_key /path/to/key.pem;
    ssl_protocols TLSv1.2 TLSv1.3;
    ssl_ciphers ECDHE-RSA-AES128-GCM-SHA256:...;

    # 其他配置...
}
```

#### 防火墙配置
```bash
# 只开放必要端口
ufw default deny incoming
ufw default allow outgoing
ufw allow ssh
ufw allow 80
ufw allow 443
ufw allow 3306  # 仅限内部访问
ufw --force enable
```

## ❓ 常见问题

### Q: 文件上传失败怎么办？
**A**: 检查以下几点：
1. 文件大小是否超过限制
2. 网络连接是否稳定
3. 服务器磁盘空间是否充足
4. 查看服务器日志中的具体错误信息

### Q: 忘记密码怎么办？
**A**: 联系管理员重置密码，或通过数据库直接修改密码哈希。

### Q: 如何清理系统空间？
**A**:
```bash
# 扫描需要清理的文件
curl -H "Authorization: Bearer ADMIN_TOKEN" \
     http://localhost:8080/api/v1/admin/cleanup/scan

# 执行清理
curl -X POST -H "Authorization: Bearer ADMIN_TOKEN" \
     -H "Content-Type: application/json" \
     -d '{"cleanup_types": ["expired_chunks", "recycle_bin"], "dry_run": false}' \
     http://localhost:8080/api/v1/admin/cleanup/selective
```

### Q: 如何备份数据？
**A**:
```bash
# 备份数据库
mysqldump -u root -p file_manager > backup.sql

# 备份文件
tar -czf uploads_backup.tar.gz uploads/
tar -czf thumbnails_backup.tar.gz thumbnails/
```

### Q: 如何升级系统？
**A**:
```bash
# 停止服务
docker-compose down

# 备份数据
# ... 备份步骤 ...

# 拉取新镜像
docker-compose pull

# 启动服务
docker-compose up -d

# 检查服务状态
docker-compose logs
```

### Q: 如何使用文件夹功能组织文件？
**A**: 文件夹功能支持层级结构，您可以：
```bash
# 创建文件夹结构
curl -X POST http://localhost:8080/api/v1/folders \
  -H "Authorization: Bearer YOUR_TOKEN" \
  -H "Content-Type: application/json" \
  -d '{"name": "项目文档"}'

# 在文件夹中创建子文件夹
curl -X POST http://localhost:8080/api/v1/folders \
  -H "Authorization: Bearer YOUR_TOKEN" \
  -H "Content-Type: application/json" \
  -d '{"name": "设计稿", "parent_id": 1}'

# 移动文件到文件夹 (需要扩展现有API)
# 目前文件夹主要用于逻辑组织，文件仍存储在全局空间
```

### Q: 如何管理文件版本？
**A**: 版本控制功能允许您：
```bash
# 上传新版本时系统会自动创建版本记录
# 查看版本历史
curl -X GET http://localhost:8080/api/v1/files/1/versions \
  -H "Authorization: Bearer YOUR_TOKEN"

# 恢复到旧版本
curl -X POST http://localhost:8080/api/v1/versions/5/restore \
  -H "Authorization: Bearer YOUR_TOKEN"

# 定期清理旧版本以节省空间
curl -X POST http://localhost:8080/api/v1/files/1/versions/cleanup \
  -H "Authorization: Bearer YOUR_TOKEN" \
  -H "Content-Type: application/json" \
  -d '{"keep_versions": 5}'
```

### Q: 如何设置文件访问权限？
**A**: 使用访问控制功能：
```bash
# 授予特定用户访问权限
curl -X POST http://localhost:8080/api/v1/acl/grant \
  -H "Authorization: Bearer YOUR_TOKEN" \
  -H "Content-Type: application/json" \
  -d '{
    "resource_type": "file",
    "resource_id": 1,
    "grantee_type": "user",
    "grantee_id": 2,
    "permissions": {"read": true, "write": false}
  }'

# 设置公开访问
curl -X POST http://localhost:8080/api/v1/acl/grant \
  -H "Authorization: Bearer YOUR_TOKEN" \
  -H "Content-Type: application/json" \
  -d '{
    "resource_type": "file",
    "resource_id": 1,
    "grantee_type": "public",
    "permissions": {"read": true}
  }'
```

### Q: 如何监控系统操作？
**A**: 使用操作审计功能：
```bash
# 查看所有操作日志
curl -X GET http://localhost:8080/api/v1/audit/logs \
  -H "Authorization: Bearer YOUR_ADMIN_TOKEN"

# 监控特定用户的活动
curl -X GET http://localhost:8080/api/v1/audit/user/2 \
  -H "Authorization: Bearer YOUR_ADMIN_TOKEN"

# 获取操作统计信息
curl -X GET http://localhost:8080/api/v1/audit/stats \
  -H "Authorization: Bearer YOUR_ADMIN_TOKEN"
```

### Q: 权限系统是如何工作的？
**A**: 系统支持多级权限控制：
- **所有者权限**: 文件/文件夹创建者拥有完全控制权
- **用户权限**: 可授予特定用户读取、写入等权限
- **组权限**: 可为用户组分配权限
- **公开权限**: 可设置为完全公开访问
- **时间限制**: 权限可以设置过期时间
- **权限检查**: 所有操作都会验证用户权限

## 🤝 贡献

欢迎提交 Issue 和 Pull Request！

### 开发环境设置
```bash
# 克隆项目
git clone <repository-url>
cd rust-file-manager

# 安装依赖
cargo build

# 运行测试
cargo test

# 代码格式化
cargo fmt

# 代码检查
cargo clippy
```

## 📞 联系我们

如有问题请通过 GitHub Issues 联系我们。

## 📋 许可证

MIT License