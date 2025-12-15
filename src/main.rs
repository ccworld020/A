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

use actix_cors::Cors;
use actix_web::{App, HttpResponse, HttpServer, web};
use sea_orm::Database;
use std::time::Duration;

use config::Config;
use handlers::{acl, admin, audit, auth, category_tag, cleanup, file, folder, stats, user, version};
use jwt::JwtService;
use middleware::{auth::AuthMiddleware, recover::RecoverMiddleware, role::RequireRoleMiddleware};
use services::chunk_manager::ChunkManager;
use state::AppState;

// Default configuration constants
const DEFAULT_WORKER_THREADS_FALLBACK: usize = 4;

/// Initialize tracing with appropriate log levels
fn init_tracing() -> std::io::Result<()> {
    let filter = tracing_subscriber::EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| {
            // Set default log levels for various components
            tracing_subscriber::EnvFilter::new("info")
                .add_directive("sqlx=warn".parse().unwrap())
                .add_directive("actix_server=warn".parse().unwrap())
                .add_directive("actix_web=warn".parse().unwrap())
        });

    tracing_subscriber::fmt()
        .with_target(false)
        .with_thread_ids(false)
        .with_file(false)
        .with_line_number(false)
        .with_env_filter(filter)
        .try_init()
        .map_err(|e| std::io::Error::other(e))?;

    Ok(())
}

#[actix_web::main]
async fn main() -> std::io::Result<()> {
    // Initialize tracing
    init_tracing()?;

    // Load configuration
    let config = load_config()?;
    let database_url = config.database_url();

    // Connect to databases
    let db = connect_sea_orm(&database_url, &config.database.host).await?;
    let sqlx_pool = connect_sqlx_pool(&database_url, &config.database.host, &config).await?;

    // Initialize JWT service
    let jwt_service = JwtService::new(
        config.jwt_secret(),
        config.jwt_access_exp(),
        config.jwt_refresh_exp(),
    );

    // Initialize shared services
    let chunk_manager = ChunkManager::new();

    tracing::info!("Automatic cleanup tasks disabled - using manual cleanup only");

    // Create application state
    let app_state = AppState {
        db,
        sqlx_pool,
        jwt_service,
        config: config.clone(),
        chunk_manager,
    };

    let app_state = web::Data::new(app_state);

    // Configure server binding and worker threads
    let bind_address = format!("{}:{}", config.server_host(), config.server_port());
    let configured_workers = config.server_worker_threads();
    let num_workers = configured_workers
        .max(1) // Ensure at least 1 worker
        .min(num_cpus::get())
        .max(DEFAULT_WORKER_THREADS_FALLBACK);

    tracing::info!("Server listening on {}", bind_address);
    tracing::info!("Starting server with {} worker threads", num_workers);

    let server_factory = move || {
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
            .configure(configure_public_routes)
            .configure(configure_protected_routes)
            .service(actix_files::Files::new("/", "./HTML/").index_file("index.html"))
    };

    HttpServer::new(server_factory)
    .workers(num_workers)
    .bind(&bind_address)?
    .run()
    .await?;

    Ok(())
}

/// Configure public routes that don't require authentication
fn configure_public_routes(cfg: &mut web::ServiceConfig) {
    cfg.service(
        web::scope("/api/v1/auth")
            .route("/register", web::post().to(auth::register))
            .route("/login", web::post().to(auth::login))
            .route("/refresh", web::post().to(auth::refresh)),
    )
    .route("/health", web::get().to(health_check))
    // Public showcase interfaces (no authentication required)
    .route(
        "/api/v1/public/stats",
        web::get().to(stats::get_file_stats_public),
    )
    .route(
        "/api/v1/public/categories/with-stats",
        web::get().to(category_tag::list_categories_with_stats_public),
    )
    .route(
        "/api/v1/public/tags/with-stats",
        web::get().to(category_tag::list_tags_with_stats_public),
    )
    .route(
        "/api/v1/public/tags/{id}/files",
        web::get().to(category_tag::list_tag_files_public),
    )
    .route(
        "/api/v1/public/files",
        web::get().to(file::list_files_public),
    )
    .route(
        "/api/v1/public/files/{id}/thumbnail",
        web::get().to(file::get_thumbnail_public),
    )
    .route(
        "/api/v1/public/files/download/{id}",
        web::get().to(file::download_file_public),
    );
}

