use crate::{
    error::AppError,
    middleware::auth::AuthenticatedUser,
    models::user::Role,
};
use actix_web::{
    Error, HttpMessage,
    dev::{Service, ServiceRequest, ServiceResponse, Transform, forward_ready},
};
use futures_util::future::LocalBoxFuture;
use std::{
    future::{Ready, ready},
    rc::Rc,
};

// Constants for error messages
const AUTHENTICATION_REQUIRED: &str = "Authentication required";
const ADMIN_ACCESS_REQUIRED: &str = "Admin access required";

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
                let user = extensions.get::<AuthenticatedUser>().ok_or_else(|| {
                    AppError::Authorization(AUTHENTICATION_REQUIRED.to_string())
                })?;

                if user.0.role != Role::Admin {
                    return Err(Error::from(AppError::Authorization(ADMIN_ACCESS_REQUIRED.to_string())));
                }
            }

            let res = service.call(req).await?;
            Ok(res)
        })
    }
}
