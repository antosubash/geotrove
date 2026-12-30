mod support;

use app::http::handlers::datasets;
use app::mail::InvitationEmail;
use app::models::{Dataset, Grant, GrantRole, Invitation, User};
use app::settings;
use laravel::auth::social::Provider;
use laravel::mail::{self, MailFake};
use laravel::model::{create, update};
use laravel::testing::TestRequest;
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use laravel::{db, feature};
use support::{comparable, dataset_of, grant, in_days, people, user};

const PARTNER: &str = "partner@example.org";
const PASSWORD: &str = "correct-horse-battery";

fn invite(app: &Application, owner: &User, dataset: &Dataset, email: &str) -> TestRequest {
    app.post(format!("/datasets/{}/invitations", dataset.id))
        .form([("email", email)])
        .acting_as(owner)
}

/// The address in the newest email.
fn newest_link(mail: &MailFake) -> String {
    mail.queued::<InvitationEmail>()
        .last()
        .expect("an invitation")
        .mailable()
        .url
        .clone()
}

fn token(link: &str) -> &str {
    link.split_once("token=").expect("a token").1
}

/// What someone without an account sends.
fn join(app: &Application, link: &str) -> TestRequest {
    app.post("/invitations").from(link).form([
        ("token", token(link)),
        ("name", "Pat Partner"),
        ("password", PASSWORD),
        ("password_confirmation", PASSWORD),
    ])
}

/// What someone sends who has an account: a password, or none if they are signed in.
fn accept(app: &Application, link: &str, password: &str) -> TestRequest {
    app.post("/invitations")
        .from(link)
        .form([("token", token(link)), ("password", password)])
}

async fn account(email: &str) -> laravel::Result<Option<User>> {
    User::query().filter(User::email.eq(email)).first().await
}

/// An owner, their dataset and the link of an open invitation to it.
async fn invited(app: &Application, mail: &MailFake, email: &str) -> laravel::Result<(User, Dataset, String)> {
    let owner = user().await?;
    let dataset = dataset_of(&owner).await?;
    invite(app, &owner, &dataset, email)
        .await
        .assert_redirect()
        .assert_valid(&[]);

    Ok((owner, dataset, newest_link(mail)))
}

#[laravel::test]
async fn an_invited_person_makes_an_account_and_sees_the_dataset_until_access_ends(
    app: Application,
) -> laravel::Result<()> {
    let mail = mail::fake();
    let owner = user().await?;
    let dataset = dataset_of(&owner).await?;
    let url = format!("/datasets/{}", dataset.id);
    let until: Timestamp = in_days(20).unwrap();

    app.post(format!("{url}/invitations"))
        .form([("email", "Partner@Example.org"), ("expires_at", &until.to_string())])
        .acting_as(&owner)
        .await
        .assert_redirect()
        .assert_valid(&[]);
    mail.assert_queued_to::<InvitationEmail>(PARTNER);
    let link = newest_link(&mail);

    app.get(&link)
        .await
        .assert_ok()
        .assert_inertia()
        .component("invitations/show")
        .equals("email", PARTNER)
        .equals("inviter.name", owner.name.as_str())
        .equals("inviter.email", owner.email.as_str())
        .equals("step", "join");

    join(&app, &link).await.assert_redirect_to(&url).assert_authenticated();

    let partner = account(PARTNER).await?.expect("an account");
    assert_eq!(partner.name, "Pat Partner");
    assert!(partner.email_verified_at.is_some());
    app.get(&url).acting_as(&partner).await.assert_ok();
    app.travel(20.days());
    app.get(&url).acting_as(&partner).await.assert_not_found();

    Ok(())
}

#[laravel::test]
async fn neither_the_page_nor_the_email_names_the_dataset(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let (owner, dataset, link) = invited(&app, &mail, PARTNER).await?;

    let page = app.get(&link).await.text();
    let queued = mail.queued::<InvitationEmail>();
    let email = format!(
        "{} {} {}",
        queued[0].subject(),
        queued[0].html().unwrap_or_default(),
        queued[0].text().unwrap_or_default()
    );

    for text in [&page, &email] {
        assert!(!text.contains(&dataset.title));
        assert!(!text.contains(&dataset.id.to_string()));
        assert!(text.contains(&owner.email));
    }

    Ok(())
}

