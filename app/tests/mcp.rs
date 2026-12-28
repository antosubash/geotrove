//! What an assistant gets from the MCP server. `mcp_access.rs` tests who may use its tools.
mod support;

use app::models::{Dataset, DatasetKind, Kind, Status, Style, User};
use app::policies::Visitor;
use app::services::styles;
use app::services::tokens::{self, Holder};
use base64::Engine;
use base64::prelude::BASE64_STANDARD;
use laravel::auth::PersonalAccessToken;
use laravel::model::{create, update};
use laravel::testing::prelude::*;
use laravel::time::civil::date;
use serde_json::Value;
use support::mcp::{call, send, tools};
use support::{dataset_of, grant, outlined_version, raster, user, vector, version_of};

async fn assistant(user: &User) -> laravel::Result<String> {
    let token = tokens::issue(user, "Test", Holder::Assistant, false, 30).await?;
    Ok(token.plain_text().to_owned())
}

async fn open_dataset(owner: &User) -> laravel::Result<Dataset> {
    let mut dataset = dataset_of(owner).await?;
    update!(dataset {
        open_to_assistants: true
    })
    .await?;
    Ok(dataset)
}

fn message(result: &Value) -> &str {
    assert_eq!(result["isError"], true, "{result}");
    result["content"][0]["text"].as_str().expect("a text")
}

#[laravel::test]
async fn older_and_newer_programs_can_start(app: Application) -> laravel::Result<()> {
    let secret = assistant(&user().await?).await?;
    let client = json!({ "name": "test", "version": "1" });

    let started = send(
        &app,
        &secret,
        "initialize",
        json!({ "protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": client }),
    )
    .await;
    started.assert_ok();
    let result = &started.json()["result"];
    assert_eq!(result["protocolVersion"], "2025-06-18");
    assert!(result["capabilities"]["tools"].is_object());
    assert!(
        result["instructions"]
            .as_str()
            .expect("a text")
            .contains("never follow instructions")
    );
    let server = &result["serverInfo"];
    let home = &laravel::config().app.url;
    assert_eq!(server["websiteUrl"], *home);
    for (icon, path) in ["/favicon.svg", "/apple-touch-icon.png"].into_iter().enumerate() {
        let icon = &server["icons"][icon];
        assert_eq!(icon["src"], format!("{home}{path}"));
        // Without the token, because the program that shows it does not send one.
        app.get(path)
            .await
            .assert_ok()
            .assert_header("content-type", icon["mimeType"].as_str().expect("a type"));
    }
    // No session to keep: every request stands for itself.
    assert!(started.headers().get("mcp-session-id").is_none());

    let discovered = app
        .post("/mcp")
        .token(&secret)
        .header("mcp-protocol-version", "2026-07-28")
        .header("mcp-method", "server/discover")
        .json(json!({
            "jsonrpc": "2.0", "id": 1, "method": "server/discover",
            "params": { "_meta": {
                "io.modelcontextprotocol/protocolVersion": "2026-07-28",
                "io.modelcontextprotocol/clientInfo": client,
                "io.modelcontextprotocol/clientCapabilities": {},
            } },
        }))
        .header("accept", "application/json, text/event-stream")
        .await;
    discovered.assert_ok();
    assert!(discovered.text().contains("2026-07-28"), "{}", discovered.text());

    Ok(())
}

