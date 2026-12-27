//! The details of a dataset, and the page where its owner corrects them.

mod support;

use app::models::Dataset;
use laravel::testing::prelude::*;
use serde_json::{Value, json};
use support::{comparable, dataset_of, people, user};

/// What the form sends, with every field filled in.
fn filled() -> Value {
    json!({
        "title": "Snow depth in the Alps",
        "description": "Daily values.",
        "licence": "CC0 1.0",
        "keywords": "snow\nclimate",
        "authors": "Ada Lovelace\nAlan Turing",
        "covers_from": "2020-01-01",
        "covers_to": "2024-12-31",
        "source_url": "https://example.org/snow",
        "source_doi": "10.5281/zenodo.123",
    })
}

fn changed(field: &str, value: impl Into<Value>) -> Value {
    let mut form = filled();
    form[field] = value.into();
    form
}

async fn stored(dataset: &Dataset) -> laravel::Result<Dataset> {
    Dataset::find_or_fail(dataset.id).await
}

#[laravel::test]
async fn the_owner_changes_each_field_and_sees_it_on_both_pages(app: Application) -> laravel::Result<()> {
    let owner = user().await?;
    let url = format!("/datasets/{}", dataset_of(&owner).await?.id);

    app.patch(&url)
        .json(filled())
        .acting_as(&owner)
        .await
        .assert_redirect_to(&url);

    for page in [url.clone(), format!("{url}/edit")] {
        let shown = app.get(&page).acting_as(&owner).await.assert_inertia();
        for (field, value) in filled().as_object().into_iter().flatten() {
            let value = value.as_str().unwrap_or_default();
            match field.as_str() {
                "keywords" | "authors" if page == url => {
                    let lines: Vec<_> = value.lines().collect();
                    shown.equals(&format!("dataset.{field}"), json!(lines))
                }
                _ => shown.equals(&format!("dataset.{field}"), value),
            };
        }
    }

    Ok(())
}

#[laravel::test]
async fn the_optional_details_can_be_emptied(app: Application) -> laravel::Result<()> {
    let owner = user().await?;
    let dataset = dataset_of(&owner).await?;
    let url = format!("/datasets/{}", dataset.id);
    app.patch(&url).json(filled()).acting_as(&owner).await;

    let mut form = filled();
    for field in [
        "description",
        "keywords",
        "authors",
        "covers_from",
        "covers_to",
        "source_url",
        "source_doi",
    ] {
        form[field] = "".into();
    }
    app.patch(&url)
        .json(&form)
        .acting_as(&owner)
        .await
        .assert_redirect_to(&url);

    let dataset = stored(&dataset).await?;
    assert_eq!(dataset.description, "");
    assert_eq!(dataset.keywords, "");
    assert_eq!(dataset.authors, "");
    assert_eq!(dataset.covers_from, None);
    assert_eq!(dataset.covers_to, None);
    assert_eq!(dataset.source_url, None);
    assert_eq!(dataset.source_doi, None);

    Ok(())
}

#[laravel::test]
async fn empty_lines_and_repeated_keywords_are_dropped(app: Application) -> laravel::Result<()> {
    let owner = user().await?;
    let dataset = dataset_of(&owner).await?;
    let mut form = changed("keywords", "  snow \r\n\r\nClimate\r\nSnow\n   \nclimate");
    form["authors"] = "\nAda Lovelace\n\n Alan Turing \n".into();

    app.patch(format!("/datasets/{}", dataset.id))
        .json(&form)
        .acting_as(&owner)
        .await;

    let dataset = stored(&dataset).await?;
    assert_eq!(dataset.keywords, "snow\nClimate");
    assert_eq!(dataset.authors, "Ada Lovelace\nAlan Turing");

    Ok(())
}

#[laravel::test]
async fn a_doi_is_kept_without_the_address_around_it(app: Application) -> laravel::Result<()> {
    let owner = user().await?;
    let dataset = dataset_of(&owner).await?;
    let url = format!("/datasets/{}", dataset.id);

    for (typed, kept) in [
        ("https://doi.org/10.5281/zenodo.9", "10.5281/zenodo.9"),
        ("http://dx.doi.org/10.5281/zenodo.9", "10.5281/zenodo.9"),
        ("DOI:10.5281/zenodo.9", "10.5281/zenodo.9"),
        ("doi.org/10.5281/zenodo.9", "10.5281/zenodo.9"),
        // A browser's address bar encodes some characters; a DOI typed alone is taken as it is.
        ("https://DOI.org/10.1002/%3C1%3E2", "10.1002/<1>2"),
        ("10.1002/a%3Cb", "10.1002/a%3Cb"),
    ] {
        app.patch(&url)
            .json(changed("source_doi", typed))
            .acting_as(&owner)
            .await
            .assert_redirect_to(&url);
        assert_eq!(stored(&dataset).await?.source_doi.as_deref(), Some(kept), "{typed}");
    }

    Ok(())
}

