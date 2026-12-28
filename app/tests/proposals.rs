//! Changes that an assistant proposes and that take effect only after its person confirms them in the browser.
mod support;

use std::time::Duration;

use app::mail::InvitationEmail;
use app::models::{AgreedAccess, Dataset, Grant, GrantRole, Invitation, Proposal, Status, User};
use app::services::deletions;
use app::services::invitations::{self, Offer};
use app::services::tokens::{self, Holder};
use laravel::auth::{NewAccessToken, PersonalAccessToken};
use laravel::model::update;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use laravel::time::civil::date;
use laravel::{mail, queue};
use serde_json::Value;
use support::mcp::call;
use support::vector::{cities, vector_version};
use support::{dataset_of, editor, grant, grant_group, group_of, in_days, user, version_of};

/// Ada with a dataset that assistants may read, her assistant, and Grace, who has an account.
struct Scene {
    app: Application,
    ada: User,
    grace: User,
    dataset: Dataset,
    token: NewAccessToken,
}

impl Scene {
    async fn new(app: Application) -> laravel::Result<Self> {
        let (ada, grace) = (user().await?, user().await?);
        let mut dataset = dataset_of(&ada).await?;
        update!(dataset {
            open_to_assistants: true
        })
        .await?;
        let token = tokens::issue(&ada, "Research helper", Holder::Assistant, true, 30).await?;

        Ok(Self {
            app,
            ada,
            grace,
            dataset,
            token,
        })
    }

    async fn call(&self, tool: &str, mut arguments: Value) -> Value {
        if tool != "check_proposal" {
            arguments["dataset_id"] = json!(self.dataset.id);
        }
        call(&self.app, self.token.plain_text(), tool, arguments).await
    }

    /// Proposes something and gives the address of its page.
    async fn propose(&self, tool: &str, arguments: Value) -> String {
        let made = self.call(tool, arguments).await;
        assert_eq!(made["structuredContent"]["state"], "waiting", "{made}");
        let made = &made["structuredContent"];
        assert!(
            made["next"]
                .as_str()
                .expect("a text")
                .contains("Nothing has changed yet")
        );
        let id = made["proposal_id"].as_str().expect("an id");
        assert!(
            made["page"]
                .as_str()
                .expect("a link")
                .ends_with(&format!("/proposals/{id}"))
        );
        format!("/proposals/{id}")
    }

    async fn share(&self, email: &str) -> String {
        self.propose("share_dataset", json!({ "email": email })).await
    }

    async fn page(&self, url: &str) -> Value {
        let page = self.app.get(url).acting_as(&self.ada).await;
        json!(page.assert_ok().assert_inertia().page().props)
    }

    async fn confirm(&self, url: &str, seen: &Value) -> TestResponse {
        self.answer(url, json!({ "seen": seen })).await
    }

    async fn answer(&self, url: &str, answer: Value) -> TestResponse {
        self.app
            .post(format!("{url}/confirm"))
            .acting_as(&self.ada)
            .json(answer)
            .await
    }

    /// Whether Grace can open the dataset.
    async fn grace_sees_it(&self) -> bool {
        let page = self.app.get(format!("/datasets/{}", self.dataset.id));
        page.acting_as(&self.grace).await.status() == 200
    }

    async fn state(&self, url: &str) -> Value {
        let id = url.rsplit('/').next().expect("an id");
        let state = self.call("check_proposal", json!({ "proposal_id": id })).await;
        state["structuredContent"]["state"].clone()
    }
}

#[laravel::test]
async fn a_share_takes_effect_only_after_the_click(app: Application) -> laravel::Result<()> {
    let scene = Scene::new(app).await?;
    let url = scene.share(&scene.grace.email.to_uppercase()).await;
    assert!(!scene.grace_sees_it().await);
    assert_eq!(scene.state(&url).await, "waiting");
    // Asking again gives the same one.
    assert_eq!(scene.share(&scene.grace.email).await, url);

    let list = scene.page("/proposals").await;
    assert_eq!(list["proposals"][0]["kind"], "share");
    assert_eq!(list["proposals"][0]["title"], scene.dataset.title);
    assert_eq!(list["proposals_waiting"], 1);

    let page = scene.page(&url).await;
    let shown = &page["proposal"];
    assert_eq!(shown["token"], "Research helper");
    assert_eq!(shown["change"]["email"], scene.grace.email);
    assert_eq!(shown["change"]["now"]["has_account"], true);
    assert_eq!(shown["change"]["now"]["role"], json!(null));
    assert_eq!(shown["opens"]["details"]["description"], scene.dataset.description);

    let done = scene.confirm(&url, &page["seen"]).await;
    done.assert_redirect_to("/proposals");
    assert!(scene.grace_sees_it().await);
    assert_eq!(scene.state(&url).await, "confirmed");
    assert_eq!(scene.page("/proposals").await["proposals"], json!([]));

    Ok(())
}

