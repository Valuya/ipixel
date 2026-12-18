//! Builds what is uploaded for a text program, and how it will look on the panel.

use image::{Rgb, RgbImage};
use ipixel_protocol::ProtocolError;
use ipixel_protocol::command::Color;
use ipixel_protocol::panel::Panel;
use ipixel_protocol::text::{
    Glyph, GlyphFormat, HorizontalAlignment, TextColoring, TextEffect, TextStyle,
    VerticalAlignment, encode_text,
};

use crate::media::AnimationFrame;
use crate::text_render::TextRenderer;
use std::time::Duration;

/// What the user chose for a text program.
#[derive(Debug, Clone)]
pub struct TextProgram {
    pub text: String,
    pub color: Color,
    pub background: Color,
    pub effect: TextEffect,
    pub speed: u8,
}

pub struct RenderedText {
    pub glyphs: Vec<Glyph>,
    pub blob: Vec<u8>,
}

pub fn render_text(
    program: &TextProgram,
    renderer: &TextRenderer,
    panel: Panel,
    format: GlyphFormat,
) -> Result<RenderedText, ProtocolError> {
    let glyphs = renderer.render(
        &program.text,
        panel.default_glyph_height,
        program.color,
        format,
    );
    let style = TextStyle {
        horizontal_alignment: HorizontalAlignment::Center,
        vertical_alignment: VerticalAlignment::Center,
        effect: program.effect,
        speed: program.speed,
        coloring: TextColoring::Solid(program.color),
        background: program.background,
    };
    let border = panel.has_text_border.then(Default::default);
    let blob = encode_text(&style, border, &glyphs, format)?;
    Ok(RenderedText { glyphs, blob })
}

/// The first screen of a text program: glyphs side by side, centred when they fit,
/// starting at the left edge otherwise (where a scroll begins).
pub fn text_preview(glyphs: &[Glyph], panel: Panel, background: Color) -> RgbImage {
    let width = u32::from(panel.size.width);
    let height = u32::from(panel.size.height);
    let background_pixel = Rgb(background.to_bytes());
    let mut preview = RgbImage::from_pixel(width, height, background_pixel);
    let text_width: u32 = glyphs.iter().map(|glyph| u32::from(glyph.width)).sum();
    let mut left = width.saturating_sub(text_width) / 2;
    for glyph in glyphs {
        let top = height.saturating_sub(u32::from(glyph.height)) / 2;
        for (index, lit) in glyph.pixels.iter().enumerate() {
            if !lit {
                continue;
            }
            let column = left + u32::try_from(index % usize::from(glyph.width)).unwrap_or(0);
            let row = top + u32::try_from(index / usize::from(glyph.width)).unwrap_or(0);
            if column < width && row < height {
                preview.put_pixel(column, row, Rgb(glyph.color.to_bytes()));
            }
        }
        left += u32::from(glyph.width);
        if left >= width {
            break;
        }
    }
    preview
}

/// Delay between two steps of a display effect at this speed (1 slow to 100 fast), as
/// watched on the panel: about 45 ms per pixel at speed 80.
fn effect_step(speed: u8) -> Duration {
    let slowness = u64::from(100u8.saturating_sub(speed.min(100)));
    Duration::from_millis(15 + slowness * 3 / 2)
}

const BLINK_HALF_PERIOD: Duration = Duration::from_millis(500);
const BREATH_STEPS: u32 = 24;
const REVEAL_STEPS: u32 = 24;

/// The whole text side by side, one pixel per LED, on the background colour.
fn text_strip(glyphs: &[Glyph], height: u32, background: Color) -> RgbImage {
    let text_width: u32 = glyphs.iter().map(|glyph| u32::from(glyph.width)).sum();
    let mut strip = RgbImage::from_pixel(text_width.max(1), height, Rgb(background.to_bytes()));
    let mut left = 0;
    for glyph in glyphs {
        let top = height.saturating_sub(u32::from(glyph.height)) / 2;
        for (index, lit) in glyph.pixels.iter().enumerate() {
            let column = left + u32::try_from(index % usize::from(glyph.width)).unwrap_or(0);
            let row = top + u32::try_from(index / usize::from(glyph.width)).unwrap_or(0);
            if *lit && column < strip.width() && row < height {
                strip.put_pixel(column, row, Rgb(glyph.color.to_bytes()));
            }
        }
        left += u32::from(glyph.width);
    }
    strip
}

