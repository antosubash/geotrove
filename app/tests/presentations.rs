//! Saving maps, stories and dashboards, and what they may hold.
mod support;

use app::models::{Presentation, PresentationKind};
use app::policies::Visitor;
use app::services::presentations;
use laravel::model::update;
use laravel::str::Uuid;
use laravel::testing::prelude::*;
use serde_json::{Value, json};
use support::presentations::{case, now, save, vector_of};
use support::raster::{elevation, raster_version};
use support::{dataset_of, grant, user};

fn ids(content: &Value) -> Vec<String> {
    let mut found = Vec::new();
    match content {
        Value::Object(fields) => {
            found.extend(fields.get("id").and_then(Value::as_str).map(str::to_owned));
            found.extend(fields.values().flat_map(ids));
        }
        Value::Array(values) => found.extend(values.iter().flat_map(ids)),
        _ => {}
    }

    found
}

#[laravel::test]
async fn a_new_one_is_a_draft_of_its_author(app: Application) -> laravel::Result<()> {
    let author = user().await?;
    app.post("/presentations")
        .form([("kind", "story"), ("title", "Rain")])
        .acting_as(&author)
        .await;
    let made = Presentation::query()
        .filter(Presentation::author_id.eq(author.id))
        .first_or_fail()
        .await?;
    assert_eq!(made.kind, PresentationKind::Story);
    assert_eq!(made.draft["title"], "Rain");
    assert!(made.published.is_none() && made.project_id.is_none() && !made.for_everyone);

    let list = app.get("/presentations").acting_as(&author).await.assert_inertia();
    list.equals("presentations.data.0.title", "Rain");
    for (kind, title) in [("poster", "Rain"), ("map", "")] {
        app.post("/presentations")
            .json(json!({ "kind": kind, "title": title }))
            .acting_as(&author)
            .await
            .assert_unprocessable();
    }

    Ok(())
}

/// An id such as “a” or “b” would tell a reader that something before it was left out.
#[laravel::test]
async fn new_parts_get_random_ids_and_are_still_named_right(app: Application) -> laravel::Result<()> {
    let it = case(PresentationKind::Story).await?;
    let version = it.version.id;
    let content = json!({
        "title": "Rain",
        "layers": [{ "id": "a", "version_id": version }, { "id": "b", "version_id": version, "title": "Upper" }],
        "sections": [{ "id": "c", "text": "Look.", "shown": ["b"], "steps": { "b": 0 },
            "chart": { "id": "d", "version_id": version, "question": {} } }],
    });
    let answer = save(&app, &it.made, &it.author, 0, &content).await;
    let answer = answer.assert_ok().json();
    let stored = &answer["content"];
    assert_eq!(answer["revision"], 1);
    assert_eq!(now(&it.made).await?.draft, *stored, "the answer is what is stored");

    let first = ids(stored);
    assert_eq!(first.len(), 4);
    assert!(first.iter().all(|id| id.len() == 16), "{first:?}");
    let upper = &stored["layers"][1];
    assert_eq!(upper["title"], "Upper");
    assert_eq!(stored["sections"][0]["shown"], json!([upper["id"]]));
    assert_eq!(
        stored["sections"][0]["steps"],
        json!({ upper["id"].as_str().expect("an id"): 0 })
    );

    // Those that are stored keep their ids, and a new one between them gets its own.
    let mut changed = stored.clone();
    let layers = changed["layers"].as_array_mut().expect("a list");
    layers.insert(1, json!({ "id": "a", "version_id": version }));
    let answer = save(&app, &it.made, &it.author, 1, &changed).await.assert_ok().json();
    let second = ids(&answer["content"]);
    assert_eq!(second.len(), 5);
    assert!(first.iter().all(|id| second.contains(id)));
    assert!(!second.contains(&"a".to_owned()));

    Ok(())
}

