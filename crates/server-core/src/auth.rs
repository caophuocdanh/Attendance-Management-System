use axum::{
    async_trait,
    extract::FromRequestParts,
    http::{header::AUTHORIZATION, request::Parts, StatusCode},
    Json,
};
use chrono::{Duration, Utc};
use jsonwebtoken::{decode, encode, DecodingKey, EncodingKey, Header, Validation};
use serde::{Deserialize, Serialize};
use shared_types::{ApiResponse, Role};
use std::sync::Arc;

use crate::AppState;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JwtClaims {
    pub sub: String,
    pub username: String,
    pub role: Role,
    pub managed_department_id: Option<String>,
    pub exp: i64,
    pub iat: i64,
}

#[derive(Debug, Clone)]
pub struct AuthUser {
    pub user_id: String,
    pub username: String,
    pub role: Role,
    pub managed_department_id: Option<String>,
}

pub fn create_access_token(
    user_id: &str,
    username: &str,
    role: Role,
    managed_department_id: Option<String>,
    secret: &str,
    expires_minutes: i64,
) -> anyhow::Result<String> {
    let now = Utc::now();
    let claims = JwtClaims {
        sub: user_id.to_string(),
        username: username.to_string(),
        role,
        managed_department_id,
        iat: now.timestamp(),
        exp: (now + Duration::minutes(expires_minutes)).timestamp(),
    };
    let token = encode(
        &Header::default(),
        &claims,
        &EncodingKey::from_secret(secret.as_bytes()),
    )?;
    Ok(token)
}

pub fn verify_access_token(token: &str, secret: &str) -> Option<JwtClaims> {
    decode::<JwtClaims>(
        token,
        &DecodingKey::from_secret(secret.as_bytes()),
        &Validation::default(),
    )
    .ok()
    .map(|data| data.claims)
}

#[async_trait]
impl FromRequestParts<Arc<AppState>> for AuthUser {
    type Rejection = (StatusCode, Json<ApiResponse<()>>);

    async fn from_request_parts(
        parts: &mut Parts,
        state: &Arc<AppState>,
    ) -> Result<Self, Self::Rejection> {
        let auth_header = parts
            .headers
            .get(AUTHORIZATION)
            .and_then(|v| v.to_str().ok())
            .ok_or_else(|| {
                (
                    StatusCode::UNAUTHORIZED,
                    Json(ApiResponse::err(
                        "UNAUTHORIZED",
                        "Thiếu token xác thực",
                        None,
                    )),
                )
            })?;

        let token = auth_header.strip_prefix("Bearer ").ok_or_else(|| {
            (
                StatusCode::UNAUTHORIZED,
                Json(ApiResponse::err(
                    "UNAUTHORIZED",
                    "Định dạng Authorization header không hợp lệ",
                    None,
                )),
            )
        })?;

        let claims = verify_access_token(token, &state.jwt_secret).ok_or_else(|| {
            (
                StatusCode::UNAUTHORIZED,
                Json(ApiResponse::err(
                    "TOKEN_INVALID",
                    "Phiên đăng nhập đã hết hạn hoặc không hợp lệ",
                    None,
                )),
            )
        })?;

        Ok(AuthUser {
            user_id: claims.sub,
            username: claims.username,
            role: claims.role,
            managed_department_id: claims.managed_department_id,
        })
    }
}
