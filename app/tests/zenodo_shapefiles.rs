//! Imports of records that list the files of a shapefile one by one.

mod support;

use std::io::{Cursor, Read};

use app::jobs::{ConvertVersion, ImportZenodo};
use app::models::{Attachment, DatasetVersion, Kind, Status, ZenodoImport};
use app::services::imports::{self, Use};
use app::services::large_files::LargeFiles;
use app::services::zenodo::File;
use app::services::zenodo_bundle::{self, Shapefile};
use laravel::http::client::{self, HttpFake};
use laravel::model::update;
use laravel::stream::StreamExt;
use laravel::testing::prelude::*;
use laravel::{queue, storage};
use md5::{Digest, Md5};
use serde_json::Value;
use support::user;
use zip::ZipArchive;

const COUNTRIES: &[u8] = include_bytes!("../../tests/data/countries.shp.zip");
const RECORD: &str = include_str!("fixtures/zenodo-record.json");
const ID: i64 = 7_254_221;
const PAGE: &str = "/imports/zenodo";
const STEM: &str = "ne_110m_admin_0_countries";

/// The files of the shapefile in `countries.shp.zip`, and one more.
fn files() -> Vec<(String, Vec<u8>)> {
    let mut archive = ZipArchive::new(Cursor::new(COUNTRIES)).unwrap();
    let mut files = vec![("readme.txt".to_owned(), b"About.".to_vec())];
    for ending in ["shp", "shx", "dbf", "prj", "cpg"] {
        let mut content = Vec::new();
        let name = format!("{STEM}.{ending}");
        archive.by_name(&name).unwrap().read_to_end(&mut content).unwrap();
        files.push((name, content));
    }
    files
}

/// A Zenodo with one record of these files. `sent` may change what arrives of one.
fn zenodo(files: &[(String, Vec<u8>)], sent: impl Fn(&str, &[u8]) -> Vec<u8>) -> HttpFake {
    let md5 = |bytes: &[u8]| -> String { Md5::digest(bytes).iter().map(|byte| format!("{byte:02x}")).collect() };
    let mut record: Value = serde_json::from_str(RECORD).unwrap();
    record["id"] = json!(ID);
    record["files"] = files
        .iter()
        .map(|(name, content)| json!({"key": name, "size": content.len(), "checksum": format!("md5:{}", md5(content))}))
        .collect();
    let mut fake = client::fake();
    for (name, content) in files {
        let url = format!("https://zenodo.org/api/records/{ID}/files/{name}/content");
        fake = fake.with(&url, client::response().body(sent(name, content)));
    }
    fake.with(&format!("https://zenodo.org/api/records/{ID}"), record)
        .prevent_stray_requests()
}