/// The answer to a save can get lost. The same request again gets the same answer, and not that the draft has changed.
#[laravel::test]
async fn a_save_sent_again_is_answered_as_saved(app: Application) -> laravel::Result<()> {
    let it = case(PresentationKind::Map).await?;
    let content = json!({ "title": "Rain", "layers": [{ "id": "new-1", "version_id": it.version.id }] });
    let first = save(&app, &it.made, &it.author, 0, &content).await.assert_ok().json();

    let made = now(&it.made).await?;
    let again = save(&app, &made, &it.author, 0, &content).await.assert_ok().json();
    assert_eq!(again, first);
    assert_eq!(now(&it.made).await?.revision, 1);

    let other = json!({ "title": "Snow", "layers": [{ "id": "new-1", "version_id": it.version.id }] });
    assert_eq!(save(&app, &made, &it.author, 0, &other).await.status(), 409);

    Ok(())
}

#[laravel::test]
async fn an_old_revision_changes_nothing(app: Application) -> laravel::Result<()> {
    let it = case(PresentationKind::Map).await?;
    save(&app, &it.made, &it.author, 0, &json!({ "title": "One" }))
        .await
        .assert_ok();
    let late = save(&app, &it.made, &it.author, 0, &json!({ "title": "Two" })).await;
    assert_eq!(late.status(), 409);
    let stored = now(&it.made).await?;
    assert_eq!((stored.revision, &stored.draft["title"]), (1, &json!("One")));

    Ok(())
}

/// Names of columns and values match only with their spaces, which Laravel would trim.
#[laravel::test]
async fn spaces_in_names_of_columns_stay(app: Application) -> laravel::Result<()> {
    let it = case(PresentationKind::Dashboard).await?;
    let content = json!({
        "title": "Rain",
        "layers": [{ "id": "a", "version_id": it.version.id, "style": { "type": "vector", "layers": [{
            "layer": "places", "colour": "#112233", "mode": "steps", "by": "people ",
            "stops": [{ "value": 5.0, "colour": "#445566", "label": null }], "label": "people ", "popup": ["people "],
        }] } }],
        "tiles": [{ "id": "b", "type": "bars", "chart": { "id": "c", "version_id": it.version.id, "question": {
            "group_by": ["people "], "filters": [{ "column": "country", "is": "equal", "value": " Austria " }],
        } } }],
    });
    let answer = save(&app, &it.made, &it.author, 0, &content).await.assert_ok().json();
    let stored = &answer["content"];
    assert_eq!(stored["layers"][0]["style"], content["layers"][0]["style"]);
    let question = &stored["tiles"][0]["chart"]["question"];
    assert_eq!(question["group_by"], json!(["people "]));
    assert_eq!(question["filters"][0]["value"], " Austria ");

    // What is stored can be sent again as it is.
    save(&app, &it.made, &it.author, 1, stored).await.assert_ok();

    Ok(())
}

/// A page sends a whole number as such, and the stored one has a point. They are the same stop.
#[laravel::test]
async fn a_whole_number_of_a_stop_reads_as_the_stored_one(app: Application) -> laravel::Result<()> {
    let it = case(PresentationKind::Map).await?;
    let content = json!({ "title": "Rain", "layers": [{ "id": "new-1", "version_id": it.version.id,
        "style": { "type": "vector", "layers": [{
            "layer": "places", "colour": "#112233", "mode": "steps", "by": "people ",
            "stops": [{ "value": 5, "colour": "#445566", "label": null }], "label": null, "popup": [],
        }] } }] });
    let first = save(&app, &it.made, &it.author, 0, &content).await.assert_ok().json();

    // The answer got lost, and the same request comes again.
    let made = now(&it.made).await?;
    let again = save(&app, &made, &it.author, 0, &content).await.assert_ok().json();
    assert_eq!(again, first);

    // The dataset is gone for its author, and they go on with the rest.
    it.version.clone().delete().await?;
    let mut renamed = first["content"].clone();
    renamed["title"] = json!("Snow");
    renamed["layers"][0]["style"]["layers"][0]["stops"][0]["value"] = json!(5);
    save(&app, &made, &it.author, 1, &renamed).await.assert_ok();

    Ok(())
}