#[laravel::test]
async fn the_page_shows_the_end_of_access_now_and_afterwards(app: Application) -> laravel::Result<()> {
    let scene = Scene::new(app).await?;
    Grant::give(scene.dataset.id, scene.grace.id, GrantRole::Viewer, in_days(3)).await?;
    let url = scene.share(&scene.grace.email).await;

    let page = scene.page(&url).await;
    let change = &page["proposal"]["change"];
    assert_eq!(change["now"]["role"], "viewer");
    assert!(change["now"]["until"].is_string(), "{change}");
    assert_eq!(change["expires_at"], json!(null));

    scene
        .confirm(&url, &page["seen"])
        .await
        .assert_redirect_to("/proposals");
    assert_eq!(Grant::query().first_or_fail().await?.expires_at, None);

    Ok(())
}

#[laravel::test]
async fn someone_without_an_account_is_invited_once(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let scene = Scene::new(app).await?;
    let url = scene.share("partner@example.org").await;
    let page = scene.page(&url).await;
    assert_eq!(page["proposal"]["change"]["now"]["has_account"], false);

    let (first, second) = tokio::join!(scene.confirm(&url, &page["seen"]), scene.confirm(&url, &page["seen"]));
    let mut answers = [first.status().as_u16(), second.status().as_u16()];
    answers.sort_unstable();
    assert_eq!(answers, [302, 404]);
    assert_eq!(Invitation::query().count().await?, 1);
    mail.assert_queued_times::<app::mail::InvitationEmail>(1);

    Ok(())
}

#[laravel::test]
async fn an_assistant_does_not_learn_who_has_access_or_an_account(app: Application) -> laravel::Result<()> {
    let _mail = mail::fake();
    let scene = Scene::new(app).await?;
    let unconfirmed = User::factory().unverified().create().await?;
    let invited = "invited@example.org";
    let offer = Offer {
        dataset: &scene.dataset,
        owner: &scene.ada,
        role: GrantRole::Viewer,
        access_until: None,
    };
    invitations::invite(invited, Some(offer)).await?;
    let member = user().await?;
    Grant::give(scene.dataset.id, member.id, GrantRole::Viewer, None).await?;

    for tool in ["share_dataset", "stop_sharing_dataset"] {
        let mut answers = Vec::new();
        for email in [
            &scene.grace.email,
            &unconfirmed.email,
            &member.email,
            invited,
            "nobody@example.org",
        ] {
            let made = scene.call(tool, json!({ "email": email })).await;
            let id = made["structuredContent"]["proposal_id"]
                .as_str()
                .expect("an id")
                .to_owned();
            answers.push(made.to_string().replace(&id, "ID"));
        }
        answers.dedup();
        assert_eq!(answers.len(), 1, "{tool}: {answers:?}");
    }

    Ok(())
}

#[laravel::test]
async fn ending_a_share_also_ends_an_invitation(app: Application) -> laravel::Result<()> {
    let _mail = mail::fake();
    let scene = Scene::new(app).await?;
    Grant::give(scene.dataset.id, scene.grace.id, GrantRole::Viewer, None).await?;
    let offer = Offer {
        dataset: &scene.dataset,
        owner: &scene.ada,
        role: GrantRole::Viewer,
        access_until: None,
    };
    invitations::invite("partner@example.org", Some(offer)).await?;

    for email in [scene.grace.email.as_str(), "partner@example.org"] {
        let url = scene.propose("stop_sharing_dataset", json!({ "email": email })).await;
        let page = scene.page(&url).await;
        let now = &page["proposal"]["change"]["now"];
        assert!(now["role"] == "viewer" || now["invited_as"] == "viewer", "{now}");
        scene
            .confirm(&url, &page["seen"])
            .await
            .assert_redirect_to("/proposals");
    }
    assert!(!scene.grace_sees_it().await);
    assert_eq!(Invitation::query().count().await?, 0);

    Ok(())
}

