use serde::Deserialize;
use std::fs;

#[derive(Debug, Deserialize, Clone)]
pub struct Config {
    pub database: DatabaseConfig,
    pub jwt: JwtConfig,
    pub server: ServerConfig,
    #[serde(default = "default_thumbnail_config")]
    pub thumbnail: ThumbnailConfig,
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
pub struct ServerConfig {
    pub host: String,
    pub port: u16,
}

#[derive(Debug, Deserialize, Clone)]
pub struct ThumbnailConfig {
    /// 缩略图加密密钥（AES-256-GCM需要正好32字节）
    pub encryption_key: String,
}

fn default_thumbnail_config() -> ThumbnailConfig {
    ThumbnailConfig {
        encryption_key: "your-32-byte-encryption-key!!".to_string(),
    }
}

impl Config {
    pub fn from_file(path: &str) -> Result<Self, Box<dyn std::error::Error>> {
        let content = fs::read_to_string(path)?;
        let config: Self = toml::from_str(&content)?;
        Ok(config)
    }

    pub fn database_url(&self) -> String {
        // URL encode password to handle special characters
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
}
