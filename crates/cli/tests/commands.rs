//! What the program does against the app. `transfers.rs` breaks its uploads and downloads.
mod support;

use app::models::{
    Dataset, DatasetVersion, Grant, GrantRole, Group, GroupMember, Presentation, Project, ProjectAccess, Status,
};
use app::services::tokens::{self, Holder};
use app::settings::{self, Reviewers};
use laravel::feature;
use laravel::model::{create, update};
use serde_json::Value;
use support::{Machine, application, person, script_token, serve};

fn json(text: &str) -> Value {
    serde_json::from_str(text).expect("JSON")
}

#[laravel::test]
async fn a_person_logs_in_creates_lists_shows_edits_and_logs_out() -> laravel::Result<()> {
    let app = application();
    app.scope(async || {
        let ada = person("ada@example.org").await?;
        let token = script_token(&ada).await?;
        let server = serve(&app).await?;
        let machine = Machine::new()?;
        std::fs::write(machine.path("snow.tif"), b"not really a raster")?;

        machine.run(&["list"]).await?.failed("login");
        let login = machine.run_with(&["login", &server], &format!("{token}\n")).await?.ok();
        assert!(!login.out.contains(&token) && !login.err.contains(&token));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let kept = std::fs::metadata(machine.path("config/geotrove/login.json"))?;
            assert_eq!(kept.permissions().mode() & 0o777, 0o600);
        }

        let upload = machine
            .run(&["upload", "snow.tif", "--title", "Snow depth", "--licence", "CC BY 4.0"])
            .await?
            .ok();
        let dataset: Dataset = Dataset::query().first().await?.expect("a dataset");
        let id = dataset.id.to_string();
        assert!(upload.out.contains(&id), "{}", upload.out);

        let listed = machine.run(&["list"]).await?.ok();
        assert!(listed.out.contains(&id) && listed.out.contains("Snow depth"));
        assert_eq!(
            json(&machine.run(&["list", "--json"]).await?.ok().out)[0]["id"],
            id.as_str()
        );

        machine
            .run(&["edit", &id, "--title", "Snow height", "--description", "Winter 2026"])
            .await?
            .ok();
        let shown = machine.run(&["show", &id]).await?.ok();
        assert!(shown.out.contains("Snow height") && shown.out.contains("Winter 2026"));
        let shown = json(&machine.run(&["show", &id, "--json"]).await?.ok().out);
        assert_eq!(
            (&shown["title"], &shown["licence"]),
            (&"Snow height".into(), &"CC BY 4.0".into())
        );

        // As in `geotrove list | head`: nobody reads the output any more.
        let mut unread = machine.command(&["list"]).spawn()?;
        drop(unread.stdout.take());
        let unread = unread.wait_with_output().await?;
        let said = String::from_utf8_lossy(&unread.stderr).into_owned();
        assert!(unread.status.success() && said.is_empty(), "{said}");

        machine.run(&["logout"]).await?.ok();
        assert!(!machine.path("config/geotrove/login.json").exists());
        machine.run(&["list"]).await?.failed("login");

        Ok(())
    })
    .await
}

#[laravel::test]
async fn a_dataset_is_shared_only_after_the_address_is_typed_again() -> laravel::Result<()> {
    let app = application();
    app.scope(async || {
        let ada = person("ada@example.org").await?;
        let ben = person("ben@example.org").await?;
        let dataset = laravel::model::create!(Dataset {
            owner_id: ada.id,
            title: "Snow depth",
            description: "",
            licence: "CC BY 4.0",
        })
        .await?;
        let id = dataset.id.to_string();
        let token = script_token(&ada).await?;
        let server = serve(&app).await?;
        let machine = Machine::new()?;
        machine.run_with(&["login", &server], &token).await?.ok();

        for answer in ["", "yes\n", "someone@example.org\n"] {
            let refused = machine.run_with(&["share", &id, "ben@example.org"], answer).await?;
            refused.failed("Nothing was changed");
        }
        assert_eq!(Grant::query().count().await?, 0);

        machine
            .run_with(
                &["share", &id, "ben@example.org", "--until", "2099-01-31"],
                "ben@example.org\n",
            )
            .await?
            .ok();
        let grant: Grant = Grant::query().first().await?.expect("a grant");
        assert_eq!((grant.user_id, grant.role), (Some(ben.id), GrantRole::Viewer));
        assert!(grant.expires_at.is_some());
        let grants = machine.run(&["grants", &id]).await?.ok();
        assert!(grants.out.contains("ben@example.org") && grants.out.contains("viewer"));

        machine
            .run_with(&["share", &id, "ben@example.org", "--editor"], "ben@example.org\n")
            .await?
            .ok();
        let grant: Grant = Grant::query().first().await?.expect("a grant");
        assert_eq!((grant.role, grant.expires_at), (GrantRole::Editor, None));

        machine
            .run_with(&["unshare", &id, "ben@example.org"], "no\n")
            .await?
            .failed("Nothing was changed");
        machine
            .run_with(&["unshare", &id, "ben@example.org"], "ben@example.org\n")
            .await?
            .ok();
        assert_eq!(Grant::query().count().await?, 0);

        Ok(())
    })
    .await
}

