//! The language of the pages: what a person chose, or else what the institute set.

mod support;

use app::models::User;
use app::services::language::{self, Language};
use app::settings;
use laravel::auth::ResetPasswordEmail;
use laravel::feature;
use laravel::mail;
use laravel::model::create;
use laravel::testing::prelude::*;
use support::user;

async fn row(person: &User) -> laravel::Result<User> {
    User::find_or_fail(person.id).await
}

#[laravel::test]
async fn pages_are_in_english_until_someone_chooses(app: Application) -> laravel::Result<()> {
    app.get("/catalog")
        .header("Accept-Language", "de")
        .await
        .assert_see(r#"<html lang="en">"#);
    Ok(())
}

#[laravel::test]
async fn the_institute_sets_the_language(app: Application) -> laravel::Result<()> {
    feature::activate_with(settings::default_language, Language::De).await?;

    app.get("/catalog").await.assert_see(r#"<html lang="de">"#);
    Ok(())
}

#[laravel::test]
async fn a_guest_keeps_their_choice_in_the_browser(app: Application) -> laravel::Result<()> {
    let chosen = app.put("/language").form([("language", "de")]).await;
    chosen.assert_redirect();

    app.get("/catalog")
        .with_cookies_from(&chosen)
        .await
        .assert_see(r#"<html lang="de">"#);
    Ok(())
}

#[laravel::test]
async fn an_account_keeps_the_choice_in_every_browser(app: Application) -> laravel::Result<()> {
    let ada = user().await?;

    app.put("/language")
        .form([("language", "de")])
        .acting_as(&ada)
        .await
        .assert_redirect();

    let ada = row(&ada).await?;
    assert_eq!(ada.locale.as_deref(), Some("de"));
    app.get("/catalog")
        .acting_as(&ada)
        .await
        .assert_see(r#"<html lang="de">"#);
    Ok(())
}

#[laravel::test]
async fn a_language_that_does_not_exist_is_refused(app: Application) -> laravel::Result<()> {
    let ada = user().await?;

    app.put("/language")
        .form([("language", "xx")])
        .acting_as(&ada)
        .await
        .assert_invalid(&["language"]);

    assert_eq!(row(&ada).await?.locale, None);
    let setting = feature::find("default_language").unwrap();
    assert!(settings::store(&setting, "xx").await.is_err());
    settings::store(&setting, "de").await?;
    app.get("/catalog").await.assert_see(r#"<html lang="de">"#);
    Ok(())
}

#[laravel::test]
async fn a_choice_made_before_signing_in_stays_with_the_account(app: Application) -> laravel::Result<()> {
    let ada = user().await?;
    let chosen = app.put("/language").form([("language", "de")]).await;

    app.get("/catalog")
        .with_cookies_from(&chosen)
        .acting_as(&ada)
        .await
        .assert_see(r#"<html lang="de">"#);

    assert_eq!(row(&ada).await?.locale.as_deref(), Some("de"));
    Ok(())
}

#[laravel::test]
async fn an_email_is_in_the_language_of_its_reader(app: Application) -> laravel::Result<()> {
    let ada = create!(User::factory() { locale: Some("de".to_owned()) }).await?;
    let bob = user().await?;
    let mail = mail::fake();

    // Asked for in a browser that shows English, as anyone can who knows the address.
    app.post("/forgot-password")
        .form([("email", ada.email.as_str())])
        .await
        .assert_redirect();

    let emails = mail.queued::<ResetPasswordEmail>();
    assert_eq!(emails[0].subject(), "Setzen Sie Ihr Passwort zurück");
    assert_eq!(language::of_reader(Some(&bob)).await?, "en");
    feature::activate_with(settings::default_language, Language::De).await?;
    assert_eq!(language::of_reader(Some(&bob)).await?, "de");
    assert_eq!(language::of_reader(None).await?, "de");
    Ok(())
}
