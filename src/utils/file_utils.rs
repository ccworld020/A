use chrono::Utc;
use std::path::{Path, PathBuf};
use uuid::Uuid;

/// 默认分片大小：4MB
pub const CHUNK_SIZE: u64 = 4 * 1024 * 1024;

/// 生成 UUID v4 文件名
#[allow(dead_code)]
pub fn generate_uuid_filename() -> String {
    Uuid::new_v4().to_string()
}

/// 根据 Blake3 和日期生成文件存储路径
/// 格式: `./Media/{yyyy}/{MM}/{dd}/{file_blake3_64位小写}/{uuid_filename}`
#[allow(dead_code)]
pub fn generate_chunk_path(blake3_hash: &str, uuid_filename: &str) -> PathBuf {
    let now = Utc::now();
    let year = now.format("%Y").to_string();
    let month = now.format("%m").to_string();
    let day = now.format("%d").to_string();

    let blake3_lower = blake3_hash.to_lowercase();

    PathBuf::from("Media")
        .join(&year)
        .join(&month)
        .join(&day)
        .join(&blake3_lower)
        .join(uuid_filename)
}

/// 生成根路径（不包含文件名）
#[allow(dead_code)]
pub fn generate_root_path(blake3_hash: &str) -> String {
    let now = Utc::now();
    let year = now.format("%Y").to_string();
    let month = now.format("%m").to_string();
    let day = now.format("%d").to_string();

    let blake3_lower = blake3_hash.to_lowercase();

    format!("Media/{year}/{month}/{day}/{blake3_lower}")
}

/// 确保目录存在
/// 如果路径看起来像文件路径（有扩展名，或者是UUID格式的文件名），则创建父目录
/// 否则创建路径本身作为目录
pub async fn ensure_dir_exists(path: &Path) -> std::io::Result<()> {
    // 检查路径是否有扩展名（可能是文件路径）
    let has_extension = path.extension().is_some();

    // 检查是否是UUID格式的文件名（8-4-4-4-12格式，如：04d63909-318b-4f70-b23d-02cb9ab3e639）
    // UUID文件名通常没有扩展名，但仍然是文件，不是目录
    let is_uuid_filename = path
        .file_name()
        .and_then(|name| name.to_str())
        .map(|name| {
            // UUID格式：xxxxxxxx-xxxx-xxxx-xxxx-xxxxxxxxxxxx（36个字符，包含4个连字符）
            name.len() == 36
                && name.matches('-').count() == 4
                && name.chars().all(|c| c.is_ascii_hexdigit() || c == '-')
        })
        .unwrap_or(false);

    // 检查是否是临时文件（如 temp_download_xxx 或 temp_verify_xxx）
    let is_temp_file = path
        .file_name()
        .and_then(|name| name.to_str())
        .map(|name| name.starts_with("temp_download_") || name.starts_with("temp_verify_"))
        .unwrap_or(false);

    let target_path = if has_extension || is_uuid_filename || is_temp_file {
        // 如果是文件路径（有扩展名、UUID格式或临时文件），确保父目录存在
        if let Some(parent) = path.parent() {
            parent
        } else {
            // 如果没有父目录，说明是根路径，直接返回
            return Ok(());
        }
    } else {
        // 如果是目录路径，创建目录本身
        path
    };

    // 使用 metadata 安全地检查路径状态（避免权限错误）
    match tokio::fs::metadata(target_path).await {
        Ok(metadata) => {
            // 路径存在，检查是否是目录
            if metadata.is_dir() {
                return Ok(());
            } else {
                // 如果存在但不是目录，返回错误
                return Err(std::io::Error::new(
                    std::io::ErrorKind::AlreadyExists,
                    format!(
                        "Path exists but is not a directory: {}",
                        target_path.display()
                    ),
                ));
            }
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            // 路径不存在，需要创建
            // 继续执行创建逻辑
        }
        Err(e) => {
            // 其他错误（如权限错误），尝试直接创建
            // 如果创建失败，会返回更明确的错误信息
            tracing::warn!(
                "Failed to check metadata for path '{}': {} (kind: {:?}), attempting to create anyway",
                target_path.display(),
                e,
                e.kind()
            );
        }
    }

    // 目录不存在或无法检查，尝试创建目录（包括所有父目录）
    // 使用 create_dir_all 会自动创建所有必要的父目录
    tokio::fs::create_dir_all(target_path).await.map_err(|e| {
        // 提供更详细的错误信息，包括路径、原始错误和操作系统错误代码
        let os_error = e.raw_os_error().unwrap_or(-1);
        let error_msg = format!(
            "Failed to create directory '{}': {} (错误类型: {:?}, 操作系统错误代码: {})",
            target_path.display(),
            e,
            e.kind(),
            os_error
        );

        // 如果是权限错误，提供更明确的提示
        if e.kind() == std::io::ErrorKind::PermissionDenied {
            tracing::error!(
                "权限错误: 无法创建目录 '{}'。请检查：\n\
                1. 程序是否有写入权限\n\
                2. 目录是否被其他程序占用\n\
                3. 是否需要以管理员权限运行\n\
                4. 父目录的权限设置\n\
                错误详情: {} (OS错误代码: {})",
                target_path.display(),
                e,
                os_error
            );
        }

        std::io::Error::new(e.kind(), error_msg)
    })?;

    Ok(())
}

/// 计算流的 Blake3 值
#[allow(dead_code)]
pub async fn calculate_blake3_stream(
    mut stream: impl tokio::io::AsyncRead + Unpin,
) -> std::io::Result<String> {
    use tokio::io::AsyncReadExt;

    let mut hasher = blake3::Hasher::new();
    let mut buffer = vec![0u8; 8192];

    loop {
        let n = stream.read(&mut buffer).await?;
        if n == 0 {
            break;
        }
        hasher.update(&buffer[..n]);
    }

    let hash = hasher.finalize();
    Ok(hash.to_hex().to_string())
}

/// 从文件路径提取扩展名
#[allow(dead_code)]
pub fn extract_extension(filename: &str) -> Option<String> {
    Path::new(filename)
        .extension()
        .and_then(|ext| ext.to_str())
        .map(ToString::to_string)
}

/// 根据扩展名猜测 MIME 类型
#[allow(dead_code)]
pub fn guess_mime_type(filename: &str) -> Option<String> {
    mime_guess::from_path(filename)
        .first()
        .map(|mime| mime.to_string())
}
