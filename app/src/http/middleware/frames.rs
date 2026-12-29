use laravel::axum::http::{HeaderValue, header};
use laravel::http::{Next, Request, Response, middleware};

/// Lets any website show these answers in a frame. Browsers then ignore the `X-Frame-Options` that Laravel sends.
#[middleware]
pub async fn framed_anywhere(request: Request, next: Next) -> Response {
    let mut response = next.run(request).await;
    response.headers_mut().insert(
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static("frame-ancestors *"),
    );

    response
}
