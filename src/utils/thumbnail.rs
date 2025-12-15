use crate::error::AppError;
use aes_gcm::{
    Aes256Gcm, Nonce,
    aead::{Aead, AeadCore, KeyInit, OsRng},
};
use image::{GenericImageView, codecs::jpeg::JpegEncoder};
use std::path::{Path, PathBuf};
use tokio::fs;
use tokio::process::Command;

/// 缩略图配置
#[allow(dead_code)]
const THUMBNAIL_SCALE_FACTOR: f64 = 0.3; // 缩放比例：30%原尺寸

/// 生成缩略图并加密
#[allow(dead_code)]
pub async fn generate_and_encrypt_thumbnail(
    file_path: &Path,
    mime_type: Option<&str>,
    encryption_key: &str,
) -> Result<(Vec<u8>, String), AppError> {
    // 检查是否是图片或视频
    let is_image = mime_type.map(|m| m.starts_with("image/")).unwrap_or(false);
    let is_video = mime_type.map(|m| m.starts_with("video/")).unwrap_or(false);

    if !is_image && !is_video {
        return Err(AppError::BadRequest(
            "File is not an image or video".to_string(),
        ));
    }

    // 生成缩略图
    let thumbnail_data = if is_image {
        generate_image_thumbnail(file_path).await?
    } else {
        generate_video_thumbnail(file_path).await?
    };

    // 加密缩略图
    let encrypted_data = encrypt_thumbnail(&thumbnail_data, encryption_key)?;

    // 生成UUID作为文件名
    let thumbnail_uuid = uuid::Uuid::new_v4().to_string();

    Ok((encrypted_data, thumbnail_uuid))
}

/// 生成图片缩略图
async fn generate_image_thumbnail(file_path: &Path) -> Result<Vec<u8>, AppError> {
    // 读取图片文件
    let image_data = fs::read(file_path).await?;

    // 解码图片
    let img = image::load_from_memory(&image_data).map_err(|e| {
        AppError::Io(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            format!("Failed to decode image: {}", e),
        ))
    })?;

    // 计算缩略图尺寸（保持宽高比）
    let (width, height) = img.dimensions();
    let (thumb_width, thumb_height) = calculate_thumbnail_size(width, height);

    // 调整图片大小
    let thumbnail = img.thumbnail(thumb_width, thumb_height);

    // 编码为JPEG格式
    let mut thumbnail_bytes = Vec::new();
    let encoder = JpegEncoder::new_with_quality(&mut thumbnail_bytes, 85);
    thumbnail.write_with_encoder(encoder).map_err(|e| {
        AppError::Io(std::io::Error::other(format!(
            "Failed to encode thumbnail: {}",
            e
        )))
    })?;

    Ok(thumbnail_bytes)
}

/// 生成视频缩略图
async fn generate_video_thumbnail(file_path: &Path) -> Result<Vec<u8>, AppError> {
    use tempfile::NamedTempFile;

    // 创建临时文件用于存储提取的视频帧（JPEG格式）
    let temp_frame_file = NamedTempFile::with_suffix(".jpg").map_err(|e| {
        AppError::Io(std::io::Error::other(format!(
            "Failed to create temp file: {}",
            e
        )))
    })?;

    let temp_frame_path = temp_frame_file.path();

    // 使用ffmpeg从视频中提取一帧（在视频的1秒位置）
    // ffmpeg -i input.mp4 -ss 00:00:01 -vframes 1 -vf "scale=300:300:force_original_aspect_ratio=decrease" -f image2 output.jpg
    let output = Command::new("ffmpeg")
        .arg("-i")
        .arg(file_path.as_os_str())
        .arg("-ss")
        .arg("00:00:01") // 在视频的1秒位置提取帧
        .arg("-vframes")
        .arg("1") // 只提取1帧
        .arg("-vf")
        .arg(format!(
            "scale=iw*{:.2}:ih*{:.2}:force_original_aspect_ratio=decrease",
            THUMBNAIL_SCALE_FACTOR, THUMBNAIL_SCALE_FACTOR
        ))
        .arg("-f")
        .arg("image2") // 指定输出格式为图片
        .arg("-y") // 覆盖输出文件
        .arg(temp_frame_path.as_os_str())
        .output()
        .await
        .map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                AppError::BadRequest(
                    "ffmpeg not found. Please install ffmpeg to generate video thumbnails."
                        .to_string(),
                )
            } else {
                AppError::Io(std::io::Error::other(format!(
                    "Failed to execute ffmpeg: {}",
                    e
                )))
            }
        })?;

    if !output.status.success() {
        let error_msg = String::from_utf8_lossy(&output.stderr);
        return Err(AppError::BadRequest(format!(
            "Failed to extract video frame: {}",
            error_msg
        )));
    }

    // 读取提取的帧图片
    let frame_data = fs::read(temp_frame_path).await?;

    // 如果ffmpeg输出的图片尺寸不符合要求，使用image库进一步处理
    let img = image::load_from_memory(&frame_data).map_err(|e| {
        AppError::Io(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            format!("Failed to decode extracted frame: {}", e),
        ))
    })?;

    // 确保尺寸符合要求
    let (width, height) = img.dimensions();
    let (thumb_width, thumb_height) = calculate_thumbnail_size(width, height);

    let thumbnail = if width != thumb_width || height != thumb_height {
        img.thumbnail(thumb_width, thumb_height)
    } else {
        img
    };

    // 编码为JPEG格式
    let mut thumbnail_bytes = Vec::new();
    let encoder = JpegEncoder::new_with_quality(&mut thumbnail_bytes, 85);
    thumbnail.write_with_encoder(encoder).map_err(|e| {
        AppError::Io(std::io::Error::other(format!(
            "Failed to encode thumbnail: {}",
            e
        )))
    })?;

    Ok(thumbnail_bytes)
}

