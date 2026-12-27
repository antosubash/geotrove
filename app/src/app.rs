use laravel::foundation::ApplicationBuilder;
use laravel::http::middleware::TrimStrings;
use laravel::{Application, inertia, model};

use crate::config::institute::Institute;
use crate::config::mail::Smtp;
use crate::config::network::Network;
use crate::config::registration::Registration;
use crate::http::middleware::HandleInertiaRequests;
use crate::models::User;
use crate::routes;
use crate::services::smtp::SmtpTransport;
use crate::social::OpenId;

laravel::db::migrations!(fn migrations = "database/migrations");

pub fn configure() -> ApplicationBuilder {
    Application::configure()
        .with_migrations(migrations())
        .with_schema(laravel::db::schema!("database/schema"))
        .with_auth(|auth, _| {
            auth.session::<model::Users<User>>();
        })
        .with_services(|app| {
            app.social()
                .extend("openid", |config| OpenId(config.section::<Institute>().openid.clone()));
            app.mail().extend("smtp", async |_app, mailer| {
                SmtpTransport::new(mailer.settings::<Smtp>()?)
            });
        })
        .with_routing(|routing, config| {
            let registration = *config.section::<Registration>();
            routing
                .web(move |route| routes::web::routes(route, registration))
                .health("/up");
        })
        .with_errors(|errors, _| {
            // Otherwise a wrong form would store the secret of an invitation or a new password in the session.
            errors.dont_flash(["token"]);
        })
        .with_middleware(|middleware, config| {
            middleware.trust_proxies(&config.section::<Network>().trusted_proxies);
            // Not `X-Forwarded-Host`: many web servers pass it on from the visitor, who could then
            // choose the host in the links of our emails.
            middleware.trust_forwarded_headers(["X-Forwarded-For", "X-Forwarded-Proto"]);
            // A style names layers, columns and values of a file, which match only with their spaces.
            middleware.replace(TrimStrings::except([
                "layers.*.layer",
                "layers.*.by",
                "layers.*.label",
                "layers.*.popup.*",
                "layers.*.stops.*.value",
            ]));
            middleware.web(|web| {
                web.append(inertia::middleware(HandleInertiaRequests));
            });
        })
}

pub fn create() -> Application {
    configure().create()
}
