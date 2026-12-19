//! The old demo-scene fire: heat rises from a flickering bed, drifts and cools row by row.
//! Also words that a blaze leaves behind, glowing like embers.

use std::time::Duration;

use image::{Rgb, RgbImage};
use ipixel_protocol::panel::PanelSize;

use super::{FittedWord, SeededRandom, scaled};
use crate::media::AnimationFrame;
use crate::sine_scroller::StripPixel;
use crate::text_render::TextRenderer;

const FRAME_COUNT: usize = 96;
/// Frames blended into the start, so the end flows back into the beginning.
const BLEND_FRAMES: usize = 24;
const WARM_UP_FRAMES: usize = 40;
const FRAME_DURATION: Duration = Duration::from_millis(45);
const MAXIMUM_HEAT: f32 = 1.0;
/// Average heat lost per row climbed, tuned so flames reach about the top of 16 rows.
const COOLING_PER_ROW: f32 = 0.1;
const BED_ROWS: usize = 2;
/// Columns of the bed that flare and fade together: wide tongues rather than noise.
const BED_TONGUE_WIDTH: usize = 5;

/// Colours from cold to hot: black, deep red, orange, yellow, then white.
const HEAT_COLORS: [[u8; 3]; 6] = [
    [0, 0, 0],
    [90, 0, 0],
    [220, 30, 0],
    [255, 120, 0],
    [255, 220, 30],
    [255, 255, 220],
];

/// The heat of every pixel, plus the burning bed below the panel.
struct FireField {
    width: usize,
    height: usize,
    heat: Vec<Vec<f32>>,
    bed_targets: Vec<f32>,
}

impl FireField {
    fn new(panel: PanelSize) -> Self {
        let width = usize::from(panel.width);
        let height = usize::from(panel.height);
        Self {
            width,
            height,
            heat: vec![vec![0.0; width]; height + BED_ROWS],
            bed_targets: vec![MAXIMUM_HEAT; width.div_ceil(BED_TONGUE_WIDTH)],
        }
    }

    /// One frame on: the bed burns at `bed_level` (0 out, 1 full), and every pixel is at
    /// least as hot as `embers` says, when given (embers make flames of their own).
    fn step(&mut self, random: &mut SeededRandom, bed_level: f32, embers: Option<&[Vec<f32>]>) {
        for target in &mut self.bed_targets {
            if random.below(4) == 0 {
                *target = 0.45 + 0.85 * random.unit();
            }
        }
        let height = self.height;
        for bed_row in &mut self.heat[height..] {
            for (column, bed_heat) in bed_row.iter_mut().enumerate() {
                let target = self.bed_targets[column / BED_TONGUE_WIDTH] * bed_level;
                *bed_heat += (target - *bed_heat) * 0.5;
            }
        }
        // Each cell takes the mean heat of the cells below it, a little cooler: the mean
        // makes smooth tongues, the random cooling makes them flicker.
        for row in 0..height {
            for column in 0..self.width {
                let left = column.saturating_sub(1);
                let right = (column + 1).min(self.width - 1);
                let below = &self.heat[row + 1];
                let mean =
                    (below[left] + below[column] + below[right] + self.heat[row + 2][column]) / 4.0;
                let cooling = COOLING_PER_ROW * (0.5 + random.unit());
                let ember = embers.map_or(0.0, |embers| embers[row][column]);
                self.heat[row][column] = (mean - cooling).max(ember).max(0.0);
            }
        }
    }

    fn visible(&self) -> Vec<Vec<f32>> {
        self.heat[..self.height].to_vec()
    }
}

/// Frames of fire filling the panel, looping without a visible seam.
pub fn fire(panel: PanelSize) -> Vec<AnimationFrame> {
    let mut random = SeededRandom::new(451);
    let mut field = FireField::new(panel);
    let mut heat_frames = Vec::with_capacity(FRAME_COUNT + BLEND_FRAMES);
    for frame_index in 0..WARM_UP_FRAMES + FRAME_COUNT + BLEND_FRAMES {
        field.step(&mut random, 1.0, None);
        if frame_index >= WARM_UP_FRAMES {
            heat_frames.push(field.visible());
        }
    }

    (0..FRAME_COUNT)
        .map(|frame_index| {
            let picture = RgbImage::from_fn(panel.width.into(), panel.height.into(), |x, y| {
                let (column, row) = (x as usize, y as usize);
                let own = heat_frames[frame_index][row][column];
                let value = if frame_index < BLEND_FRAMES {
                    // Fade in from where the run continues past its last frame.
                    let share = frame_index as f32 / BLEND_FRAMES as f32;
                    let continuation = heat_frames[FRAME_COUNT + frame_index][row][column];
                    continuation + (own - continuation) * share
                } else {
                    own
                };
                heat_color(value)
            });
            AnimationFrame {
                picture,
                duration: FRAME_DURATION,
            }
        })
        .collect()
}

/// When things happen in a word's turn, in frames from its start.
struct BurnTimeline;

impl BurnTimeline {
    /// The blaze grows from nothing to full.
    const IGNITION_END: usize = 16;
    /// The letters start glowing under the full blaze.
    const REVEAL_START: usize = 12;
    const REVEAL_END: usize = 34;
    /// The blaze dies down and leaves the glowing letters.
    const BLAZE_FADE_START: usize = 34;
    const BLAZE_FADE_END: usize = 52;
    /// The letters cool to nothing.
    const EMBERS_FADE_START: usize = 80;
    const EMBERS_FADE_END: usize = 98;
    /// Dark frames for the last smoke to clear, so the next word (or the loop) starts clean.
    const END: usize = 108;

