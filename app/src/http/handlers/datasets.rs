use laravel::inertia::{self, Page};

#[laravel::auth::page(home)]
pub async fn index() -> Page {
    inertia::render("datasets/index", ())
}