#[laravel::test]
async fn an_old_a_used_a_withdrawn_and_an_unknown_link_answer_the_same(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let (_, _, used) = invited(&app, &mail, "used@example.org").await?;
    join(&app, &used).await.assert_redirect();
    let (owner, dataset, withdrawn) = invited(&app, &mail, "withdrawn@example.org").await?;
    let invitation = Invitation::query()
        .filter(Invitation::email.eq("withdrawn@example.org"))
        .first_or_fail()
        .await?;
    app.delete(format!("/datasets/{}/invitations/{}", dataset.id, invitation.id))
        .acting_as(&owner)
        .await
        .assert_redirect();
    let (_, _, old) = invited(&app, &mail, "old@example.org").await?;
    app.travel(13.days());
    app.get(&old).await.assert_ok();
    app.travel(1.days());

    let mut answers = Vec::new();
    for link in [
        used.as_str(),
        &withdrawn,
        &old,
        "http://localhost/invitations?token=unknown",
        "http://localhost/invitations?token=%00",
        "http://localhost/invitations?token=",
    ] {
        let shown = app.get(link).await;
        let accepted = join(&app, link).await;
        assert_eq!(shown.status(), 404, "{link}");
        assert_eq!(accepted.status(), 404, "{link}");
        // The page repeats the address that was asked for.
        answers.push((comparable(&shown, token(link)), comparable(&accepted, token(link))));
    }
    // Encoded NUL is repeated in another spelling, and an empty token cannot be replaced by a word.
    let first = &answers[0];
    assert!(answers[..4].iter().all(|answer| answer == first), "{answers:#?}");
    app.get("/invitations").await.assert_not_found();
    app.post("/invitations").await.assert_not_found();

    assert!(account("withdrawn@example.org").await?.is_none());
    assert!(account("old@example.org").await?.is_none());

    Ok(())
}

#[laravel::test]
async fn inviting_again_replaces_the_first_link(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let (owner, dataset, first) = invited(&app, &mail, PARTNER).await?;
    app.travel(10.days());
    invite(&app, &owner, &dataset, PARTNER).await.assert_redirect();
    let second = newest_link(&mail);

    app.get(&first).await.assert_not_found();
    app.travel(10.days());
    app.get(&second).await.assert_ok();
    assert_eq!(Invitation::query().count().await?, 1);

    // Also once it was used and the access removed.
    join(&app, &second).await.assert_redirect();
    Grant::query().delete().await?;
    invite(&app, &owner, &dataset, PARTNER).await.assert_redirect();
    app.get(newest_link(&mail)).await.assert_ok();

    Ok(())
}

#[laravel::test]
async fn an_existing_account_accepts_only_as_itself(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let person = user().await?;
    let other = user().await?;
    let (owner, dataset, link) = invited(&app, &mail, &person.email).await?;
    let url = format!("/datasets/{}", dataset.id);

    // Someone else who got hold of the link, also with the right to sign in as themselves.
    app.get(&link)
        .acting_as(&other)
        .await
        .assert_inertia()
        .equals("step", "other");
    for request in [accept(&app, &link, "password"), join(&app, &link)] {
        request.acting_as(&other).await.assert_invalid(&["email"]);
    }
    accept(&app, &link, "wrong")
        .await
        .assert_invalid(&["email"])
        .assert_guest();
    // The link alone gives no new password to an account whose address is confirmed.
    join(&app, &link).await.assert_invalid(&["email"]).assert_guest();
    assert_eq!(Grant::query().count().await?, 0);
    assert_eq!(User::find_or_fail(person.id).await?.name, person.name);

    // With the password.
    app.get(&link).await.assert_inertia().equals("step", "log_in");
    accept(&app, &link, "password")
        .await
        .assert_redirect_to(&url)
        .assert_authenticated_as(&person);
    app.get(&url).acting_as(&person).await.assert_ok();
    app.get(&url).acting_as(&other).await.assert_not_found();

    // Already signed in.
    invite(&app, &owner, &dataset, &person.email).await.assert_redirect();
    let link = newest_link(&mail);
    app.get(&link)
        .acting_as(&person)
        .await
        .assert_inertia()
        .equals("step", "accept");
    accept(&app, &link, "")
        .acting_as(&person)
        .await
        .assert_redirect_to(&url);

    Ok(())
}

