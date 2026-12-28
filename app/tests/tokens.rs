//! Access tokens, and what is left of a person's rights when an AI assistant or a script asks.
mod support;

use app::models::{Dataset, DatasetVersion, User};
use app::policies::{DatasetPolicy, Through, Visitor};
use app::services::tokens::{self, Holder};
use laravel::auth::{Authorizable, PersonalAccessToken};
use laravel::db;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use support::assistants::{arrange_for_assistants, assistant_levels, token};
use support::levels::{OPENED, Right, hold_all_back};
use support::{dataset_of, people, user, version_of};

async fn rights_of(visitor: &Visitor, dataset: &Dataset) -> laravel::Result<Right> {
    let mut right = Right::None;
    for (next, condition, allowed) in [
        (
            Right::See,
            Dataset::visible_to(visitor),
            visitor.can(DatasetPolicy::view, dataset).await?,
        ),
        (
            Right::Propose,
            Dataset::proposed_by(visitor),
            Dataset::proposable_or_404(visitor, dataset.id).await.is_ok(),
        ),
        (
            Right::Upload,
            Dataset::filled_by(visitor),
            Dataset::filled_or_404(visitor, dataset.id).await.is_ok(),
        ),
        (
            Right::Edit,
            Dataset::edited_by(visitor),
            visitor.can(DatasetPolicy::edit, dataset).await?,
        ),
        (
            Right::Manage,
            Dataset::managed_by(visitor),
            visitor.can(DatasetPolicy::manage, dataset).await?,
        ),
    ] {
        let listed = Dataset::query().filter(condition).get().await?;
        assert!(listed.iter().all(|found| found.id == dataset.id), "{next:?}");
        assert_eq!(listed.len() == 1, allowed, "{next:?}: the list and the policy");
        if allowed {
            right = next;
        }
    }

    Ok(right)
}

#[laravel::test]
async fn an_assistant_gets_what_the_owner_allows(app: Application) -> laravel::Result<()> {
    let _app = app;
    for (situation, rights) in assistant_levels() {
        let people = people().await?;
        arrange_for_assistants(&situation, &people).await?;
        let version = version_of(&people.dataset).await?;
        assert_eq!(
            rights.len(),
            people.everyone().len() - 1,
            "{situation}: list everyone but the guest"
        );

        for (who, person) in people.everyone() {
            let Some(person) = person else { continue };
            let case = format!("{who} ({situation})");
            let assistant = Visitor::with_token(person.clone(), token(person, Holder::Assistant).await?.token());
            assert_eq!(rights_of(&assistant, &people.dataset).await?, rights[who], "{case}");

            let sees = rights[who] >= Right::See;
            let versions = DatasetVersion::query()
                .filter(DatasetVersion::visible_to(&assistant))
                .get()
                .await?;
            assert_eq!(versions.len() == 1, sees, "versions: {case}");
            assert_eq!(
                DatasetVersion::still_served(&assistant, version.id).await.is_ok(),
                sees,
                "during a download: {case}"
            );

            // A script may do all that the person may, except what an administrator opened for an hour.
            let script = Visitor::with_token(person.clone(), token(person, Holder::Script).await?.token());
            let browser = Visitor::in_browser(Some(person.clone()));
            let has_opened = who == "administrator" && situation.ends_with(OPENED);
            assert_eq!(
                rights_of(&script, &people.dataset).await?,
                if has_opened {
                    Right::None
                } else {
                    rights_of(&browser, &people.dataset).await?
                },
                "a script: {case}"
            );
        }

        hold_all_back().await?;
    }

    Ok(())
}

#[laravel::test]
async fn a_token_of_unknown_kind_is_an_assistants(app: Application) -> laravel::Result<()> {
    let _app = app;
    let user = user().await?;
    for scopes in [vec!["*"], vec!["read"], vec!["*", "script"], vec!["something"]] {
        let token = PersonalAccessToken::create(&user, "Other").scopes(&scopes).await?;
        let visitor = Visitor::with_token(user.clone(), token.token());
        assert_eq!(visitor.through(), Through::Assistant(token.token().id), "{scopes:?}");
    }

    Ok(())
}