/// 计算缩略图尺寸（按照固定比例缩放，保持宽高比）
fn calculate_thumbnail_size(width: u32, height: u32) -> (u32, u32) {
    // 直接按固定比例缩放原尺寸
    let new_width = ((width as f64 * THUMBNAIL_SCALE_FACTOR) as u32).max(1);
    let new_height = ((height as f64 * THUMBNAIL_SCALE_FACTOR) as u32).max(1);

    (new_width, new_height)
}

/// 加密缩略图数据
fn encrypt_thumbnail(data: &[u8], encryption_key: &str) -> Result<Vec<u8>, AppError> {
    // 验证密钥长度（AES-256-GCM需要正好32字节）
    let key_bytes = encryption_key.as_bytes();
    if key_bytes.len() != 32 {
        return Err(AppError::Internal(format!(
            "Encryption key must be exactly 32 bytes, got {} bytes",
            key_bytes.len()
        )));
    }

    // 创建加密器
    let cipher = Aes256Gcm::new_from_slice(key_bytes)
        .map_err(|e| AppError::Internal(format!("Failed to create cipher: {}", e)))?;

    // 生成随机nonce
    let nonce = Aes256Gcm::generate_nonce(&mut OsRng);

    // 加密数据
    let ciphertext = cipher
        .encrypt(&nonce, data)
        .map_err(|e| AppError::Internal(format!("Encryption failed: {}", e)))?;

    // 将nonce和密文组合：nonce(12字节) + ciphertext
    let mut encrypted = nonce.to_vec();
    encrypted.extend_from_slice(&ciphertext);

    Ok(encrypted)
}

/// 解密缩略图数据
pub fn decrypt_thumbnail(encrypted_data: &[u8], encryption_key: &str) -> Result<Vec<u8>, AppError> {
    if encrypted_data.len() < 12 {
        return Err(AppError::BadRequest("Invalid encrypted data".to_string()));
    }

    // 验证密钥长度（AES-256-GCM需要正好32字节）
    let key_bytes = encryption_key.as_bytes();
    if key_bytes.len() != 32 {
        return Err(AppError::Internal(format!(
            "Encryption key must be exactly 32 bytes, got {} bytes",
            key_bytes.len()
        )));
    }

    // 提取nonce和密文
    let nonce = Nonce::from_slice(&encrypted_data[..12]);
    let ciphertext = &encrypted_data[12..];

    // 创建解密器
    let cipher = Aes256Gcm::new_from_slice(key_bytes)
        .map_err(|e| AppError::Internal(format!("Failed to create cipher: {}", e)))?;

    // 解密数据
    let plaintext = cipher
        .decrypt(nonce, ciphertext)
        .map_err(|e| AppError::Internal(format!("Decryption failed: {}", e)))?;

    Ok(plaintext)
}

/// 加密 HLS m3u8 文件内容
#[allow(dead_code)]
pub fn encrypt_hls_m3u8(data: &[u8], encryption_key: &str) -> Result<Vec<u8>, AppError> {
    // 复用缩略图的加密逻辑
    encrypt_thumbnail(data, encryption_key)
}

/// 解密 HLS m3u8 文件内容
#[allow(dead_code)]
pub fn decrypt_hls_m3u8(encrypted_data: &[u8], encryption_key: &str) -> Result<Vec<u8>, AppError> {
    // 复用缩略图的解密逻辑
    decrypt_thumbnail(encrypted_data, encryption_key)
}

/// 保存加密的缩略图到文件
#[allow(dead_code)]
pub async fn save_encrypted_thumbnail(
    thumbnail_dir: &Path,
    thumbnail_uuid: &str,
    encrypted_data: &[u8],
) -> Result<PathBuf, AppError> {
    // 确保目录存在
    fs::create_dir_all(thumbnail_dir).await?;

    // 构建文件路径
    let thumbnail_path = thumbnail_dir.join(format!("{}.thumb", thumbnail_uuid));

    // 写入文件
    fs::write(&thumbnail_path, encrypted_data).await?;

    Ok(thumbnail_path)
}

