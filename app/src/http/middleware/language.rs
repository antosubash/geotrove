use laravel::http::{Next, Request, Response, middleware};
use laravel::lang;

use crate::services::language;

/// Writes the pages, their messages and the emails of this request in the reader's language. The API and the MCP
/// server have no such reader, so they stay in English.
#[middleware]
pub async fn localize(request: Request, next: Next) -> laravel::Result<Response> {
    lang::set_locale(language::of_request(&request).await?.code());

    Ok(next.run(request).await)
}
