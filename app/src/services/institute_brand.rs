//! The institute's own name and logo, which stand beside those of Geotrove.

use std::io::Cursor;

use image::imageops::FilterType;
use image::{DynamicImage, ImageDecoder, ImageFormat, ImageReader, Limits};
use laravel::{context, db, feature, task};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::services::hex;
use crate::settings::{self, InstituteLogo};

/// Where everyone gets the current logo.
pub const LOGO: &str = "/institute-logo.png";

/// Twice the size at which pages show it, for sharp screens.
const WIDEST: u32 = 480;
const HIGHEST: u32 = 160;

/// A small file can hold a picture that fills the memory, so its size is checked before it is decoded.
pub const MOST_PIXELS: u32 = 4000;
const MOST_MEMORY: u64 = 200_000_000;

/// The size in emails, whose programs often ignore styles.
const EMAIL_WIDTH: u32 = 200;
const EMAIL_HEIGHT: u32 = 40;

/// What pages show. Without a name and a logo there is nothing.
#[derive(Debug, Serialize, Deserialize)]
pub struct InstituteBrand {
    name: Option<String>,
    logo: Option<Picture>,
}

#[derive(Debug, Serialize, Deserialize)]
struct Picture {
    url: String,
    width: u32,
    height: u32,
}

impl InstituteBrand {
    pub async fn current() -> laravel::Result<Option<Self>> {
        let name = feature::value(settings::institute_name).await?;
        let logo = feature::value(settings::institute_logo).await?;
        if name.is_none() && logo.is_none() {
            return Ok(None);
        }

        Ok(Some(Self {
            name: name.map(|name| name.as_str().to_owned()),
            logo: logo.map(Picture::from),
        }))
    }
}

impl From<InstituteLogo> for Picture {
    fn from(logo: InstituteLogo) -> Self {
        Self {
            // The route always answers with the current logo. The hash makes open pages fetch a new one.
            url: format!("{LOGO}?v={}", logo.hash),
            width: logo.width,
            height: logo.height,
        }
    }
}

/// Where a request or job keeps what its emails show.
const IN_EMAILS: &str = "institute_in_emails";

/// Gives the name and logo to the emails that are written next, also those of Laravel. Call it before each one: a view
/// cannot wait for a setting, and emails do not get what is shared with other views. Without it, an email shows only
/// Geotrove.
pub async fn show_in_emails() -> laravel::Result<()> {
    let mut brand = InstituteBrand::current().await?;
    if let Some(logo) = brand.as_mut().and_then(|brand| brand.logo.as_mut()) {
        // No hash: an old email then shows the logo of today instead of a gap. Not from the host in the request, which
        // a visitor chooses.
        logo.url = format!("{}{LOGO}", laravel::config().app.url);
        let shrink = (f64::from(EMAIL_WIDTH) / f64::from(logo.width))
            .min(f64::from(EMAIL_HEIGHT) / f64::from(logo.height))
            .min(1.0);
        logo.width = scaled(logo.width, shrink);
        logo.height = scaled(logo.height, shrink);
    }
    context::add_hidden(IN_EMAILS, brand);

    Ok(())
}

/// What `show_in_emails` left for the frame of the emails, which calls this as `institute()`.
pub fn in_emails() -> Option<InstituteBrand> {
    context::get_hidden(IN_EMAILS)
}

fn scaled(length: u32, by: f64) -> u32 {
    ((f64::from(length) * by).round() as u32).max(1)
}

/// Replaces the logo. Returns false if the file is not a picture that can be used.
pub async fn store_logo(file: Vec<u8>) -> laravel::Result<bool> {
    let drawn = task::spawn_blocking(move || redraw(&file)).await?;
    let (png, width, height) = match drawn {
        Ok(drawn) => drawn,
        Err(error) => {
            tracing::info!(%error, "a logo could not be read");
            return Ok(false);
        }
    };
    let hash = hex(Sha256::digest(&png));

    db::transaction(async |_| {
        // A single row. Two administrators at once wait for each other here, so the setting fits the picture.
        db::query!(
            "INSERT INTO institute_logo (id, hash, png) VALUES (1, {hash}, {png})
             ON CONFLICT (id) DO UPDATE SET hash = excluded.hash, png = excluded.png"
        )
        .insert()
        .await?;
        feature::activate_with(settings::institute_logo, InstituteLogo { hash, width, height }).await
    })
    .await?;

    Ok(true)
}

pub async fn remove_logo() -> laravel::Result<()> {
    db::transaction(async |_| {
        db::query!("DELETE FROM institute_logo").delete().await?;
        feature::forget(settings::institute_logo).await
    })
    .await
}

/// The picture of the logo with this hash.
pub async fn picture(hash: &str) -> laravel::Result<Option<Vec<u8>>> {
    db::query!("SELECT png FROM institute_logo WHERE hash = {hash}")
        .scalar()
        .await
}

/// Draws an uploaded picture anew, so that nothing else in the file is ever served.
fn redraw(file: &[u8]) -> image::ImageResult<(Vec<u8>, u32, u32)> {
    let mut reader = ImageReader::new(Cursor::new(file)).with_guessed_format()?;
    let mut limits = Limits::default();
    limits.max_image_width = Some(MOST_PIXELS);
    limits.max_image_height = Some(MOST_PIXELS);
    limits.max_alloc = Some(MOST_MEMORY);
    reader.limits(limits);

    let mut decoder = reader.into_decoder()?;
    // A photo or scan may say that it lies on its side.
    let orientation = decoder.orientation()?;
    let mut picture = DynamicImage::from_decoder(decoder)?;
    picture.apply_orientation(orientation);
    let mut picture = picture.into_rgba8();
    if picture.width() > WIDEST || picture.height() > HIGHEST {
        // Weighed by how solid each pixel is, or the hidden colour of clear pixels would show as a rim.
        for pixel in picture.pixels_mut() {
            let alpha = u16::from(pixel[3]);
            for channel in &mut pixel.0[..3] {
                *channel = (u16::from(*channel) * alpha / 255) as u8;
            }
        }
        picture = DynamicImage::from(picture)
            .resize(WIDEST, HIGHEST, FilterType::Lanczos3)
            .into_rgba8();
        for pixel in picture.pixels_mut() {
            let alpha = u16::from(pixel[3]).max(1);
            for channel in &mut pixel.0[..3] {
                *channel = (u16::from(*channel) * 255 / alpha).min(255) as u8;
            }
        }
    }

    let (width, height) = picture.dimensions();
    let mut png = Vec::new();
    picture.write_to(&mut Cursor::new(&mut png), ImageFormat::Png)?;

    Ok((png, width, height))
}