/// 从文件读取加密的缩略图
#[allow(dead_code)]
pub async fn load_encrypted_thumbnail(thumbnail_path: &Path) -> Result<Vec<u8>, AppError> {
    let encrypted_data = fs::read(thumbnail_path).await?;
    Ok(encrypted_data)
}

/// 生成缩略图存储目录路径
#[allow(dead_code)]
pub fn generate_thumbnail_dir(file_blake3: &str) -> PathBuf {
    use chrono::Utc;
    let now = Utc::now();
    let year = now.format("%Y").to_string();
    let month = now.format("%m").to_string();
    let day = now.format("%d").to_string();

    PathBuf::from("Media")
        .join("thumbnails")
        .join(&year)
        .join(&month)
        .join(&day)
        .join(file_blake3)
}

/// 提取图片或视频的尺寸
#[allow(dead_code)]
pub async fn extract_media_dimensions(
    file_path: &Path,
    mime_type: Option<&str>,
) -> Result<Option<(u32, u32)>, AppError> {
    let is_image = mime_type.map(|m| m.starts_with("image/")).unwrap_or(false);
    let is_video = mime_type.map(|m| m.starts_with("video/")).unwrap_or(false);

    if !is_image && !is_video {
        return Ok(None);
    }

    if is_image {
        // 提取图片尺寸
        let image_data = fs::read(file_path).await?;
        let img = image::load_from_memory(&image_data).map_err(|e| {
            AppError::Io(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                format!("Failed to decode image: {}", e),
            ))
        })?;

        let (width, height) = img.dimensions();
        return Ok(Some((width, height)));
    }

    // 使用ffprobe提取视频尺寸
    // ffprobe -v error -select_streams v:0 -show_entries stream=width,height -of json input.mp4
    let output = Command::new("ffprobe")
        .arg("-v")
        .arg("error")
        .arg("-select_streams")
        .arg("v:0")
        .arg("-show_entries")
        .arg("stream=width,height")
        .arg("-of")
        .arg("json")
        .arg(file_path.as_os_str())
        .output()
        .await;

    match output {
        Ok(output) if output.status.success() => {
            // 解析ffprobe的JSON输出
            let json_output = String::from_utf8_lossy(&output.stdout);
            if let Ok(json_value) = serde_json::from_str::<serde_json::Value>(&json_output)
                && let Some(streams) = json_value.get("streams").and_then(|s| s.as_array())
                    && let Some(first_stream) = streams.first()
                        && let (Some(width), Some(height)) = (
                            first_stream.get("width").and_then(|w| w.as_u64()),
                            first_stream.get("height").and_then(|h| h.as_u64()),
                        )
                            && width > 0 && height > 0 {
                                return Ok(Some((width as u32, height as u32)));
                            }
        }
        Ok(_) | Err(_) => {
            // ffprobe执行失败或未找到，尝试使用ffmpeg获取视频信息
            // 使用ffmpeg -i 命令获取视频信息（输出到stderr）
            let ffmpeg_output = Command::new("ffmpeg")
                .arg("-i")
                .arg(file_path.as_os_str())
                .output()
                .await;

            if let Ok(ffmpeg_output) = ffmpeg_output {
                // 从stderr中解析视频尺寸信息
                // ffmpeg输出格式示例: Stream #0:0: Video: h264, yuv420p, 1920x1080...
                let stderr = String::from_utf8_lossy(&ffmpeg_output.stderr);

                // 尝试从输出中提取尺寸信息（格式：宽x高，例如 1920x1080）
                // 查找形如 "数字x数字" 的模式
                let mut width_start = None;
                let mut x_pos = None;

                for (i, chunk) in stderr.as_bytes().windows(2).enumerate() {
                    // 查找 "数字x" 模式
                    if chunk[0].is_ascii_digit() && chunk[1] == b'x' {
                        // 向前查找宽度的开始位置
                        let mut start = i;
                        while start > 0 && stderr.as_bytes()[start - 1].is_ascii_digit() {
                            start -= 1;
                        }
                        width_start = Some(start);
                        x_pos = Some(i + 1);
                        break;
                    }
                }

                if let (Some(start), Some(x)) = (width_start, x_pos) {
                    // 提取宽度
                    let width_str = &stderr[start..x];
                    // 提取高度（从x之后开始）
                    let mut height_end = x + 1;
                    while height_end < stderr.len()
                        && stderr.as_bytes()[height_end].is_ascii_digit()
                    {
                        height_end += 1;
                    }
                    let height_str = &stderr[x + 1..height_end];

                    if let (Ok(width), Ok(height)) =
                        (width_str.parse::<u32>(), height_str.parse::<u32>())
                        && width > 0 && height > 0 && width <= 100000 && height <= 100000 {
                            return Ok(Some((width, height)));
                        }
                }
            }
        }
    }

    // 如果都失败了，返回None，不影响上传流程
    tracing::warn!(
        "Failed to extract video dimensions, ffprobe/ffmpeg may not be available or video format is unsupported"
    );
    Ok(None)
}