/// The strip placed with its left edge at `left` and its top at `top` (both may be off-panel).
fn place(
    strip: &RgbImage,
    width: u32,
    height: u32,
    left: i64,
    top: i64,
    background: Color,
) -> RgbImage {
    let mut frame = RgbImage::from_pixel(width, height, Rgb(background.to_bytes()));
    image::imageops::replace(&mut frame, strip, left, top);
    frame
}

/// The text as the display animates it, for the preview. Scrolling, blinking and breathing
/// follow what the panel does; snowflakes and laser are approximations.
pub fn text_preview_animation(
    glyphs: &[Glyph],
    panel: Panel,
    background: Color,
    effect: TextEffect,
    speed: u8,
) -> Vec<AnimationFrame> {
    let width = u32::from(panel.size.width);
    let height = u32::from(panel.size.height);
    let strip = text_strip(glyphs, height, background);
    let strip_width = i64::from(strip.width());
    let centred_left = (i64::from(width) - strip_width).max(0) / 2;
    let still = text_preview(glyphs, panel, background);
    let step = effect_step(speed);
    let frame = |picture: RgbImage, duration: Duration| AnimationFrame { picture, duration };
    match effect {
        TextEffect::Fixed => vec![frame(still, Duration::from_secs(1))],
        TextEffect::ScrollLeft | TextEffect::ScrollRight => {
            let lefts = -strip_width..=i64::from(width);
            let lefts: Vec<i64> = match effect {
                TextEffect::ScrollLeft => lefts.rev().collect(),
                _ => lefts.collect(),
            };
            lefts
                .into_iter()
                .map(|left| frame(place(&strip, width, height, left, 0, background), step))
                .collect()
        }
        TextEffect::ScrollUp | TextEffect::ScrollDown => {
            let tops = -i64::from(height)..=i64::from(height);
            let tops: Vec<i64> = match effect {
                TextEffect::ScrollUp => tops.rev().collect(),
                _ => tops.collect(),
            };
            tops.into_iter()
                .map(|top| {
                    let picture = place(&strip, width, height, centred_left, top, background);
                    // Linger while the text is in place.
                    let duration = if top == 0 { step * 20 } else { step * 2 };
                    frame(picture, duration)
                })
                .collect()
        }
        TextEffect::Blink => {
            let blank = RgbImage::from_pixel(width, height, Rgb(background.to_bytes()));
            vec![
                frame(still, BLINK_HALF_PERIOD),
                frame(blank, BLINK_HALF_PERIOD),
            ]
        }
        TextEffect::Breath => (0..BREATH_STEPS)
            .map(|index| {
                let phase = index as f32 / BREATH_STEPS as f32 * std::f32::consts::TAU;
                let brightness = 0.55 - 0.45 * phase.cos();
                frame(fade(&still, background, brightness), step * 2)
            })
            .collect(),
        TextEffect::Snowflakes => (1..=REVEAL_STEPS)
            .map(|index| {
                let picture = reveal(&still, background, |column, row| {
                    // A fixed scatter: each LED gets its own turn to appear.
                    (column * 7 + row * 13) % REVEAL_STEPS < index
                });
                let duration = if index == REVEAL_STEPS {
                    step * 30
                } else {
                    step * 2
                };
                frame(picture, duration)
            })
            .collect(),
        TextEffect::Laser => (0..=width)
            .map(|reached| {
                let mut picture = reveal(&still, background, |column, _| column < reached);
                if reached < width {
                    for row in 0..height {
                        picture.put_pixel(reached, row, Rgb([255, 40, 40]));
                    }
                }
                let duration = if reached == width { step * 30 } else { step };
                frame(picture, duration)
            })
            .collect(),
    }
}

/// The picture with the text scaled towards the background (0 hidden, 1 full).
fn fade(picture: &RgbImage, background: Color, brightness: f32) -> RgbImage {
    let back = background.to_bytes();
    let mut faded = picture.clone();
    for pixel in faded.pixels_mut() {
        for (channel, value) in pixel.0.iter_mut().enumerate() {
            let start = f32::from(back[channel]);
            *value = (start + (f32::from(*value) - start) * brightness).round() as u8;
        }
    }
    faded
}

/// The picture where `shown(column, row)` holds, background elsewhere.
fn reveal(picture: &RgbImage, background: Color, shown: impl Fn(u32, u32) -> bool) -> RgbImage {
    let mut revealed = picture.clone();
    for (column, row, pixel) in revealed.enumerate_pixels_mut() {
        if !shown(column, row) {
            *pixel = Rgb(background.to_bytes());
        }
    }
    revealed
}