/// The institute account behind it may be someone else's, because the institute did not confirm the address.
#[laravel::test]
async fn an_unverified_account_loses_its_link_to_an_institute_account(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let user = create!(User::factory().unverified() {
        email: PARTNER,
        provider: Provider::new("openid"),
        provider_id: "mallory-1",
        staff_until: in_days(30).unwrap(),
    })
    .await?;

    let (_, _, link) = invited(&app, &mail, PARTNER).await?;
    join(&app, &link).await.assert_authenticated_as(&user);

    let after = account(PARTNER).await?.expect("an account");
    assert_eq!(
        (after.provider, after.provider_id, after.staff_until),
        (None, None, None)
    );

    Ok(())
}

/// Anyone could have registered the address, so nothing of that account may survive.
#[laravel::test]
async fn an_unverified_account_is_taken_from_whoever_registered_it(app: Application) -> laravel::Result<()> {
    feature::activate(settings::open_registration).await?;
    let mail = mail::fake();
    app.post("/register")
        .form([
            ("name", "Mallory"),
            ("email", PARTNER),
            ("password", "chosen-by-mallory"),
            ("password_confirmation", "chosen-by-mallory"),
        ])
        .await
        .assert_authenticated();
    let squatter = app
        .post("/login")
        .form([
            ("email", PARTNER),
            ("password", "chosen-by-mallory"),
            ("remember", "true"),
        ])
        .await;
    let cookies: Vec<_> = squatter
        .headers()
        .get_all("set-cookie")
        .iter()
        .filter_map(|cookie| cookie.to_str().ok()?.split(';').next())
        .collect();
    let as_squatter = |url: &str| app.get(url).header("cookie", cookies.join("; "));
    as_squatter("/verify-email").await.assert_ok();
    let before = account(PARTNER).await?.expect("an account");

    let (_, dataset, link) = invited(&app, &mail, PARTNER).await?;
    app.get(&link).await.assert_inertia().equals("step", "join");
    // Its old password does not accept the invitation.
    accept(&app, &link, "chosen-by-mallory")
        .await
        .assert_invalid(&["name", "password"])
        .assert_guest();
    let url = format!("/datasets/{}", dataset.id);
    join(&app, &link).await.assert_redirect_to(&url);

    let after = account(PARTNER).await?.expect("an account");
    assert_eq!((after.id, after.name.as_str()), (before.id, "Pat Partner"));
    assert!(after.email_verified_at.is_some());
    as_squatter("/verify-email").await.assert_redirect_to("/login");
    as_squatter(&url).await.assert_not_found();
    for (password, works) in [("chosen-by-mallory", false), (PASSWORD, true)] {
        let login = app
            .post("/login")
            .form([("email", PARTNER), ("password", password)])
            .await;
        if works {
            login.assert_authenticated_as(&after);
        } else {
            login.assert_invalid(&["email"]).assert_guest();
        }
    }

    Ok(())
}

#[laravel::test]
async fn an_unverified_account_that_is_signed_in_still_needs_a_new_password(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let unverified = User::factory().unverified().create().await?;
    let (_, _, link) = invited(&app, &mail, &unverified.email).await?;

    app.get(&link)
        .acting_as(&unverified)
        .await
        .assert_inertia()
        .equals("step", "join");
    accept(&app, &link, "")
        .acting_as(&unverified)
        .await
        .assert_invalid(&["name", "password"]);
    assert!(User::find_or_fail(unverified.id).await?.email_verified_at.is_none());
    assert_eq!(Grant::query().count().await?, 0);

    Ok(())
}

#[laravel::test]
async fn an_invitation_gives_no_access_that_the_inviter_no_longer_has_to_give(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let (_, mut moved, to_moved) = invited(&app, &mail, "moved@example.org").await?;
    update!(moved {
        owner_id: user().await?.id
    })
    .await?;
    let (_, deleted, to_deleted) = invited(&app, &mail, "deleted@example.org").await?;
    Dataset::query().filter(Dataset::id.eq(deleted.id)).delete().await?;

    for link in [to_moved, to_deleted] {
        join(&app, &link)
            .await
            .assert_redirect_to("/datasets")
            .assert_authenticated();
    }
    assert!(account("moved@example.org").await?.is_some());
    assert!(account("deleted@example.org").await?.is_some());
    assert_eq!(Grant::query().count().await?, 0);

    Ok(())
}