#[laravel::test]
async fn text_from_the_server_cannot_steer_the_terminal() -> laravel::Result<()> {
    let app = application();
    app.scope(async || {
        let ada = person("ada@example.org").await?;
        let mut dataset = laravel::model::create!(Dataset {
            owner_id: ada.id,
            title: "Snow",
            description: "",
            licence: "CC BY 4.0",
        })
        .await?;
        update!(dataset {
            title: "Snow\u{1b}]0;owned\u{7}\u{9b}2J\u{202e}depth"
        })
        .await?;
        let token = script_token(&ada).await?;
        let server = serve(&app).await?;
        let machine = Machine::new()?;
        machine.run_with(&["login", &server], &token).await?.ok();

        for args in [&["list"][..], &["list", "--json"], &["show", &dataset.id.to_string()]] {
            let out = machine.run(args).await?.ok().out;
            let odd = out.chars().find(|c| (c.is_control() && *c != '\n') || *c == '\u{202e}');
            assert_eq!(odd, None, "{args:?}: {out:?}");
            assert!(out.contains("depth"), "{args:?}: {out:?}");
        }

        Ok(())
    })
    .await
}

#[laravel::test]
async fn a_token_is_only_sent_where_it_belongs() -> laravel::Result<()> {
    let app = application();
    app.scope(async || {
        let ada = person("ada@example.org").await?;
        let token = script_token(&ada).await?;
        let server = serve(&app).await?;
        let machine = Machine::new()?;

        // In the clear to another machine.
        machine
            .run_with(&["login", "http://geotrove.example.org"], &token)
            .await?
            .failed("https");
        // A token the server does not know is not kept.
        machine
            .run_with(&["login", &server], "geotrove_wrong")
            .await?
            .failed("token");
        assert!(!machine.path("config/geotrove/login.json").exists());

        machine.run_with(&["login", &server], &token).await?.ok();
        // The kept token is not for another address.
        let elsewhere = server.replace("127.0.0.1", "localhost");
        let output = machine
            .command(&["list"])
            .env("GEOTROVE_URL", &elsewhere)
            .output()
            .await?;
        assert_eq!(output.status.code(), Some(1));
        assert!(String::from_utf8_lossy(&output.stderr).contains("GEOTROVE_TOKEN"));
        // Both from the environment need no login.
        let other = Machine::new()?;
        let output = other
            .command(&["list"])
            .env("GEOTROVE_URL", &server)
            .env("GEOTROVE_TOKEN", &token)
            .output()
            .await?;
        assert_eq!(output.status.code(), Some(0));

        Ok(())
    })
    .await
}

#[laravel::test]
async fn a_corrected_file_says_what_changed_and_is_released() -> laravel::Result<()> {
    let app = application();
    app.scope(async || {
        let ada = person("ada@example.org").await?;
        let token = script_token(&ada).await?;
        let server = serve(&app).await?;
        let machine = Machine::new()?;
        machine.run_with(&["login", &server], &token).await?.ok();
        std::fs::write(machine.path("snow.tif"), b"not really a raster")?;
        std::fs::write(machine.path("better.tif"), b"not a raster either")?;
        machine
            .run(&["upload", "snow.tif", "--title", "Snow depth", "--licence", "CC BY 4.0"])
            .await?
            .ok();
        let mut first: DatasetVersion = DatasetVersion::query().first().await?.expect("a version");
        // What the worker would do.
        update!(first {
            status: Status::Ready,
            released_at: laravel::now(),
        })
        .await?;
        let id = first.dataset_id.to_string();

        let upload = ["upload", "better.tif", "--dataset", &id];
        machine.run(&upload).await?.failed("Say what has changed");
        machine
            .run(&[&upload[..], &["--note", "The height was in feet"]].concat())
            .await?
            .ok();
        let mut second = DatasetVersion::query()
            .filter(DatasetVersion::number.eq(2))
            .first_or_fail()
            .await?;
        assert_eq!(second.change_note.as_deref(), Some("The height was in feet"));

        let release = ["release", &second.id.to_string()];
        machine.run(&release).await?.failed("ready");
        update!(second { status: Status::Ready }).await?;
        let waits = machine.run(&["status", &second.id.to_string()]).await?.ok();
        assert!(waits.out.contains("Not released"), "{}", waits.out);
        let released = machine.run(&release).await?.ok();
        assert!(released.out.contains("version 2"), "{}", released.out);
        let shown = json(&machine.run(&["show", &id, "--json"]).await?.ok().out);
        assert_eq!(shown["version"]["number"], 2);

        Ok(())
    })
    .await
}