#[laravel::test]
async fn a_wrong_content_is_refused_at_its_place(app: Application) -> laravel::Result<()> {
    let it = case(PresentationKind::Map).await?;
    let version = it.version.id;
    let layer = |more: Value| {
        let mut layer = json!({ "id": "a", "version_id": version });
        layer
            .as_object_mut()
            .expect("an object")
            .extend(more.as_object().expect("an object").clone());
        json!({ "title": "Rain", "layers": [layer] })
    };
    let eleven: Vec<_> = (0..11)
        .map(|id| json!({ "id": id.to_string(), "version_id": version }))
        .collect();
    let styled = |style: Value| layer(json!({ "style": style }));
    let vector = |more: Value| {
        let mut one = json!({ "layer": "places", "colour": null, "mode": "single", "by": null, "stops": [],
            "label": null, "popup": [] });
        one.as_object_mut()
            .expect("an object")
            .extend(more.as_object().expect("an object").clone());
        styled(json!({ "type": "vector", "layers": [one] }))
    };

    for (content, place) in [
        (json!({ "title": "Rain", "colour": "red" }), "content"),
        (layer(json!({ "colour": "red" })), "content.layers.0"),
        (json!({}), "content"),
        (json!({ "title": " " }), "content.title"),
        (json!({ "title": "x".repeat(256) }), "content.title"),
        (json!({ "title": "a\u{0}b" }), "content.title"),
        (
            json!({ "title": "Rain", "summary": "x".repeat(10_001) }),
            "content.summary",
        ),
        (json!({ "title": "Rain", "view": [10, 50, 5, 40] }), "content.view"),
        (json!({ "title": "Rain", "layers": eleven }), "content.layers"),
        (
            json!({ "title": "Rain", "layers": [
                { "id": "a", "version_id": version }, { "id": "a", "version_id": version },
            ] }),
            "content.title",
        ),
        (
            json!({ "title": "Rain", "sections": [{ "id": "a" }] }),
            "content.sections",
        ),
        (
            json!({ "title": "Rain", "tiles": [{ "id": "a", "type": "text" }] }),
            "content.tiles",
        ),
        (layer(json!({ "opacity": 1.5 })), "content.layers.0.opacity"),
        (layer(json!({ "step": 1 })), "content.layers.0.step"),
        (layer(json!({ "off": ["roads"] })), "content.layers.0.off"),
        (
            styled(json!({ "type": "ramp", "min": 0, "max": 1, "ramp": "viridis" })),
            "content.layers.0.style",
        ),
        (
            styled(json!({ "type": "vector", "layers": [], "extra": 1 })),
            "content.layers.0.style",
        ),
        (vector(json!({ "label": "missing" })), "content.layers.0.style"),
        (
            vector(json!({ "mode": "categories", "by": "country",
                "stops": [{ "value": "x".repeat(256), "colour": "#112233", "label": null }] })),
            "content.layers.0.style",
        ),
        (vector(json!({ "colour": "url(x)" })), "content.layers.0.style"),
    ] {
        let answer = save(&app, &it.made, &it.author, 0, &content).await;
        assert_eq!(answer.status(), 422, "{content}");
        let errors = answer.json()["errors"].clone();
        let places: Vec<_> = errors.as_object().expect("the errors").keys().collect();
        assert!(
            places.iter().any(|found| found.starts_with(place)),
            "{content}: {places:?}"
        );
    }
    let stored = now(&it.made).await?;
    assert_eq!((stored.revision, stored.draft), (0, json!({ "title": "Rain" })));

    // What a layer of one colour does not use is not kept.
    let unused = vector(json!({ "by": "missing", "stops": [{ "value": 1, "colour": "#112233", "label": null }] }));
    let answer = save(&app, &it.made, &it.author, 0, &unused).await.assert_ok().json();
    let style = &answer["content"]["layers"][0]["style"]["layers"][0];
    assert_eq!((&style["by"], &style["stops"]), (&json!(null), &json!([])));

    let broken = app
        .put(format!("/presentations/{}/draft", it.made.id))
        .header("content-type", "application/json")
        .header("accept", "application/json")
        .body("{\"revision\": 0, ")
        .acting_as(&it.author)
        .await;
    assert_eq!(broken.status(), 400);

    Ok(())
}

