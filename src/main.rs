mod config;
mod dto;
mod error;
mod handlers;
mod jwt;
mod middleware;
mod models;
mod services;
mod state;
mod utils;

use actix_web::{web, App, HttpServer, HttpResponse};
use actix_cors::Cors;
use sea_orm::Database;

use config::Config;
use handlers::{admin, auth, user, file, category_tag, stats};
use jwt::JwtService;
use state::AppState;
use middleware::{auth::AuthMiddleware, role::RequireRoleMiddleware, recover::RecoverMiddleware};
use services::chunk_manager::ChunkManager;

#[actix_web::main]
async fn main() -> std::io::Result<()> {
    // Initialize tracing with filtered log levels
    // Filter out verbose SQL and server logs, only show INFO and above for our app
    let filter = tracing_subscriber::EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| {
            // 这些 parse 操作在编译时已知是有效的，使用 unwrap 是安全的
            tracing_subscriber::EnvFilter::new("info")
                .add_directive("sqlx=warn".parse().expect("Invalid filter directive: sqlx=warn"))
                .add_directive("actix_server=warn".parse().expect("Invalid filter directive: actix_server=warn"))
                .add_directive("actix_web=warn".parse().expect("Invalid filter directive: actix_web=warn"))
        });
    
    tracing_subscriber::fmt()
        .with_target(false)
        .with_thread_ids(false)
        .with_file(false)
        .with_line_number(false)
        .with_env_filter(filter)
        .init();

    // Load configuration from file
    let config = Config::from_file("config.toml")
        .map_err(|e| {
            tracing::error!("Failed to load config.toml: {}", e);
            std::io::Error::other(e.to_string())
        })?;
    tracing::info!("Configuration loaded from config.toml");

    // Connect to database
    let database_url = config.database_url();
    let db = Database::connect(&database_url).await
        .map_err(|e| {
            tracing::error!("Failed to connect to database: {}", e);
            std::io::Error::other(e.to_string())
        })?;
    tracing::info!("Connected to database: {}", config.database.host);

    // Connect to database with sqlx (配置连接池以支持高并发)
    let sqlx_pool = sqlx::pool::PoolOptions::<sqlx::MySql>::new()
        .min_connections(10)  // 最小连接数
        .max_connections(100) // 最大连接数，支持高并发
        .acquire_timeout(std::time::Duration::from_secs(30))
        .connect(&database_url)
        .await
        .map_err(|e| {
            tracing::error!("Failed to connect to database with sqlx: {}", e);
            std::io::Error::other(e.to_string())
        })?;
    tracing::info!("Connected to database with sqlx: {} (pool: 10-100 connections)", config.database.host);

    // Initialize JWT service
    let jwt_service = JwtService::new(
        config.jwt_secret(),
        config.jwt_access_exp(),
        config.jwt_refresh_exp(),
    );

    // Initialize ChunkManager (shared across all requests)
    let chunk_manager = ChunkManager::new();

    // Create app state
    let app_state = AppState {
        db,
        sqlx_pool,
        jwt_service,
        config: config.clone(),
        chunk_manager,
    };

    let app_state = web::Data::new(app_state);

    // Start server
    let bind_address = format!("{}:{}", config.server_host(), config.server_port());
    tracing::info!("Server listening on {}", bind_address);

    // 获取 CPU 核心数，用于配置工作线程
    let num_workers = num_cpus::get().max(4); // 至少4个工作线程
    tracing::info!("Starting server with {} worker threads", num_workers);

    HttpServer::new(move || {
        let cors = Cors::default()
            .allow_any_origin()
            .allow_any_method()
            .allow_any_header()
            .max_age(3600);

        App::new()
            .app_data(app_state.clone())
            .wrap(cors)
            .wrap(tracing_actix_web::TracingLogger::default())
            .wrap(RecoverMiddleware)
            // Public routes
            .service(
                web::scope("/api/v1/auth")
                    .route("/register", web::post().to(auth::register))
                    .route("/login", web::post().to(auth::login))
                    .route("/refresh", web::post().to(auth::refresh))
            )
            .route("/health", web::get().to(health_check))
            // 公开的展示接口（不需要认证）
            .route("/api/v1/public/stats", web::get().to(stats::get_file_stats_public))
            .route("/api/v1/public/categories/with-stats", web::get().to(category_tag::list_categories_with_stats_public))
            .route("/api/v1/public/tags/with-stats", web::get().to(category_tag::list_tags_with_stats_public))
            .route("/api/v1/public/tags/{id}/files", web::get().to(category_tag::list_tag_files_public))
            .route("/api/v1/public/files", web::get().to(file::list_files_public))
            .route("/api/v1/public/files/{id}/thumbnail", web::get().to(file::get_thumbnail_public))
            .route("/api/v1/public/files/download/{id}", web::get().to(file::download_file_public))
            // HLS 静态文件服务（需要认证）
            .service(
                web::scope("/hls")
                    .wrap(AuthMiddleware)
                    .route("/{file_path:.*}", web::get().to(file::serve_hls_file))
            )
            // Protected routes (require authentication)
            .service(
                web::scope("/api/v1")
                    .wrap(AuthMiddleware)
                    .route("/users/me", web::get().to(user::get_me))
                    .route("/users/me", web::patch().to(user::update_me))
                    .route("/users/me/password", web::patch().to(user::change_password))
                    .route("/auth/logout", web::post().to(auth::logout))
                    // Stats routes
                    .route("/stats", web::get().to(stats::get_file_stats))
                    // Admin routes (require admin role)
                    .service(
                        web::scope("/admin")
                            .wrap(RequireRoleMiddleware)
                            .route("/users", web::get().to(admin::list_users))
                            .route("/users/{id}", web::get().to(admin::get_user))
                            .route("/users/{id}", web::patch().to(admin::update_user))
                            .route("/users/{id}", web::delete().to(admin::delete_user))
                    )
                    // File management routes
                    .service(
                        web::scope("/files")
                            .route("/chunk/init", web::post().to(file::init_chunk_upload))
                            .route("/chunk/upload", web::post().to(file::upload_chunk))
                            .route("/chunk/complete", web::post().to(file::complete_upload))
                            .route("/chunk/status/{upload_id}", web::get().to(file::get_upload_status))
                            .route("/download/{id}", web::get().to(file::download_file))
                            .route("", web::get().to(file::list_files))
                            .route("/{id}", web::get().to(file::get_file))
                            .route("/{id}", web::patch().to(file::update_file))
                            .route("/{id}", web::delete().to(file::delete_file))
                            .route("/{id}/restore", web::post().to(file::restore_file))
                            .route("/{id}/permanent-from-user-bin", web::delete().to(file::permanently_delete_from_user_recycle_bin))
                            .route("/{id}/permanent", web::delete().to(file::permanent_delete_file))
                            .route("/{id}/favorite", web::post().to(file::add_favorite))
                            .route("/{id}/favorite", web::delete().to(file::remove_favorite))
                            .route("/{id}/tags", web::post().to(file::add_tags))
                            .route("/{id}/categories", web::post().to(file::add_categories))
                            .route("/{id}/thumbnail", web::post().to(file::generate_thumbnail))
                            .route("/{id}/thumbnail", web::get().to(file::get_thumbnail))
                            .route("/{id}/hls", web::post().to(file::generate_hls))
                            .route("/{id}/hls", web::get().to(file::get_hls_url))
                            .route("/{id}/hls/m3u8", web::get().to(file::get_decrypted_hls_m3u8))
                    )
                    // Category and Tag management routes
                    .service(
                        web::scope("/categories")
                            .route("", web::get().to(category_tag::list_categories))
                            .route("/with-stats", web::get().to(category_tag::list_categories_with_stats))
                            .route("", web::post().to(category_tag::create_category))
                            .route("/{id}", web::patch().to(category_tag::update_category))
                            .route("/{id}", web::delete().to(category_tag::delete_category))
                    )
                    .service(
                        web::scope("/tags")
                            .route("", web::get().to(category_tag::list_tags))
                            .route("/with-stats", web::get().to(category_tag::list_tags_with_stats))
                            .route("", web::post().to(category_tag::create_tag))
                            .route("/{id}", web::patch().to(category_tag::update_tag))
                            .route("/{id}", web::delete().to(category_tag::delete_tag))
                    )
            )
    })
    .workers(num_workers) // 配置工作线程数
    .bind(&bind_address)?
    .run()
    .await
}

async fn health_check() -> HttpResponse {
    HttpResponse::Ok().body("OK")
}
