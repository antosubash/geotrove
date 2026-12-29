//! Maps, stories and dashboards: how they are saved and what each reader gets of them. `publishing` publishes them and
//! takes them down.
//!
//! Whoever locks more than one kind of row does it in this order, or two requests could wait for each other: the project,
//! the author's account, the versions of datasets, the presentation, then its reviews. Rows of one kind go by their id.

use std::collections::{BTreeMap, BTreeSet};

use futures_util::future::join_all;
use laravel::container::Inject;
use laravel::db::{self, Condition};
use laravel::lang;
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::str::Uuid;
use serde_json::{Value, json};

use crate::models::presentation::Content;
use crate::models::{Dataset, DatasetVersion, Presentation, PresentationKind, PresentationVersion, Project, User};
use crate::policies::{Through, Visitor};
use crate::services::catalog;
use crate::services::large_files::LargeFiles;
use crate::services::map;
use crate::services::presentation_checks::{self as checks, Change};
use crate::services::questions;
use crate::services::reviews;
use crate::services::tiles::Tiles;

/// What this reader gets of a presentation, if anything is published. Nothing in the answer says that something was left
/// out, or how much. The only function that makes it, for each way in.
pub async fn shown_to(visitor: &Visitor, presentation: &Presentation) -> laravel::Result<Option<Content>> {
    let Some(mut content) = presentation.published_content()? else {
        return Ok(None);
    };
    if let Some(approved) = presentation.approved_parts()? {
        let in_full = Presentation::id.eq(presentation.id) & Presentation::read_in_full_by(visitor);
        if !Presentation::query().filter(in_full).exists().await? {
            // A dataset that has opened since the review does not take with it what nobody has approved.
            content.keep_parts(&approved);
        }
    }

    Ok(Some(opened_to(visitor, content).await?))
}

/// What everyone would get of a draft, for whoever reviews it.
pub async fn seen_by_guests(draft: Content) -> laravel::Result<Content> {
    opened_to(&Visitor::in_browser(None), draft).await
}

/// The content without the parts that this visitor may not open.
async fn opened_to(visitor: &Visitor, content: Content) -> laravel::Result<Content> {
    let mut content = with_only(DatasetVersion::presented_to(visitor), content).await?;
    content.drop_empty();

    Ok(content)
}

/// The content without the parts whose version does not match.
async fn with_only(condition: Condition, mut content: Content) -> laravel::Result<Content> {
    let versions = content.versions();
    let open: BTreeSet<Uuid> = if versions.is_empty() {
        BTreeSet::new()
    } else {
        DatasetVersion::query()
            .filter(DatasetVersion::id.is_in(versions) & condition)
            .pluck(DatasetVersion::id)
            .await?
            .into_iter()
            .collect()
    };
    content.keep(|version| open.contains(version));

    Ok(content)
}

/// The datasets behind a content, as far as this visitor may open them.
pub async fn sources(visitor: &Visitor, content: &Content) -> laravel::Result<Vec<Value>> {
    let named = DatasetVersion::id.is_in(content.versions()) & DatasetVersion::usable_by(visitor);
    let versions = DatasetVersion::query()
        .with(DatasetVersion::dataset)
        .filter(named)
        .get()
        .await?;

    Ok(versions
        .iter()
        .map(|version| source(version, &version.dataset))
        .collect())
}

pub(super) fn source(version: &DatasetVersion, dataset: &Dataset) -> Value {
    json!({
        "version_id": version.id,
        "number": version.number,
        "dataset_id": version.dataset_id,
        "title": dataset.title,
        "licence": dataset.licence,
    })
}

/// How many datasets an author is offered at once. Whoever wants another one searches for it.
const CHOICES: u64 = 10;

/// The datasets that an author can add to a map, as [`sources`] has them: each with the newest version that everyone who
/// has the dataset gets, if that can be drawn. Never those that the author can only find.
pub async fn choices(visitor: &Visitor, words: &str) -> laravel::Result<Vec<Value>> {
    let drawable = db::raw!("kind <> 'images' AND withdrawn_at IS NULL").into();
    let offered = newest_of(visitor, words, drawable).await?;

    Ok(offered
        .iter()
        .map(|(dataset, version)| source(version, dataset))
        .collect())
}

