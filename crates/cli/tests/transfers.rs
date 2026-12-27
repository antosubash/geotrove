//! Uploads and downloads that break, and go on where they stopped.
mod support;

use std::sync::Arc;

use app::models::{Dataset, DatasetVersion, Status};
use laravel::model::update;
use support::{Machine, Traffic, application, numbered_file, person, proxy, script_token, serve};

const MIB: u64 = 1024 * 1024;
/// Three parts of 64 MiB, the last one short.
const SIZE: u64 = 130 * MIB;

#[laravel::test]
async fn a_large_file_goes_up_and_comes_down_after_a_break_in_each() -> laravel::Result<()> {
    let app = application();
    app.scope(async || {
        let ada = person("ada@example.org").await?;
        let token = script_token(&ada).await?;
        let traffic = Arc::new(Traffic::default());
        let server = proxy(&serve(&app).await?, traffic.clone()).await?;
        let machine = Machine::new()?;
        machine.run_with(&["login", &server], &token).await?.ok();
        let file = numbered_file(&machine.path("snow.tif"), SIZE as usize)?;
        let upload = ["upload", "snow.tif", "--title", "Snow depth", "--licence", "CC BY 4.0"];

        // The connection stops in the second part, and the program is killed.
        Traffic::set(&traffic.stop_up_at, 70 * MIB);
        machine.run_and_kill(&upload, &traffic.up, 70 * MIB).await?;
        Traffic::set(&traffic.stop_up_at, 0);
        let sent_before = Traffic::get(&traffic.up);

        // The same command goes on, and one more connection drops on the way.
        Traffic::set(&traffic.cut_up_at, sent_before + 20 * MIB);
        machine.run(&upload).await?.ok();
        assert_eq!(Traffic::get(&traffic.cut_up_at), 0, "the cut never happened");
        let sent = Traffic::get(&traffic.up) - sent_before;
        // Parts two and three, plus what the cut lost. Not the first part again.
        assert!(sent < 66 * MIB + 30 * MIB, "sent {sent}");

        assert_eq!(Dataset::query().count().await?, 1);
        assert_eq!(DatasetVersion::query().count().await?, 1);
        let mut version: DatasetVersion = DatasetVersion::query().first().await?.expect("a version");
        assert_eq!(version.status, Status::Converting);
        assert_eq!(std::fs::read_dir(machine.path("config/geotrove/uploads"))?.count(), 0);
        // What the worker would do.
        update!(version { status: Status::Ready }).await?;

        let id = version.dataset_id.to_string();
        let download = ["download", &id, "--to", "copy.tif"];
        let got_before = Traffic::get(&traffic.down);
        Traffic::set(&traffic.stop_down_at, got_before + 50 * MIB);
        machine
            .run_and_kill(&download, &traffic.down, got_before + 50 * MIB)
            .await?;
        Traffic::set(&traffic.stop_down_at, 0);
        assert!(!machine.path("copy.tif").exists());

        let got_before = Traffic::get(&traffic.down);
        Traffic::set(&traffic.cut_down_at, got_before + 20 * MIB);
        machine.run(&download).await?.ok();
        assert_eq!(Traffic::get(&traffic.cut_down_at), 0, "the cut never happened");
        let got = Traffic::get(&traffic.down) - got_before;
        assert!(got < SIZE - 30 * MIB, "got {got}");
        assert!(std::fs::read(machine.path("copy.tif"))? == file, "the copy differs");
        assert!(!machine.path(&format!("copy.tif.{}.part", version.id)).exists());

        Ok(())
    })
    .await
}

#[laravel::test]
async fn an_upload_that_the_server_gave_up_starts_again_in_the_same_dataset() -> laravel::Result<()> {
    let app = application();
    app.scope(async || {
        let ada = person("ada@example.org").await?;
        let token = script_token(&ada).await?;
        let traffic = Arc::new(Traffic::default());
        let server = proxy(&serve(&app).await?, traffic.clone()).await?;
        let machine = Machine::new()?;
        machine.run_with(&["login", &server], &token).await?.ok();
        numbered_file(&machine.path("snow.tif"), 20 * MIB as usize)?;
        let upload = ["upload", "snow.tif", "--title", "Snow depth", "--licence", "CC BY 4.0"];

        let at = Traffic::get(&traffic.up) + 5 * MIB;
        Traffic::set(&traffic.stop_up_at, at);
        machine.run_and_kill(&upload, &traffic.up, at).await?;
        Traffic::set(&traffic.stop_up_at, 0);
        DatasetVersion::query().delete().await?;

        machine.run(&upload).await?.ok();
        assert_eq!(Dataset::query().count().await?, 1);
        assert_eq!(DatasetVersion::query().count().await?, 1);

        Ok(())
    })
    .await
}

#[laravel::test]
async fn a_download_keeps_an_existing_file_and_takes_no_path_from_the_server() -> laravel::Result<()> {
    let app = application();
    app.scope(async || {
        let ada = person("ada@example.org").await?;
        let token = script_token(&ada).await?;
        let server = serve(&app).await?;
        let machine = Machine::new()?;
        machine.run_with(&["login", &server], &token).await?.ok();
        let file = numbered_file(&machine.path("snow.tif"), 1000)?;
        machine
            .run(&["upload", "snow.tif", "--title", "Snow", "--licence", "CC0"])
            .await?
            .ok();
        let mut version: DatasetVersion = DatasetVersion::query().first().await?.expect("a version");
        let id = version.dataset_id.to_string();
        machine.run(&["download", &id]).await?.failed("ready");
        update!(version { status: Status::Ready }).await?;

        machine.run(&["download", &id]).await?.failed("--force");
        std::fs::write(machine.path("snow.tif"), b"mine")?;
        machine.run(&["download", &id]).await?.failed("--force");
        assert_eq!(std::fs::read(machine.path("snow.tif"))?, b"mine");
        machine.run(&["download", &id, "--force"]).await?.ok();
        assert_eq!(std::fs::read(machine.path("snow.tif"))?, file);

        update!(version {
            original_name: "../../.profile"
        })
        .await?;
        std::fs::create_dir(machine.path("deep"))?;
        let output = machine
            .command(&["download", &id])
            .current_dir(machine.path("deep"))
            .output()
            .await?;
        assert_eq!(
            output.status.code(),
            Some(0),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert_eq!(std::fs::read(machine.path("deep/profile"))?, file);

        Ok(())
    })
    .await
}
