use chrono::{Duration, Utc};
use jsonwebtoken::{DecodingKey, EncodingKey, Header, Validation, decode, encode};
use serde::{Deserialize, Serialize};

#[derive(Debug, Serialize, Deserialize)]
pub struct Claims {
    pub sub: u64, // user id
    pub username: String,
    pub role: String,
    pub exp: i64,
    pub iat: i64,
    pub token_type: String, // "access" or "refresh"
}

impl Claims {
    pub fn new(user_id: u64, username: String, role: String, token_type: String, exp: i64) -> Self {
        let iat = Utc::now().timestamp();
        Self {
            sub: user_id,
            username,
            role,
            exp,
            iat,
            token_type,
        }
    }

    pub fn access_token(user_id: u64, username: String, role: String, exp: i64) -> Self {
        Self::new(user_id, username, role, "access".to_string(), exp)
    }

    pub fn refresh_token(user_id: u64, username: String, role: String, exp: i64) -> Self {
        Self::new(user_id, username, role, "refresh".to_string(), exp)
    }
}

#[derive(Clone)]
pub struct JwtService {
    encoding_key: EncodingKey,
    decoding_key: DecodingKey,
    access_exp: i64,
    refresh_exp: i64,
}

impl JwtService {
    pub fn new(secret: &str, access_exp: i64, refresh_exp: i64) -> Self {
        Self {
            encoding_key: EncodingKey::from_secret(secret.as_ref()),
            decoding_key: DecodingKey::from_secret(secret.as_ref()),
            access_exp,
            refresh_exp,
        }
    }

    pub fn generate_access_token(
        &self,
        user_id: u64,
        username: String,
        role: String,
    ) -> Result<String, jsonwebtoken::errors::Error> {
        let exp = Utc::now() + Duration::seconds(self.access_exp);
        let claims = Claims::access_token(user_id, username, role, exp.timestamp());
        encode(&Header::default(), &claims, &self.encoding_key)
    }

    pub fn generate_refresh_token(
        &self,
        user_id: u64,
        username: String,
        role: String,
    ) -> Result<String, jsonwebtoken::errors::Error> {
        let exp = Utc::now() + Duration::seconds(self.refresh_exp);
        let claims = Claims::refresh_token(user_id, username, role, exp.timestamp());
        encode(&Header::default(), &claims, &self.encoding_key)
    }

    pub fn verify_token(&self, token: &str) -> Result<Claims, jsonwebtoken::errors::Error> {
        let mut validation = Validation::default();
        validation.validate_exp = true;
        let token_data = decode::<Claims>(token, &self.decoding_key, &validation)?;
        Ok(token_data.claims)
    }

    pub fn verify_refresh_token(&self, token: &str) -> Result<Claims, jsonwebtoken::errors::Error> {
        let claims = self.verify_token(token)?;
        if claims.token_type != "refresh" {
            return Err(jsonwebtoken::errors::ErrorKind::InvalidToken.into());
        }
        Ok(claims)
    }
}