#[laravel::test]
async fn owners_who_took_the_invited_address_get_no_grant_on_their_own_dataset(
    app: Application,
) -> laravel::Result<()> {
    let mail = mail::fake();
    let (mut owner, dataset, link) = invited(&app, &mail, PARTNER).await?;
    update!(owner { email: PARTNER }).await?;

    accept(&app, &link, "")
        .acting_as(&owner)
        .await
        .assert_redirect_to_route(datasets::show, dataset.id);

    assert!(!Grant::query().filter(Grant::dataset_id.eq(dataset.id)).exists().await?);

    Ok(())
}

#[laravel::test]
async fn accepting_twice_makes_one_account_and_one_grant(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let (_, _, link) = invited(&app, &mail, PARTNER).await?;

    join(&app, &link).await.assert_redirect();
    let first = account(PARTNER).await?.expect("an account");
    join(&app, &link).await.assert_not_found();

    assert_eq!(User::query().filter(User::email.eq(PARTNER)).count().await?, 1);
    assert_eq!(account(PARTNER).await?.unwrap().updated_at, first.updated_at);
    assert_eq!(Grant::query().count().await?, 1);

    Ok(())
}

#[laravel::test]
async fn a_wrong_form_keeps_the_invitation_open(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let (_, _, link) = invited(&app, &mail, PARTNER).await?;

    app.post("/invitations")
        .from(&link)
        .form([
            ("token", token(&link)),
            ("name", ""),
            ("password", "short"),
            ("password_confirmation", "other"),
        ])
        .await
        .assert_redirect_to(&link)
        .assert_invalid(&["name", "password"])
        // The session is stored, and the database must not hold a link that works.
        .assert_session_missing_input("token")
        .assert_guest();
    assert!(account(PARTNER).await?.is_none());
    join(&app, &link).await.assert_authenticated();

    Ok(())
}

#[laravel::test]
async fn the_database_holds_only_a_hash_of_the_link(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let (_, _, link) = invited(&app, &mail, PARTNER).await?;
    let stored = Invitation::query().first_or_fail().await?;

    assert!(token(&link).len() >= 43);
    assert_eq!(stored.token_hash.len(), 64);
    assert_ne!(stored.token_hash, token(&link));
    let hash = format!("http://localhost/invitations?token={}", stored.token_hash);
    app.get(hash).await.assert_not_found();

    Ok(())
}

fn stored_sessions() -> Application {
    app::testing::configure()
        .with_env("SESSION_DRIVER", "database")
        .create()
}

/// The framework stores the last address each visitor opened, which includes the secret.
#[laravel::test(app = stored_sessions)]
async fn opening_the_link_leaves_no_readable_copy_in_the_database(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let (_, _, link) = invited(&app, &mail, PARTNER).await?;
    app.get(&link).await.assert_ok();

    let sessions: Vec<String> = db::table("sessions").pluck("payload").await?;
    assert!(!sessions.is_empty());
    for payload in sessions {
        assert!(!payload.contains(token(&link)), "{payload}");
        // Not merely in another spelling: a readable session names what it holds.
        assert!(!payload.contains("_previous"), "{payload}");
    }

    Ok(())
}

#[laravel::test]
async fn only_the_owner_invites_and_withdraws(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let people = people().await?;
    let url = format!("/datasets/{}/invitations", people.dataset.id);
    invite(&app, &people.owner, &people.dataset, PARTNER)
        .await
        .assert_redirect();
    let invitation = Invitation::query().first_or_fail().await?;

    let mut refused: Vec<_> = people
        .refused
        .iter()
        .map(|(who, person)| (*who, person.as_ref()))
        .collect();
    refused.push(("colleague", Some(&people.colleague)));
    for (who, person) in refused {
        // A wrong form must not answer differently either.
        for request in [
            app.post(&url).form([("email", "someone@example.org")]),
            app.post(&url).form([("email", "not an address")]),
            app.delete(format!("{url}/{}", invitation.id)),
        ] {
            let response = match person {
                Some(person) => request.acting_as(person).await,
                None => request.await,
            };
            assert_eq!(response.status(), 404, "{who}");
        }
    }
    mail.assert_queued_times::<InvitationEmail>(1);

    // An invitation is only found through its own dataset.
    let stranger = user().await?;
    let own = dataset_of(&stranger).await?;
    for id in [
        invitation.id.to_string(),
        laravel::str::uuid7().to_string(),
        "not-an-id".into(),
    ] {
        app.delete(format!("/datasets/{}/invitations/{id}", own.id))
            .acting_as(&stranger)
            .await
            .assert_not_found();
    }
    assert_eq!(Invitation::query().count().await?, 1);

    app.delete(format!("{url}/{}", invitation.id))
        .acting_as(&people.owner)
        .await
        .assert_redirect();
    assert_eq!(Invitation::query().count().await?, 0);

    Ok(())
}

