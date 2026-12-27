mod support;

use app::models::{Dataset, DatasetVersion, Grant, User};
use app::policies::DatasetPolicy;
use laravel::auth::Auth;
use laravel::prelude::Params;
use laravel::str::Uuid;
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use support::{dataset_of, grant, user, version_of};

const CREATE_ACCOUNT_FIRST: &str = "Ask them to create an account and confirm their email first.";

fn in_days(days: i64) -> Option<Timestamp> {
    Some(laravel::now().plus(days.days()).into())
}

/// Everyone who may ask for a dataset, and who of them may see and manage it.
struct People {
    dataset: Dataset,
    owner: User,
    colleague: User,
    refused: Vec<(&'static str, Option<User>)>,
}

async fn people() -> laravel::Result<People> {
    let owner = user().await?;
    let dataset = dataset_of(&owner).await?;
    let (colleague, expired) = (user().await?, user().await?);
    let unverified = User::factory().unverified().create().await?;
    grant(&dataset, &colleague, None).await?;
    grant(&dataset, &expired, in_days(-1)).await?;
    grant(&dataset, &unverified, None).await?;

    // Someone else's dataset, shared with someone else, which must not turn up anywhere.
    grant(&dataset_of(&user().await?).await?, &user().await?, None).await?;

    Ok(People {
        dataset,
        owner,
        colleague,
        refused: vec![
            ("guest", None),
            ("stranger", Some(user().await?)),
            ("unverified account", Some(unverified)),
            ("colleague with an expired grant", Some(expired)),
        ],
    })
}

#[laravel::test]
async fn only_the_owner_and_colleagues_see_a_dataset(app: Application) -> laravel::Result<()> {
    let people = people().await?;
    let url = format!("/datasets/{}", people.dataset.id);

    app.get(&url).acting_as(&people.owner).await.assert_ok();
    app.get(&url).acting_as(&people.colleague).await.assert_ok();

    for (who, person) in &people.refused {
        let request = app.get(&url);
        let response = match person {
            Some(person) => request.acting_as(person).await,
            None => request.await,
        };
        assert_eq!(response.status(), 404, "{who}");
    }

    Ok(())
}

#[laravel::test]
async fn a_hidden_a_missing_and_an_impossible_dataset_answer_the_same(app: Application) -> laravel::Result<()> {
    let stranger = user().await?;
    let owner = user().await?;
    let dataset = dataset_of(&owner).await?;
    let own = dataset_of(&stranger).await?;
    let granted = grant(&dataset, &user().await?, None).await?;

    let hidden = dataset.id.to_string();
    let missing = laravel::str::uuid7().to_string();
    // Without the current version, Inertia answers 409 and asks for a fresh page.
    let version = app.get("/login").await.assert_inertia().page().version.clone();
    let kinds: [&[(&str, &str)]; 3] = [
        &[("accept", "text/html")],
        &[("accept", "application/json")],
        &[
            ("accept", "text/html"),
            ("x-inertia", "true"),
            ("x-inertia-version", version.as_str()),
        ],
    ];

    for headers in kinds {
        let mut seen = Vec::new();
        for id in [hidden.as_str(), missing.as_str(), "not-an-id"] {
            for (method, url) in [
                ("GET", format!("/datasets/{id}")),
                ("POST", format!("/datasets/{id}/grants")),
                ("DELETE", format!("/datasets/{id}/grants/{}", granted.id)),
            ] {
                for person in [None, Some(&stranger)] {
                    let mut request = match method {
                        "GET" => app.get(&url),
                        "POST" => app.post(&url),
                        _ => app.delete(&url),
                    };
                    for (name, value) in headers {
                        request = request.header(name, value);
                    }
                    if let Some(person) = person {
                        request = request.acting_as(person);
                    }
                    let response = request.await;
                    assert_eq!(response.status(), 404, "{method} {url} {headers:?}");
                    // The page repeats the address that was asked for; nothing else may differ.
                    let mut answer = vec![response.text().replace(id, "ID")];
                    for (name, value) in response.headers() {
                        // These change with every request, or with the length of the address.
                        let varies = [
                            "x-request-id",
                            "date",
                            "set-cookie",
                            "content-length",
                            "x-ratelimit-remaining",
                        ];
                        if !varies.contains(&name.as_str()) {
                            let value = String::from_utf8_lossy(value.as_bytes()).replace(id, "ID");
                            answer.push(format!("{name}: {value}"));
                        }
                    }
                    answer[1..].sort();
                    seen.push(((method, person.is_some()), answer, id));
                }
            }
        }
        for (case, answer, id) in &seen {
            let first = seen
                .iter()
                .find(|(other, ..)| other == case)
                .map(|(_, answer, _)| answer);
            assert_eq!(Some(answer), first, "{case:?} {id} {headers:?}");
        }
    }

    // A number too large for the database is no grant either.
    for grant in ["-1", "0", "9223372036854775807", "18446744073709551615"] {
        app.delete(format!("/datasets/{}/grants/{grant}", own.id))
            .acting_as(&stranger)
            .await
            .assert_not_found();
    }

    // A grant is only found through its own dataset.
    app.delete(format!("/datasets/{}/grants/{}", own.id, granted.id))
        .acting_as(&stranger)
        .await
        .assert_not_found();
    assert_eq!(Grant::query().count().await?, 1);

    Ok(())
}

#[laravel::test]
async fn a_grant_counts_until_it_expires(app: Application) -> laravel::Result<()> {
    let (dataset, colleague) = (dataset_of(&user().await?).await?, user().await?);
    grant(&dataset, &colleague, in_days(1)).await?;
    let url = format!("/datasets/{}", dataset.id);

    app.get(&url).acting_as(&colleague).await.assert_ok();
    app.travel(1.days());
    app.get(&url).acting_as(&colleague).await.assert_not_found();

    Ok(())
}

#[laravel::test]
async fn the_list_and_the_policy_agree_with_the_page(app: Application) -> laravel::Result<()> {
    let people = people().await?;

    for (person, visible, managed) in [(&people.owner, true, true), (&people.colleague, true, false)] {
        let ids = Dataset::query().filter(Dataset::visible_to(Some(person))).get().await?;
        assert_eq!(ids.len() == 1, visible);
        assert_eq!(
            DatasetPolicy::view(Some(person), &people.dataset).await?.allowed(),
            visible
        );
        assert_eq!(
            DatasetPolicy::manage(Some(person), &people.dataset).await?.allowed(),
            managed
        );
        app.get("/datasets")
            .acting_as(person)
            .await
            .assert_inertia()
            .has_count("datasets", 1)
            .equals("datasets.0.is_owner", managed);
    }
    for (who, person) in &people.refused {
        let person = person.as_ref();
        let list = match person {
            Some(person) => app.get("/datasets").acting_as(person).await,
            None => app.get("/datasets").await,
        };
        match *who {
            "guest" => _ = list.assert_redirect_to("/login"),
            "unverified account" => _ = list.assert_redirect_to("/verify-email"),
            _ => _ = list.assert_inertia().has_count("datasets", 0),
        }
        assert!(
            !Dataset::query().filter(Dataset::visible_to(person)).exists().await?,
            "{who}"
        );
        assert!(!DatasetPolicy::view(person, &people.dataset).await?.allowed(), "{who}");
        assert!(
            !DatasetPolicy::manage(person, &people.dataset).await?.allowed(),
            "{who}"
        );
    }

    Ok(())
}

/// No route holds only a version id yet, so the tests of versions bring their own.
fn app_with_version_routes() -> Application {
    app::testing::configure()
        .with_routing(|routing, _| {
            routing.web(|route| {
                route.get(
                    "/test/visible/{version}",
                    async |auth: Auth<User>, Params(id): Params<Uuid>| {
                        DatasetVersion::visible_or_404(&auth, id).await.map(|_| "ok")
                    },
                );
                route.get(
                    "/test/managed/{version}",
                    async |auth: Auth<User>, Params(id): Params<Uuid>| {
                        DatasetVersion::managed_or_404(&auth, id).await.map(|_| "ok")
                    },
                );
            });
        })
        .create()
}

#[laravel::test]
async fn a_version_follows_its_dataset() -> laravel::Result<()> {
    let app = app_with_version_routes();
    app.scope(async || a_version_follows_its_dataset_in(&app).await).await
}

async fn a_version_follows_its_dataset_in(app: &Application) -> laravel::Result<()> {
    let people = people().await?;
    let version = version_of(&people.dataset).await?;

    let visible = format!("/test/visible/{}", version.id);
    let managed = format!("/test/managed/{}", version.id);

    app.get(&visible).acting_as(&people.owner).await.assert_ok();
    app.get(&managed).acting_as(&people.owner).await.assert_ok();
    app.get(&visible).acting_as(&people.colleague).await.assert_ok();
    app.get(&managed).acting_as(&people.colleague).await.assert_not_found();

    for (who, person) in &people.refused {
        for url in [&visible, &managed] {
            let request = app.get(url);
            let response = match person {
                Some(person) => request.acting_as(person).await,
                None => request.await,
            };
            assert_eq!(response.status(), 404, "{who} {url}");
        }
    }

    Ok(())
}

#[laravel::test]
async fn nobody_but_the_owner_can_share_or_stop_sharing(app: Application) -> laravel::Result<()> {
    let people = people().await?;
    let url = format!("/datasets/{}/grants", people.dataset.id);
    let grants = Grant::query()
        .filter(Grant::dataset_id.eq(people.dataset.id))
        .get()
        .await?;
    let all_grants = Grant::query().count().await?;
    let someone = user().await?;

    let mut refused: Vec<_> = people
        .refused
        .iter()
        .map(|(who, person)| (*who, person.as_ref()))
        .collect();
    refused.push(("colleague", Some(&people.colleague)));

    for (who, person) in refused {
        // A wrong form must not answer differently either.
        for email in [someone.email.as_str(), "not an address"] {
            let request = app.post(&url).form([("email", email)]);
            let response = match person {
                Some(person) => request.acting_as(person).await,
                None => request.await,
            };
            assert_eq!(response.status(), 404, "{who} shares with {email}");
        }
        let request = app.delete(format!("{url}/{}", grants[0].id));
        let response = match person {
            Some(person) => request.acting_as(person).await,
            None => request.await,
        };
        assert_eq!(response.status(), 404, "{who} removes a grant");
    }
    assert_eq!(Grant::query().count().await?, all_grants);

    Ok(())
}

#[laravel::test]
async fn the_owner_shares_changes_the_end_date_and_stops_sharing(app: Application) -> laravel::Result<()> {
    let (owner, colleague) = (user().await?, user().await?);
    let dataset = dataset_of(&owner).await?;
    let url = format!("/datasets/{}", dataset.id);
    let share = |end: Option<Timestamp>| {
        app.post(format!("{url}/grants"))
            .form([
                ("email", colleague.email.to_uppercase()),
                ("expires_at", end.map(|end| end.to_string()).unwrap_or_default()),
            ])
            .acting_as(&owner)
    };

    share(in_days(1)).await.assert_redirect().assert_valid(&[]);
    share(None).await.assert_redirect().assert_valid(&[]);

    let grants = Grant::query().get().await?;
    assert_eq!(grants.len(), 1);
    assert_eq!(grants[0].expires_at, None);
    app.get(&url).acting_as(&colleague).await.assert_ok();

    app.delete(format!("{url}/grants/{}", grants[0].id))
        .acting_as(&owner)
        .await
        .assert_redirect();
    app.get(&url).acting_as(&colleague).await.assert_not_found();

    share(in_days(-1)).await.assert_invalid(&["expires_at"]);
    assert_eq!(Grant::query().count().await?, 0);

    Ok(())
}

#[laravel::test]
async fn unknown_and_unconfirmed_addresses_answer_the_same(app: Application) -> laravel::Result<()> {
    let owner = user().await?;
    let unverified = User::factory().unverified().create().await?;
    let url = format!("/datasets/{}/grants", dataset_of(&owner).await?.id);

    for email in [unverified.email.as_str(), "nobody@example.org"] {
        let response = app
            .post(&url)
            .header("accept", "application/json")
            .form([("email", email)])
            .acting_as(&owner)
            .await;
        assert_eq!(response.status(), 422);
        assert_eq!(response.json()["errors"]["email"][0], CREATE_ACCOUNT_FIRST);
    }
    app.post(&url)
        .form([("email", owner.email.as_str())])
        .acting_as(&owner)
        .await
        .assert_invalid(&["email"]);
    assert_eq!(Grant::query().count().await?, 0);

    Ok(())
}

#[laravel::test]
async fn only_the_owner_learns_who_has_access(app: Application) -> laravel::Result<()> {
    let people = people().await?;
    let url = format!("/datasets/{}", people.dataset.id);

    app.get(&url)
        .acting_as(&people.owner)
        .await
        .assert_inertia()
        .has_count("grants", 3);
    let page = app.get(&url).acting_as(&people.colleague).await;
    page.assert_inertia().has_count("grants", 0).equals("is_owner", false);
    assert!(!page.text().contains(&people.owner.email));

    Ok(())
}

#[laravel::test]
async fn a_new_dataset_belongs_to_its_creator_alone(app: Application) -> laravel::Result<()> {
    let (owner, stranger) = (user().await?, user().await?);
    let unverified = User::factory().unverified().create().await?;
    let form = [("title", "Snow depth"), ("licence", "CC BY 4.0")];

    app.post("/datasets").form(form).await.assert_redirect_to("/login");
    app.post("/datasets")
        .form(form)
        .acting_as(&unverified)
        .await
        .assert_redirect_to("/verify-email");
    assert_eq!(Dataset::query().count().await?, 0);

    app.post("/datasets")
        .form(form)
        .acting_as(&owner)
        .await
        .assert_redirect();
    let dataset = Dataset::query().first_or_fail().await?;
    assert_eq!(dataset.owner_id, owner.id);
    app.get(format!("/datasets/{}", dataset.id))
        .acting_as(&stranger)
        .await
        .assert_not_found();

    Ok(())
}

#[laravel::test]
async fn an_owner_whose_email_is_not_confirmed_has_no_access() -> laravel::Result<()> {
    let app = app_with_version_routes();
    app.scope(async || {
        let owner = User::factory().unverified().create().await?;
        let dataset = dataset_of(&owner).await?;
        let version = version_of(&dataset).await?;
        let granted = grant(&dataset, &user().await?, None).await?;
        let url = format!("/datasets/{}", dataset.id);

        for request in [
            app.get(&url),
            app.post(format!("{url}/grants")).form([("email", "x@example.org")]),
            app.delete(format!("{url}/grants/{}", granted.id)),
            app.get(format!("/test/visible/{}", version.id)),
            app.get(format!("/test/managed/{}", version.id)),
        ] {
            request.acting_as(&owner).await.assert_not_found();
        }

        Ok(())
    })
    .await
}

#[laravel::test]
async fn a_description_is_optional_and_odd_text_is_refused_politely(app: Application) -> laravel::Result<()> {
    let owner = user().await?;
    let create = |title: &str, description: &str| {
        app.post("/datasets")
            .form([("title", title), ("licence", "CC BY 4.0"), ("description", description)])
            .acting_as(&owner)
    };

    create("Snow depth", "").await.assert_redirect().assert_valid(&[]);
    assert_eq!(Dataset::query().first_or_fail().await?.description, "");

    create("Snow\0depth", "").await.assert_invalid(&["title"]);
    create("Snow depth", "a\0b").await.assert_invalid(&["description"]);
    assert_eq!(Dataset::query().count().await?, 1);

    Ok(())
}
