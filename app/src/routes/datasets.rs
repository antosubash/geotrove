use laravel::auth::{Authenticate, RequireVerifiedEmail};
use laravel::http::middleware::Throttle;
use laravel::prelude::*;

use crate::http::handlers::{
    access_logs, assistants, contact, dataset_projects, datasets, drafts, favourites, grants, imports, invitations,
    usage,
};

pub fn routes(route: &mut Router) {
    route
        .middleware(Authenticate)
        .middleware(RequireVerifiedEmail)
        .group(|route| {
            route.get("/datasets", datasets::index);
            route.post("/datasets", datasets::store);
            route.get("/datasets/create", datasets::create);

            // Each request asks Zenodo, which limits how often this server may do that.
            route
                .get("/imports/zenodo", imports::create)
                .middleware(Throttle::per_minute(20).bucket("zenodo"));
            route
                .post("/imports/zenodo", imports::store)
                .middleware(Throttle::per_minute(20).bucket("zenodo"));
        });

    // No sign-in in front of these: being sent there would tell a guest that the dataset exists.
    route.get("/datasets/{dataset}", datasets::show);
    route.patch("/datasets/{dataset}", datasets::update);
    route.delete("/datasets/{dataset}", datasets::destroy);
    route.get("/datasets/{dataset}/edit", datasets::edit);
    route.post("/datasets/{dataset}/details/draft", drafts::store);
    route.get("/datasets/{dataset}/versions/{number}", datasets::version);
    route.put("/datasets/{dataset}/favourite", favourites::store);
    route.delete("/datasets/{dataset}/favourite", favourites::destroy);
    route.get("/datasets/{dataset}/log", access_logs::index);
    route.get("/datasets/{dataset}/usage", usage::show);
    route
        .post("/datasets/{dataset}/messages", contact::store)
        .middleware(Throttle::per_minute(10).bucket("contact"));
    route.get("/datasets/{dataset}/project", dataset_projects::edit);
    route.patch("/datasets/{dataset}/project", dataset_projects::update);
    route.put("/datasets/{dataset}/assistants", assistants::update);
    route
        .post("/datasets/{dataset}/grants", grants::store)
        .middleware(Throttle::per_minute(20).bucket("grants"));
    route.delete("/datasets/{dataset}/grants/{grant}", grants::destroy);

    route
        .post("/datasets/{dataset}/invitations", invitations::store)
        .middleware(Throttle::per_minute(20).bucket("invitations"));
    route.delete("/datasets/{dataset}/invitations/{invitation}", invitations::destroy);

    // For guests and for people who are signed in: the page says what each has to do.
    route.get("/invitations", invitations::show);
    route
        .post("/invitations", invitations::accept)
        .middleware(Throttle::per_minute(12).bucket("invitation-accept"));
}
