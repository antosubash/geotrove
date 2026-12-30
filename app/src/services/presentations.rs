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
use crate::models::presentation::MapLayer;
use crate::models::{
    Dataset, DatasetVersion, Image, Presentation, PresentationKind, PresentationPhoto, PresentationVersion, Project,
    User,
};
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
    let content = with_only(DatasetVersion::presented_to(visitor), content).await?;
    let mut content = with_only_photos(Image::presented_to(visitor), content).await?;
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

/// The content without the photos that do not match.
async fn with_only_photos(condition: Condition, mut content: Content) -> laravel::Result<Content> {
    let images = content.images();
    let open: BTreeSet<Uuid> = if images.is_empty() {
        BTreeSet::new()
    } else {
        Image::query()
            .filter(Image::id.is_in(images) & condition)
            .pluck(Image::id)
            .await?
            .into_iter()
            .collect()
    };
    content.keep_photos(|image| open.contains(image));

    Ok(content)
}

/// What a page says under each photo of a content, by photo, as far as this visitor may open it. The licence and the
/// credit are read now, so that they are never older than the photo. `is_hidden` is for the author: readers only get
/// content that holds no hidden one.
pub async fn photos(visitor: &Visitor, content: &Content) -> laravel::Result<BTreeMap<Uuid, Value>> {
    let named = content.images();
    let images = if named.is_empty() {
        Vec::new()
    } else {
        Image::query()
            .filter(Image::id.is_in(named) & Image::visible_to(visitor))
            .get()
            .await?
    };
    let presented: Vec<Uuid> = if images.is_empty() {
        Vec::new()
    } else {
        Image::query()
            .filter(Image::id.is_in(images.iter().map(|image| image.id)) & Image::presented_to(visitor))
            .pluck(Image::id)
            .await?
    };

    Ok(images
        .iter()
        .map(|image| {
            let about = json!({
                "licence": image.licence,
                "credit": image.credit,
                "is_hidden": !presented.contains(&image.id),
            });

            (image.id, about)
        })
        .collect())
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
    let offered = newest_of(visitor, words, drawable()).await?;

    Ok(offered
        .iter()
        .map(|(dataset, version)| source(version, dataset))
        .collect())
}

/// The same for a chart, which needs a file with rows.
pub async fn table_choices(visitor: &Visitor, words: &str) -> laravel::Result<Vec<Value>> {
    let has_rows = db::raw!("kind IN ('vector', 'table') AND withdrawn_at IS NULL").into();
    let mut choices = Vec::new();
    for (dataset, version) in newest_of(visitor, words, has_rows).await? {
        // A few vector files have shapes only.
        if !questions::tables(&version)?.is_empty() {
            choices.push(source(&version, &dataset));
        }
    }

    Ok(choices)
}

/// The version of a dataset that a map of this visitor would get, if there is one.
pub async fn addable(visitor: &Visitor, dataset: &Dataset) -> laravel::Result<Option<DatasetVersion>> {
    let fits = Dataset::query()
        .filter(Dataset::id.eq(dataset.id) & catalog::newest_where(drawable()))
        .exists()
        .await?;
    if !fits {
        return Ok(None);
    }
    let newest = newest_among(visitor, vec![dataset.clone()]).await?;

    Ok(newest.into_iter().next().map(|(_, version)| version))
}

/// What a newest version has to be for a map to draw it.
fn drawable() -> Condition {
    db::raw!("kind IN ('raster', 'vector') AND withdrawn_at IS NULL").into()
}

/// The datasets that match the words and whose newest version meets the condition, each with that version.
async fn newest_of(visitor: &Visitor, words: &str, fits: Condition) -> laravel::Result<Vec<(Dataset, DatasetVersion)>> {
    let datasets = catalog::matching(visitor, &catalog::Filters::searching(words))
        .filter(catalog::newest_where(fits))
        .limit(CHOICES)
        .get()
        .await?;

    newest_among(visitor, datasets).await
}