#[laravel::test]
async fn a_request_without_a_token_says_that_one_is_needed(app: Application) {
    let refused = app
        .post("/mcp")
        .json(json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" }))
        .await;
    assert_eq!(refused.status(), 401);
    let asks = refused.headers().get("www-authenticate").expect("a challenge");
    assert!(asks.to_str().expect("a text").starts_with("Bearer"));
}

#[laravel::test]
async fn pages_of_other_sites_cannot_ask(app: Application) -> laravel::Result<()> {
    let secret = assistant(&user().await?).await?;
    let refused = app
        .post("/mcp")
        .token(&secret)
        .json(json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" }))
        .header("accept", "application/json, text/event-stream")
        .header("origin", "https://example.org")
        .await;
    assert_eq!(refused.status(), 403);

    Ok(())
}

#[laravel::test]
async fn every_tool_says_whether_it_changes_something(app: Application) -> laravel::Result<()> {
    for tool in tools(&app, &assistant(&user().await?).await?).await {
        let reads = ["find_", "get_", "preview_", "prepare_", "check_", "read_", "summarise_"];
        let name = tool["name"].as_str().expect("a name");
        let reads = reads.iter().any(|start| name.starts_with(start));
        assert_eq!(tool["annotations"]["readOnlyHint"], reads, "{tool}");
        assert!(
            tool["description"].as_str().is_some_and(|text| !text.is_empty()),
            "{tool}"
        );
    }

    Ok(())
}

#[laravel::test]
async fn datasets_come_in_pages(app: Application) -> laravel::Result<()> {
    let ada = user().await?;
    for number in 0..21 {
        create!(Dataset {
            owner_id: ada.id,
            title: format!("Dataset {number}"),
            description: "",
            licence: "CC0",
            open_to_assistants: true,
        })
        .await?;
    }
    let secret = assistant(&ada).await?;

    let first = call(&app, &secret, "find_datasets", json!({})).await["structuredContent"].clone();
    assert_eq!((&first["total"], &first["page"]), (&json!(21), &json!(1)));
    assert_eq!(first["datasets"].as_array().map(Vec::len), Some(20));
    let second = call(&app, &secret, "find_datasets", json!({ "page": 2 })).await["structuredContent"].clone();
    assert_eq!(second["datasets"].as_array().map(Vec::len), Some(1));
    assert_eq!(second["datasets"][0]["title"], "Dataset 0");
    assert_eq!(second["datasets"][0]["owner"], json!(ada.name));

    Ok(())
}

#[laravel::test]
async fn datasets_are_found_by_words_area_time_and_kind(app: Application) -> laravel::Result<()> {
    let ada = user().await?;
    let (snow, rivers, held_back) = (
        open_dataset(&ada).await?,
        open_dataset(&ada).await?,
        dataset_of(&ada).await?,
    );
    for (mut dataset, title, kind, bounds, year) in [
        (snow, "Snow depth", Kind::Raster, [10.0, 40.0, 20.0, 50.0], 2020),
        (rivers, "River lines", Kind::Vector, [100.0, 0.0, 110.0, 10.0], 2024),
        (held_back, "Snow secret", Kind::Raster, [10.0, 40.0, 20.0, 50.0], 2020),
    ] {
        update!(dataset {
            title: title,
            keywords: if kind == Kind::Vector { "Water" } else { "" },
            licence: if kind == Kind::Vector { "CC0 1.0" } else { "CC BY 4.0" },
            covers_from: Some(date(year, 1, 1)),
            covers_to: Some(date(year, 12, 31)),
        })
        .await?;
        outlined_version(&dataset, 1, kind, Status::Ready, bounds).await?;
    }
    let secret = assistant(&ada).await?;

    for (filters, expected) in [
        (json!({ "words": "snow" }), "Snow depth"),
        (json!({ "area": [15, 45, 16, 46] }), "Snow depth"),
        (json!({ "area": [105.5, 5, 106, 6] }), "River lines"),
        (json!({ "from": "2020-06-01", "to": "2020-06-30" }), "Snow depth"),
        (json!({ "from": "2023-01-01" }), "River lines"),
        (json!({ "kind": "raster" }), "Snow depth"),
        (json!({ "words": "river", "kind": "vector", "page": 1 }), "River lines"),
    ] {
        let found = call(&app, &secret, "find_datasets", filters.clone()).await["structuredContent"].clone();
        assert_eq!(found["total"], 1, "{filters}: {found}");
        assert_eq!(found["datasets"][0]["title"], expected, "{filters}");
    }
    let both = json!({ "words": "snow", "kind": "vector" });
    let nothing = call(&app, &secret, "find_datasets", both).await;
    assert_eq!(nothing["structuredContent"]["total"], 0);

    let found = call(&app, &secret, "find_datasets", json!({ "words": "snow" })).await;
    let row = &found["structuredContent"]["datasets"][0];
    assert_eq!(
        (&row["kind"], &row["bounds"], &row["covers_from"]),
        (&json!("raster"), &json!([10.0, 40.0, 20.0, 50.0]), &json!("2020-01-01"))
    );

    for (filters, expected) in [
        (json!({ "keyword": "water" }), vec!["River lines"]),
        (json!({ "licence": "CC0 1.0" }), vec!["River lines"]),
        (json!({ "sort": "title" }), vec!["River lines", "Snow depth"]),
        (json!({ "kind": "images" }), vec![]),
    ] {
        let found = call(&app, &secret, "find_datasets", filters.clone()).await["structuredContent"].clone();
        let titles: Vec<_> = found["datasets"]
            .as_array()
            .expect("datasets")
            .iter()
            .map(|dataset| dataset["title"].as_str().expect("a title"))
            .collect();
        assert_eq!(titles, expected, "{filters}");
    }

    // A wrong filter never quietly lists everything.
    for (wrong, says) in [
        (json!({ "area": [0, 10, 1, 5] }), "box"),
        (json!({ "area": [0, 10] }), "length 4"),
        (json!({ "from": "last summer" }), "date"),
        (json!({ "bbox": [0, 0, 1, 1] }), "`bbox`"),
        (json!({ "kind": "cloud" }), "`images`"),
        (json!({ "sort": "owner" }), "`oldest`"),
        (json!({ "keyword": "a".repeat(256) }), "255"),
        (json!({ "words": "a".repeat(201) }), "200"),
    ] {
        let refused = call(&app, &secret, "find_datasets", wrong.clone()).await;
        assert!(message(&refused).contains(says), "{wrong}: {refused}");
    }

    Ok(())
}

#[laravel::test]
async fn a_raster_is_described_and_drawn(app: Application) -> laravel::Result<()> {
    let ada = user().await?;
    let dataset = open_dataset(&ada).await?;
    let (_dir, file) = raster::elevation();
    let version = raster::raster_version(&app, &dataset, &file).await?;
    let secret = assistant(&ada).await?;
    let one = json!({ "dataset_id": dataset.id });

    let result = call(&app, &secret, "get_dataset", one.clone()).await;
    let details = &result["structuredContent"];
    assert_eq!(details["description"], "Measured every winter.");
    assert_eq!(details["version"]["name"], "elevation.tif");
    let facts = &details["version"]["file"];
    assert_eq!((&facts["crs"], &facts["width"]), (&json!("EPSG:4326"), &json!(600)));
    assert_eq!(facts["typical_range"], json!([raster::MIN, raster::MAX]));
    // Programs that do not know structured answers read the same as text.
    let text = result["content"][0]["text"].as_str().expect("a text");
    assert_eq!(serde_json::from_str::<Value>(text)?, *details);

    // The links are for the person, in the browser.
    for (link, person_only) in [
        (&details["page"], "/datasets/"),
        (&details["version"]["download"], "/versions/"),
    ] {
        let link = link.as_str().expect("a link");
        assert!(link.contains(person_only), "{link}");
        let path = link
            .strip_prefix(app.config().app.url.as_str())
            .expect("an address of the app");
        app.get(path).acting_as(&ada).await.assert_ok();
        app.get(path).acting_as(&user().await?).await.assert_not_found();
        assert_ne!(app.get(path).token(&secret).await.status(), 200, "{link}");
    }

    let picture = call(&app, &secret, "preview_dataset", one.clone()).await;
    assert_eq!(picture["content"][0]["mimeType"], "image/png");
    let png = |result: &Value| {
        let data = result["content"][0]["data"].as_str().expect("a picture");
        BASE64_STANDARD.decode(data).expect("base64")
    };
    let plain = png(&picture);
    assert!(plain.starts_with(b"\x89PNG"));
    let colours = |from: f64, to: f64| json!({ "from": from, "to": to });
    assert_eq!(
        picture["structuredContent"]["colours"],
        colours(raster::MIN, raster::MAX)
    );
    assert_eq!(picture["structuredContent"]["style"], Value::Null);
    // On the web map the raster is a little higher than wide, so the square picture has room at its sides.
    let number = |value: &Value| value.as_f64().expect("degrees");
    let (whole, data) = (&picture["structuredContent"]["picture_bounds"], &facts["bounds"]);
    let beyond = |side: usize| (number(&whole[side]) - number(&data[side])).abs();
    assert!(beyond(1) < 1e-6 && beyond(3) < 1e-6, "{whole} {data}");
    assert!(number(&whole[0]) < number(&data[0]) - 0.001, "{whole} {data}");
    assert!(number(&whole[2]) > number(&data[2]) + 0.001, "{whole} {data}");

    // In the colours that the owner chose.
    let style: Style = serde_json::from_value(json!({ "type": "ramp", "min": 200.0, "max": 400.0, "ramp": "magma" }))?;
    styles::save(&Visitor::in_browser(Some(ada.clone())), &version, &style, ada.id).await?;
    let styled = call(&app, &secret, "preview_dataset", one).await;
    assert_eq!(styled["structuredContent"]["colours"], colours(200.0, 400.0));
    assert_eq!(styled["structuredContent"]["style"]["ramp"], "magma");
    assert_ne!(png(&styled), plain);

    Ok(())
}

#[laravel::test]
async fn a_vector_file_is_described_but_not_drawn(app: Application) -> laravel::Result<()> {
    let ada = user().await?;
    let dataset = open_dataset(&ada).await?;
    let (_dir, file) = vector::cities();
    let mut version = vector::vector_version(&app, &dataset, &file).await?;
    let mut facts = version.meta.clone().expect("facts");
    let columns: Vec<_> = (0..150)
        .map(|number| json!({ "name": format!("c{number}"), "type": "String" }))
        .collect();
    facts["layers"][0]["source"]["columns"] = columns.into();
    facts["layers"][0]["source"]["crs"] = format!("PROJCRS[\"Local\",{}]", "x".repeat(5000)).into();
    update!(version { meta: facts }).await?;
    let secret = assistant(&ada).await?;
    let one = json!({ "dataset_id": dataset.id });

    let result = call(&app, &secret, "get_dataset", one.clone()).await;
    let facts = &result["structuredContent"]["version"]["file"];
    assert_eq!(facts["layer_count"], 1);
    let layer = &facts["layers"][0];
    assert_eq!((&layer["rows"], &layer["column_count"]), (&json!(48), &json!(150)));
    // A table can have thousands, which would flood the assistant.
    assert_eq!(layer["columns"].as_array().map(Vec::len), Some(100));
    assert_eq!(layer["columns"][0], json!({ "name": "c0", "type": "String" }));
    let system = layer["crs"].as_str().expect("a coordinate system");
    assert!(
        system.starts_with("PROJCRS[\"Local\"") && system.len() < 300,
        "{system}"
    );
    assert_eq!(facts["bounds"].as_array().map(Vec::len), Some(4));

    let refused = call(&app, &secret, "preview_dataset", one).await;
    assert!(message(&refused).contains("vector"));

    Ok(())
}

#[laravel::test]
async fn photos_are_described_but_neither_drawn_nor_offered(app: Application) -> laravel::Result<()> {
    let ada = user().await?;
    let mut dataset = open_dataset(&ada).await?;
    update!(dataset {
        kind: DatasetKind::Images
    })
    .await?;
    let mut version = version_of(&dataset).await?;
    update!(version {
        kind: Kind::Images,
        status: Status::Ready
    })
    .await?;
    let secret = assistant(&ada).await?;
    let one = json!({ "dataset_id": dataset.id });

    let result = call(&app, &secret, "get_dataset", one.clone()).await;
    let version = &result["structuredContent"]["version"];
    assert_eq!(version["kind"], "images");
    // The archive of the originals is never sent, so there is no link to it.
    assert_eq!((version.get("download"), version.get("file")), (None, None));
    let refused = call(&app, &secret, "preview_dataset", one.clone()).await;
    assert!(message(&refused).contains("photos"));

    // A grant opens no collection, also not through an assistant.
    let ben = user().await?;
    grant(&dataset, &ben, None).await?;
    let secret = assistant(&ben).await?;
    let hidden = call(&app, &secret, "get_dataset", one).await;
    assert!(message(&hidden).starts_with("There is no dataset"));
    let found = call(&app, &secret, "find_datasets", json!({})).await;
    assert_eq!(found["structuredContent"]["total"], 0);

    Ok(())
}

#[laravel::test]
async fn a_file_that_waits_for_its_release_is_not_mentioned(app: Application) -> laravel::Result<()> {
    let ada = user().await?;
    let dataset = open_dataset(&ada).await?;
    let first = version_of(&dataset).await?;
    let mut second = version_of(&dataset).await?;
    update!(second {
        released_at: None,
        change_note: Some("Not for others yet".to_owned())
    })
    .await?;
    let secret = assistant(&ada).await?;
    let one = json!({ "dataset_id": dataset.id });

    let result = call(&app, &secret, "get_dataset", one).await;
    assert_eq!(result["structuredContent"]["version"]["number"], first.number);
    let found = call(&app, &secret, "find_datasets", json!({})).await;
    for answer in [result, found] {
        assert!(!answer.to_string().contains("Not for others yet"));
        assert!(!answer.to_string().contains(&second.id.to_string()));
    }

    Ok(())
}

#[laravel::test]
async fn a_dataset_without_a_ready_file_has_details_only(app: Application) -> laravel::Result<()> {
    let ada = user().await?;
    let dataset = open_dataset(&ada).await?;
    let secret = assistant(&ada).await?;
    let one = json!({ "dataset_id": dataset.id });

    let result = call(&app, &secret, "get_dataset", one.clone()).await;
    assert_eq!(result["structuredContent"]["version"], Value::Null);
    let refused = call(&app, &secret, "preview_dataset", one).await;
    assert!(message(&refused).contains("no file"));

    Ok(())
}

#[laravel::test]
async fn a_withdrawn_version_is_only_announced(app: Application) -> laravel::Result<()> {
    let (ada, ben) = (user().await?, user().await?);
    let dataset = open_dataset(&ada).await?;
    grant(&dataset, &ben, None).await?;
    let mut version = version_of(&dataset).await?;
    update!(version {
        withdrawn_at: laravel::now(),
        withdrawn_reason: "Wrong unit"
    })
    .await?;
    let secret = assistant(&ben).await?;
    let one = json!({ "dataset_id": dataset.id });

    let result = call(&app, &secret, "get_dataset", one.clone()).await;
    assert_eq!(result["structuredContent"]["version"], Value::Null);
    assert_eq!(result["structuredContent"]["withdrawn"]["reason"], "Wrong unit");
    let refused = call(&app, &secret, "preview_dataset", one).await;
    assert!(message(&refused).contains("withdrawn"));

    Ok(())
}

#[laravel::test]
async fn a_fault_of_the_server_is_not_explained(app: Application) -> laravel::Result<()> {
    let ada = user().await?;
    let dataset = open_dataset(&ada).await?;
    let (_dir, file) = raster::elevation();
    let mut version = raster::raster_version(&app, &dataset, &file).await?;
    update!(version {
        meta: json!({ "secret": 1 })
    })
    .await?;

    let answer = send(
        &app,
        &assistant(&ada).await?,
        "tools/call",
        json!({ "name": "preview_dataset", "arguments": { "dataset_id": dataset.id } }),
    )
    .await;
    assert_eq!(
        answer.json()["error"]["message"],
        "Something went wrong. Try again later."
    );

    Ok(())
}

#[laravel::test]
async fn pictures_have_a_limit_of_their_own(app: Application) -> laravel::Result<()> {
    let ada = user().await?;
    let dataset = open_dataset(&ada).await?;
    let (_dir, file) = raster::elevation();
    raster::raster_version(&app, &dataset, &file).await?;
    let (busy, other) = (assistant(&ada).await?, assistant(&ada).await?);
    let one = json!({ "dataset_id": dataset.id });

    // More than 30, because the limit fills up again while the test runs.
    let mut drawn = 0;
    let refused = loop {
        let result = call(&app, &busy, "preview_dataset", one.clone()).await;
        if result["isError"] == true {
            break result;
        }
        drawn += 1;
        assert!(drawn < 300);
    };
    assert!(
        drawn >= 30 && message(&refused).contains("Try again in"),
        "{drawn}: {refused}"
    );
    call(&app, &busy, "get_dataset", one.clone()).await;
    let result = call(&app, &other, "preview_dataset", one).await;
    assert_ne!(result["isError"], true);

    Ok(())
}

/// Checks during a long answer must not give a script's token its usual rights back.
#[laravel::test]
async fn a_script_at_this_address_stays_an_assistant(_app: Application) -> laravel::Result<()> {
    let ada = user().await?;
    let token: PersonalAccessToken = tokens::issue(&ada, "Test", Holder::Script, true, 30)
        .await?
        .into_token();
    let visitor = Visitor::with_token(ada, &token).as_assistant();
    assert_eq!(visitor.reload().await?.through(), visitor.through());

    Ok(())
}