/// Configure protected routes that require authentication
fn configure_protected_routes(cfg: &mut web::ServiceConfig) {
    cfg.service(
        web::scope("/api/v1")
            .wrap(AuthMiddleware)
            // User routes
            .route("/users/me", web::get().to(user::get_me))
            .route("/users/me", web::patch().to(user::update_me))
            .route("/users/me/password", web::patch().to(user::change_password))
            .route("/auth/logout", web::post().to(auth::logout))
            // Stats routes
            .route("/stats", web::get().to(stats::get_file_stats))
            // Admin routes (require admin role)
            .configure(configure_admin_routes)
            // File management routes
            .configure(configure_file_routes)
            // Category and Tag management routes
            .configure(configure_category_tag_routes)
            // Folder management routes
            .configure(configure_folder_routes)
            // Version control routes
            .configure(configure_version_routes)
            // Access control routes
            .configure(configure_acl_routes)
            // Audit routes
            .configure(configure_audit_routes),
    )
    // HLS static file serving (requires authentication)
    .service(
        web::scope("/hls")
            .wrap(AuthMiddleware)
            .route("/{file_path:.*}", web::get().to(file::serve_hls_file)),
    );
}

/// Configure admin-only routes
fn configure_admin_routes(cfg: &mut web::ServiceConfig) {
    cfg.service(
        web::scope("/admin")
            .wrap(RequireRoleMiddleware)
            .route("/users", web::get().to(admin::list_users))
            .route("/users/{id}", web::get().to(admin::get_user))
            .route("/users/{id}", web::patch().to(admin::update_user))
            .route("/users/{id}", web::delete().to(admin::delete_user))
            // Cleanup routes
            .route("/cleanup", web::post().to(cleanup::perform_cleanup))
            .route("/cleanup/scan", web::get().to(cleanup::scan_cleanup))
            .route(
                "/cleanup/config",
                web::get().to(cleanup::get_cleanup_config),
            )
            // Selective cleanup routes (new)
            .route(
                "/cleanup/selective",
                web::post().to(cleanup::perform_selective_cleanup),
            )
            .route(
                "/cleanup/massive",
                web::post().to(cleanup::perform_selective_cleanup),
            )
            // Cleanup history and stats routes
            .route(
                "/cleanup/history",
                web::get().to(cleanup::get_cleanup_history),
            )
            .route(
                "/cleanup/stats",
                web::get().to(cleanup::get_cleanup_stats),
            )
            // Orphaned files cleanup routes
            .route(
                "/cleanup/orphaned-files",
                web::post().to(cleanup::cleanup_orphaned_files),
            )
            .route(
                "/cleanup/orphaned-files/scan",
                web::get().to(cleanup::scan_orphaned_files),
            )
            // Blake3 test route
            .route("/test/blake3", web::post().to(cleanup::test_blake3)),
    );
}

/// Configure file management routes
fn configure_file_routes(cfg: &mut web::ServiceConfig) {
    cfg.service(
        web::scope("/files")
            .route("/chunk/init", web::post().to(file::init_chunk_upload))
            .route("/chunk/upload", web::post().to(file::upload_chunk))
            .route("/chunk/complete", web::post().to(file::complete_upload))
            .route(
                "/chunk/status/{upload_id}",
                web::get().to(file::get_upload_status),
            )
            .route("/download/{id}", web::get().to(file::download_file))
            .route("/bulk-download", web::get().to(file::bulk_download_files))
            .route("/all", web::get().to(file::get_all_files))
            .route("", web::get().to(file::list_files))
            .route("/{id}", web::get().to(file::get_file))
            .route("/{id}", web::patch().to(file::update_file))
            .route("/{id}", web::delete().to(file::delete_file))
            .route("/{id}/restore", web::post().to(file::restore_file))
            .route(
                "/{id}/permanent-from-user-bin",
                web::delete().to(file::permanently_delete_from_user_recycle_bin),
            )
            .route(
                "/{id}/permanent",
                web::delete().to(file::permanent_delete_file),
            )
            .route("/{id}/favorite", web::post().to(file::add_favorite))
            .route("/{id}/favorite", web::delete().to(file::remove_favorite))
            .route("/{id}/tags", web::post().to(file::add_tags))
            .route("/{id}/categories", web::post().to(file::add_categories))
            .route("/{id}/thumbnail", web::post().to(file::generate_thumbnail))
            .route("/{id}/thumbnail", web::get().to(file::get_thumbnail))
            .route("/{id}/hls", web::post().to(file::generate_hls))
            .route("/{id}/hls", web::get().to(file::get_hls_url))
            .route(
                "/{id}/hls/m3u8",
                web::get().to(file::get_decrypted_hls_m3u8),
            ),
    );
}

