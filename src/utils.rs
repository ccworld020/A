pub mod file_utils;

/// Sanitize filename to prevent path traversal attacks and remove dangerous characters
pub fn sanitize_filename(filename: &str) -> String {
    // Remove or replace dangerous characters
    let sanitized = filename
        .chars()
        .map(|c| match c {
            // Replace path separators and traversal characters
            '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => '_',
            // Replace control characters
            c if c.is_control() => '_',
            // Keep other characters
            c => c,
        })
        .collect::<String>();

    // Remove leading/trailing dots and spaces
    let sanitized = sanitized.trim_matches('.').trim();

    // Ensure filename is not empty and not too long
    if sanitized.is_empty() {
        "unnamed_file".to_string()
    } else if sanitized.len() > 255 {
        format!("{}.{}", &sanitized[..251], "file")
    } else {
        sanitized.to_string()
    }
}
pub mod thumbnail;

use argon2::password_hash::{SaltString, rand_core::OsRng};
use argon2::{Argon2, PasswordHash, PasswordHasher, PasswordVerifier};

pub fn hash_password(password: &str) -> Result<String, argon2::password_hash::Error> {
    let salt = SaltString::generate(&mut OsRng);
    let argon2 = Argon2::default();
    let password_hash = argon2.hash_password(password.as_bytes(), &salt)?;
    Ok(password_hash.to_string())
}

pub fn verify_password(password: &str, hash: &str) -> Result<bool, argon2::password_hash::Error> {
    let parsed_hash = PasswordHash::parse(hash, argon2::password_hash::Encoding::default())?;
    let argon2 = Argon2::default();
    match argon2.verify_password(password.as_bytes(), &parsed_hash) {
        Ok(()) => Ok(true),
        Err(argon2::password_hash::Error::Password) => Ok(false),
        Err(e) => Err(e),
    }
}
