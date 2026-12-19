//! Words on a sign that turns in 3D: each half turn shows the next word on its other face.

use std::f32::consts::PI;
use std::time::Duration;

use image::RgbImage;
use ipixel_protocol::panel::PanelSize;

use super::scaled;
use crate::media::AnimationFrame;
use crate::sine_scroller::{PictureStrip, StripPixel, WaveColors};
use crate::text_render::TextRenderer;

const FRAME_DURATION: Duration = Duration::from_millis(40);
/// Frames a word stays facing the viewer.
const HOLD_FRAMES: u32 = 30;
/// Frames of a half turn.
const TURN_FRAMES: u32 = 22;
/// Distance from the viewer to the sign's axis, in panel pixels: the smaller, the deeper.
const VIEWING_DISTANCE: f32 = 70.0;
/// Columns between the sign's edge and the panel's edge.
const SIDE_MARGIN: u32 = 2;
const COLOR_CYCLE_COLUMNS: f32 = 40.0;
/// Colour cycles over the whole loop: a whole number, so the loop has no seam.
const COLOR_CYCLES_PER_LOOP: f32 = 2.0;
const SHADOW_LIGHT: f32 = 0.35;

/// One face of the sign: a word laid out at a height that fits the panel width.
struct SignFace {
    strip: PictureStrip,
    height: u32,
}

impl SignFace {
    fn build(word: &str, renderer: &TextRenderer, panel: PanelSize) -> Self {
        let room = u32::from(panel.width) - 2 * SIDE_MARGIN;
        let mut height = u32::from(panel.height) - 2;
        loop {
            let strip = PictureStrip::build(word, renderer, height);
            if strip.width() <= room || height <= 7 {
                return Self { strip, height };
            }
            height -= 1;
        }
    }
}

/// Frames of `words` taking turns on a sign that spins around its vertical axis.
pub fn spinning_text(
    words: &[String],
    renderer: &TextRenderer,
    panel: PanelSize,
    colors: &WaveColors,
) -> Vec<AnimationFrame> {
    let faces: Vec<SignFace> = words
        .iter()
        .map(|word| SignFace::build(word, renderer, panel))
        .collect();
    if faces.is_empty() {
        return Vec::new();
    }
    let frames_per_word = HOLD_FRAMES + TURN_FRAMES;
    let total_frames = frames_per_word * faces.len() as u32;
    let center_column = f32::from(panel.width) / 2.0;
    let center_row = f32::from(panel.height) / 2.0;

    (0..total_frames)
        .map(|frame_index| {
            let word_index = (frame_index / frames_per_word) as usize;
            let step = frame_index % frames_per_word;
            let turn_progress = step.saturating_sub(HOLD_FRAMES) as f32 / TURN_FRAMES as f32;
            // Ease in and out, so the sign starts and stops turning gently.
            let angle = PI * (1.0 - (PI * turn_progress).cos()) / 2.0;
            let (sine, cosine) = angle.sin_cos();
            let front = &faces[word_index];
            let back = &faces[(word_index + 1) % faces.len()];
            let (face, facing) = if cosine >= 0.0 {
                (front, 1.0)
            } else {
                (back, -1.0)
            };
            let light = SHADOW_LIGHT + (1.0 - SHADOW_LIGHT) * cosine.abs();
            let color_time = COLOR_CYCLES_PER_LOOP * frame_index as f32 / total_frames as f32;

            let mut picture = RgbImage::new(panel.width.into(), panel.height.into());
            for panel_column in 0..u32::from(panel.width) {
                let screen = panel_column as f32 + 0.5 - center_column;
                // Where on the sign this column looks, in perspective: solve
                // screen = distance * along * cosine / (distance + along * sine).
                let denominator = VIEWING_DISTANCE * cosine - screen * sine;
                if denominator.abs() < 1e-3 {
                    continue;
                }
                let along = screen * VIEWING_DISTANCE / denominator;
                let depth = VIEWING_DISTANCE + along * sine;
                if depth <= 1.0 {
                    continue;
                }
                let magnification = VIEWING_DISTANCE / depth;
                // The back face reads the right way round once it faces the viewer.
                let face_along = along * facing;
                let strip_column = (face_along + face.strip.width() as f32 / 2.0).floor() as i64;
                let text_color =
                    colors.color_at(strip_column as f32 / COLOR_CYCLE_COLUMNS + color_time);
                for panel_row in 0..u32::from(panel.height) {
                    let offset = (panel_row as f32 + 0.5 - center_row) / magnification;
                    let strip_row = (offset + face.height as f32 / 2.0).floor() as i64;
                    let color = match face.strip.pixel(strip_column, strip_row) {
                        StripPixel::Dark => continue,
                        StripPixel::Text => text_color,
                        StripPixel::Painted(color) => color,
                    };
                    picture.put_pixel(panel_column, panel_row, scaled(color, light));
                }
            }
            AnimationFrame {
                picture,
                duration: FRAME_DURATION,
            }
        })
        .collect()
}
