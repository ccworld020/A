use actix_web::{
    dev::{forward_ready, Service, ServiceRequest, ServiceResponse, Transform},
    Error, HttpMessage,
};
use futures_util::future::LocalBoxFuture;
use std::{
    future::{ready, Ready},
    rc::Rc,
};
use crate::error::AppError;
use crate::middleware::auth::AuthenticatedUser;
use crate::models::user::Role;

pub struct RequireRoleMiddleware;

impl<S, B> Transform<S, ServiceRequest> for RequireRoleMiddleware
where
    S: Service<ServiceRequest, Response = ServiceResponse<B>, Error = Error> + 'static,
    S::Future: 'static,
    B: 'static,
{
    type Response = ServiceResponse<B>;
    type Error = Error;
    type InitError = ();
    type Transform = RequireRoleService<S>;
    type Future = Ready<Result<Self::Transform, Self::InitError>>;

    fn new_transform(&self, service: S) -> Self::Future {
        ready(Ok(RequireRoleService {
            service: Rc::new(service),
        }))
    }
}

pub struct RequireRoleService<S> {
    service: Rc<S>,
}

impl<S, B> Service<ServiceRequest> for RequireRoleService<S>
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
            {
                let extensions = req.extensions();
                let user = extensions
                    .get::<AuthenticatedUser>()
                    .ok_or_else(|| AppError::Authorization("Authentication required".to_string()))?;

                if user.0.role != Role::Admin {
                    return Err(Error::from(AppError::Authorization("Admin access required".to_string())));
                }
            }

            let res = service.call(req).await?;
            Ok(res)
        })
    }
}