    fn ramp(frame: usize, start: usize, end: usize) -> f32 {
        ((frame as f32 - start as f32) / (end - start) as f32).clamp(0.0, 1.0)
    }

    /// How hard the bed burns: past 1, so the blaze covers the whole panel.
    const BLAZE_STRENGTH: f32 = 1.8;

    fn bed_level(frame: usize) -> f32 {
        Self::BLAZE_STRENGTH
            * Self::ramp(frame, 0, Self::IGNITION_END)
            * (1.0 - Self::ramp(frame, Self::BLAZE_FADE_START, Self::BLAZE_FADE_END))
    }

    fn glow(frame: usize) -> f32 {
        Self::ramp(frame, Self::REVEAL_START, Self::REVEAL_END)
            * (1.0 - Self::ramp(frame, Self::EMBERS_FADE_START, Self::EMBERS_FADE_END))
    }
}

/// Embers give off this share of their glow as heat: enough for small flames above the
/// letters, not so much that the flames hide them.
const EMBER_FLAME_SHARE: f32 = 0.55;
/// The heat a fully glowing letter is drawn at: yellow to white.
const LETTER_HEAT: f32 = 0.88;
/// Rows between the letters and the bottom edge.
const LETTER_BOTTOM_MARGIN: u32 = 1;
const TALLEST_LETTERS: u32 = 12;
/// Text that does not fit at this height burns in several parts, one after the other.
const SMALLEST_LETTERS: u32 = 10;

/// Frames of each word, in turn (cut in parts when too long), revealed by a blaze that burns down and leaves it glowing.
pub fn burning_text(
    words: &[String],
    renderer: &TextRenderer,
    panel: PanelSize,
) -> Vec<AnimationFrame> {
    let width = usize::from(panel.width);
    let height = usize::from(panel.height);
    let mut random = SeededRandom::new(1666);
    let mut field = FireField::new(panel);
    let mut frames = Vec::new();
    let parts = words
        .iter()
        .flat_map(|word| FittedWord::split_to_fit(word, renderer, panel, SMALLEST_LETTERS));
    for part in parts {
        let layout = FittedWord::build(&part, renderer, panel, TALLEST_LETTERS);
        let left = (u32::from(panel.width).saturating_sub(layout.strip.width()) / 2) as i64;
        let top =
            u32::from(panel.height).saturating_sub(layout.height + LETTER_BOTTOM_MARGIN) as i64;
        let letter_at =
            |column: usize, row: usize| layout.strip.pixel(column as i64 - left, row as i64 - top);
        for frame in 0..BurnTimeline::END {
            let glow = BurnTimeline::glow(frame);
            let embers: Vec<Vec<f32>> = (0..height)
                .map(|row| {
                    (0..width)
                        .map(|column| match letter_at(column, row) {
                            StripPixel::Dark => 0.0,
                            _ => glow * EMBER_FLAME_SHARE,
                        })
                        .collect()
                })
                .collect();
            field.step(&mut random, BurnTimeline::bed_level(frame), Some(&embers));
            let picture = RgbImage::from_fn(panel.width.into(), panel.height.into(), |x, y| {
                let (column, row) = (x as usize, y as usize);
                let flame = heat_color(field.heat[row][column]);
                let flicker = 0.9 + 0.1 * random.unit();
                match letter_at(column, row) {
                    StripPixel::Dark => flame,
                    StripPixel::Text => {
                        let letter_heat = LETTER_HEAT * glow * flicker;
                        heat_color(letter_heat.max(field.heat[row][column]))
                    }
                    StripPixel::Painted(color) => brighter(flame, scaled(color, glow * flicker)),
                }
            });
            frames.push(AnimationFrame {
                picture,
                duration: FRAME_DURATION,
            });
        }
    }
    frames
}

fn brighter(first: Rgb<u8>, second: Rgb<u8>) -> Rgb<u8> {
    Rgb(std::array::from_fn(|channel| {
        first.0[channel].max(second.0[channel])
    }))
}

fn heat_color(heat: f32) -> Rgb<u8> {
    let position = (heat / MAXIMUM_HEAT).clamp(0.0, 1.0) * (HEAT_COLORS.len() - 1) as f32;
    let index = (position as usize).min(HEAT_COLORS.len() - 2);
    let share = position - index as f32;
    let (from, to) = (HEAT_COLORS[index], HEAT_COLORS[index + 1]);
    Rgb(std::array::from_fn(|channel| {
        (f32::from(from[channel]) + (f32::from(to[channel]) - f32::from(from[channel])) * share)
            .round() as u8
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fire_is_hot_at_the_bottom_and_dark_at_the_top() {
        let panel = PanelSize {
            width: 64,
            height: 16,
        };
        let frames = fire(panel);
        assert_eq!(frames.len(), FRAME_COUNT);
        let red_total = |row: u32| -> u32 {
            frames
                .iter()
                .map(|frame| {
                    (0..64)
                        .map(|column| u32::from(frame.picture.get_pixel(column, row).0[0]))
                        .sum::<u32>()
                })
                .sum()
        };
        assert!(red_total(15) > 2 * red_total(0));
    }

    #[test]
    fn the_blaze_dies_before_the_letters_and_both_end_dark() {
        assert_eq!(BurnTimeline::bed_level(0), 0.0);
        assert_eq!(
            BurnTimeline::bed_level(BurnTimeline::REVEAL_END),
            BurnTimeline::BLAZE_STRENGTH
        );
        assert_eq!(BurnTimeline::glow(BurnTimeline::BLAZE_FADE_END), 1.0);
        assert_eq!(BurnTimeline::bed_level(BurnTimeline::BLAZE_FADE_END), 0.0);
        assert_eq!(BurnTimeline::glow(BurnTimeline::EMBERS_FADE_END), 0.0);
    }
}
