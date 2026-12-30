//! Tries every tool of the MCP server in every situation of a dataset, for the assistant of every person.
//!
//! `access-tools.json` lists the tools. A new tool goes into that file, or the build fails. `right` says what the
//! assistant needs, as `access-assistants.json` gives it to each person's:
//!
//! - `see` for a tool about a dataset or one of its versions. Everyone else gets the answer for a dataset that does not exist.
//! - `propose` for a tool that changes a dataset, helps to, or asks its owner to.
//! - `none` for a tool that takes no dataset. Its answer may name only datasets that the assistant may see.
//!
//! `unknown` is true if `send` names something that nobody has made, so that everyone gets an error.
//! `write` is true for a tool that needs a token which may make changes, of a confirmed account. Any other gets the same answer for every
//! dataset. `upload` is true for a tool that the assistant may also use for a dataset that it created.
//! `presentation` is true for a tool about maps, stories and dashboards. The one of the world is closed to every
//! assistant, so a tool that names it answers everyone as for one that does not exist, and a list names no dataset.
//! `mcp_presentations.rs` tries the ones that are open.
//!
//! The token of a disabled account is refused before any tool.
//!
//! `send` holds the arguments, with names in braces as in `access-matrix/`, and `version` is what the dataset
//! holds. `access_matrix.rs` tries the address `/mcp` itself, with bad tokens and without one.
mod support;

use std::collections::BTreeMap;

use app::models::{Grant, GrantRole};
use app::services::tokens::{self, Holder};
use laravel::auth::MustVerifyEmail;
use laravel::model::update;
use laravel::testing::prelude::*;
use serde::Deserialize;
use serde_json::Value;
use support::DECOY;
use support::assistants::{arrange_for_assistants, assistant_levels};
use support::levels::Right;
use support::mcp::{call, send, tools};
use support::world::{Files, Version, World};

const TOOLS: &str = include_str!("access-tools.json");

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Tool {
    right: Right,
    #[serde(default)]
    unknown: bool,
    #[serde(default)]
    write: bool,
    #[serde(default)]
    upload: bool,
    #[serde(default)]
    presentation: bool,
    send: Value,
    version: Option<Version>,
}

fn listed() -> BTreeMap<String, Tool> {
    serde_json::from_str(TOOLS).expect("access-tools.json names a right for every tool")
}

fn filled(world: &World, send: &Value) -> Value {
    serde_json::from_str(&world.fill(&send.to_string())).expect("JSON")
}

/// Checks that a tool says the same about this dataset as about one that does not exist.
async fn assert_hidden(app: &Application, world: &World, secret: &str, name: &str, tool: &Tool, case: &str) {
    let hidden = call(app, secret, name, filled(world, &tool.send)).await;
    assert_eq!(hidden["isError"], true, "{name} {case}: {hidden}");
    for private in &world.private {
        assert!(!hidden.to_string().contains(private), "{name} {case}: {hidden}");
    }
    for other in [&laravel::str::uuid7().to_string(), "not-an-id", ""] {
        let send = tool
            .send
            .to_string()
            .replace("{dataset}", other)
            .replace("{version}", other)
            .replace("{presentation}", other);
        let send = serde_json::from_str(&send).expect("JSON");
        assert_eq!(call(app, secret, name, send).await, hidden, "{name} {case}: “{other}”");
    }
}

#[laravel::test]
async fn every_tool_is_listed(app: Application) -> laravel::Result<()> {
    let user = support::user().await?;
    let token = tokens::issue(&user, "Test", Holder::Assistant, false, 30).await?;
    let mut offered: Vec<String> = tools(&app, token.plain_text())
        .await
        .iter()
        .map(|tool| tool["name"].as_str().expect("a name").to_owned())
        .collect();
    offered.sort();
    assert_eq!(
        offered,
        listed().into_keys().collect::<Vec<_>>(),
        "add each tool to app/tests/access-tools.json with the right it needs"
    );

    Ok(())
}

#[test]
fn every_tool_about_a_dataset_needs_a_right() {
    for (name, tool) in listed() {
        let send = tool.send.to_string();
        let about_one = send.contains("{dataset}") || send.contains("{version}");
        assert_eq!(about_one, tool.right != Right::None, "{name}");
    }
}

