use crate::{
    error::AppError,
    models::user::{Column, Entity as UserEntity, Model as UserModel, Status},
    state::AppState,
};
use actix_web::{
    Error, HttpMessage, HttpRequest,
    dev::{Service, ServiceRequest, ServiceResponse, Transform, forward_ready},
    web,
};
use futures_util::future::LocalBoxFuture;
use sea_orm::{ColumnTrait, EntityTrait, QueryFilter};
use std::{
    future::{Ready, ready},
    rc::Rc,
};

// Constants for error messages
const AUTH_REQUIRED: &str = "Authentication required";
const INVALID_ACCESS_TOKEN: &str = "Invalid or expired access token";
const INVALID_TOKEN_TYPE: &str = "Invalid token type, access token required";
const USER_NOT_FOUND: &str = "User account not found or deactivated";
const SERVER_CONFIG_ERROR: &str = "Server configuration error";
const INVALID_AUTH_HEADER: &str = "Missing or invalid Authorization header. Expected format: 'Bearer <token>'";

#[derive(Clone)]
pub struct AuthenticatedUser(pub UserModel);

/// Extract authenticated user from request extensions
pub fn get_authenticated_user(req: &HttpRequest) -> crate::error::Result<AuthenticatedUser> {
    req.extensions()
        .get::<AuthenticatedUser>()
        .cloned()
        .ok_or_else(|| AppError::Auth(AUTH_REQUIRED.to_string()))
}

/// Extract Bearer token from Authorization header
fn extract_bearer_token(auth_header: Option<&str>) -> Option<String> {
    auth_header
        .and_then(|header| header.strip_prefix("Bearer "))
        .map(ToString::to_string)
}

/// Validate JWT token and extract claims
async fn validate_token_and_get_user(
    token: &str,
    app_state: &web::Data<AppState>,
) -> Result<UserModel, AppError> {
    // Verify JWT token
    let claims = app_state
        .jwt_service
        .verify_token(token)
        .map_err(|_| AppError::Auth(INVALID_ACCESS_TOKEN.to_string()))?;

    // Ensure it's an access token
    if claims.token_type != "access" {
        return Err(AppError::Auth(INVALID_TOKEN_TYPE.to_string()));
    }

    // Find and validate user
    let user = UserEntity::find_by_id(claims.sub)
        .filter(Column::Status.eq(Status::Active))
        .one(&app_state.db)
        .await
        .map_err(AppError::Database)?
        .ok_or_else(|| AppError::Auth(USER_NOT_FOUND.to_string()))?;

    Ok(user)
}

pub struct AuthMiddleware;

impl<S, B> Transform<S, ServiceRequest> for AuthMiddleware
where
    S: Service<ServiceRequest, Response = ServiceResponse<B>, Error = Error> + 'static,
    S::Future: 'static,
    B: 'static,
{
    type Response = ServiceResponse<B>;
    type Error = Error;
    type InitError = ();
    type Transform = AuthMiddlewareService<S>;
    type Future = Ready<Result<Self::Transform, Self::InitError>>;

    fn new_transform(&self, service: S) -> Self::Future {
        ready(Ok(AuthMiddlewareService {
            service: Rc::new(service),
        }))
    }
}

pub struct AuthMiddlewareService<S> {
    service: Rc<S>,
}

impl<S, B> Service<ServiceRequest> for AuthMiddlewareService<S>
where
    S: Service<ServiceRequest, Response = ServiceResponse<B>, Error = Error> + 'static,
    S::Future: 'static,
    B: 'static,
{
    type Response = ServiceResponse<B>;
    type Error = Error;
    type Future = LocalBoxFuture<'static, Result<Self::Response, Self::Error>>;

    forward_ready!(service);

    fn call(&self, req: ServiceRequest) -> Self::Future {
        let service = self.service.clone();

        Box::pin(async move {
            // Get application state
            let app_state = req
                .app_data::<web::Data<AppState>>()
                .ok_or_else(|| {
                    tracing::error!("AppState not found in request - server configuration error");
                    Error::from(AppError::Internal(SERVER_CONFIG_ERROR.to_string()))
                })?
                .clone();

            // Extract Authorization header
            let auth_header = req
                .headers()
                .get("authorization")
                .and_then(|h| h.to_str().ok());

            // Validate Authorization header format
            let token = extract_bearer_token(auth_header)
                .ok_or_else(|| AppError::Auth(INVALID_AUTH_HEADER.to_string()))?;

            // Validate token and get authenticated user
            let user = validate_token_and_get_user(&token, &app_state).await?;

            // Store authenticated user in request extensions for downstream handlers
            req.extensions_mut().insert(AuthenticatedUser(user));

            // Proceed with the request
            let res = service.call(req).await?;
            Ok(res)
        })
    }
}