/// The same for a chart, which needs a file with rows.
pub async fn table_choices(visitor: &Visitor, words: &str) -> laravel::Result<Vec<Value>> {
    let has_rows = db::raw!("kind = 'vector' AND withdrawn_at IS NULL").into();
    let mut choices = Vec::new();
    for (dataset, version) in newest_of(visitor, words, has_rows).await? {
        // A few vector files have shapes only.
        if !questions::tables(&version)?.is_empty() {
            choices.push(source(&version, &dataset));
        }
    }

    Ok(choices)
}

/// The datasets that match the words and whose newest version meets the condition, each with that version.
async fn newest_of(visitor: &Visitor, words: &str, fits: Condition) -> laravel::Result<Vec<(Dataset, DatasetVersion)>> {
    let datasets = catalog::matching(visitor, &catalog::Filters::searching(words))
        .filter(catalog::newest_where(fits))
        .limit(CHOICES)
        .get()
        .await?;
    if datasets.is_empty() {
        return Ok(Vec::new());
    }
    let theirs = DatasetVersion::dataset_id.is_in(datasets.iter().map(|dataset| dataset.id));
    let versions = DatasetVersion::query()
        .filter(theirs & DatasetVersion::shown() & DatasetVersion::usable_by(visitor))
        .order_by(DatasetVersion::number.desc())
        .get()
        .await?;

    Ok(datasets
        .into_iter()
        .filter_map(|dataset| {
            let newest = versions
                .iter()
                .find(|version| version.dataset_id == dataset.id)?
                .clone();

            Some((dataset, newest))
        })
        .collect())
}

/// What the page draws for each layer of a content, by version, as far as this visitor may open it. The same for all
/// readers: nobody gets what only an editor of a dataset is told. A version that cannot be drawn is left out.
pub async fn maps(
    visitor: &Visitor,
    content: &Content,
    tiles: &Tiles,
    files: &Inject<LargeFiles>,
) -> laravel::Result<BTreeMap<Uuid, Value>> {
    let named: BTreeSet<Uuid> = content.layers.iter().map(|layer| layer.version_id).collect();
    let versions = if named.is_empty() {
        Vec::new()
    } else {
        DatasetVersion::query()
            .filter(DatasetVersion::id.is_in(named) & DatasetVersion::usable_by(visitor))
            .get()
            .await?
    };
    // At once, because each raster can make the page wait for its file.
    let drawn = join_all(versions.iter().map(|version| async {
        let drawn = map::of(tiles, files.clone(), version, false).await?;

        Some((version.id, drawn.map))
    }));

    Ok(drawn.await.into_iter().flatten().collect())
}

/// The tables that a chart can ask about, by version, as far as this visitor may open it.
pub async fn tables(visitor: &Visitor, content: &Content) -> laravel::Result<BTreeMap<Uuid, Vec<Value>>> {
    let named = DatasetVersion::id.is_in(content.versions()) & DatasetVersion::usable_by(visitor);
    let versions = DatasetVersion::query().filter(named).get().await?;

    versions
        .iter()
        .map(|version| Ok((version.id, questions::tables(version)?)))
        .collect()
}

/// Starts a draft, which only its author sees.
pub async fn create(author: &User, kind: PresentationKind, title: String) -> laravel::Result<Presentation> {
    create!(Presentation {
        author_id: author.id,
        kind: kind,
        draft: serde_json::to_value(Content::titled(title))?,
    })
    .await
}

fn has_changed() -> laravel::Error {
    laravel::abort_with(
        409,
        lang::get!("This draft has been changed elsewhere since you opened it. Load it again before you go on."),
    )
}

