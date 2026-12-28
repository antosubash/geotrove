//! The institute's own name and logo beside those of Geotrove, as settings.

mod support;

use std::fs;
use std::io::Cursor;
use std::path::PathBuf;

use app::mail::InvitationEmail;
use app::settings;
use image::{DynamicImage, ImageFormat, Rgba, RgbaImage};
use laravel::auth::ResetPasswordEmail;
use laravel::feature;
use laravel::http::client::Attachment;
use laravel::mail;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use serde_json::Value;
use support::{administrator, dataset_of, user};

const LOGO: &str = "/institute-logo.png";

#[laravel::test]
async fn without_them_only_geotrove_shows(app: Application) {
    app.get("/login")
        .await
        .assert_ok()
        .assert_inertia()
        .equals("institute", Value::Null);
    app.get(LOGO).await.assert_not_found();
}

#[laravel::test]
async fn an_administrator_sets_and_removes_the_name(app: Application) -> laravel::Result<()> {
    // One that looks like a number is a name too.
    for (typed, stored) in [("  Institute of Maps ", "Institute of Maps"), ("1836", "1836")] {
        name(&app, typed).await?.assert_redirect().assert_valid(&[]);
        app.get("/").await.assert_inertia().equals("institute.name", stored);
    }
    for unfit in ["   ", "two\nlines", &"x".repeat(101)] {
        name(&app, unfit).await?.assert_invalid(&["value"]);
    }
    app.get("/").await.assert_inertia().equals("institute.name", "1836");

    remove(&app, "institute_name").await?;
    app.get("/").await.assert_inertia().equals("institute", Value::Null);

    Ok(())
}

#[laravel::test]
async fn an_administrator_replaces_and_removes_the_logo(app: Application) -> laravel::Result<()> {
    upload(&app, picture(30, 20, ImageFormat::Png)).await?.assert_valid(&[]);
    let first = app.get(LOGO).await;
    first
        .assert_ok()
        .assert_header("content-type", "image/png")
        .assert_header("x-content-type-options", "nosniff");
    let tag = first.header("etag").expect("a tag").to_owned();
    app.get(LOGO).header("if-none-match", &tag).await.assert_status(304);
    app.get("/login")
        .await
        .assert_inertia()
        .equals("institute.logo.width", 30)
        .equals("institute.logo.height", 20);

    upload(&app, picture(3000, 500, ImageFormat::Jpeg))
        .await?
        .assert_valid(&[]);
    let second = app.get(LOGO).header("if-none-match", &tag).await;
    second.assert_ok().assert_header("content-type", "image/png");
    let shown = image::load_from_memory_with_format(second.bytes(), ImageFormat::Png).expect("a PNG");
    assert_eq!((shown.width(), shown.height()), (480, 80));

    remove(&app, "institute_logo").await?;
    app.get(LOGO).await.assert_not_found();
    app.get("/login")
        .await
        .assert_inertia()
        .equals("institute", Value::Null);

    Ok(())
}

#[laravel::test]
async fn nothing_of_the_file_but_its_picture_is_served(app: Application) -> laravel::Result<()> {
    let mut file = picture(30, 20, ImageFormat::Png);
    file.extend_from_slice(b"<script>alert(1)</script>");
    upload(&app, file).await?.assert_valid(&[]);

    let served = app.get(LOGO).await.bytes().to_vec();
    assert!(!served.windows(7).any(|part| part == b"<script"));

    Ok(())
}

#[laravel::test]
async fn a_file_that_is_no_usable_picture_changes_nothing(app: Application) -> laravel::Result<()> {
    upload(&app, picture(30, 20, ImageFormat::Png)).await?.assert_valid(&[]);
    let before = app.get(LOGO).await.bytes().to_vec();

    let svg = br#"<svg xmlns="http://www.w3.org/2000/svg"><script>alert(1)</script></svg>"#;
    let whole = picture(300, 200, ImageFormat::Png);
    let mut huge = picture(30, 20, ImageFormat::Png);
    // The width in the header, which then says 1,073,741,854 pixels.
    huge[16] = 0x40;
    for unfit in [
        svg.to_vec(),
        b"<html><script>alert(1)</script></html>".to_vec(),
        whole[..whole.len() / 2].to_vec(),
        huge,
        picture(4001, 1, ImageFormat::Png),
        Vec::new(),
    ] {
        upload(&app, unfit).await?.assert_invalid(&["value"]);
    }
    assert_eq!(*app.get(LOGO).await.bytes(), before);

    Ok(())
}

#[laravel::test]
async fn a_picture_that_lies_on_its_side_is_turned(app: Application) -> laravel::Result<()> {
    let mut file = picture(30, 20, ImageFormat::Jpeg);
    // An Exif segment after the start of the file, which only says: turn by 90 degrees.
    let exif = b"\xff\xe1\x00\x22Exif\0\0MM\0\x2a\0\0\0\x08\0\x01\x01\x12\0\x03\0\0\0\x01\0\x06\0\0\0\0\0\0";
    file.splice(2..2, exif.iter().copied());
    upload(&app, file).await?.assert_valid(&[]);
    app.get("/login")
        .await
        .assert_inertia()
        .equals("institute.logo.width", 20)
        .equals("institute.logo.height", 30);

    Ok(())
}