#[laravel::test]
async fn only_the_owner_sees_open_invitations(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let (owner, dataset, link) = invited(&app, &mail, PARTNER).await?;
    let colleague = user().await?;
    grant(&dataset, &colleague, None).await?;
    let url = format!("/datasets/{}", dataset.id);

    app.get(&url)
        .acting_as(&owner)
        .await
        .assert_inertia()
        .has_count("owner.invitations", 1)
        .equals("owner.invitations.0.email", PARTNER)
        .missing("owner.invitations.0.token_hash");
    let page = app.get(&url).acting_as(&colleague).await;
    page.assert_inertia().equals("owner", None::<()>);
    assert!(!page.text().contains(PARTNER));

    join(&app, &link).await.assert_redirect();
    app.get(&url)
        .acting_as(&owner)
        .await
        .assert_inertia()
        .has_count("owner.invitations", 0)
        .has_count("owner.grants", 2);

    Ok(())
}

#[laravel::test]
async fn the_owner_is_offered_to_invite_an_address_without_a_confirmed_account(
    app: Application,
) -> laravel::Result<()> {
    let owner = user().await?;
    let dataset = dataset_of(&owner).await?;
    let unverified = User::factory().unverified().create().await?;

    for email in [unverified.email.as_str(), PARTNER] {
        app.post(format!("/datasets/{}/grants", dataset.id))
            .form([("email", email)])
            .acting_as(&owner)
            .await
            .assert_invalid(&["email", "invite"]);
    }

    Ok(())
}

/// Otherwise the answer would tell who has started to register, or already has an account.
#[laravel::test]
async fn inviting_answers_the_same_whoever_has_an_account(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let owner = user().await?;
    let dataset = dataset_of(&owner).await?;
    let unverified = User::factory().unverified().create().await?;
    let verified = user().await?;

    let mut answers = Vec::new();
    for email in [PARTNER, &unverified.email, &verified.email] {
        let answer = invite(&app, &owner, &dataset, email).await;
        answer
            .assert_valid(&[])
            .assert_session_has("status", format!("We've sent an invitation to {email}."));
        answers.push(comparable(&answer, email));
    }
    assert!(answers.iter().all(|answer| *answer == answers[0]));
    mail.assert_queued_times::<InvitationEmail>(3);

    Ok(())
}

#[laravel::test]
async fn an_invitation_needs_an_address_of_someone_else_and_a_date_ahead(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let owner = user().await?;
    let dataset = dataset_of(&owner).await?;

    for email in [
        "",
        "not an address",
        "a\0b@example.org",
        owner.email.to_uppercase().as_str(),
    ] {
        invite(&app, &owner, &dataset, email).await.assert_invalid(&["email"]);
    }
    app.post(format!("/datasets/{}/invitations", dataset.id))
        .form([("email", PARTNER), ("expires_at", &in_days(-1).unwrap().to_string())])
        .acting_as(&owner)
        .await
        .assert_invalid(&["expires_at"]);
    mail.assert_nothing_sent();

    Ok(())
}

#[laravel::test]
async fn twenty_invitations_a_minute_are_the_limit(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let owner = user().await?;
    let dataset = dataset_of(&owner).await?;
    // An invitation would come back after 3 seconds, which a slow machine takes.
    app.freeze_time();

    for number in 0..20 {
        invite(&app, &owner, &dataset, &format!("p{number}@example.org"))
            .await
            .assert_redirect();
    }
    let response = invite(&app, &owner, &dataset, PARTNER).await;
    assert_eq!(response.status(), 429);
    mail.assert_queued_times::<InvitationEmail>(20);

    Ok(())
}

