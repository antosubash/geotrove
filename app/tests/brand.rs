//! The logo that browsers, phones, chats and mail programs show for the app.

mod support;

use app::mail::InvitationEmail;
use app::settings;
use laravel::auth::{ResetPasswordEmail, VerificationEmail};
use laravel::feature;
use laravel::mail;
use laravel::testing::prelude::*;
use support::{dataset_of, user};

#[laravel::test]
async fn every_page_names_icons_that_exist(app: Application) {
    let page = app.get("/login").await;
    page.assert_ok();

    for (icon, content_type) in [
        ("/favicon.svg", "image/svg+xml"),
        ("/favicon.ico", "image/x-icon"),
        ("/apple-touch-icon.png", "image/png"),
    ] {
        page.assert_see_html(&format!("href=\"{icon}\""));
        app.get(icon)
            .await
            .assert_ok()
            .assert_header("content-type", content_type);
    }
}

#[laravel::test]
async fn a_shared_link_shows_the_same_picture_for_every_page(app: Application) -> laravel::Result<()> {
    let hidden = format!("/datasets/{}", dataset_of(&user().await?).await?.id);
    let missing = format!("/datasets/{}", laravel::str::uuid7());
    let picture = format!("{}/link-preview.png", laravel::config().app.url);

    // The last one names another host, which must not get into the address of the picture.
    for page in ["/login", &hidden, &missing, "http://other.example/login"] {
        app.get(page)
            .await
            .assert_head()
            .meta("og:image", &picture)
            .meta("twitter:card", "summary_large_image")
            .has("og:description")
            // It would name the path, and a hidden page must look like a missing one.
            .missing("og:url")
            .missing("canonical");
    }
    assert_eq!(head(&app, &hidden).await, head(&app, &missing).await);
    app.get("/link-preview.png")
        .await
        .assert_ok()
        .assert_header("content-type", "image/png");

    Ok(())
}

#[laravel::test]
async fn the_head_of_a_page_holds_no_secret_of_its_link(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let link = invitation(&app, &mail).await?;
    let secret = link.split_once("token=").expect("a token").1;

    let page = head(&app, &link).await;
    assert!(page.contains("og:image"), "{page}");
    assert!(!page.contains(secret), "{page}");

    Ok(())
}

#[laravel::test]
async fn emails_show_the_mark_and_the_name(app: Application) -> laravel::Result<()> {
    feature::activate(settings::open_registration).await?;
    let mail = mail::fake();
    invitation(&app, &mail).await?;
    app.post("/register")
        .form([
            ("name", "Ada Lovelace"),
            ("email", "ada@example.org"),
            ("password", "correct-horse-battery"),
            ("password_confirmation", "correct-horse-battery"),
        ])
        .await
        .assert_redirect();
    let person = user().await?;
    app.post("/forgot-password")
        .form([("email", person.email.as_str())])
        .await
        .assert_redirect();

    let name = laravel::config().app.name.clone();
    let mark = format!("src=\"{}/mail-mark.png\"", laravel::config().app.url);
    let check = |html: Option<&str>, text: Option<&str>| {
        let (html, text) = (html.expect("a body"), text.expect("a plain text body"));
        assert!(html.contains(&mark), "{html}");
        assert!(html.contains(&format!(">{name}</span>")), "{html}");
        assert!(text.contains(&name), "{text}");
        assert!(!text.contains("mail-mark"), "{text}");
    };
    let invitation = &mail.queued::<InvitationEmail>()[0];
    check(invitation.html(), invitation.text());
    let verification = &mail.queued::<VerificationEmail>()[0];
    check(verification.html(), verification.text());
    let reset = &mail.queued::<ResetPasswordEmail>()[0];
    check(reset.html(), reset.text());

    app.get("/mail-mark.png")
        .await
        .assert_ok()
        .assert_header("content-type", "image/png");

    Ok(())
}

/// The link in an email that invites someone to a dataset.
async fn invitation(app: &Application, mail: &mail::MailFake) -> laravel::Result<String> {
    let owner = user().await?;
    let dataset = dataset_of(&owner).await?;
    app.post(format!("/datasets/{}/invitations", dataset.id))
        .form([("email", "partner@example.org")])
        .acting_as(&owner)
        .await
        .assert_redirect()
        .assert_valid(&[]);

    Ok(mail.queued::<InvitationEmail>()[0].mailable().url.clone())
}

/// What a program reads that shows a link: only the head of the page.
async fn head(app: &Application, page: &str) -> String {
    let page = app.get(page).await.text();
    page.split_once("</head>").expect("a head").0.to_owned()
}