#[laravel::test]
async fn an_edit_waits_once_others_can_open_the_dataset(app: Application) -> laravel::Result<()> {
    let _mail = mail::fake();
    let scene = Scene::new(app).await?;
    let edit = |text: &str| json!({ "description": text, "keywords": ["snow", "ice"] });
    let at_once = scene.call("edit_dataset", edit("At once")).await;
    assert_eq!(at_once["structuredContent"]["description"], "At once", "{at_once}");

    let mut dataset = Dataset::find_or_fail(scene.dataset.id).await?;
    for (index, opened) in ["shared", "invited", "agreed"].into_iter().enumerate() {
        Grant::query().delete().await?;
        Invitation::query().delete().await?;
        match opened {
            "shared" => Grant::give(dataset.id, scene.grace.id, GrantRole::Viewer, None).await?,
            "invited" => {
                let offer = Offer {
                    dataset: &dataset,
                    owner: &scene.ada,
                    role: GrantRole::Viewer,
                    access_until: None,
                };
                invitations::invite("partner@example.org", Some(offer)).await?;
            }
            _ => {
                update!(dataset {
                    agreed_access: Some(AgreedAccess::Public)
                })
                .await?;
            }
        }

        let before = Dataset::find_or_fail(dataset.id).await?.description;
        let text = format!("Text {index}");
        let url = scene.propose("edit_dataset", edit(&text)).await;
        assert_eq!(Dataset::find_or_fail(dataset.id).await?.description, before, "{opened}");

        let page = scene.page(&url).await;
        assert_eq!(
            page["proposal"]["change"]["fields"],
            json!([{ "name": "description", "before": before, "after": text }]),
            "{opened}"
        );
        scene
            .confirm(&url, &page["seen"])
            .await
            .assert_redirect_to("/proposals");
        assert_eq!(Dataset::find_or_fail(dataset.id).await?.description, text, "{opened}");
    }

    // One that could never work is refused at once.
    for (wrong, reason) in [
        (edit("Text 2"), "already"),
        (json!({ "title": "" }), "title"),
        (
            json!({ "covers_from": "2024-02-02", "covers_to": "2024-02-01" }),
            "before it starts",
        ),
    ] {
        let refused = scene.call("edit_dataset", wrong).await;
        assert_eq!(refused["isError"], true);
        assert!(refused.to_string().contains(reason), "{refused}");
    }

    Ok(())
}

#[laravel::test]
async fn a_dataset_is_deleted_after_delete_is_typed(app: Application) -> laravel::Result<()> {
    let _queue = queue::fake();
    let scene = Scene::new(app).await?;
    let url = scene.propose("delete_dataset", json!({})).await;
    let page = scene.page(&url).await;
    let seen = &page["seen"];

    scene.confirm(&url, seen).await.assert_invalid(&["confirmation"]);
    let wrong = json!({ "seen": seen, "confirmation": "Something else" });
    scene.answer(&url, wrong).await.assert_invalid(&["confirmation"]);
    // It still waits.
    assert_eq!(scene.state(&url).await, "waiting");

    let right = json!({ "seen": seen, "confirmation": "Delete " });
    scene.answer(&url, right).await.assert_redirect_to("/proposals");
    assert_eq!(Dataset::query().count().await?, 0);
    let gone = scene
        .call("check_proposal", json!({ "proposal_id": url.rsplit('/').next() }))
        .await;
    assert!(gone.to_string().contains("the dataset is gone"), "{gone}");

    Ok(())
}