#[laravel::test]
async fn sections_and_tiles_are_checked(app: Application) -> laravel::Result<()> {
    let story = case(PresentationKind::Story).await?;
    let board = case(PresentationKind::Dashboard).await?;
    let (_dir, file) = elevation();
    let raster = raster_version(&app, &dataset_of(&board.author).await?, &file).await?;
    let chart = |version: Uuid, question: Value| json!({ "id": "c", "version_id": version, "question": question });
    let tile = |more: Value| {
        let mut tile = json!({ "id": "a", "type": "number" });
        tile.as_object_mut()
            .expect("an object")
            .extend(more.as_object().expect("an object").clone());
        json!({ "title": "Rain", "tiles": [tile] })
    };
    let section = |more: Value| json!({ "title": "Rain", "sections": [more] });

    for (it, content) in [
        (&story, section(json!({ "id": "a", "shown": ["missing"] }))),
        (&story, section(json!({ "id": "a", "steps": { "missing": 1 } }))),
        (
            &story,
            json!({ "title": "Rain", "layers": [{ "id": "b", "version_id": story.version.id }],
                "sections": [{ "id": "a", "steps": { "b": 1 } }] }),
        ),
        (&story, section(json!({ "id": "a", "photo": { "image_id": "x" } }))),
        (&board, tile(json!({}))),
        (
            &board,
            tile(json!({ "type": "text", "chart": chart(board.version.id, json!({})) })),
        ),
        (&board, tile(json!({ "type": "map", "text": "No" }))),
        (
            &board,
            tile(json!({ "chart": chart(board.version.id, json!({ "layer": 2 })) })),
        ),
        (
            &board,
            tile(json!({ "chart": chart(board.version.id, json!({ "colums": [] })) })),
        ),
        (&board, tile(json!({ "chart": chart(raster.id, json!({})) }))),
        (
            &board,
            json!({ "title": "Rain", "tiles": [{ "id": "a", "type": "map" }, { "id": "b", "type": "map" }] }),
        ),
    ] {
        let answer = save(&app, &it.made, &it.author, 0, &content).await;
        assert_eq!(answer.status(), 422, "{content}");
    }

    Ok(())
}