/// Configure category and tag management routes
fn configure_category_tag_routes(cfg: &mut web::ServiceConfig) {
    cfg.service(
        web::scope("/categories")
            .route("", web::get().to(category_tag::list_categories))
            .route(
                "/with-stats",
                web::get().to(category_tag::list_categories_with_stats),
            )
            .route("", web::post().to(category_tag::create_category))
            .route("/{id}", web::patch().to(category_tag::update_category))
            .route("/{id}", web::delete().to(category_tag::delete_category)),
    )
    .service(
        web::scope("/tags")
            .route("", web::get().to(category_tag::list_tags))
            .route(
                "/with-stats",
                web::get().to(category_tag::list_tags_with_stats),
            )
            .route("", web::post().to(category_tag::create_tag))
            .route("/{id}", web::patch().to(category_tag::update_tag))
            .route("/{id}", web::delete().to(category_tag::delete_tag)),
    );
}

async fn health_check() -> HttpResponse {
    HttpResponse::Ok().body("OK")
}

/// Start the scheduled cleanup task
#[allow(dead_code)]
fn start_cleanup_task(sqlx_pool: sqlx::MySqlPool, config: &Config) {
    let cleanup_config = config.clone();
    tokio::spawn(async move {
        let cleanup_service = services::cleanup_service::CleanupService::new(sqlx_pool);

        let interval_seconds = cleanup_config.task_cleanup_interval_hours() * 60 * 60;
        let mut interval = tokio::time::interval(Duration::from_secs(interval_seconds));

        loop {
            interval.tick().await;

            let config = services::cleanup_service::CleanupConfig {
                recycle_bin_retention_days: cleanup_config.cleanup_recycle_bin_retention_days()
                    as i64,
                chunk_temp_retention_hours: cleanup_config.cleanup_chunk_temp_retention_hours()
                    as i64,
                dry_run: true, // Emergency fix: dry run mode to prevent accidental deletion
                batch_size: cleanup_config.cleanup_batch_size() as u64,
            };

            match cleanup_service.perform_full_cleanup(&config).await {
                Ok(stats) => {
                    tracing::info!(
                        "Scheduled cleanup completed - deleted files: {}, deleted chunks: {}, freed space: {} bytes",
                        stats.deleted_files,
                        stats.deleted_chunks,
                        stats.freed_space
                    );

                    if !stats.errors.is_empty() {
                        tracing::warn!("{} errors occurred during cleanup", stats.errors.len());
                        for error in &stats.errors {
                            tracing::warn!("Cleanup error: {}", error);
                        }
                    }
                }
                Err(e) => {
                    tracing::error!("Scheduled cleanup task failed: {}", e);
                }
            }
        }
    });
}

/// Start the timeout upload cleanup task
#[allow(dead_code)]
fn start_timeout_cleanup_task(file_service: services::file_service::FileService, config: &Config) {
    let interval_minutes = config.task_timeout_cleanup_interval_minutes();
    tokio::spawn(async move {
        let interval_seconds = interval_minutes * 60;
        let mut interval = tokio::time::interval(Duration::from_secs(interval_seconds));

        loop {
            interval.tick().await;

            match file_service.perform_timeout_cleanup().await {
                Ok(_) => tracing::debug!("Timeout upload cleanup task completed"),
                Err(e) => tracing::error!("Timeout upload cleanup task failed: {}", e),
            }
        }
    });
}

/// Load configuration from config.toml
fn load_config() -> std::io::Result<Config> {
    let config = Config::from_file("config.toml").map_err(|e| {
        tracing::error!("Failed to load config.toml: {}", e);
        std::io::Error::other(format!("{}", e))
    })?;
    tracing::info!("Configuration loaded from config.toml");
    Ok(config)
}

