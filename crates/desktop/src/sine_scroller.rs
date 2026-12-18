//! A demo-scene sine scroller: text sliding across the panel, every column riding a sine
//! wave, coloured by a rainbow that cycles. Rendered here as frames, played as a GIF.

use std::f32::consts::TAU;
use std::time::Duration;

use image::{Rgb, RgbImage};
use ipixel_protocol::command::Color;
use ipixel_protocol::panel::PanelSize;
use ipixel_protocol::text::{Glyph, GlyphFormat};

use crate::media::AnimationFrame;
use crate::pixel_art::{SPRITE_SIZE, Sprite, TextPiece, split_pieces};
use crate::text_render::TextRenderer;

#[derive(Debug, Clone, Copy)]
pub struct SineScrollerOptions {
    /// Text height relative to the panel height (the rest is room for the wave).
    pub text_height_ratio: f32,
    /// Columns per sine period.
    pub wavelength: f32,
    /// Sine phase advance per frame, in periods.
    pub wave_speed: f32,
    /// Columns per rainbow cycle.
    pub rainbow_length: f32,
    /// Rainbow advance per frame, in cycles.
    pub rainbow_speed: f32,
    /// Pixels scrolled per frame.
    pub scroll_step: u32,
    pub frame_duration: Duration,
}

impl Default for SineScrollerOptions {
    fn default() -> Self {
        Self {
            text_height_ratio: 0.72,
            wavelength: 60.0,
            wave_speed: 0.07,
            rainbow_length: 48.0,
            rainbow_speed: 0.03,
            scroll_step: 2,
            frame_duration: Duration::from_millis(45),
        }
    }
}

/// What one pixel of a strip shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum StripPixel {
    Dark,
    /// Part of a letter: coloured by whoever draws the strip.
    Text,
    /// Part of a sprite, with its own colour.
    Painted(Rgb<u8>),
}

/// Text and sprites laid side by side, one column after another.
pub(crate) struct PictureStrip {
    height: u32,
    columns: Vec<Vec<StripPixel>>,
}

impl PictureStrip {
    /// Lays out `text`, its `:shortcode:` markers drawn as sprites centred on the strip.
    pub(crate) fn build(text: &str, renderer: &TextRenderer, height: u32) -> Self {
        let mut strip = Self {
            height,
            columns: Vec::new(),
        };
        let glyph_height = u8::try_from(height).unwrap_or(u8::MAX);
        for piece in split_pieces(text) {
            match piece {
                TextPiece::Words(words) => {
                    let glyphs =
                        renderer.render(&words, glyph_height, Color::WHITE, GlyphFormat::Sized);
                    for glyph in &glyphs {
                        strip.push_glyph(glyph);
                    }
                }
                TextPiece::Picture(sprite) => strip.push_sprite(sprite),
            }
        }
        strip
    }

    fn push_glyph(&mut self, glyph: &Glyph) {
        let glyph_width = usize::from(glyph.width);
        for column in 0..glyph_width {
            let pixels = (0..self.height as usize)
                .map(|row| {
                    let lit = glyph.pixels.get(row * glyph_width + column).copied();
                    if lit == Some(true) {
                        StripPixel::Text
                    } else {
                        StripPixel::Dark
                    }
                })
                .collect();
            self.columns.push(pixels);
        }
    }

    fn push_sprite(&mut self, sprite: Sprite) {
        let top = i64::from(self.height.saturating_sub(SPRITE_SIZE) / 2);
        self.columns
            .push(vec![StripPixel::Dark; self.height as usize]);
        for column in 0..SPRITE_SIZE {
            let pixels = (0..i64::from(self.height))
                .map(|row| {
                    u32::try_from(row - top)
                        .ok()
                        .and_then(|sprite_row| sprite.pixel(column, sprite_row))
                        .map_or(StripPixel::Dark, StripPixel::Painted)
                })
                .collect();
            self.columns.push(pixels);
        }
        self.columns
            .push(vec![StripPixel::Dark; self.height as usize]);
    }

    pub(crate) fn width(&self) -> u32 {
        u32::try_from(self.columns.len()).unwrap_or(u32::MAX)
    }

    pub(crate) fn pixel(&self, column: i64, row: i64) -> StripPixel {
        usize::try_from(column)
            .ok()
            .and_then(|column| self.columns.get(column))
            .zip(usize::try_from(row).ok())
            .and_then(|(pixels, row)| pixels.get(row).copied())
            .unwrap_or(StripPixel::Dark)
    }
}

/// Frames of `text` (with optional `:shortcode:` sprites) scrolling along a sine wave.
pub fn sine_scroller(
    text: &str,
    renderer: &TextRenderer,
    panel: PanelSize,
    options: SineScrollerOptions,
) -> Vec<AnimationFrame> {
    let panel_width = u32::from(panel.width);
    let panel_height = u32::from(panel.height);
    let text_height = ((panel_height as f32 * options.text_height_ratio).round() as u32).max(5);
    let strip = PictureStrip::build(text, renderer, text_height);
    let amplitude = (panel_height - text_height) as f32 / 2.0;
    let resting_top = amplitude;
    let travel = strip.width() + panel_width;
    let frame_count = travel.div_ceil(options.scroll_step.max(1));

    (0..frame_count)
        .map(|frame_index| {
            let scroll = frame_index * options.scroll_step;
            let time = frame_index as f32;
            let mut picture = RgbImage::new(panel_width, panel_height);
            for panel_column in 0..panel_width {
                let strip_column = i64::from(panel_column + scroll) - i64::from(panel_width);
                let phase = strip_column as f32 / options.wavelength + time * options.wave_speed;
                let top = resting_top + amplitude * (phase * TAU).sin();
                let hue = (strip_column as f32 / options.rainbow_length
                    + time * options.rainbow_speed)
                    .rem_euclid(1.0);
                let text_color = rainbow(hue);
                for panel_row in 0..panel_height {
                    let strip_row = (panel_row as f32 - top).round() as i64;
                    match strip.pixel(strip_column, strip_row) {
                        StripPixel::Dark => {}
                        StripPixel::Text => picture.put_pixel(panel_column, panel_row, text_color),
                        StripPixel::Painted(color) => {
                            picture.put_pixel(panel_column, panel_row, color);
                        }
                    }
                }
            }
            AnimationFrame {
                picture,
                duration: options.frame_duration,
            }
        })
        .collect()
}

/// Fully saturated colour at `hue` (0 to 1).
pub(crate) fn rainbow(hue: f32) -> Rgb<u8> {
    let sector = hue * 6.0;
    let rising = sector.fract();
    let falling = 1.0 - rising;
    let (red, green, blue) = match sector as u32 {
        0 => (1.0, rising, 0.0),
        1 => (falling, 1.0, 0.0),
        2 => (0.0, 1.0, rising),
        3 => (0.0, falling, 1.0),
        4 => (rising, 0.0, 1.0),
        _ => (1.0, 0.0, falling),
    };
    let channel = |value: f32| (value * 255.0).round() as u8;
    Rgb([channel(red), channel(green), channel(blue)])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rainbow_starts_red_and_passes_through_green() {
        assert_eq!(rainbow(0.0), Rgb([255, 0, 0]));
        assert_eq!(rainbow(2.0 / 6.0), Rgb([0, 255, 0]));
    }
}