/// Otherwise a page would have to guess what to draw, and a line would join groups that do not follow each other.
#[laravel::test]
async fn a_chart_has_the_question_that_it_can_draw(app: Application) -> laravel::Result<()> {
    let it = case(PresentationKind::Dashboard).await?;
    let story = case(PresentationKind::Story).await?;
    let (all, groups) = (json!({}), json!({ "group_by": ["country"] }));
    let in_order = json!({ "group_by": [{ "column": "people ", "step": 10 }], "in_order": true });
    let two = json!({ "group_by": ["country", "people "], "in_order": true });
    let count = json!({ "of": "count", "column": "country" });
    let results = json!({ "group_by": ["country"], "summaries": [count, count] });

    let mut wrong = Vec::new();
    for (kind, fitting) in [
        (Some("number"), vec![&all]),
        (Some("bars"), vec![&groups, &in_order]),
        (Some("line"), vec![&in_order]),
        (None, vec![&all, &groups, &in_order]),
    ] {
        for question in [&all, &groups, &in_order, &two, &results] {
            let (it, place) = if kind.is_some() {
                (&it, "tiles")
            } else {
                (&story, "sections")
            };
            let mut part = json!({ "id": "a", "chart": {
                "id": "b", "version_id": it.version.id, "question": question,
            } });
            if let Some(kind) = kind {
                part["type"] = json!(kind);
            }
            let mut content = json!({ "title": "Rain" });
            content[place] = json!([part]);
            let revision = now(&it.made).await?.revision;
            let status = save(&app, &it.made, &it.author, revision, &content).await.status();
            if (status == 200) != fitting.contains(&question) {
                wrong.push(format!("{kind:?} {question}: {status}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));

    Ok(())
}

/// Which colours a raster takes is only in its file.
#[laravel::test]
async fn a_style_is_checked_against_the_raster_too(app: Application) -> laravel::Result<()> {
    let it = case(PresentationKind::Map).await?;
    let (_dir, file) = elevation();
    let version = raster_version(&app, &dataset_of(&it.author).await?, &file).await?;
    let styled = |min: f64| {
        json!({ "title": "Rain", "layers": [{ "id": "a", "version_id": version.id,
            "style": { "type": "ramp", "min": min, "max": 900.0, "ramp": "magma" } }] })
    };
    save(&app, &it.made, &it.author, 0, &styled(1000.0))
        .await
        .assert_unprocessable();
    save(&app, &it.made, &it.author, 0, &styled(100.0)).await.assert_ok();

    Ok(())
}

/// The answer does not tell whether a version exists that the author may not open.
#[laravel::test]
async fn a_hidden_version_is_refused_like_a_missing_one(app: Application) -> laravel::Result<()> {
    let it = case(PresentationKind::Dashboard).await?;
    let hidden = vector_of(&dataset_of(&user().await?).await?).await?;
    let style = json!({ "type": "vector", "layers": [{ "layer": "no such", "colour": null, "mode": "single",
        "by": null, "stops": [], "label": null, "popup": [] }] });
    let mut answers = Vec::new();
    for version in [hidden.id, laravel::str::uuid7()] {
        let content = json!({
            "title": "Rain",
            "layers": [{ "id": "a", "version_id": version, "style": style, "off": ["no such"], "step": 7 }],
            "tiles": [{ "id": "b", "type": "number",
                "chart": { "id": "c", "version_id": version, "question": { "layer": 9 } } }],
        });
        let answer = save(&app, &it.made, &it.author, 0, &content).await;
        answers.push(answer.assert_unprocessable().text());
    }
    assert_eq!(answers[0], answers[1]);

    Ok(())
}

#[laravel::test]
async fn the_editor_learns_which_columns_a_chart_can_ask_about(app: Application) -> laravel::Result<()> {
    let it = case(PresentationKind::Dashboard).await?;
    let mut version = vector_of(&dataset_of(&it.author).await?).await?;
    let mut meta = version.meta.clone().expect("a vector file has facts");
    let columns = [
        ("name ", "String"),
        ("people", "Integer64"),
        ("rain", "Real"),
        ("day", "Date"),
        ("seen", "DateTime"),
        ("is_wet", "Boolean"),
        ("scan", "Binary"),
        ("codes", "StringList"),
    ];
    let columns: Vec<Value> = columns.map(|(name, kind)| json!({ "name": name, "type": kind })).into();
    meta["layers"][0]["source"]["columns"] = json!(columns);
    let without_table = meta["layers"][0].clone();
    meta["layers"].as_array_mut().expect("a list").push(without_table);
    meta["tables"] = json!(1);
    update!(version { meta: meta }).await?;
    let layers = json!([{ "id": "a", "version_id": version.id }]);
    save(
        &app,
        &it.made,
        &it.author,
        0,
        &json!({ "title": "Rain", "layers": layers }),
    )
    .await
    .assert_ok();

    let page = app
        .get(format!("/presentations/{}/edit", it.made.id))
        .acting_as(&it.author)
        .await;
    let shown = json!([
        { "name": "name ", "type": "text" },
        { "name": "people", "type": "integer" },
        { "name": "rain", "type": "number" },
        { "name": "day", "type": "date" },
        { "name": "seen", "type": "time" },
        { "name": "is_wet", "type": "boolean" },
    ]);
    page.assert_inertia().equals(
        "tables",
        json!({ (version.id.to_string()): [{ "layer": 1, "name": "places", "columns": shown }] }),
    );

    Ok(())
}

/// Losing access to a dataset does not stop the author from saving, but gives them nothing new of it.
#[laravel::test]
async fn an_author_goes_on_without_access_to_a_dataset(app: Application) -> laravel::Result<()> {
    let it = case(PresentationKind::Dashboard).await?;
    let lent = dataset_of(&user().await?).await?;
    let version = vector_of(&lent).await?;
    let access = grant(&lent, &it.author, None).await?;
    let content = json!({
        "title": "Rain",
        "layers": [{ "id": "a", "version_id": version.id }],
        "tiles": [{ "id": "b", "type": "number", "chart": { "id": "c", "version_id": version.id, "question": {} } }],
    });
    let answer = save(&app, &it.made, &it.author, 0, &content).await.assert_ok().json();
    access.delete().await?;

    let mut content = answer["content"].clone();
    content["title"] = json!("Snow");
    content["layers"][0]["opacity"] = json!(0.5);
    let answer = save(&app, &it.made, &it.author, 1, &content).await.assert_ok().json();

    let stored = &answer["content"];
    let mut asks_more = stored.clone();
    asks_more["tiles"][0]["chart"]["question"] = json!({ "layer": 1 });
    let mut looks_new = stored.clone();
    looks_new["layers"][0]["off"] = json!(["places"]);
    let mut again = stored.clone();
    again["layers"]
        .as_array_mut()
        .expect("a list")
        .push(json!({ "id": "x", "version_id": version.id }));
    for content in [asks_more, looks_new, again] {
        save(&app, &it.made, &it.author, 2, &content)
            .await
            .assert_unprocessable();
    }

    // The editor learns which dataset is gone by finding nothing about it.
    let page = app
        .get(format!("/presentations/{}/edit", it.made.id))
        .acting_as(&it.author)
        .await;
    page.assert_inertia()
        .equals("sources", json!([]))
        .equals("tables", json!({}));
    assert!(!page.text().contains(&lent.id.to_string()));

    Ok(())
}

#[laravel::test]
async fn turning_assistants_off_also_stops_the_last_one(app: Application) -> laravel::Result<()> {
    let it = case(PresentationKind::Map).await?;
    let mut made = now(&it.made).await?;
    update!(made {
        drafted_through: Some(7_i64)
    })
    .await?;
    for open in [true, false] {
        app.put(format!("/presentations/{}/assistants", made.id))
            .json(json!({ "open": open }))
            .acting_as(&it.author)
            .await;
        let stored = now(&made).await?;
        assert_eq!(
            (stored.open_to_assistants, stored.drafted_through.is_some()),
            (open, open)
        );
    }

    // A change in the browser is the author's own, which the assistant has not seen.
    update!(made {
        drafted_through: Some(8_i64)
    })
    .await?;
    save(&app, &made, &it.author, 0, &json!({ "title": "Mine" }))
        .await
        .assert_ok();
    assert_eq!(now(&made).await?.drafted_through, None);

    Ok(())
}

/// Two requests that both passed the first check: the second finds the draft changed once it holds it.
#[laravel::test]
async fn of_two_changes_at_once_one_is_kept(app: Application) -> laravel::Result<()> {
    let it = case(PresentationKind::Map).await?;
    let visitor = Visitor::in_browser(Some(it.author.clone()));
    let loaded = now(&it.made).await?;
    let (tiles, files) = (app.resolve().await, app.resolve().await);
    let change = |title: &str| {
        let body = json!({ "revision": 0, "content": { "title": title } }).to_string();
        app::services::presentation_checks::read(body.as_bytes())
    };
    presentations::save(&visitor, &loaded, change("One")?, &tiles, &files).await?;
    let second = presentations::save(&visitor, &loaded, change("Two")?, &tiles, &files).await;
    assert!(second.is_err());
    assert_eq!(now(&it.made).await?.draft["title"], "One");

    Ok(())
}