#[laravel::test]
async fn a_change_after_the_look_stops_the_click(app: Application) -> laravel::Result<()> {
    let _mail = mail::fake();
    let scene = Scene::new(app).await?;
    let url = scene.share(&scene.grace.email).await;

    let mut version = version_of(&scene.dataset).await?;
    let mut partner = grant(&scene.dataset, &user().await?, None).await?;
    for change in [
        "a description",
        "a release",
        "a version",
        "an editor",
        "a group",
        "an invitation",
        "a day",
    ] {
        let page = scene.page(&url).await;
        match change {
            "a description" => {
                scene.call("edit_dataset", json!({ "description": "Private" })).await;
            }
            "a version" => {
                update!(version { status: Status::Failed }).await?;
            }
            "a release" => {
                update!(version {
                    released_at: None::<Timestamp>
                })
                .await?;
            }
            "an editor" => {
                update!(partner {
                    role: GrantRole::Editor
                })
                .await?;
            }
            "a group" => {
                grant_group(&scene.dataset, &group_of(&[]).await?, None).await?;
            }
            "a day" => {
                let mut dataset = Dataset::find_or_fail(scene.dataset.id).await?;
                update!(dataset {
                    public_from: in_days(9)
                })
                .await?;
            }
            _ => {
                let offer = Offer {
                    dataset: &scene.dataset,
                    owner: &scene.ada,
                    role: GrantRole::Viewer,
                    access_until: None,
                };
                invitations::invite("partner@example.org", Some(offer)).await?;
            }
        }
        scene.confirm(&url, &page["seen"]).await.assert_invalid(&["seen"]);
        assert!(!scene.grace_sees_it().await, "{change}");
    }
    let page = scene.page(&url).await;
    scene
        .confirm(&url, &page["seen"])
        .await
        .assert_redirect_to("/proposals");

    Ok(())
}

#[laravel::test]
async fn nobody_is_let_in_while_a_file_is_on_its_way(app: Application) -> laravel::Result<()> {
    let scene = Scene::new(app).await?;
    let (_dir, file) = cities();
    let mut first = vector_version(&scene.app, &scene.dataset, &file).await?;
    update!(first {
        status: Status::Converting,
        released_at: None::<Timestamp>
    })
    .await?;
    let url = scene.share(&scene.grace.email).await;

    let page = scene.page(&url).await;
    let blocked = page["proposal"]["blocked"].as_str().expect("a reason");
    assert!(blocked.contains("on its way"), "{blocked}");
    scene.confirm(&url, &page["seen"]).await.assert_invalid(&["seen"]);
    assert!(!scene.grace_sees_it().await);

    // A corrected file waits for its own release, so it does not matter here.
    update!(first {
        status: Status::Ready,
        released_at: laravel::now()
    })
    .await?;
    let mut second = version_of(&scene.dataset).await?;
    update!(second {
        status: Status::Converting,
        released_at: None::<Timestamp>
    })
    .await?;
    let page = scene.page(&url).await;
    let versions = &page["proposal"]["opens"]["opening"]["versions"];
    assert_eq!(versions.as_array().map(Vec::len), Some(1), "{versions}");
    assert_eq!(versions[0]["layers"][0]["name"], "places", "{versions}");
    scene
        .confirm(&url, &page["seen"])
        .await
        .assert_redirect_to("/proposals");
    assert!(scene.grace_sees_it().await);

    Ok(())
}

#[laravel::test]
async fn a_proposal_that_no_longer_waits_does_nothing(app: Application) -> laravel::Result<()> {
    for reason in ["declined", "expired", "token ended", "token expired", "given away"] {
        let mut scene = Scene::new(app.clone()).await?;
        let url = scene.share(&scene.grace.email).await;
        let page = scene.page(&url).await;
        let mut proposal = Proposal::query().order_by(Proposal::id.desc()).first_or_fail().await?;
        match reason {
            "declined" => {
                let declined = scene.app.delete(&url).acting_as(&scene.ada).await;
                declined.assert_redirect_to("/proposals");
                assert_eq!(scene.state(&url).await, "declined");
            }
            "expired" => {
                update!(proposal {
                    expires_at: laravel::now()
                })
                .await?;
                assert_eq!(scene.state(&url).await, "expired");
            }
            "token ended" => {
                let token = PersonalAccessToken::find(&scene.ada, scene.token.token().id).await?;
                token.expect("a token").revoke().await?;
            }
            "token expired" => {
                update!(proposal {
                    token_id: tokens::issue(&scene.ada, "Old", Holder::Assistant, true, 0)
                        .await?
                        .token()
                        .id
                })
                .await?;
            }
            _ => {
                let new_owner = user().await?.id;
                update!(scene.dataset {
                    owner_id: new_owner
                })
                .await?;
            }
        }

        scene.confirm(&url, &page["seen"]).await.assert_not_found();
        scene.app.get(&url).acting_as(&scene.ada).await.assert_not_found();
        scene.app.delete(&url).acting_as(&scene.ada).await.assert_not_found();
        assert!(!scene.grace_sees_it().await, "{reason}");
    }

    Ok(())
}