#[laravel::test]
async fn wrong_values_are_refused_and_change_nothing(app: Application) -> laravel::Result<()> {
    let owner = user().await?;
    let dataset = dataset_of(&owner).await?;
    let url = format!("/datasets/{}", dataset.id);
    let numbered = |count: usize| (0..count).map(|n| format!("word {n}")).collect::<Vec<_>>().join("\n");

    let refused = [
        ("title", "".to_owned()),
        ("title", "a".repeat(256)),
        ("title", "Snow\0depth".to_owned()),
        ("description", "a".repeat(10001)),
        ("licence", "".to_owned()),
        ("keywords", numbered(21)),
        ("keywords", "a".repeat(101)),
        ("keywords", "a\0b".to_owned()),
        ("authors", numbered(51)),
        ("authors", "a".repeat(256)),
        ("covers_from", "2024-02-30".to_owned()),
        ("covers_to", "2019-12-31".to_owned()),
        ("source_url", "ftp://example.org/snow".to_owned()),
        ("source_url", "javascript:alert(1)".to_owned()),
        ("source_url", format!("https://example.org/{}", "a".repeat(2000))),
        ("source_doi", "not a DOI".to_owned()),
        // Decoding must not let in what cannot be stored, or what is no text.
        ("source_doi", "https://doi.org/10.1000/a%00b".to_owned()),
        ("source_doi", "https://doi.org/10.1000/a%FF".to_owned()),
    ];
    for (field, value) in refused {
        app.patch(&url)
            .json(changed(field, value))
            .acting_as(&owner)
            .await
            .assert_invalid(&[field]);
    }

    let unchanged = stored(&dataset).await?;
    assert_eq!(unchanged.title, dataset.title);
    assert_eq!(unchanged.licence, dataset.licence);
    assert_eq!(unchanged.updated_at, dataset.updated_at);

    Ok(())
}

#[laravel::test]
async fn the_limits_themselves_are_allowed_and_either_date_may_be_empty(app: Application) -> laravel::Result<()> {
    let owner = user().await?;
    let url = format!("/datasets/{}", dataset_of(&owner).await?.id);
    let numbered = |count: usize, length: usize| {
        (0..count)
            .map(|n| format!("{n:0>length$}"))
            .collect::<Vec<_>>()
            .join("\r\n")
    };

    for form in [
        changed("keywords", numbered(20, 100)),
        changed("authors", numbered(50, 255)),
        changed("covers_from", ""),
        changed("covers_to", ""),
        changed("covers_to", "2020-01-01"),
    ] {
        app.patch(&url)
            .json(&form)
            .acting_as(&owner)
            .await
            .assert_redirect_to(&url);
    }

    Ok(())
}

#[laravel::test]
async fn only_the_owner_reaches_the_edit_page_and_changes_anything(app: Application) -> laravel::Result<()> {
    let people = people().await?;
    let id = people.dataset.id.to_string();
    let missing = laravel::str::Uuid::nil().to_string();

    app.get(format!("/datasets/{id}/edit"))
        .acting_as(&people.owner)
        .await
        .assert_inertia()
        .component("datasets/edit");

    let mut refused = people.refused;
    refused.push(("colleague", Some(people.colleague)));

    for (who, person) in &refused {
        // A wrong form must answer the same, or it would tell that the dataset exists.
        for form in [filled(), changed("title", "")] {
            let mut answers = Vec::new();
            for id in [&id, &missing] {
                let mut page = app.get(format!("/datasets/{id}/edit"));
                let mut change = app.patch(format!("/datasets/{id}")).json(&form);
                if let Some(person) = person {
                    page = page.acting_as(person);
                    change = change.acting_as(person);
                }
                let (page, change) = (page.await, change.await);
                page.assert_status(404);
                change.assert_status(404);
                answers.push((comparable(&page, id), comparable(&change, id)));
            }
            assert_eq!(answers[0], answers[1], "{who}");
        }
    }

    assert_eq!(
        Dataset::find_or_fail(people.dataset.id).await?.title,
        people.dataset.title
    );

    Ok(())
}
