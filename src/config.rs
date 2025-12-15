use serde::Deserialize;
use std::fs;

#[derive(Debug, Deserialize, Clone)]
pub struct Config {
    pub database: DatabaseConfig,
    pub jwt: JwtConfig,
    pub server: ServerConfig,
    pub thumbnail: ThumbnailConfig,
    #[serde(default = "default_cleanup_config")]
    pub cleanup: CleanupConfig,
    #[serde(default = "default_task_config")]
    pub tasks: TaskConfig,
    #[serde(default = "default_database_pool_config")]
    pub database_pool: DatabasePoolConfig,
}

fn default_cleanup_config() -> CleanupConfig {
    CleanupConfig {
        recycle_bin_retention_days: 30,
        chunk_temp_retention_hours: 24,
        batch_size: 100,
    }
}

fn default_task_config() -> TaskConfig {
    TaskConfig {
        cleanup_interval_hours: 24,
        timeout_cleanup_interval_minutes: 5,
    }
}

fn default_database_pool_config() -> DatabasePoolConfig {
    DatabasePoolConfig {
        min_connections: 10,
        max_connections: 100,
        acquire_timeout_seconds: 30,
    }
}

#[derive(Debug, Deserialize, Clone)]
pub struct DatabaseConfig {
    pub host: String,
    pub port: u16,
    pub username: String,
    pub password: String,
    pub database: String,
}

#[derive(Debug, Deserialize, Clone)]
pub struct JwtConfig {
    pub secret: String,
    pub access_exp: i64,
    pub refresh_exp: i64,
}

#[derive(Debug, Deserialize, Clone)]
pub struct ThumbnailConfig {
    /// Thumbnail encryption key (AES-256-GCM requires exactly 32 bytes)
    pub encryption_key: String,
}

#[derive(Debug, Deserialize, Clone)]
pub struct CleanupConfig {
    /// Recycle bin retention days
    pub recycle_bin_retention_days: u32,
    /// Chunk temp retention hours
    pub chunk_temp_retention_hours: u32,
    /// Cleanup batch size
    pub batch_size: usize,
}

#[derive(Debug, Deserialize, Clone)]
pub struct TaskConfig {
    /// Cleanup task interval in hours
    pub cleanup_interval_hours: u64,
    /// Timeout cleanup task interval in minutes
    pub timeout_cleanup_interval_minutes: u64,
}

#[derive(Debug, Deserialize, Clone)]
pub struct DatabasePoolConfig {
    /// Minimum database connections
    pub min_connections: u32,
    /// Maximum database connections
    pub max_connections: u32,
    /// Connection acquire timeout in seconds
    pub acquire_timeout_seconds: u64,
}

#[derive(Debug, Deserialize, Clone)]
pub struct ServerConfig {
    /// Server host
    pub host: String,
    /// Server port
    pub port: u16,
    /// Worker threads (0 means auto-detect based on CPU cores)
    #[serde(default = "default_worker_threads")]
    pub worker_threads: usize,
}

fn default_worker_threads() -> usize {
    0 // 0 means auto-detect
}

impl Config {
    /// Load configuration from a TOML file
    pub fn from_file(path: &str) -> Result<Self, Box<dyn std::error::Error>> {
        let content = fs::read_to_string(path)?;
        let config: Self = toml::from_str(&content)?;
        Ok(config)
    }

    /// Build database connection URL with URL-encoded password
    pub fn database_url(&self) -> String {
        let encoded_password = urlencoding::encode(&self.database.password);
        format!(
            "mysql://{}:{}@{}:{}/{}",
            self.database.username,
            encoded_password,
            self.database.host,
            self.database.port,
            self.database.database
        )
    }

    pub fn jwt_secret(&self) -> &str {
        &self.jwt.secret
    }

    pub const fn jwt_access_exp(&self) -> i64 {
        self.jwt.access_exp
    }

    pub const fn jwt_refresh_exp(&self) -> i64 {
        self.jwt.refresh_exp
    }

    pub fn server_host(&self) -> &str {
        &self.server.host
    }

    pub const fn server_port(&self) -> u16 {
        self.server.port
    }

    pub fn thumbnail_encryption_key(&self) -> &str {
        &self.thumbnail.encryption_key
    }

    pub const fn cleanup_recycle_bin_retention_days(&self) -> u32 {
        self.cleanup.recycle_bin_retention_days
    }

    pub const fn cleanup_chunk_temp_retention_hours(&self) -> u32 {
        self.cleanup.chunk_temp_retention_hours
    }

    pub const fn cleanup_batch_size(&self) -> usize {
        self.cleanup.batch_size
    }

    pub const fn task_cleanup_interval_hours(&self) -> u64 {
        self.tasks.cleanup_interval_hours
    }

    pub const fn task_timeout_cleanup_interval_minutes(&self) -> u64 {
        self.tasks.timeout_cleanup_interval_minutes
    }

    pub const fn database_pool_min_connections(&self) -> u32 {
        self.database_pool.min_connections
    }

    pub const fn database_pool_max_connections(&self) -> u32 {
        self.database_pool.max_connections
    }

    pub const fn database_pool_acquire_timeout_seconds(&self) -> u64 {
        self.database_pool.acquire_timeout_seconds
    }

    pub const fn server_worker_threads(&self) -> usize {
        self.server.worker_threads
    }
}