/// Stores a changed draft and gives it back as it is stored, with ids of its own. Refuses it with 409 if the draft has
/// changed since the revision that the change was made on. The change that was stored last may be sent again, because
/// its answer can get lost.
pub async fn save(
    visitor: &Visitor,
    presentation: &Presentation,
    change: Change,
    tiles: &Tiles,
    files: &Inject<LargeFiles>,
) -> laravel::Result<Presentation> {
    let Change { revision, mut content } = change;
    let stored = presentation.draft_content()?;
    if presentation.revision != revision {
        let is_repeat = revision.checked_add(1) == Some(presentation.revision) && content.is_repeat_of(&stored);

        return if is_repeat {
            Ok(presentation.clone())
        } else {
            Err(has_changed())
        };
    }
    checks::shape(&content, presentation.kind)?;
    // Before the transaction, because it can wait for a file.
    checks::parts(visitor, &mut content, &stored, tiles, files).await?;
    content.rename_new(&stored);

    let id = presentation.id;
    let draft = serde_json::to_value(&content)?;
    let added: Vec<Uuid> = content.versions().difference(&stored.versions()).copied().collect();
    db::transaction(async |_| {
        // Whoever deletes one of these datasets waits until the draft names it, and then removes it there.
        let held = DatasetVersion::query()
            .filter(DatasetVersion::id.is_in(added.clone()))
            .order_by(DatasetVersion::id.asc())
            .shared_lock()
            .get()
            .await?;
        if held.len() < added.len() {
            return Err(has_changed());
        }
        Presentation::hold(id).await?;
        let mut presentation = Presentation::drafted_or_404(visitor, id).await?;
        if presentation.revision != revision {
            return Err(has_changed());
        }
        update!(presentation {
            draft: draft.clone(),
            revision: revision + 1,
            drafted_through: match visitor.through() {
                Through::Assistant(token) => Some(token),
                Through::Browser | Through::Script(_) => None,
            },
        })
        .await?;
        note_versions(&presentation).await?;
        reviews::end_for_presentation(id).await?;

        Ok(presentation)
    })
    .await
}

/// Writes down which versions the two contents name. The caller holds the presentation.
pub(super) async fn note_versions(presentation: &Presentation) -> laravel::Result<()> {
    let draft = presentation.draft_content()?.versions();
    let published = presentation
        .published_content()?
        .map(|content| content.versions())
        .unwrap_or_default();
    let noted = PresentationVersion::query()
        .filter(PresentationVersion::presentation_id.eq(presentation.id))
        .get()
        .await?;
    let mut missing: BTreeSet<Uuid> = draft.union(&published).copied().collect();
    for mut row in noted {
        if missing.remove(&row.version_id) {
            // Stores nothing if nothing is different.
            update!(row {
                in_draft: draft.contains(&row.version_id),
                in_published: published.contains(&row.version_id),
            })
            .await?;
        } else {
            row.delete().await?;
        }
    }
    if missing.is_empty() {
        return Ok(());
    }
    // A restored content can still name a version that was deleted. That must not keep anyone from changing the rest.
    let existing: BTreeSet<Uuid> = DatasetVersion::query()
        .filter(DatasetVersion::id.is_in(missing))
        .pluck(DatasetVersion::id)
        .await?
        .into_iter()
        .collect();
    for version_id in existing {
        create!(PresentationVersion {
            presentation_id: presentation.id,
            version_id: version_id,
            in_draft: draft.contains(&version_id),
            in_published: published.contains(&version_id),
        })
        .await?;
    }

    Ok(())
}

/// Lets AI assistants read the draft, or stops them.
pub async fn open_to_assistants(visitor: &Visitor, id: Uuid, open: bool) -> laravel::Result<()> {
    db::transaction(async |_| {
        let mut presentation = Presentation::locked_or_404(id, Presentation::written_by(visitor)).await?;
        update!(presentation {
            open_to_assistants: open,
            // “No” also counts for the assistant that changed it last.
            drafted_through: presentation.drafted_through.filter(|_| open),
        })
        .await
    })
    .await
}

pub async fn delete(visitor: &Visitor, id: Uuid) -> laravel::Result<()> {
    db::transaction(async |_| {
        let presentation = Presentation::locked_or_404(id, Presentation::written_by(visitor)).await?;
        presentation.delete().await?;

        Ok(())
    })
    .await
}