#[laravel::test]
async fn only_the_person_decides_and_only_in_the_browser(app: Application) -> laravel::Result<()> {
    let scene = Scene::new(app).await?;
    let url = scene.share(&scene.grace.email).await;
    let seen = scene.page(&url).await["seen"].clone();
    let confirm = format!("{url}/confirm");

    let missing = format!("/proposals/{}", laravel::str::uuid7());
    for address in [&url, &missing] {
        scene.app.get(address).acting_as(&scene.grace).await.assert_not_found();
        let body = json!({ "seen": seen });
        let answered = scene.app.post(format!("{address}/confirm")).acting_as(&scene.grace);
        answered.json(body).await.assert_not_found();
        scene
            .app
            .delete(address)
            .acting_as(&scene.grace)
            .await
            .assert_not_found();
    }

    let script = tokens::issue(&scene.ada, "Script", Holder::Script, true, 30).await?;
    for secret in [scene.token.plain_text(), script.plain_text()] {
        let answered = scene
            .app
            .post(&confirm)
            .token(secret)
            .json(json!({ "seen": seen }))
            .await;
        assert!(
            [302, 401].contains(&answered.status().as_u16()),
            "{}",
            answered.status()
        );
        let shown = scene
            .app
            .get(&url)
            .token(secret)
            .header("accept", "application/json")
            .await;
        assert_eq!(shown.status(), 401);
    }
    assert!(!scene.grace_sees_it().await);

    // Another token of the same person learns nothing about it.
    let state = call(
        &scene.app,
        script.plain_text(),
        "check_proposal",
        json!({ "proposal_id": url.rsplit('/').next() }),
    )
    .await;
    assert_eq!(state["isError"], true);

    Ok(())
}

#[laravel::test]
async fn at_most_20_wait_and_old_ones_are_removed(app: Application) -> laravel::Result<()> {
    let scene = Scene::new(app).await?;
    for number in 0..20 {
        scene.share(&format!("person-{number}@example.org")).await;
    }
    let refused = scene.call("delete_dataset", json!({})).await;
    assert_eq!(refused["isError"], true);
    assert!(refused.to_string().contains("20 changes"), "{refused}");

    scene.app.travel(29.days());
    scene.app.command("proposals:clean").await.assert_successful();
    assert_eq!(Proposal::query().count().await?, 20);
    scene.app.travel(2.days());
    scene.app.command("proposals:clean").await.assert_successful();
    assert_eq!(Proposal::query().count().await?, 0);

    Ok(())
}

/// Both take the same locks as the confirmation, and must not wait for each other for ever.
#[laravel::test]
async fn confirming_while_the_dataset_is_deleted_ends(app: Application) -> laravel::Result<()> {
    let _queue = queue::fake();
    let _mail = mail::fake();
    for _ in 0..5 {
        let scene = Scene::new(app.clone()).await?;
        let offer = Offer {
            dataset: &scene.dataset,
            owner: &scene.ada,
            role: GrantRole::Viewer,
            access_until: None,
        };
        invitations::invite(&scene.grace.email, Some(offer)).await?;
        let url = scene.share(&scene.grace.email).await;
        let page = scene.page(&url).await;
        let (answer, deleted) = tokio::join!(scene.confirm(&url, &page["seen"]), deletions::delete(&scene.dataset));
        deleted?;
        assert!([302, 404].contains(&answer.status().as_u16()), "{}", answer.text());
    }

    Ok(())
}