#[laravel::test]
async fn the_page_offers_the_files_of_a_shapefile_as_one_map(app: Application) -> laravel::Result<()> {
    let files = files();
    let _zenodo = zenodo(&files, |_, content| content.to_vec());

    let shown = app
        .get(format!("{PAGE}?record={ID}"))
        .acting_as(&user().await?)
        .await
        .assert_inertia();

    shown
        .equals("record.files.0.name", format!("{STEM}.shp"))
        .equals("record.files.0.use", "map")
        .equals("record.files.0.with.0", format!("{STEM}.shx"))
        .equals("record.files.0.with.3", format!("{STEM}.cpg"));
    let uses: Vec<_> = shown.page().props["record"]["files"]
        .as_array()
        .unwrap()
        .iter()
        .map(|file| file["use"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(uses, ["map", "attachment", "part", "part", "part", "part"]);
    Ok(())
}

/// Starts an import of the `.shp` file, whose job waits.
async fn waiting(app: &Application) -> laravel::Result<DatasetVersion> {
    let owner = user().await?;
    let _queue = queue::fake();
    app.post(PAGE)
        .json(json!({ "record": ID, "file": format!("{STEM}.shp") }))
        .acting_as(&owner)
        .await
        .assert_redirect();
    DatasetVersion::query().first_or_fail().await
}

#[laravel::test]
async fn the_files_of_a_shapefile_become_one_zipped_original(app: Application) -> laravel::Result<()> {
    let files = files();
    let _zenodo = zenodo(&files, |_, content| content.to_vec());

    let version = waiting(&app).await?;

    let queue = queue::fake();
    app.job(ImportZenodo { version_id: version.id })
        .await
        .assert_succeeded();

    queue.assert_pushed::<ConvertVersion>();
    let version = DatasetVersion::find_or_fail(version.id).await?;
    assert_eq!((version.status, version.kind), (Status::Converting, Kind::Vector));
    assert_eq!(version.original_name, format!("{STEM}.zip"));
    let original = storage::disk("s3")?.get(&version.original_key).await?;
    assert_eq!(version.size_bytes, i64::try_from(original.len())?);
    let mut archive = ZipArchive::new(Cursor::new(original.to_vec()))?;
    assert_eq!(archive.len(), 5);
    // The parts have made way for the archive.
    let folder = format!("originals/{}", version.id);
    let mut stored = Vec::new();
    let mut listed = storage::disk("s3")?.all_files(&folder);
    while let Some(key) = listed.next().await {
        stored.push(key?);
    }
    assert_eq!(stored, std::slice::from_ref(&version.original_key));
    for (name, content) in &files[1..] {
        let mut stored = Vec::new();
        archive.by_name(name)?.read_to_end(&mut stored)?;
        assert_eq!(&stored, content, "{name}");
    }
    let attachments: Vec<_> = Attachment::query()
        .get()
        .await?
        .into_iter()
        .map(|one| one.name)
        .collect();
    assert_eq!(attachments, ["readme.txt"]);
    assert!(ZenodoImport::find(version.id).await?.is_none());
    Ok(())
}

#[laravel::test]
async fn a_damaged_file_of_a_shapefile_ends_the_import_and_leaves_nothing(app: Application) -> laravel::Result<()> {
    let files = files();
    let _zenodo = zenodo(&files, |name, content| {
        let mut content = content.to_vec();
        if name.ends_with(".dbf") {
            content[40] ^= 1;
        }
        content
    });

    let version = waiting(&app).await?;

    // Runs at once, and tells of the failure through its error.
    let _ = ImportZenodo { version_id: version.id }.dispatch().await;

    let version = DatasetVersion::find_or_fail(version.id).await?;
    assert_eq!(version.status, Status::Failed);
    let reason = version.failure_reason.unwrap_or_default();
    assert!(reason.contains(".dbf") && reason.contains("checksum"), "{reason}");
    let stored = app.resolve::<LargeFiles>().await.size(&version.original_key).await?;
    assert_eq!(stored, None);
    Ok(())
}

#[test]
fn a_shapefile_above_the_upload_limit_is_not_zipped() {
    let listed: Vec<File> = ["a.shp", "a.shx", "a.dbf"]
        .map(|name| File {
            name: name.to_owned(),
            size: 10,
            checksum: String::new(),
        })
        .into();
    let mapped = |limit| {
        imports::uses(&listed, limit)
            .iter()
            .filter(|(_, one)| matches!(one, Use::Part))
            .count()
    };

    assert_eq!((mapped(30), mapped(29)), (2, 0));
}

/// GDAL finds the files beside a `.shp` file only under exactly its name.
#[laravel::test]
async fn parts_with_a_name_in_another_case_are_zipped_under_the_name_of_the_shapes(
    app: Application,
) -> laravel::Result<()> {
    let mut files = files();
    for (name, _) in &mut files[3..] {
        *name = name.to_ascii_uppercase();
    }
    let _zenodo = zenodo(&files, |_, content| content.to_vec());
    let version = waiting(&app).await?;

    let _queue = queue::fake();
    app.job(ImportZenodo { version_id: version.id })
        .await
        .assert_succeeded();

    let original = storage::disk("s3")?.get(&version.original_key).await?;
    let archive = ZipArchive::new(Cursor::new(original.to_vec()))?;
    let mut names = archive
        .file_names()
        .map(|name| name.map(|name| name.into_owned()))
        .collect::<Result<Vec<_>, _>>()?;
    names.sort();
    assert_eq!(
        names,
        ["cpg", "dbf", "prj", "shp", "shx"].map(|ending| format!("{STEM}.{ending}"))
    );
    Ok(())
}

#[laravel::test]
async fn zipping_stops_when_the_import_has_ended(app: Application) -> laravel::Result<()> {
    let files = files();
    let _zenodo = zenodo(&files, |_, content| content.to_vec());
    let mut version = waiting(&app).await?;
    let mut parts = Vec::new();
    for (name, content) in &files[1..] {
        let key = zenodo_bundle::part_key(version.id, name);
        storage::disk("s3")?.put(&key, content.clone()).await?;
        parts.push(File {
            name: name.clone(),
            size: i64::try_from(content.len())?,
            checksum: String::new(),
        });
    }
    update!(version { status: Status::Failed }).await?;

    // In parts so small that much of the archive is still to come when the uploader stops.
    let large = app.resolve::<LargeFiles>().await;
    let zipping = zenodo_bundle::zip_in_chunks(&large, version.id, &version.original_key, &parts, 1024);
    let wanted = tokio::time::timeout(std::time::Duration::from_secs(30), zipping).await??;

    assert!(!wanted);
    assert_eq!(large.size(&version.original_key).await?, None);
    assert!(large.unfinished(&version.original_key).await?.is_empty());
    storage::disk("s3")?
        .delete_directory(&format!("originals/{}", version.id))
        .await?;
    Ok(())
}

#[test]
fn a_part_of_another_shapefile_is_not_taken() {
    let listed: Vec<File> = ["a.shp", "A.shp", "A.shx", "A.dbf"]
        .map(|name| File {
            name: name.to_owned(),
            size: 10,
            checksum: String::new(),
        })
        .into();

    assert!(Shapefile::of(&listed[0], &listed).is_none());
    assert!(Shapefile::of(&listed[1], &listed).is_some());
}
