//! Checks `access-levels.json` itself, and that everything that decides access agrees with it.
//! `access_matrix.rs` then tries every route.
mod support;

use std::collections::HashSet;

use app::models::{Dataset, DatasetVersion, User};
use app::policies::{DatasetPolicy, Visitor};
use laravel::auth::Authorizable;
use laravel::queue;
use laravel::testing::prelude::*;
use support::levels::{DELETED, OPENED, Right, UNRELEASED, UNRELEASED_IN_REVIEW, arrange, hold_all_back, levels};
use support::{people, version_of};

/// What holds in every situation, and for a dataset that nobody has opened to others.
#[laravel::test]
async fn the_levels_keep_the_basic_rules(app: Application) -> laravel::Result<()> {
    let _app = app;
    let people = people().await?;
    for (situation, rights) in levels() {
        let listed: Vec<_> = rights.keys().map(String::as_str).collect();
        let mut everyone: Vec<_> = people.everyone().iter().map(|(who, _)| *who).collect();
        everyone.sort_unstable();
        assert_eq!(listed, everyone, "access-levels.json, {situation}: list every person");

        assert_eq!(
            rights["unverified account"], rights["guest"],
            "{situation}: an unverified account counts as a guest"
        );
        assert_eq!(
            rights["disabled account with a grant"], rights["guest"],
            "{situation}: a disabled account counts as a guest"
        );
        for administrator in ["administrator", "another administrator"] {
            let has_opened = administrator == "administrator" && situation == OPENED;
            assert_eq!(
                rights[administrator],
                if has_opened { Right::See } else { rights["stranger"] },
                "{situation}: an administrator sees no more than anyone else without an opening, not: {administrator}"
            );
        }
        for (who, right) in &rights {
            assert_eq!(
                *right == Right::Manage,
                who == "owner" && situation != DELETED,
                "{situation}: only the owner manages, and nobody once it is deleted, not: {who}"
            );
        }
    }
    let held_back = &levels()["held back"];
    for (who, _) in &people.refused {
        assert_eq!(held_back[*who], Right::None, "held back: {who}");
    }

    Ok(())
}

#[laravel::test]
async fn lists_pages_and_rights_agree(app: Application) -> laravel::Result<()> {
    // Deleting sends a job that needs the storage.
    let _queue = queue::fake();
    for (situation, rights) in levels() {
        let people = people().await?;
        let dataset = &people.dataset;
        let version = version_of(dataset).await?;
        arrange(&situation, &people).await?;

        // Then nobody belongs to a project of the dataset.
        let by_level_only = situation.ends_with("no project");
        for (who, person) in people.everyone() {
            let case = format!("{who} ({situation})");
            let right = rights[who];
            let visitor = Visitor::in_browser(person.cloned());
            let request = app.get(format!("/datasets/{}", dataset.id));
            let page = match person {
                Some(person) => request.acting_as(person).await,
                None => request.await,
            };
            assert_eq!(page.status() == 200, right >= Right::Find, "the page as {case}");
            if right >= Right::Find {
                let shown = if right == Right::Find {
                    "datasets/found"
                } else {
                    "datasets/show"
                };
                page.assert_inertia().component(shown);
            }

            // The other dataset in `people` must not turn up either, so compare whole lists.
            let sees = if right >= Right::See {
                vec![dataset.id]
            } else {
                Vec::new()
            };
            let ids = |datasets: Vec<Dataset>| datasets.iter().map(|dataset| dataset.id).collect::<Vec<_>>();
            let visible = Dataset::query().filter(Dataset::visible_to(&visitor)).get().await?;
            assert_eq!(ids(visible), sees, "`visible_to` as {case}");
            let finds = if right >= Right::Find {
                vec![dataset.id]
            } else {
                Vec::new()
            };
            let found = Dataset::query().filter(Dataset::found_by(&visitor)).get().await?;
            assert_eq!(ids(found), finds, "`found_by` as {case}");
            let is_released = ![UNRELEASED, UNRELEASED_IN_REVIEW].contains(&situation.as_str());
            let reviews = who == "reviewer" && situation == UNRELEASED_IN_REVIEW;
            for (condition, sees_it) in [
                (
                    DatasetVersion::visible_to(&visitor),
                    right >= if is_released { Right::See } else { Right::Edit } || reviews,
                ),
                (
                    DatasetVersion::visible_to(&visitor) & DatasetVersion::shown(),
                    right >= Right::See && is_released,
                ),
            ] {
                let versions = DatasetVersion::query().filter(condition).get().await?;
                let versions: Vec<_> = versions.iter().map(|version| version.id).collect();
                let expected = if sees_it { vec![version.id] } else { Vec::new() };
                assert_eq!(versions, expected, "versions as {case}");
            }

            let edited = Dataset::query().filter(Dataset::edited_by(&visitor)).get().await?;
            assert_eq!(
                ids(edited) == sees && !sees.is_empty(),
                right >= Right::Edit,
                "`edited_by` as {case}"
            );
            let managed = Dataset::query().filter(Dataset::managed_by(&visitor)).get().await?;
            assert_eq!(
                ids(managed) == sees && !sees.is_empty(),
                right >= Right::Manage,
                "`managed_by` as {case}"
            );

            for (needed, allowed) in [
                (Right::Find, visitor.can(DatasetPolicy::find, dataset).await?),
                (Right::See, visitor.can(DatasetPolicy::view, dataset).await?),
                (Right::Edit, visitor.can(DatasetPolicy::edit, dataset).await?),
                (Right::Manage, visitor.can(DatasetPolicy::manage, dataset).await?),
            ] {
                assert_eq!(allowed, right >= needed, "the policy for {needed:?} as {case}");
            }

            // A person's own list leaves out what they can only find in the catalog, and never names a dataset whose
            // page is refused.
            let own = Dataset::query()
                .filter(Dataset::own_or_shared_with(&visitor))
                .get()
                .await?;
            let listed = match who {
                "owner" | "editor" | "colleague" | "colleague through a group" => right >= Right::See,
                "project owner" | "project member" | "project contributor" | "project member through a group" => {
                    right >= Right::See && !by_level_only
                }
                _ => false,
            };
            assert_eq!(
                ids(own),
                if listed { sees.clone() } else { Vec::new() },
                "`own_or_shared_with` as {case}"
            );

            // The catalog lists and counts exactly what has a page, and its map only what the person may see.
            for (url, total, expected) in [
                ("/catalog", "results.total", finds.len()),
                ("/catalog/outlines", "total", sees.len()),
            ] {
                let request = app.get(url);
                let answer = match person {
                    Some(person) => request.acting_as(person).await,
                    None => request.await,
                };
                let counted = if url == "/catalog" {
                    answer.assert_inertia().prop(total).cloned()
                } else {
                    answer.json().get(total).cloned()
                };
                let counted = counted.and_then(|total| total.as_u64());
                assert_eq!(counted, Some(expected as u64), "{url} as {case}");
            }
        }

        hold_all_back().await?;
    }

    Ok(())
}

/// The access matrix looks for the names of others in each answer. Two people with one name would each see "the other".
#[laravel::test]
async fn no_two_invented_people_share_a_name(_app: Application) -> laravel::Result<()> {
    let people = User::factory().count(10_000).create().await?;
    let names: HashSet<_> = people.iter().map(|person| &person.name).collect();
    assert_eq!(names.len(), people.len());

    Ok(())
}
