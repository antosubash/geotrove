use laravel::auth::social::Provider;
use laravel::foundation::ApplicationBuilder;
use laravel::http::middleware::TrimStrings;
use laravel::{Application, inertia};

use crate::config::mail::MAILER;
use crate::config::network::Network;
use crate::http::middleware::HandleInertiaRequests;
use crate::routes;
use crate::services::accounts::Accounts;
use crate::services::smtp::SmtpTransport;
use crate::settings::OPENID;
use crate::social::InstituteDriver;

laravel::db::migrations!(fn migrations = "database/migrations");

pub fn configure() -> ApplicationBuilder {
    Application::configure()
        .with_migrations(migrations())
        .with_schema(laravel::db::schema!("database/schema"))
        .with_auth(|auth, _| {
            auth.session::<Accounts>();
            // Lets secret scanners recognise a token that someone published by accident.
            auth.tokens().prefix("geotrove_");
        })
        .with_services(|app| {
            app.social().extend(OPENID, |_| InstituteDriver);
            app.social().extend(Provider::MICROSOFT, |_| InstituteDriver);
            app.mail().extend(MAILER, async |_app, _mailer| Ok(SmtpTransport));
        })
        .with_routing(|routing, _| {
            routing
                .web(routes::web::routes)
                .api(routes::api::routes)
                .routes(routes::mcp::routes)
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
