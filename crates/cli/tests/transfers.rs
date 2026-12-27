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
        update!(version {
            status: Status::Ready,
            released_at: laravel::now(),
        })
        .await?;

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
        machine.run(&["download", &id]).await?.failed("released");
        update!(version {
            status: Status::Ready,
            released_at: laravel::now(),
        })
        .await?;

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

/// Waits until `done`, and fails if the program ends first.
async fn until(child: &mut tokio::process::Child, mut done: impl AsyncFnMut() -> bool) -> laravel::Result<()> {
    tokio::time::timeout(std::time::Duration::from_secs(60), async {
        while !done().await {
            assert!(child.try_wait()?.is_none(), "the program ended too soon");
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
        Ok::<_, std::io::Error>(())
    })
    .await??;

    Ok(())
}

#[laravel::test]
async fn a_second_run_of_the_same_transfer_is_refused_while_the_first_goes_on() -> laravel::Result<()> {
    let app = application();
    app.scope(async || {
        let ada = person("ada@example.org").await?;
        let token = script_token(&ada).await?;
        let traffic = Arc::new(Traffic::default());
        let server = proxy(&serve(&app).await?, traffic.clone()).await?;
        let machine = Machine::new()?;
        machine.run_with(&["login", &server], &token).await?.ok();
        numbered_file(&machine.path("snow.tif"), 4 * MIB as usize)?;
        let upload = ["upload", "snow.tif", "--title", "Snow", "--licence", "CC0"];

        let at = Traffic::get(&traffic.up) + MIB;
        Traffic::set(&traffic.stop_up_at, at);
        let mut first = machine.command(&upload).spawn()?;
        until(&mut first, async || Traffic::get(&traffic.up) >= at).await?;
        // The first stays stuck, and new connections pass again.
        Traffic::set(&traffic.stop_up_at, 0);
        machine.run(&upload).await?.failed("already");
        first.kill().await?;
        machine.run(&upload).await?.ok();
        assert_eq!(Dataset::query().count().await?, 1);

        let mut version: DatasetVersion = DatasetVersion::query().first().await?.expect("a version");
        update!(version {
            status: Status::Ready,
            released_at: laravel::now(),
        })
        .await?;
        let id = version.dataset_id.to_string();
        let download = ["download", &id, "--to", "copy.tif"];
        let at = Traffic::get(&traffic.down) + MIB;
        Traffic::set(&traffic.stop_down_at, at);
        let mut first = machine.command(&download).spawn()?;
        until(&mut first, async || Traffic::get(&traffic.down) >= at).await?;
        Traffic::set(&traffic.stop_down_at, 0);
        machine.run(&download).await?.failed("already");
        first.kill().await?;

        Ok(())
    })
    .await
}

#[laravel::test]
async fn a_break_while_waiting_for_the_conversion_sends_nothing_again() -> laravel::Result<()> {
    let app = application();
    app.scope(async || {
        let ada = person("ada@example.org").await?;
        let token = script_token(&ada).await?;
        let server = serve(&app).await?;
        let machine = Machine::new()?;
        machine.run_with(&["login", &server], &token).await?.ok();
        numbered_file(&machine.path("snow.tif"), 1000)?;
        let upload = ["upload", "snow.tif", "--title", "Snow", "--licence", "CC0", "--wait"];

        let mut first = machine.command(&upload).spawn()?;
        until(&mut first, async || {
            matches!(
                DatasetVersion::query().first().await,
                Ok(Some(version)) if version.status == Status::Converting
            )
        })
        .await?;
        // Long enough for the program to hear that the file is complete.
        tokio::time::sleep(std::time::Duration::from_secs(1)).await;
        first.kill().await?;
        let mut version: DatasetVersion = DatasetVersion::query().first().await?.expect("a version");
        update!(version {
            status: Status::Ready,
            released_at: laravel::now(),
        })
        .await?;

        let again = machine.run(&upload).await?.ok();
        assert!(again.out.contains("Ready"), "{}", again.out);
        assert_eq!(Dataset::query().count().await?, 1);
        assert_eq!(DatasetVersion::query().count().await?, 1);
        assert_eq!(std::fs::read_dir(machine.path("config/geotrove/uploads"))?.count(), 0);

        Ok(())
    })
    .await
}

#[laravel::test]
async fn an_upload_whose_dataset_was_deleted_starts_a_new_one_at_once() -> laravel::Result<()> {
    let app = application();
    app.scope(async || {
        let ada = person("ada@example.org").await?;
        let token = script_token(&ada).await?;
        let traffic = Arc::new(Traffic::default());
        let server = proxy(&serve(&app).await?, traffic.clone()).await?;
        let machine = Machine::new()?;
        machine.run_with(&["login", &server], &token).await?.ok();
        numbered_file(&machine.path("snow.tif"), 4 * MIB as usize)?;
        let upload = ["upload", "snow.tif", "--title", "Snow", "--licence", "CC0"];

        let at = Traffic::get(&traffic.up) + MIB;
        Traffic::set(&traffic.stop_up_at, at);
        machine.run_and_kill(&upload, &traffic.up, at).await?;
        Traffic::set(&traffic.stop_up_at, 0);
        DatasetVersion::query().delete().await?;
        Dataset::query().delete().await?;

        machine.run(&upload).await?.ok();
        assert_eq!(Dataset::query().count().await?, 1);

        Ok(())
    })
    .await
}

#[laravel::test]
async fn a_download_copes_with_long_names_and_says_why_it_cannot_write() -> laravel::Result<()> {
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
        update!(version {
            status: Status::Ready,
            released_at: laravel::now(),
            original_name: format!("{}.tif", "é".repeat(200)),
        })
        .await?;

        machine.run(&["download", &id]).await?.ok();
        let long = std::fs::read_dir(machine.home.path())?
            .filter_map(Result::ok)
            .find(|entry| entry.file_name().to_string_lossy().starts_with('é'))
            .expect("the file");
        assert!(long.file_name().to_string_lossy().ends_with(".tif"));
        assert_eq!(std::fs::read(long.path())?, file);

        // Not six tries at the server for a folder that is not there.
        let started = std::time::Instant::now();
        machine
            .run(&["download", &id, "--to", "missing/copy.tif"])
            .await?
            .failed("cannot write");
        assert!(started.elapsed() < std::time::Duration::from_secs(10));

        Ok(())
    })
    .await
}