#[laravel::test]
async fn an_assistant_that_may_not_see_the_version_is_told_that_it_may_wait() -> laravel::Result<()> {
    let app = application();
    app.scope(async || {
        let ada = person("ada@example.org").await?;
        let token = tokens::issue(&ada, "Test", Holder::Assistant, true, 30).await?;
        let server = serve(&app).await?;
        let machine = Machine::new()?;
        machine.run_with(&["login", &server], token.plain_text()).await?.ok();
        std::fs::write(machine.path("snow.tif"), b"not really a raster")?;
        machine
            .run(&["upload", "snow.tif", "--title", "Snow depth", "--licence", "CC BY 4.0"])
            .await?
            .ok();
        let mut version: DatasetVersion = DatasetVersion::query().first().await?.expect("a version");
        update!(version {
            status: Status::Ready,
            released_at: laravel::now(),
        })
        .await?;

        let status = machine.run(&["status", &version.id.to_string()]).await?.ok();
        assert!(
            status.out.starts_with("ready\nIt may wait for its release."),
            "{}",
            status.out
        );

        Ok(())
    })
    .await
}

#[laravel::test]
async fn someone_who_must_set_up_two_step_sign_in_is_told_so() -> laravel::Result<()> {
    let app = application();
    app.scope(async || {
        let token = script_token(&person("ada@example.org").await?).await?;
        let server = serve(&app).await?;
        let machine = Machine::new()?;
        machine.run_with(&["login", &server], &token).await?.ok();

        feature::activate(settings::require_two_step).await?;
        machine.run(&["list"]).await?.failed("requires two-step sign-in");

        Ok(())
    })
    .await
}

#[laravel::test]
async fn a_script_makes_a_map_and_publishes_it_after_the_title_is_typed_again() -> laravel::Result<()> {
    let app = application();
    app.scope(async || {
        let ada = person("ada@example.org").await?;
        let token = script_token(&ada).await?;
        let project = create!(Project {
            name: "Alpine water",
            owner_id: ada.id,
            access: ProjectAccess::Public,
        })
        .await?;
        let server = serve(&app).await?;
        let machine = Machine::new()?;
        machine.run_with(&["login", &server], &format!("{token}\n")).await?.ok();
        std::fs::write(machine.path("rain.json"), r#"{ "title": "Rain" }"#)?;

        let made = machine.run(&["presentations", "create", "rain.json"]).await?.ok();
        let id = made.out.trim().to_owned();
        let listed = machine.run(&["presentations", "list"]).await?.ok();
        assert!(
            listed.out.contains(&id) && listed.out.contains("Rain  (map, draft)"),
            "{}",
            listed.out
        );

        let draft = machine
            .run(&["presentations", "show", &id, "--draft", "--json"])
            .await?
            .ok();
        let mut changed = json(&draft.out);
        changed["content"]["title"] = "Snow".into();
        std::fs::write(machine.path("draft.json"), changed.to_string())?;
        machine.run(&["presentations", "edit", &id, "draft.json"]).await?.ok();
        // The file is of the revision before.
        changed["content"]["title"] = "Hail".into();
        std::fs::write(machine.path("draft.json"), changed.to_string())?;
        machine
            .run(&["presentations", "edit", &id, "draft.json"])
            .await?
            .failed("changed elsewhere");
        // What readers get has no revision.
        std::fs::write(machine.path("draft.json"), r#"{ "content": { "title": "Hail" } }"#)?;
        machine
            .run(&["presentations", "edit", &id, "draft.json"])
            .await?
            .failed("not a draft");

        let publish = ["presentations", "publish", &id, "--project", &project.id.to_string()];
        machine
            .run_with(&publish, "Hail\n")
            .await?
            .failed("Nothing was changed");
        assert!(Presentation::query().first_or_fail().await?.published.is_none());

        // While someone reviews, it waits.
        name_reviewers("reviewers").await?;
        let sent = machine.run_with(&publish, "Snow\n").await?.ok();
        assert!(sent.out.contains("It waits"), "{}", sent.out);
        assert!(Presentation::query().first_or_fail().await?.published.is_none());
        feature::deactivate(settings::reviewers).await?;

        let done = machine.run_with(&publish, "Snow\n").await?.ok();
        assert!(done.out.contains("Published."), "{}", done.out);
        let shown = machine.run(&["presentations", "show", &id]).await?.ok();
        assert!(shown.out.contains("Title: Snow"), "{}", shown.out);
        machine.run(&["presentations", "unpublish", &id]).await?.ok();
        assert!(Presentation::query().first_or_fail().await?.published.is_none());
        // Never “Taken down” for nothing.
        machine
            .run(&["presentations", "unpublish", &id])
            .await?
            .failed("not published");

        Ok(())
    })
    .await
}

async fn name_reviewers(group: &str) -> laravel::Result<()> {
    let made = create!(Group { name: group }).await?;
    let reviewer = person("rita@example.org").await?;
    create!(GroupMember {
        group_id: made.id,
        user_id: reviewer.id,
    })
    .await?;
    let reviewers = Reviewers::try_from(group.to_owned()).map_err(laravel::Error::msg)?;
    feature::activate_with(settings::reviewers, reviewers).await
}