#[laravel::test]
async fn every_tool_follows_the_rules_for_assistants(app: Application) -> laravel::Result<()> {
    let files = Files::make();
    for (name, tool) in listed() {
        for (situation, rights) in assistant_levels() {
            let world = World::create(&app, &files, None, tool.version).await?;
            arrange_for_assistants(&situation, &world.people).await?;
            // Otherwise the limit on requests from one address would answer.
            app.travel(1.minutes());

            for (who, person) in world.people.everyone() {
                let Some(person) = person else { continue };
                // At this address, a script's token counts as an assistant's.
                for (holder, may_write) in [
                    (Holder::Assistant, false),
                    (Holder::Assistant, true),
                    (Holder::Script, true),
                ] {
                    let case = format!("as {who}, {holder:?} ({situation})");
                    let token = tokens::issue(person, "Test", holder, may_write, 30).await?;
                    let secret = token.plain_text();

                    if person.disabled_at.is_some() {
                        // A guest may see a public dataset, but a bad token gets no answer at all.
                        let request = json!({ "name": name, "arguments": filled(&world, &tool.send) });
                        let refused = send(&app, secret, "tools/call", request).await;
                        assert_eq!(refused.status(), 401, "{name} {case}");
                        continue;
                    }
                    let refused = tool.unknown || tool.write && (!may_write || !person.has_verified_email());
                    if refused && tool.right == Right::None {
                        let refused = call(&app, secret, &name, filled(&world, &tool.send)).await;
                        assert_eq!(refused["isError"], true, "{name} {case}: {refused}");
                        continue;
                    }
                    let closed = tool.presentation && tool.send.to_string().contains("{presentation}");
                    if tool.right > rights[who] || refused || closed {
                        assert_hidden(&app, &world, secret, &name, &tool, &case).await;
                        continue;
                    }
                    let result = call(&app, secret, &name, filled(&world, &tool.send)).await;
                    let text = result.to_string();
                    assert_ne!(result["isError"], true, "{name} {case}: {text}");
                    assert!(!text.contains(DECOY), "{name} {case}");
                    if tool.presentation {
                        assert!(!text.contains("\"total\":1"), "{name} {case}");
                    }
                    // Assistants never learn who else has access.
                    for (other, user) in world.people.everyone() {
                        let Some(user) = user else { continue };
                        assert!(!text.contains(&user.email), "{name} {case}: {other}");
                        assert!(other == "owner" || !text.contains(&user.name), "{name} {case}: {other}");
                    }
                    if tool.right == Right::None && !tool.write && !tool.presentation {
                        let id = world.people.dataset.id.to_string();
                        assert_eq!(text.contains(&id), rights[who] >= Right::See, "{name} {case}");
                    }
                }
            }
        }
    }

    Ok(())
}

/// It may finish the upload, but reads nothing until the owner allows it.
#[laravel::test]
async fn the_assistant_that_created_a_dataset_cannot_read_it(app: Application) -> laravel::Result<()> {
    let files = Files::make();
    for (name, tool) in listed() {
        let world = World::create(&app, &files, None, tool.version).await?;
        arrange_for_assistants("held back, shared with nobody", &world.people).await?;
        let creator = tokens::issue(&world.people.owner, "Creator", Holder::Assistant, true, 30).await?;
        let mut dataset = world.people.dataset.clone();
        update!(dataset {
            created_through: Some(creator.token().id)
        })
        .await?;

        if tool.right == Right::None {
            let result = call(&app, creator.plain_text(), &name, filled(&world, &tool.send)).await;
            assert!(!result.to_string().contains(&dataset.id.to_string()), "{name}");
        } else if tool.upload {
            let allowed = call(&app, creator.plain_text(), &name, filled(&world, &tool.send)).await;
            assert_ne!(allowed["isError"], true, "{name}: {allowed}");
            // It knows the id, which comes first in the list.
            for private in &world.private[1..] {
                assert!(!allowed.to_string().contains(private), "{name}: {allowed}");
            }
            Grant::give(dataset.id, world.people.named("colleague").id, GrantRole::Viewer, None).await?;
            assert_hidden(&app, &world, creator.plain_text(), &name, &tool, "after sharing").await;
        } else {
            assert_hidden(&app, &world, creator.plain_text(), &name, &tool, "its creator").await;
        }
    }

    Ok(())
}
