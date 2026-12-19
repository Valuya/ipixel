//! The old demo-scene fire: heat rises from a flickering bed, drifts and cools row by row.

use std::time::Duration;

use image::{Rgb, RgbImage};
use ipixel_protocol::panel::PanelSize;

use super::SeededRandom;
use crate::media::AnimationFrame;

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

/// Frames of fire filling the panel, looping without a visible seam.
pub fn fire(panel: PanelSize) -> Vec<AnimationFrame> {
    let width = usize::from(panel.width);
    let height = usize::from(panel.height);
    let mut random = SeededRandom::new(451);
    // Two rows more than the panel: the burning bed below the bottom edge.
    let mut heat = vec![vec![0.0f32; width]; height + BED_ROWS];
    let mut bed_targets = vec![MAXIMUM_HEAT; width.div_ceil(BED_TONGUE_WIDTH)];
    let mut heat_frames = Vec::with_capacity(FRAME_COUNT + BLEND_FRAMES);
    for frame_index in 0..WARM_UP_FRAMES + FRAME_COUNT + BLEND_FRAMES {
        for target in &mut bed_targets {
            if random.below(4) == 0 {
                *target = 0.45 + 0.85 * random.unit();
            }
        }
        for bed_row in &mut heat[height..] {
            for (column, bed_heat) in bed_row.iter_mut().enumerate() {
                let target = bed_targets[column / BED_TONGUE_WIDTH];
                *bed_heat += (target - *bed_heat) * 0.5;
            }
        }
        // Each cell takes the mean heat of the cells below it, a little cooler: the mean
        // makes smooth tongues, the random cooling makes them flicker.
        for row in 0..height {
            for column in 0..width {
                let left = column.saturating_sub(1);
                let right = (column + 1).min(width - 1);
                let below = &heat[row + 1];
                let mean =
                    (below[left] + below[column] + below[right] + heat[row + 2][column]) / 4.0;
                let cooling = COOLING_PER_ROW * (0.5 + random.unit());
                heat[row][column] = (mean - cooling).max(0.0);
            }
        }
        if frame_index >= WARM_UP_FRAMES {
            heat_frames.push(heat[..height].to_vec());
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
}