/// Clear pixels often have a hidden colour, which must not show as a rim once the logo is made smaller.
#[laravel::test]
async fn a_smaller_logo_keeps_its_colours(app: Application) -> laravel::Result<()> {
    let logo = RgbaImage::from_fn(1440, 480, |x, _| {
        // The edge falls inside a pixel of the smaller logo.
        if x < 721 {
            Rgba([200, 0, 0, 255])
        } else {
            Rgba([0, 255, 0, 0])
        }
    });
    upload(&app, encode(DynamicImage::from(logo), ImageFormat::Png))
        .await?
        .assert_valid(&[]);

    let served = image::load_from_memory(app.get(LOGO).await.bytes()).expect("a picture");
    let served = served.into_rgba8();
    assert_eq!(served.dimensions(), (480, 160));
    assert!(served.pixels().any(|pixel| (1..255).contains(&pixel[3])), "no edge");
    for pixel in served.pixels().filter(|pixel| pixel[3] > 0) {
        assert_eq!(pixel[1], 0, "green in {pixel:?}");
    }

    Ok(())
}

#[laravel::test]
async fn emails_show_the_name_and_the_logo(app: Application) -> laravel::Result<()> {
    name(&app, "Maps & <Data>").await?;
    upload(&app, picture(400, 40, ImageFormat::Png)).await?;
    let mail = mail::fake();
    let person = user().await?;
    // Laravel's own email, asked for under a host that must not get into it.
    app.post("http://other.example/forgot-password")
        .form([("email", person.email.as_str())])
        .await
        .assert_redirect();
    app.post(format!("/datasets/{}/invitations", dataset_of(&person).await?.id))
        .form([("email", "partner@example.org")])
        .acting_as(&person)
        .await
        .assert_redirect();

    let logo = format!(
        "<img src=\"{}{LOGO}\" alt=\"\" width=\"200\" height=\"20\"",
        laravel::config().app.url
    );
    let check = |html: Option<&str>, text: Option<&str>| {
        let (html, text) = (html.expect("a body"), text.expect("a plain text body"));
        assert!(html.contains(&logo), "{html}");
        assert!(html.contains("Maps &amp; &lt;Data&gt;"), "{html}");
        assert!(html.contains("mail-mark.png"), "{html}");
        assert!(text.contains("Maps & <Data>"), "{text}");
    };
    let reset = &mail.queued::<ResetPasswordEmail>()[0];
    check(reset.html(), reset.text());
    let invitation = &mail.queued::<InvitationEmail>()[0];
    check(invitation.html(), invitation.text());

    Ok(())
}

#[laravel::test]
async fn on_the_server_the_name_can_be_set_but_not_the_logo(app: Application) -> laravel::Result<()> {
    app.command(r#"settings:set institute_name "Institute of Maps""#)
        .await
        .assert_successful();
    app.get("/")
        .await
        .assert_inertia()
        .equals("institute.name", "Institute of Maps");

    app.command("settings:set institute_logo logo.png")
        .await
        .assert_failed()
        .assert_error_output_contains("settings page");
    upload(&app, picture(30, 20, ImageFormat::Png)).await?;
    app.command("settings:reset institute_logo").await.assert_successful();
    app.get(LOGO).await.assert_not_found();
    // Nor with a text on the page, where it would name a picture that does not exist.
    change(&app, "institute_logo", r#"{"hash": "x", "width": 1, "height": 1}"#)
        .await?
        .assert_invalid(&["value"]);
    assert!(feature::value(settings::institute_logo).await?.is_none());

    Ok(())
}

/// An email that forgets it shows only Geotrove, which nobody would notice.
#[test]
fn whatever_sends_an_email_shows_the_institute_in_it() {
    let mut folders = vec![concat!(env!("CARGO_MANIFEST_DIR"), "/src").into()];
    let mut senders = 0;
    while let Some(folder) = folders.pop() {
        for entry in fs::read_dir::<PathBuf>(folder).expect("a folder") {
            let path = entry.expect("an entry").path();
            if path.is_dir() {
                folders.push(path);
                continue;
            }
            let code = fs::read_to_string(&path).expect("code");
            // The test email of the server is plain text without a frame.
            if path.ends_with("console/settings.rs") {
                continue;
            }
            if code.contains("mail::to(") || code.contains(".send_link(") {
                senders += 1;
                assert!(code.contains("show_in_emails()"), "{}", path.display());
            }
        }
    }
    assert!(senders >= 8, "only {senders} found");
}

async fn name(app: &Application, name: &str) -> laravel::Result<TestResponse> {
    change(app, "institute_name", name).await
}

async fn change(app: &Application, setting: &str, value: &str) -> laravel::Result<TestResponse> {
    Ok(app
        .patch(format!("/admin/settings/{setting}"))
        .form([("value", value)])
        .acting_as(&administrator().await?)
        .await)
}

async fn remove(app: &Application, setting: &str) -> laravel::Result<()> {
    app.delete(format!("/admin/settings/{setting}"))
        .acting_as(&administrator().await?)
        .await
        .assert_redirect()
        .assert_valid(&[]);

    Ok(())
}

async fn upload(app: &Application, file: Vec<u8>) -> laravel::Result<TestResponse> {
    Ok(app
        .post("/admin/settings/institute_logo")
        .attach("value", Attachment::from_data(file, "logo.png"))
        .acting_as(&administrator().await?)
        .await)
}

fn picture(width: u32, height: u32, format: ImageFormat) -> Vec<u8> {
    let picture = RgbaImage::from_fn(width, height, |x, y| Rgba([x as u8, y as u8, 90, 255]));
    // JPEG has no transparency.
    encode(DynamicImage::from(picture).into_rgb8().into(), format)
}

fn encode(picture: DynamicImage, format: ImageFormat) -> Vec<u8> {
    let mut file = Vec::new();
    picture
        .write_to(&mut Cursor::new(&mut file), format)
        .expect("an encoded picture");
    file
}
