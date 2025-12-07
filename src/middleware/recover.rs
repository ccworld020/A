use actix_web::{
    dev::{forward_ready, Service, ServiceRequest, ServiceResponse, Transform},
    Error, ResponseError,
};
use futures_util::future::LocalBoxFuture;
use std::future::{ready, Ready};
use std::rc::Rc;
use crate::error::AppError;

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
                    // 尝试从 Error 中提取状态码
                    let status_code = e.as_error::<AppError>()
                        .map(|app_error| app_error.status_code())
                        .unwrap_or_else(|| {
                            // 如果不是 AppError，尝试从 ResponseError trait 获取
                            e.as_response_error().status_code()
                        });

                    // 根据状态码决定日志级别
                    let status_u16 = status_code.as_u16();
                    if status_u16 >= 500 {
                        // 5xx 服务器错误：记录为 ERROR
                        tracing::error!("Server error ({}): {}", status_code, e);
                    } else if status_u16 >= 400 {
                        // 4xx 客户端错误：记录为 WARN（认证失败等是正常的业务逻辑）
                        tracing::warn!("Client error ({}): {}", status_code, e);
                    } else {
                        // 其他错误：记录为 ERROR
                        tracing::error!("Unhandled error ({}): {}", status_code, e);
                    }
                    
                    // 错误会被 AppError 的 ResponseError 实现处理
                    Err(e)
                }
            }
        })
    }
}