/// Removing someone must not leave them a link that lets them back in, nor may an old link change a
/// newer end date.
#[laravel::test]
async fn sharing_and_removing_access_close_an_open_invitation(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let (owner, dataset, first) = invited(&app, &mail, PARTNER).await?;
    let (_, _, elsewhere) = invited(&app, &mail, PARTNER).await?;
    let partner = create!(User::factory() { email: PARTNER }).await?;
    let grants = format!("/datasets/{}/grants", dataset.id);

    app.post(&grants)
        .form([("email", PARTNER)])
        .acting_as(&owner)
        .await
        .assert_redirect()
        .assert_valid(&[]);
    app.get(&first).await.assert_not_found();

    invite(&app, &owner, &dataset, PARTNER).await.assert_redirect();
    let second = newest_link(&mail);
    let granted = Grant::query()
        .filter(Grant::user_id.eq(partner.id))
        .first_or_fail()
        .await?;
    app.delete(format!("{grants}/{}", granted.id))
        .acting_as(&owner)
        .await
        .assert_redirect();
    app.get(&second).await.assert_not_found();

    // The invitation to someone else's dataset is not theirs to close.
    app.get(&elsewhere).await.assert_ok();

    Ok(())
}

#[laravel::test]
async fn anyone_may_register_once_it_is_open(app: Application) -> laravel::Result<()> {
    feature::activate(settings::open_registration).await?;
    app.get("/register").await.assert_ok();
    app.get("/login")
        .await
        .assert_inertia()
        .equals("registration_open", true);

    Ok(())
}

#[laravel::test]
async fn only_invited_people_may_register_by_default(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    app.get("/register").await.assert_not_found();
    app.post("/register")
        .form([
            ("name", "Ada Lovelace"),
            ("email", "ada@example.org"),
            ("password", PASSWORD),
            ("password_confirmation", PASSWORD),
        ])
        .await
        .assert_not_found();
    assert!(account("ada@example.org").await?.is_none());
    app.get("/login")
        .await
        .assert_inertia()
        .equals("registration_open", false);

    let (_, dataset, link) = invited(&app, &mail, PARTNER).await?;
    join(&app, &link)
        .await
        .assert_redirect_to(format!("/datasets/{}", dataset.id));

    Ok(())
}

#[laravel::test]
async fn the_first_person_is_invited_on_the_server(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    app.command("accounts:invite First@Example.org")
        .await
        .assert_successful();
    let first = newest_link(&mail);
    app.command("accounts:invite first@example.org")
        .await
        .assert_successful();
    let second = newest_link(&mail);
    mail.assert_queued_to::<InvitationEmail>("first@example.org");

    app.get(&first).await.assert_not_found();
    app.get(&second)
        .await
        .assert_inertia()
        .equals("inviter", None::<String>);
    join(&app, &second)
        .await
        .assert_redirect_to("/datasets")
        .assert_authenticated();
    assert!(account("first@example.org").await?.unwrap().email_verified_at.is_some());

    app.command("accounts:invite nonsense").await.assert_failed();
    app.command("accounts:invite first@example.org").await.assert_failed();
    mail.assert_queued_times::<InvitationEmail>(2);

    Ok(())
}

#[laravel::test]
async fn an_invitation_does_not_open_a_disabled_account(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let disabled = create!(User::factory().unverified() { disabled_at: laravel::now() }).await?;
    let (_, _, link) = invited(&app, &mail, &disabled.email).await?;

    join(&app, &link).await.assert_invalid(&["email"]).assert_guest();

    let after = User::find_or_fail(disabled.id).await?;
    assert_eq!((after.name, after.email_verified_at), (disabled.name, None));
    assert!(after.last_login_at.is_none());
    assert_eq!(Grant::query().count().await?, 0);
    // The invitation still works once the account is enabled.
    app.get(&link).await.assert_ok();

    Ok(())
}

#[laravel::test]
async fn an_invited_person_gets_the_role_of_the_newest_invitation(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let owner = user().await?;
    let dataset = dataset_of(&owner).await?;
    for (role, email, expected) in [
        ("editor", PARTNER, GrantRole::Editor),
        ("viewer", "other@example.org", GrantRole::Viewer),
    ] {
        for role in ["viewer", "editor", role] {
            app.post(format!("/datasets/{}/invitations", dataset.id))
                .form([("email", email), ("role", role)])
                .acting_as(&owner)
                .await
                .assert_valid(&[]);
        }
        join(&app, &newest_link(&mail)).await.assert_redirect();
        let person = account(email).await?.expect("an account");
        let given = Grant::query()
            .filter(Grant::user_id.eq(person.id))
            .first_or_fail()
            .await?;
        assert_eq!(given.role, expected, "{email}");
    }

    Ok(())
}