/// Someone accepts an earlier invitation at the moment when the owner confirms to share with them. Whoever comes second
/// waits, and the owner then sees that the dataset has changed.
#[laravel::test]
async fn confirming_while_the_invitation_is_accepted_ends(app: Application) -> laravel::Result<()> {
    for _ in 0..5 {
        let mail = mail::fake();
        let scene = Scene::new(app.clone()).await?;
        let offer = Offer {
            dataset: &scene.dataset,
            owner: &scene.ada,
            role: GrantRole::Viewer,
            access_until: None,
        };
        invitations::invite(&scene.grace.email, Some(offer)).await?;
        let sent = mail.queued::<InvitationEmail>();
        let (_, token) = sent[0].mailable().url.split_once("token=").expect("a token");
        let url = scene.share(&scene.grace.email).await;
        let page = scene.page(&url).await;
        let (answer, accepted) = tokio::join!(scene.confirm(&url, &page["seen"]), invitations::accept(token, None));
        accepted?;
        assert!([302, 422].contains(&answer.status().as_u16()), "{}", answer.text());
        assert!(scene.grace_sees_it().await);
    }

    Ok(())
}

/// Two tabs: what declining says has to be true, also while the change is being confirmed. Which of them comes first is a
/// matter of time, so this tries many times.
#[laravel::test]
async fn confirming_and_declining_at_once_agree(app: Application) -> laravel::Result<()> {
    for tenths in 0..100 {
        let scene = Scene::new(app.clone()).await?;
        let url = scene.share(&scene.grace.email).await;
        let page = scene.page(&url).await;
        let declining = async {
            tokio::time::sleep(Duration::from_micros(tenths * 100)).await;
            scene.app.delete(&url).acting_as(&scene.ada).await
        };
        let (_, declined) = tokio::join!(scene.confirm(&url, &page["seen"]), declining);
        let shared = scene.grace_sees_it().await;
        assert_eq!(
            declined.status(),
            if shared { 404 } else { 302 },
            "{tenths} {}",
            declined.text().chars().take(300).collect::<String>()
        );
    }

    Ok(())
}

/// The page still opens, says why, and the person can get rid of it.
#[laravel::test]
async fn a_change_that_became_impossible_can_only_be_declined(app: Application) -> laravel::Result<()> {
    for (tool, arguments, reason) in [
        (
            "share_dataset",
            json!({ "email": "partner@example.org", "expires_at": in_days(1) }),
            "Choose a date in the future.",
        ),
        (
            "edit_dataset",
            json!({ "covers_from": "2024-02-02" }),
            "The data cannot end before it starts.",
        ),
    ] {
        let mut scene = Scene::new(app.clone()).await?;
        Grant::give(scene.dataset.id, scene.grace.id, GrantRole::Viewer, None).await?;
        let url = scene.propose(tool, arguments).await;
        update!(scene.dataset {
            covers_to: Some(date(2023, 1, 1))
        })
        .await?;
        // A share waits as long as its end date is ahead here, so the end comes first.
        let mut proposal = Proposal::query().order_by(Proposal::id.desc()).first_or_fail().await?;
        update!(proposal {
            expires_at: laravel::now().plus(3.days())
        })
        .await?;
        scene.app.travel(2.days());

        let page = scene.page(&url).await;
        assert_eq!(page["proposal"]["blocked"], reason, "{tool}");
        let refused = scene.confirm(&url, &page["seen"]).await;
        assert_eq!(refused.status(), 422, "{}", refused.text());
        assert!(refused.text().contains(reason), "{}", refused.text());
        scene
            .app
            .delete(&url)
            .acting_as(&scene.ada)
            .await
            .assert_redirect_to("/proposals");
    }

    Ok(())
}

/// The assistant is not told about it, so the page has to say what such a share takes away.
#[laravel::test]
async fn an_editor_becomes_a_viewer_only_after_the_owner_read_it(app: Application) -> laravel::Result<()> {
    let scene = Scene::new(app).await?;
    editor(&scene.dataset, &scene.grace, None).await?;
    let url = scene.share(&scene.grace.email).await;

    let page = scene.page(&url).await;
    assert_eq!(page["proposal"]["change"]["now"]["role"], "editor");
    assert_eq!(Grant::query().first_or_fail().await?.role, GrantRole::Editor);
    scene
        .confirm(&url, &page["seen"])
        .await
        .assert_redirect_to("/proposals");
    assert_eq!(Grant::query().first_or_fail().await?.role, GrantRole::Viewer);

    Ok(())
}
