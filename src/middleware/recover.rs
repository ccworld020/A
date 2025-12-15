use crate::error::AppError;
use actix_web::{
    Error, ResponseError,
    dev::{Service, ServiceRequest, ServiceResponse, Transform, forward_ready},
};
use futures_util::future::LocalBoxFuture;
use std::future::{Ready, ready};
use std::rc::Rc;

pub struct RecoverMiddleware;

impl<S, B> Transform<S, ServiceRequest> for RecoverMiddleware
where
    S: Service<ServiceRequest, Response = ServiceResponse<B>, Error = Error> + 'static,
    S::Future: 'static,
    B: 'static,
{
    type Response = ServiceResponse<B>;
    type Error = Error;
    type InitError = ();
    type Transform = RecoverMiddlewareService<S>;
    type Future = Ready<Result<Self::Transform, Self::InitError>>;

    fn new_transform(&self, service: S) -> Self::Future {
        ready(Ok(RecoverMiddlewareService {
            service: Rc::new(service),
        }))
    }
}

pub struct RecoverMiddlewareService<S> {
    service: Rc<S>,
}

impl<S, B> Service<ServiceRequest> for RecoverMiddlewareService<S>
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
            let result = service.call(req).await;
            match result {
                Ok(resp) => Ok(resp),
                Err(e) => {
                    // Extract status code from error
                    let status_code = e
                        .as_error::<AppError>()
                        .map(|app_error| app_error.status_code())
                        .unwrap_or_else(|| e.as_response_error().status_code());

                    // Log based on status code
                    let status_u16 = status_code.as_u16();
                    if status_u16 >= 500 {
                        // 5xx server errors: log as ERROR
                        tracing::error!("Server error ({}): {}", status_code, e);
                    } else if status_u16 >= 400 {
                        // 4xx client errors: log as WARN (authentication failures are normal business logic)
                        tracing::warn!("Client error ({}): {}", status_code, e);
                    } else {
                        // Other errors: log as ERROR
                        tracing::error!("Unhandled error ({}): {}", status_code, e);
                    }

                    // Error will be handled by AppError's ResponseError implementation
                    Err(e)
                }
            }
        })
    }
}
