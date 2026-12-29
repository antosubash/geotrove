use laravel::auth::social::Provider;
use laravel::foundation::ApplicationBuilder;
use laravel::head::{Head, Icon, ImageType, Media, OgImage, OgType, TwitterCard};
use laravel::http::middleware::TrimStrings;
use laravel::view::minijinja::Value;
use laravel::{Application, inertia, lang};

use crate::config::mail::MAILER;
use crate::config::network::Network;
use crate::http::middleware::{HandleInertiaRequests, localize, mark_robots, require_two_step};
use crate::routes;
use crate::services::accounts::Accounts;
use crate::services::institute_brand;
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
                .routes(routes::public::routes)
                .routes(routes::embed::routes)
                .health("/up");
        })
        .with_head(|head, config| {
            head.defaults(
                Head::new()
                    // What a chat or a social network shows for a link. Only a page that guests can open says more,
                    // so that it does not tell whether a hidden dataset exists. No canonical address: the paths
                    // are private.
                    .description("Keep, control and show public and private map data in one place.")
                    .og_type(OgType::Website)
                    .og_site_name(&config.app.name)
                    // From `APP_URL`, not from the host that a visitor names in the request.
                    .og_image(
                        OgImage::new(format!("{}/link-preview.png", config.app.url))
                            .alt("The Geotrove logo")
                            .size(1280, 640),
                    )
                    .twitter_card(TwitterCard::SummaryLargeImage)
                    // Older browsers take the .ico. One size, not all it holds, steers the others to the .svg.
                    .icon(Icon::new("/favicon.ico").sizes("48x48"))
                    .icon(Icon::new("/favicon.svg").mime(ImageType::Svg))
                    .apple_touch_icon(Icon::new("/apple-touch-icon.png").sizes("180x180"))
                    // The page grounds, slate 50 and slate 900: the same as `bg-zinc-50` and `bg-zinc-900`.
                    .theme_color("#f8fafc")
                    .theme_color_for(Media::Dark, "#0f172a"),
            );
        })
        .with_views(|views, _| {
            views.minijinja(|environment| {
                environment.add_function("institute", || Value::from_serialize(institute_brand::in_emails()));
                environment.add_function("language", || lang::locale().to_string());
            });
        })
        .with_errors(|errors, _| {
            // Otherwise a wrong form would store the secret of an invitation or a new password in the session.
            errors.dont_flash(["token"]);
            // A question to the catalog is not kept anywhere.
            errors.dont_flash(["question"]);
        })
        .with_middleware(|middleware, config| {
            middleware.trust_proxies(&config.section::<Network>().trusted_proxies);
            // Not `X-Forwarded-Host`: many web servers pass it on from the visitor, who could then
            // choose the host in the links of our emails.
            middleware.trust_forwarded_headers(["X-Forwarded-For", "X-Forwarded-Proto"]);
            middleware.append(mark_robots);
            // A style names layers, columns and values of a file, which match only with their spaces.
            middleware.replace(TrimStrings::except([
                "longitude_column",
                "latitude_column",
                "layers.*.layer",
                "layers.*.by",
                "layers.*.label",
                "layers.*.popup.*",
                "layers.*.stops.*.value",
            ]));
            middleware.web(|web| {
                // Before anything that writes a message for the reader.
                web.append(localize);
                web.append(inertia::middleware(HandleInertiaRequests));
                // For every page, so that a new one is never forgotten. The few that it leaves out say so themselves.
                web.append(require_two_step);
            });
        })
}

pub fn create() -> Application {
    configure().create()
}