/// Removes every part that names one of these versions from all drafts and all that is published: a style can hold values
/// of their columns. The caller is deleting the versions and holds them, so no draft can start to name one.
pub async fn forget(versions: &[Uuid]) -> laravel::Result<()> {
    let using = PresentationVersion::version_id.is_in(versions.to_vec());
    let presentations = Presentation::query()
        .filter(Presentation::versions.exists_where(using))
        .order_by(Presentation::id.asc())
        .lock_for_update();

    remove_from(presentations.get().await?, versions).await
}

/// The same for versions that were deleted while the restored database did not run, so that only the contents still name
/// them.
pub async fn forget_restored(versions: Vec<Uuid>) -> laravel::Result<()> {
    if versions.is_empty() {
        return Ok(());
    }
    db::transaction(async |_| {
        // Only the places that `Content::versions` reads: the filter of a chart can hold any JSON.
        let gone: Vec<String> = versions.iter().map(Uuid::to_string).collect();
        let named = db::query!(
            "SELECT id FROM presentations, jsonb_build_array(draft, published) AS contents WHERE EXISTS (
                SELECT FROM (
                    SELECT jsonb_path_query(contents, '$[*].layers[*].version_id')
                    UNION ALL SELECT jsonb_path_query(contents, '$[*].sections[*].chart.version_id')
                    UNION ALL SELECT jsonb_path_query(contents, '$[*].tiles[*].chart.version_id')
                ) AS named (version)
                WHERE version #>> '{{}}' IN ({...gone}))"
        )
        .select_as::<Uuid>()
        .await?;
        let presentations = Presentation::query()
            .filter(Presentation::id.is_in(named))
            .order_by(Presentation::id.asc())
            .lock_for_update();

        remove_from(presentations.get().await?, &versions).await
    })
    .await
}

async fn remove_from(presentations: Vec<Presentation>, versions: &[Uuid]) -> laravel::Result<()> {
    for mut presentation in presentations {
        let mut draft = presentation.draft_content()?;
        draft.keep(|version| !versions.contains(version));
        let mut published = presentation.published_content()?;
        if let Some(published) = &mut published {
            published.keep(|version| !versions.contains(version));
        }
        update!(presentation {
            draft: serde_json::to_value(draft)?,
            published: published.map(serde_json::to_value).transpose()?,
            // So that an open editor cannot write them back.
            revision: presentation.revision + 1,
        })
        .await?;
        note_versions(&presentation).await?;
        reviews::end_for_presentation(presentation.id).await?;
    }

    Ok(())
}

/// Settles what someone leaves who closes their account. Their drafts go. What is published goes to the owner of its
/// project, who gets nothing with it that they could not open: that is left out for readers too.
pub async fn pass_on(author: &User) -> laravel::Result<()> {
    let theirs = Presentation::query()
        .filter(Presentation::author_id.eq(author.id))
        .order_by(Presentation::id.asc())
        .lock_for_update();
    for mut presentation in theirs.get().await? {
        let (Some(project_id), Some(published)) = (presentation.project_id, presentation.published_content()?) else {
            presentation.delete().await?;
            continue;
        };
        let project = Project::find_or_fail(project_id).await?;
        let owner = User::find_or_fail(project.owner_id).await?;
        // A withdrawn version stays, because it can come back.
        let theirs = DatasetVersion::usable_by(&Visitor::in_browser(Some(owner)));
        let mut content = with_only(theirs, published).await?;
        // Or a gap would tell the new author that something was there.
        content.drop_empty();
        let content = serde_json::to_value(content)?;
        update!(presentation {
            author_id: project.owner_id,
            draft: content.clone(),
            published: content,
            revision: presentation.revision + 1,
            // The new author has allowed no assistant anything.
            drafted_through: None::<i64>,
            open_to_assistants: false,
        })
        .await?;
        note_versions(&presentation).await?;
        reviews::end_for_presentation(presentation.id).await?;
    }

    Ok(())
}