#[laravel::test]
async fn a_download_is_locked_by_its_file_and_needs_no_configuration_folder() -> laravel::Result<()> {
    let app = application();
    app.scope(async || {
        let ada = person("ada@example.org").await?;
        let token = script_token(&ada).await?;
        let traffic = Arc::new(Traffic::default());
        let server = proxy(&serve(&app).await?, traffic.clone()).await?;
        let machine = Machine::new()?;
        machine.run_with(&["login", &server], &token).await?.ok();
        let file = numbered_file(&machine.path("snow.tif"), 4 * MIB as usize)?;
        machine
            .run(&["upload", "snow.tif", "--title", "Snow", "--licence", "CC0"])
            .await?
            .ok();
        let mut version: DatasetVersion = DatasetVersion::query().first().await?.expect("a version");
        update!(version {
            status: Status::Ready,
            released_at: laravel::now(),
        })
        .await?;
        let id = version.dataset_id.to_string();

        // A script that only has the two variables, in a home it cannot write to.
        let output = machine
            .command(&["download", &id, "--to", "bare.tif"])
            .env("XDG_CONFIG_HOME", "/proc/nowhere")
            .env("HOME", "/proc/nowhere")
            .env("GEOTROVE_URL", &server)
            .env("GEOTROVE_TOKEN", &token)
            .output()
            .await?;
        assert_eq!(
            output.status.code(),
            Some(0),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(std::fs::read(machine.path("bare.tif"))? == file);

        // The same file under another name of its folder.
        #[cfg(unix)]
        {
            std::fs::create_dir(machine.path("real"))?;
            std::os::unix::fs::symlink(machine.path("real"), machine.path("link"))?;
            let at = Traffic::get(&traffic.down) + MIB;
            Traffic::set(&traffic.stop_down_at, at);
            let mut first = machine.command(&["download", &id, "--to", "real/x.tif"]).spawn()?;
            until(&mut first, async || Traffic::get(&traffic.down) >= at).await?;
            Traffic::set(&traffic.stop_down_at, 0);
            machine
                .run(&["download", &id, "--to", "link/x.tif"])
                .await?
                .failed("already");
            first.kill().await?;
        }

        Ok(())
    })
    .await
}
