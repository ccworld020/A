use actix_web::{
    dev::{forward_ready, Service, ServiceRequest, ServiceResponse, Transform},
    web, Error, HttpMessage,
};
use futures_util::future::LocalBoxFuture;
use std::{
    future::{ready, Ready},
    rc::Rc,
};
use crate::error::AppError;
use crate::models::user::{Entity as UserEntity, Model as UserModel};
use crate::state::AppState;
use sea_orm::{EntityTrait, ColumnTrait, QueryFilter};

#[derive(Clone)]
pub struct AuthenticatedUser(pub UserModel);

fn extract_bearer_token(auth_header: Option<&str>) -> Option<String> {
    auth_header
        .and_then(|header| {
            header.strip_prefix("Bearer ")
                .map(ToString::to_string)
        })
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
            let app_state = req.app_data::<web::Data<AppState>>()
                .ok_or_else(|| {
                    tracing::error!("AppState not found in request extensions");
                    Error::from(AppError::Internal("Server configuration error".to_string()))
                })?
                .clone();

            let auth_header = req.headers().get("authorization")
                .and_then(|h| h.to_str().ok());

            let token = extract_bearer_token(auth_header)
                .ok_or_else(|| AppError::Auth("Missing authorization token".to_string()))?;

            let claims = app_state
                .jwt_service
                .verify_token(&token)
                .map_err(|_| AppError::Auth("Invalid or expired token".to_string()))?;

            if claims.token_type != "access" {
                return Err(Error::from(AppError::Auth("Invalid token type".to_string())));
            }

            let user = UserEntity::find_by_id(claims.sub)
                .filter(crate::models::user::Column::Status.eq(crate::models::user::Status::Active))
                .one(&app_state.db)
                .await
                .map_err(|e| Error::from(AppError::Database(e)))?
                .ok_or_else(|| AppError::Auth("User not found or inactive".to_string()))?;

            req.extensions_mut().insert(AuthenticatedUser(user));

            let res = service.call(req).await?;
            Ok(res)
        })
    }
}