/// Each dataset with the newest version of it that this visitor gets. One without is left out.
async fn newest_among(visitor: &Visitor, datasets: Vec<Dataset>) -> laravel::Result<Vec<(Dataset, DatasetVersion)>> {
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

/// The collections from which an author can choose a photo. Never those that the author can only find.
pub async fn collections(visitor: &Visitor, words: &str) -> laravel::Result<Vec<Value>> {
    let of_photos: Condition = db::raw!("kind = 'images' AND withdrawn_at IS NULL").into();
    let datasets = catalog::matching(visitor, &catalog::Filters::searching(words))
        .filter(catalog::newest_where(of_photos))
        .limit(CHOICES)
        .get()
        .await?;

    Ok(datasets
        .iter()
        .map(|dataset| json!({ "id": dataset.id, "title": dataset.title }))
        .collect())
}

/// How many photos an author is shown at once.
const PHOTOS: u64 = 24;

/// The photos of a collection that an author can show: those that others can get.
pub async fn photo_choices(visitor: &Visitor, dataset_id: Uuid) -> laravel::Result<Value> {
    let theirs = Image::dataset_id.eq(dataset_id) & Image::presented_to(visitor);
    let page = Image::query()
        .filter(theirs)
        .order_by(Image::taken_at.asc())
        .order_by(Image::id.asc())
        .paginate(PHOTOS)
        .await?
        .map(|image| json!({ "id": image.id }));
    let mut page = serde_json::to_value(page)?;
    // So that the chooser does not show these under another title.
    page["collection"] = json!(dataset_id);

    Ok(page)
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
    create_with(author, kind, Content::titled(title), None).await
}

/// Starts a draft that a program sends whole. It is checked as a change of an empty draft is.
pub async fn create_from(
    visitor: &Visitor,
    author: &User,
    new: checks::New,
    tiles: &Tiles,
    files: &Inject<LargeFiles>,
) -> laravel::Result<Presentation> {
    let checks::New { kind, mut content } = new;
    let empty = Content::default();
    checks::shape(&content, kind)?;
    checks::parts(visitor, &mut content, &empty, tiles, files).await?;
    content.rename_new(&empty);

    create_with(author, kind, content, assistant_of(visitor)).await
}

fn assistant_of(visitor: &Visitor) -> Option<i64> {
    match visitor.through() {
        Through::Assistant(token) => Some(token),
        Through::Browser | Through::Script(_) => None,
    }
}

/// A draft that starts with one dataset, as its own page offers it.
pub async fn start_with(author: &User, title: String, version: &DatasetVersion) -> laravel::Result<Presentation> {
    let mut content = Content::titled(title);
    content.layers.push(MapLayer::of(laravel::str::random(16), version.id));

    create_with(author, PresentationKind::Map, content, None).await
}

async fn create_with(
    author: &User,
    kind: PresentationKind,
    content: Content,
    drafted_through: Option<i64>,
) -> laravel::Result<Presentation> {
    let draft = serde_json::to_value(&content)?;
    db::transaction(async |_| {
        hold_named(content.versions(), content.images()).await?;
        let presentation = create!(Presentation {
            author_id: author.id,
            kind: kind,
            draft: draft.clone(),
            drafted_through: drafted_through,
        })
        .await?;
        note_parts(&presentation).await?;

        Ok(presentation)
    })
    .await
}

/// Holds the versions that a draft starts to name, also those of its new photos, until the transaction ends. Whoever
/// deletes one of them waits until the draft names it, and then removes it there. Refuses one that is gone already.
async fn hold_named(mut versions: BTreeSet<Uuid>, photos: BTreeSet<Uuid>) -> laravel::Result<()> {
    if !photos.is_empty() {
        let images = Image::query().filter(Image::id.is_in(photos.clone()));
        versions.extend(images.pluck(Image::version_id).await?);
    }
    let held = DatasetVersion::query()
        .filter(DatasetVersion::id.is_in(versions.clone()))
        .order_by(DatasetVersion::id.asc())
        .shared_lock()
        .get()
        .await?;
    if held.len() < versions.len() {
        return Err(has_changed());
    }
    // One that was deleted while its version was not held yet is still in the content.
    let still = Image::query().filter(Image::id.is_in(photos.clone()));
    if still.count().await? < photos.len() as u64 {
        return Err(has_changed());
    }

    Ok(())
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
    let added: BTreeSet<Uuid> = content.versions().difference(&stored.versions()).copied().collect();
    let new_photos: BTreeSet<Uuid> = content.images().difference(&stored.images()).copied().collect();
    db::transaction(async |_| {
        hold_named(added.clone(), new_photos.clone()).await?;
        Presentation::hold(id).await?;
        let mut presentation = Presentation::drafted_or_404(visitor, id).await?;
        if presentation.revision != revision {
            return Err(has_changed());
        }
        update!(presentation {
            draft: draft.clone(),
            revision: revision + 1,
            drafted_through: assistant_of(visitor),
        })
        .await?;
        note_parts(&presentation).await?;
        reviews::end_for_presentation(id).await?;

        Ok(presentation)
    })
    .await
}

/// Writes down which photos the two contents name. The caller holds the presentation.
async fn note_photos(presentation: &Presentation) -> laravel::Result<()> {
    let draft = presentation.draft_content()?.images();
    let published = presentation
        .published_content()?
        .map(|content| content.images())
        .unwrap_or_default();
    let noted = PresentationPhoto::query()
        .filter(PresentationPhoto::presentation_id.eq(presentation.id))
        .get()
        .await?;
    let mut missing: BTreeSet<Uuid> = draft.union(&published).copied().collect();
    for mut row in noted {
        if missing.remove(&row.image_id) {
            update!(row {
                in_draft: draft.contains(&row.image_id),
                in_published: published.contains(&row.image_id),
            })
            .await?;
        } else {
            row.delete().await?;
        }
    }
    if missing.is_empty() {
        return Ok(());
    }
    // As with versions: a content can still name a photo that was deleted.
    let existing = Image::query().filter(Image::id.is_in(missing)).pluck(Image::id).await?;
    for image_id in existing {
        create!(PresentationPhoto {
            presentation_id: presentation.id,
            image_id: image_id,
            in_draft: draft.contains(&image_id),
            in_published: published.contains(&image_id),
        })
        .await?;
    }

    Ok(())
}

/// Writes down which versions and photos the two contents name. The caller holds the presentation.
pub(super) async fn note_parts(presentation: &Presentation) -> laravel::Result<()> {
    note_photos(presentation).await?;
    note_versions(presentation).await
}

/// Writes down which versions the two contents name.
async fn note_versions(presentation: &Presentation) -> laravel::Result<()> {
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

/// Removes every part that names one of these versions, or a photo of one, from all drafts and all that is published: a
/// style can hold values of their columns. The caller is deleting the versions and holds them, so no draft can start to
/// name one.
pub async fn forget(versions: &[Uuid]) -> laravel::Result<()> {
    let photos: BTreeSet<Uuid> = Image::query()
        .filter(Image::version_id.is_in(versions.to_vec()))
        .pluck(Image::id)
        .await?
        .into_iter()
        .collect();
    let using = Presentation::versions.exists_where(PresentationVersion::version_id.is_in(versions.to_vec()));
    let showing = Presentation::photos.exists_where(PresentationPhoto::image_id.is_in(photos.clone()));
    let presentations = Presentation::query()
        .filter(using | showing)
        .order_by(Presentation::id.asc())
        .lock_for_update();

    remove_from(presentations.get().await?, versions, &photos).await
}

/// The same for one photo that is deleted. The caller holds its version.
pub async fn forget_photo(image_id: Uuid) -> laravel::Result<()> {
    let showing = Presentation::photos.exists_where(PresentationPhoto::image_id.eq(image_id));
    let presentations = Presentation::query()
        .filter(showing)
        .order_by(Presentation::id.asc())
        .lock_for_update();

    remove_from(presentations.get().await?, &[], &BTreeSet::from([image_id])).await
}

/// The same for versions and photos that were deleted while the restored database did not run, so that only the contents
/// still name them.
pub async fn forget_restored(versions: Vec<Uuid>) -> laravel::Result<()> {
    db::transaction(async |_| {
        // Only the places that `Content` reads: the filter of a chart can hold any JSON.
        let photos: BTreeSet<Uuid> = db::query!(
            "SELECT DISTINCT (image #>> '{{}}')::uuid
             FROM presentations, jsonb_build_array(draft, published) AS contents,
                jsonb_path_query(contents, '$[*].sections[*].photo.image_id') AS named (image)
             WHERE NOT EXISTS (SELECT FROM images WHERE images.id::text = image #>> '{{}}')"
        )
        .select_as::<Uuid>()
        .await?
        .into_iter()
        .collect();
        if versions.is_empty() && photos.is_empty() {
            return Ok(());
        }
        let mut gone: Vec<String> = versions.iter().map(Uuid::to_string).collect();
        gone.extend(photos.iter().map(Uuid::to_string));
        let named = db::query!(
            "SELECT id FROM presentations, jsonb_build_array(draft, published) AS contents WHERE EXISTS (
                SELECT FROM (
                    SELECT jsonb_path_query(contents, '$[*].layers[*].version_id')
                    UNION ALL SELECT jsonb_path_query(contents, '$[*].sections[*].chart.version_id')
                    UNION ALL SELECT jsonb_path_query(contents, '$[*].sections[*].photo.image_id')
                    UNION ALL SELECT jsonb_path_query(contents, '$[*].tiles[*].chart.version_id')
                    UNION ALL SELECT jsonb_path_query(contents, '$[*].choice.version_id')
                ) AS named (part)
                WHERE part #>> '{{}}' IN ({...gone}))"
        )
        .select_as::<Uuid>()
        .await?;
        let presentations = Presentation::query()
            .filter(Presentation::id.is_in(named))
            .order_by(Presentation::id.asc())
            .lock_for_update();

        remove_from(presentations.get().await?, &versions, &photos).await
    })
    .await
}

async fn remove_from(
    presentations: Vec<Presentation>,
    versions: &[Uuid],
    photos: &BTreeSet<Uuid>,
) -> laravel::Result<()> {
    let without = |content: &mut Content| {
        content.keep(|version| !versions.contains(version));
        content.keep_photos(|image| !photos.contains(image));
    };
    for mut presentation in presentations {
        let mut draft = presentation.draft_content()?;
        without(&mut draft);
        let mut published = presentation.published_content()?;
        if let Some(published) = &mut published {
            without(published);
        }
        update!(presentation {
            draft: serde_json::to_value(draft)?,
            published: published.map(serde_json::to_value).transpose()?,
            // So that an open editor cannot write them back.
            revision: presentation.revision + 1,
        })
        .await?;
        note_parts(&presentation).await?;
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
        let owner = Visitor::in_browser(Some(owner));
        let content = with_only(DatasetVersion::usable_by(&owner), published).await?;
        // A photo that is hidden for now stays in the same way.
        let mut content = with_only_photos(Image::kept_for(&owner), content).await?;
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
        note_parts(&presentation).await?;
        reviews::end_for_presentation(presentation.id).await?;
    }

    Ok(())
}
