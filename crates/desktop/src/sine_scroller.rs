//! A demo-scene sine scroller: text sliding across the panel, every column riding a sine
//! wave, coloured by a rainbow that cycles. Rendered here as frames, played as a GIF.

use std::f32::consts::TAU;
use std::time::Duration;

use image::{Rgb, RgbImage};
use ipixel_protocol::command::Color;
use ipixel_protocol::panel::PanelSize;
use ipixel_protocol::text::{Glyph, GlyphFormat};

use crate::media::AnimationFrame;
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

/// Lit pixels of the whole text, side by side.
struct TextStrip {
    width: u32,
    height: u32,
    lit: Vec<bool>,
}

impl TextStrip {
    fn from_glyphs(glyphs: &[Glyph], height: u32) -> Self {
        let width: u32 = glyphs.iter().map(|glyph| u32::from(glyph.width)).sum();
        let mut lit = vec![false; (width * height) as usize];
        let mut left = 0;
        for glyph in glyphs {
            let glyph_width = usize::from(glyph.width.max(1));
            for (index, pixel) in glyph.pixels.iter().enumerate() {
                let column = left + (index % glyph_width) as u32;
                let row = (index / glyph_width) as u32;
                if *pixel && row < height {
                    lit[(row * width + column) as usize] = true;
                }
            }
            left += u32::from(glyph.width);
        }
        Self { width, height, lit }
    }

    fn is_lit(&self, column: i64, row: i64) -> bool {
        if column < 0 || row < 0 || column >= i64::from(self.width) || row >= i64::from(self.height)
        {
            return false;
        }
        self.lit[(row as u32 * self.width + column as u32) as usize]
    }
}

pub fn sine_scroller(
    text: &str,
    renderer: &TextRenderer,
    panel: PanelSize,
    options: SineScrollerOptions,
) -> Vec<AnimationFrame> {
    let panel_width = u32::from(panel.width);
    let panel_height = u32::from(panel.height);
    let text_height = ((panel_height as f32 * options.text_height_ratio).round() as u32).max(5);
    let glyph_height = u8::try_from(text_height).unwrap_or(u8::MAX);
    let glyphs = renderer.render(text, glyph_height, Color::WHITE, GlyphFormat::Sized);
    let strip = TextStrip::from_glyphs(&glyphs, text_height);
    let amplitude = (panel_height - text_height) as f32 / 2.0;
    let resting_top = amplitude;
    let travel = strip.width + panel_width;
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
                let color = rainbow(hue);
                for panel_row in 0..panel_height {
                    let strip_row = (panel_row as f32 - top).round() as i64;
                    if strip.is_lit(strip_column, strip_row) {
                        picture.put_pixel(panel_column, panel_row, color);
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
fn rainbow(hue: f32) -> Rgb<u8> {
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