/// Connect to database using SeaORM
async fn connect_sea_orm(
    database_url: &str,
    host: &str,
) -> std::io::Result<sea_orm::DatabaseConnection> {
    let db = Database::connect(database_url).await.map_err(|e| {
        tracing::error!("Failed to connect to database: {}", e);
        std::io::Error::other(format!("{}", e))
    })?;
    tracing::info!("Connected to database: {}", host);
    Ok(db)
}

/// Connect to database with sqlx pool for high concurrency
async fn connect_sqlx_pool(
    database_url: &str,
    host: &str,
    config: &Config,
) -> std::io::Result<sqlx::MySqlPool> {
    let pool = sqlx::pool::PoolOptions::<sqlx::MySql>::new()
        .min_connections(config.database_pool_min_connections())
        .max_connections(config.database_pool_max_connections())
        .acquire_timeout(Duration::from_secs(
            config.database_pool_acquire_timeout_seconds(),
        ))
        .connect(database_url)
        .await
        .map_err(|e| {
            tracing::error!("Failed to connect to database with sqlx: {}", e);
            std::io::Error::other(format!("{}", e))
        })?;
    tracing::info!(
        "Connected to database with sqlx: {} (pool: {}-{} connections)",
        host,
        config.database_pool_min_connections(),
        config.database_pool_max_connections()
    );
    Ok(pool)
}

fn configure_folder_routes(cfg: &mut web::ServiceConfig) {
    cfg.service(
        web::scope("/folders")
            .route("", web::post().to(folder::create_folder))
            .route("", web::get().to(folder::list_folders))
            .route("/{id}", web::get().to(folder::get_folder))
            .route("/{id}", web::put().to(folder::update_folder))
            .route("/{id}", web::delete().to(folder::delete_folder))
            .route("/{id}/move", web::put().to(folder::move_folder))
            .route("/{id}/share", web::post().to(folder::share_folder))
            .route("/{id}/share", web::delete().to(folder::unshare_folder)),
    );
}

fn configure_version_routes(cfg: &mut web::ServiceConfig) {
    cfg.service(
        web::scope("/files")
            .service(
                web::scope("/{file_id}/versions")
                    .route("", web::post().to(version::create_version))
                    .route("", web::get().to(version::list_file_versions))
                    .route("/cleanup", web::post().to(version::cleanup_versions))
                    .route("/stats", web::get().to(version::get_version_stats)),
            )
            .service(
                web::scope("/versions/{version_id}")
                    .route("", web::get().to(version::get_version))
                    .route("/restore", web::post().to(version::restore_version))
                    .route("", web::delete().to(version::delete_version)),
            ),
    );
}

fn configure_acl_routes(cfg: &mut web::ServiceConfig) {
    cfg.service(
        web::scope("/acl")
            .route("/grant", web::post().to(acl::grant_permission))
            .route(
                "/revoke/{resource_type}/{resource_id}/{grantee_type}/{grantee_id}",
                web::delete().to(acl::revoke_permission),
            )
            .route(
                "/{resource_type}/{resource_id}",
                web::get().to(acl::get_resource_permissions),
            )
            .route(
                "/check/{resource_type}/{resource_id}",
                web::post().to(acl::check_user_permission),
            )
            .route("/user", web::get().to(acl::get_user_permissions))
            .route("/{acl_id}", web::put().to(acl::update_permission))
            .route("/cleanup", web::post().to(acl::cleanup_expired_permissions)),
    );
}

fn configure_audit_routes(cfg: &mut web::ServiceConfig) {
    cfg.service(
        web::scope("/audit")
            .route("/logs", web::get().to(audit::get_operation_logs))
            .route("/user/{user_id}", web::get().to(audit::get_user_operation_logs))
            .route("/file/{file_id}", web::get().to(audit::get_file_operation_logs))
            .route("/folder/{folder_id}", web::get().to(audit::get_folder_operation_logs))
            .route("/stats", web::get().to(audit::get_operation_stats))
            .route("/search", web::post().to(audit::search_operation_logs))
            .route("/cleanup", web::post().to(audit::cleanup_old_logs)),
    );
}