#[laravel::test]
async fn an_ended_token_stops_a_running_download(app: Application) -> laravel::Result<()> {
    let owner = user().await?;
    let version = version_of(&dataset_of(&owner).await?).await?;

    let revoked = token(&owner, Holder::Script).await?.into_token();
    let visitor = Visitor::with_token(owner.clone(), &revoked);
    DatasetVersion::still_served(&visitor, version.id).await?;
    revoked.revoke().await?;
    assert!(DatasetVersion::still_served(&visitor, version.id).await.is_err());

    let expired = tokens::issue(&owner, "Short", Holder::Script, false, 1).await?;
    let visitor = Visitor::with_token(owner, expired.token());
    DatasetVersion::still_served(&visitor, version.id).await?;
    app.travel(1.days());
    assert!(DatasetVersion::still_served(&visitor, version.id).await.is_err());

    Ok(())
}

async fn create(app: &Application, user: &User, body: serde_json::Value) -> TestResponse {
    app.post("/tokens").json(body).acting_as(user).await
}

#[laravel::test]
async fn a_person_creates_and_ends_tokens(app: Application) -> laravel::Result<()> {
    let (ada, ben) = (user().await?, user().await?);
    let response = create(
        &app,
        &ada,
        json!({ "name": "Notebook", "holder": "assistant", "may_write": false, "days": 30 }),
    )
    .await;
    response.assert_ok().assert_header("cache-control", "no-store");
    let secret = response.json()["token"].as_str().expect("the secret").to_owned();
    assert!(secret.starts_with("geotrove_"));

    let token = PersonalAccessToken::of(&ada).await?.remove(0);
    assert_eq!(Holder::of(&token), Holder::Assistant);
    assert!(token.can("read") && !token.can("write") && !token.can("share"));
    let end = token.expires_at.expect("an end date");
    assert!(end > laravel::now().plus(29.days()).into() && end <= laravel::now().plus(30.days()).into());

    // Neither the table nor any later page holds the secret.
    let stored: String = db::query!("SELECT row_to_json(t)::text FROM personal_access_tokens t")
        .scalar()
        .await?
        .expect("one token");
    let page = app.get("/tokens").acting_as(&ada).await;
    page.assert_ok().assert_see("Notebook");
    let random = &secret["geotrove_".len()..];
    assert!(!stored.contains(random) && !page.text().contains(random));

    let address = format!("/tokens/{}", token.id);
    app.delete(&address).acting_as(&ben).await.assert_not_found();
    assert_eq!(PersonalAccessToken::of(&ada).await?.len(), 1);
    app.delete(&address).acting_as(&ada).await.assert_redirect();
    assert!(PersonalAccessToken::of(&ada).await?.is_empty());

    Ok(())
}

#[laravel::test]
async fn every_token_has_a_name_a_kind_and_an_end(app: Application) -> laravel::Result<()> {
    let ada = user().await?;
    let good = json!({ "name": "Notebook", "holder": "script", "may_write": true, "days": 365 });
    for (field, value) in [
        ("name", json!("")),
        ("name", json!("a\0b")),
        ("holder", json!("person")),
        ("holder", json!(null)),
        ("may_write", json!("perhaps")),
        ("days", json!(null)),
        ("days", json!(0)),
        ("days", json!(366)),
    ] {
        let mut wrong = good.clone();
        wrong[field] = value.clone();
        let response = create(&app, &ada, wrong).await;
        assert_eq!(response.status(), 422, "{field}: {value}");
    }
    assert!(PersonalAccessToken::of(&ada).await?.is_empty());

    create(&app, &ada, good).await.assert_ok();
    let token = PersonalAccessToken::of(&ada).await?.remove(0);
    assert_eq!(Holder::of(&token), Holder::Script);
    assert!(token.can("read") && token.can("write") && token.can("share"));

    Ok(())
}

#[laravel::test]
async fn only_the_owner_opens_a_dataset_to_assistants(app: Application) -> laravel::Result<()> {
    let people = people().await?;
    let id = people.dataset.id;
    let address = format!("/datasets/{id}/assistants");
    assert!(!people.dataset.open_to_assistants);

    app.put(&address)
        .json(json!({ "open": true }))
        .acting_as(&people.colleague)
        .await
        .assert_not_found();
    assert!(!Dataset::find_or_fail(id).await?.open_to_assistants);

    app.put(&address)
        .json(json!({ "open": true }))
        .acting_as(&people.owner)
        .await
        .assert_redirect();
    assert!(Dataset::find_or_fail(id).await?.open_to_assistants);

    app.put(&address)
        .json(json!({ "open": false }))
        .acting_as(&people.owner)
        .await
        .assert_redirect();
    assert!(!Dataset::find_or_fail(id).await?.open_to_assistants);

    Ok(())
}
