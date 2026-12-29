//! Turns the values of a window into the colours of a PNG.

use super::Window;
use crate::grid::TILE;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Ramp {
    #[default]
    Viridis,
    Magma,
    Grey,
}

/// The colour of one value of a raster whose numbers stand for classes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Class {
    pub value: f64,
    pub colour: [u8; 3],
}

/// How values become colours. Colour images and rasters with a colour table ignore `ramp`,
/// except that colour images with more than 8 bits are scaled from `min` to `max`.
#[derive(Debug, Clone, PartialEq)]
pub struct Style {
    pub min: f64,
    pub max: f64,
    pub ramp: Ramp,
    /// If there are any, a single band is drawn in these colours only, and values
    /// without a class are transparent. Colour images ignore them.
    pub classes: Vec<Class>,
    /// A value that is not drawn, such as that of a background that the file does not mark as
    /// without data.
    pub hidden: Option<f64>,
}

impl Style {
    /// Where a value lies between `min` and `max`, from 0 to 1.
    fn position(&self, value: f64) -> f64 {
        if self.max > self.min {
            ((value - self.min) / (self.max - self.min)).clamp(0.0, 1.0)
        } else if value >= self.max {
            1.0
        } else {
            0.0
        }
    }

    fn scaled(&self, value: f64) -> u8 {
        (self.position(value) * 255.0).round() as u8
    }

    fn colour(&self, value: f64) -> [u8; 3] {
        match self.ramp {
            Ramp::Viridis => colorous::VIRIDIS.eval_continuous(self.position(value)).into_array(),
            Ramp::Magma => colorous::MAGMA.eval_continuous(self.position(value)).into_array(),
            Ramp::Grey => [self.scaled(value); 3],
        }
    }
}

/// Draws a window as a 256 by 256 PNG.
pub fn render(window: &Window, style: &Style) -> Vec<u8> {
    encode(&colours(window, style))
}

/// The colours of a window, four bytes for each pixel, transparent where there is no data.
pub(crate) fn colours(window: &Window, style: &Style) -> Vec<u8> {
    let mut rgba = vec![0u8; TILE * TILE * 4];
    let pixels = window.values().chunks_exact(window.channels()).zip(window.alpha());
    for (out, (values, &alpha)) in rgba.as_chunks_mut::<4>().0.iter_mut().zip(pixels) {
        if alpha == 0 {
            continue;
        }
        let colour = match (values, &window.palette) {
            // Where all drawn bands hold the value, such as the black border of an image with more
            // than 8 bits. Images of 8-bit colours take no style.
            (values, _)
                if !window.colours
                    && style
                        .hidden
                        .is_some_and(|hidden| values.iter().all(|&value| window.holds(value, hidden))) =>
            {
                continue;
            }
            (&[value], _) if !style.classes.is_empty() => match window.class_of(value, &style.classes) {
                Some(class) => class.colour,
                None => continue,
            },
            (&[r, g, b], _) if window.colours => [r as u8, g as u8, b as u8],
            (&[r, g, b], _) => [r, g, b].map(|v| style.scaled(v)),
            (values, Some(palette)) => from_palette(palette, values[0]),
            (values, None) => style.colour(values[0]),
        };
        out[..3].copy_from_slice(&colour);
        out[3] = alpha;
    }
    rgba
}

/// TIFF colour tables hold all the reds, then all the greens, then all the blues, in 16 bits.
fn from_palette(palette: &[u16], value: f64) -> [u8; 3] {
    let size = palette.len() / 3;
    let index = value as usize;
    [0, 1, 2].map(|channel| {
        let entry = (index < size).then(|| palette.get(channel * size + index)).flatten();
        entry.map_or(0, |&v| (v >> 8) as u8)
    })
}

/// A PNG of 256 by 256 pixels.
pub(crate) fn encode(rgba: &[u8]) -> Vec<u8> {
    let mut png = Vec::new();
    let mut encoder = png::Encoder::new(&mut png, TILE as u32, TILE as u32);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_compression(png::Compression::Fast);
    encoder
        .write_header()
        .and_then(|mut writer| writer.write_image_data(rgba))
        .expect("writing a PNG of the right size to memory cannot fail");
    png
}
