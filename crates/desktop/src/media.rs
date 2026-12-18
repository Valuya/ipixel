//! Turns pictures and animations into what the display expects: panel-sized RGB888 frames
//! and panel-sized GIF files.

use std::io::Cursor;
use std::path::Path;
use std::time::Duration;

use anyhow::Context;
use image::codecs::gif::GifDecoder;
use image::imageops::FilterType;
use image::{AnimationDecoder, DynamicImage, ImageReader, Rgb, RgbImage, RgbaImage};
use ipixel_protocol::panel::PanelSize;

/// Browsers clamp shorter GIF delays the same way.
const MINIMUM_FRAME_DURATION: Duration = Duration::from_millis(20);
/// 1 (best) to 30 (fastest) quantisation speed of the GIF encoder.
const GIF_ENCODING_SPEED: i32 = 10;
/// 256 colours × RGB: the only palette size the firmware decodes.
const FULL_PALETTE_LENGTH: usize = 256 * 3;

/// How a picture of another shape goes onto the panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Fit {
    /// Whole picture visible, black bars around it.
    #[default]
    Contain,
    /// Panel filled, edges cropped.
    Cover,
    /// Panel filled, picture distorted.
    Stretch,
}

/// Raw RGB888 bytes, row-major, of a picture fitted to the panel.
pub fn still_image(path: &Path, panel: PanelSize, fit: Fit) -> anyhow::Result<RgbImage> {
    let picture = ImageReader::open(path)
        .with_context(|| format!("opening {}", path.display()))?
        .with_guessed_format()?
        .decode()
        .with_context(|| format!("decoding {}", path.display()))?;
    Ok(fit_to_panel(&picture, panel, fit))
}

pub fn fit_to_panel(picture: &DynamicImage, panel: PanelSize, fit: Fit) -> RgbImage {
    let width = u32::from(panel.width);
    let height = u32::from(panel.height);
    let rgba = fit_rgba(&picture.to_rgba8(), width, height, fit);
    let mut panel_image = RgbImage::from_pixel(width, height, Rgb([0, 0, 0]));
    for (column, row, pixel) in rgba.enumerate_pixels() {
        let alpha = u16::from(pixel[3]);
        let blend = |channel: u8| u8::try_from(u16::from(channel) * alpha / 255).unwrap_or(255);
        panel_image.put_pixel(
            column,
            row,
            Rgb([blend(pixel[0]), blend(pixel[1]), blend(pixel[2])]),
        );
    }
    panel_image
}

fn fit_rgba(picture: &RgbaImage, width: u32, height: u32, fit: Fit) -> RgbaImage {
    let source = DynamicImage::ImageRgba8(picture.clone());
    match fit {
        Fit::Stretch => source
            .resize_exact(width, height, FilterType::Lanczos3)
            .to_rgba8(),
        Fit::Cover => source
            .resize_to_fill(width, height, FilterType::Lanczos3)
            .to_rgba8(),
        Fit::Contain => {
            let resized = source
                .resize(width, height, FilterType::Lanczos3)
                .to_rgba8();
            let mut canvas = RgbaImage::new(width, height);
            let left = (width - resized.width()) / 2;
            let top = (height - resized.height()) / 2;
            image::imageops::overlay(&mut canvas, &resized, i64::from(left), i64::from(top));
            canvas
        }
    }
}

/// One frame of a fitted animation and how long it stays on screen.
#[derive(Debug, Clone)]
pub struct AnimationFrame {
    pub picture: RgbImage,
    pub duration: Duration,
}

/// Frames of a GIF animation fitted to the panel.
pub fn animation_frames(
    path: &Path,
    panel: PanelSize,
    fit: Fit,
) -> anyhow::Result<Vec<AnimationFrame>> {
    let file_bytes = std::fs::read(path).with_context(|| format!("reading {}", path.display()))?;
    let decoder = GifDecoder::new(Cursor::new(file_bytes)).context("decoding the GIF")?;
    let frames = decoder
        .into_frames()
        .collect_frames()
        .context("decoding GIF frames")?;
    anyhow::ensure!(!frames.is_empty(), "the GIF has no frame");
    Ok(frames
        .into_iter()
        .map(|frame| {
            let duration = Duration::from(frame.delay()).max(MINIMUM_FRAME_DURATION);
            let picture = fit_to_panel(&DynamicImage::ImageRgba8(frame.into_buffer()), panel, fit);
            AnimationFrame { picture, duration }
        })
        .collect())
}

/// Encodes fitted frames as the GIF file the display stores.
///
/// The firmware's decoder only plays GIFs shaped like the ones the official app writes:
/// a full 256-colour global palette, 8-bit LZW codes, a full 256-colour local palette on
/// every later frame, full-panel frames, no transparency and no disposal method.
/// Files with smaller palettes or background disposal stay frozen on their first frame.
pub fn encode_animation(frames: &[AnimationFrame]) -> anyhow::Result<Vec<u8>> {
    let first = frames.first().context("no frame to encode")?;
    let width = u16::try_from(first.picture.width()).context("panel too wide")?;
    let height = u16::try_from(first.picture.height()).context("panel too high")?;
    let mut indexed_frames: Vec<gif::Frame<'static>> = frames
        .iter()
        .map(|frame| {
            let mut indexed = gif::Frame::from_rgb_speed(
                width,
                height,
                frame.picture.as_raw(),
                GIF_ENCODING_SPEED,
            );
            let mut palette = indexed.palette.take().unwrap_or_default();
            palette.resize(FULL_PALETTE_LENGTH, 0);
            indexed.palette = Some(palette);
            indexed.delay = gif_delay(frame.duration);
            indexed.dispose = gif::DisposalMethod::Any;
            indexed.transparent = None;
            indexed
        })
        .collect();
    // The first frame's palette becomes the global one; later frames keep a local palette
    // unless theirs is identical.
    let global_palette = indexed_frames[0].palette.take().unwrap_or_default();
    for indexed in indexed_frames.iter_mut().skip(1) {
        if indexed.palette.as_deref() == Some(global_palette.as_slice()) {
            indexed.palette = None;
        }
    }
    let mut output = Vec::new();
    {
        let mut encoder = gif::Encoder::new(&mut output, width, height, &global_palette)?;
        encoder.set_repeat(gif::Repeat::Infinite)?;
        for indexed in &indexed_frames {
            encoder.write_frame(indexed)?;
        }
    }
    Ok(output)
}

/// GIF delays count hundredths of a second.
fn gif_delay(duration: Duration) -> u16 {
    u16::try_from(duration.as_millis().div_ceil(10)).unwrap_or(u16::MAX)
}

/// A GIF animation fitted to the panel, as the bytes of a new GIF file.
pub fn animation(path: &Path, panel: PanelSize, fit: Fit) -> anyhow::Result<Vec<u8>> {
    encode_animation(&animation_frames(path, panel, fit)?)
}

/// A colourful diagonal gradient, to check the panel's geometry and colours.
pub fn test_pattern(panel: PanelSize) -> RgbImage {
    let width = u32::from(panel.width);
    let height = u32::from(panel.height);
    RgbImage::from_fn(width, height, |column, row| {
        let scale =
            |value: u32, maximum: u32| u8::try_from(value * 255 / maximum.max(1)).unwrap_or(255);
        let mut pixel = Rgb([
            scale(column, width - 1),
            scale(row, height - 1),
            scale(width - 1 - column, width - 1),
        ]);
        if column == 0 || row == 0 || column == width - 1 || row == height - 1 {
            pixel = Rgb([255, 255, 255]);
        }
        pixel
    })
}
