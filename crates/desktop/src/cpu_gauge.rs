//! A CPU gauge for the panel: a cool face, a rainbow "CPU" label and a bar going from
//! green to red, with a shimmer running along it.

use std::f32::consts::TAU;
use std::time::Duration;

use anyhow::Context;
use image::{Rgb, RgbImage};
use ipixel_protocol::panel::PanelSize;

use crate::media::AnimationFrame;
use crate::pixel_art::{SPRITE_SIZE, Sprite};
use crate::sine_scroller::{PictureStrip, StripPixel, rainbow};
use crate::text_render::TextRenderer;

const LABEL: &str = "CPU";
const LABEL_HEIGHT: u32 = 9;
const FRAME_COUNT: u32 = 20;
const FRAME_DURATION: Duration = Duration::from_millis(70);
const BORDER_COLOR: Rgb<u8> = Rgb([70, 70, 90]);
const EMPTY_COLOR: Rgb<u8> = Rgb([8, 8, 24]);
/// Hue of an empty gauge (green); a full one is red (hue 0).
const GREEN_HUE: f32 = 1.0 / 3.0;

/// Cumulated CPU time since boot, from the first line of `/proc/stat`.
#[derive(Debug, Clone, Copy)]
pub struct CpuTimes {
    busy: u64,
    total: u64,
}

impl CpuTimes {
    pub fn read() -> anyhow::Result<Self> {
        let statistics = std::fs::read_to_string("/proc/stat").context("reading /proc/stat")?;
        Self::parse(&statistics)
    }

    fn parse(statistics: &str) -> anyhow::Result<Self> {
        let line = statistics.lines().next().context("empty /proc/stat")?;
        let counters: Vec<u64> = line
            .split_whitespace()
            .skip(1)
            .map(str::parse)
            .collect::<Result<_, _>>()
            .context("unexpected /proc/stat line")?;
        anyhow::ensure!(counters.len() >= 5, "unexpected /proc/stat line: {line}");
        // user nice system idle iowait irq softirq steal ...
        let idle = counters[3] + counters[4];
        let total: u64 = counters.iter().take(8).sum();
        Ok(Self {
            busy: total - idle,
            total,
        })
    }

    /// Share of the time spent busy between two readings, from 0 to 1.
    pub fn load_since(&self, earlier: &CpuTimes) -> f32 {
        let total = self.total.saturating_sub(earlier.total);
        if total == 0 {
            return 0.0;
        }
        (self.busy.saturating_sub(earlier.busy) as f32 / total as f32).clamp(0.0, 1.0)
    }
}

/// The gauge showing `load` (0 to 1), as a short looping animation.
pub fn cpu_gauge(load: f32, renderer: &TextRenderer, panel: PanelSize) -> Vec<AnimationFrame> {
    let width = u32::from(panel.width);
    let height = u32::from(panel.height);
    let label = PictureStrip::build(LABEL, renderer, LABEL_HEIGHT);
    let sprite_left = 1;
    let sprite_top = height.saturating_sub(SPRITE_SIZE) / 2;
    let label_left = sprite_left + SPRITE_SIZE + 2;
    let label_top = height.saturating_sub(LABEL_HEIGHT) / 2;
    let bar_left = label_left + label.width() + 2;
    let bar_right = width.saturating_sub(2);
    let bar_top = height.saturating_sub(10) / 2;
    let bar_bottom = bar_top + 9;
    let inner_width = bar_right.saturating_sub(bar_left + 1).max(1);
    let filled = (load.clamp(0.0, 1.0) * inner_width as f32).round() as u32;

    (0..FRAME_COUNT)
        .map(|frame_index| {
            let time = frame_index as f32 / FRAME_COUNT as f32;
            let mut picture = RgbImage::new(width, height);
            for row in 0..SPRITE_SIZE {
                for column in 0..SPRITE_SIZE {
                    if let Some(color) = Sprite::CoolFace.pixel(column, row) {
                        put(&mut picture, sprite_left + column, sprite_top + row, color);
                    }
                }
            }
            for column in 0..label.width() {
                let color = rainbow((column as f32 / 18.0 + time).rem_euclid(1.0));
                for row in 0..LABEL_HEIGHT {
                    if label.pixel(i64::from(column), i64::from(row)) == StripPixel::Text {
                        put(&mut picture, label_left + column, label_top + row, color);
                    }
                }
            }
            for column in bar_left..=bar_right {
                put(&mut picture, column, bar_top, BORDER_COLOR);
                put(&mut picture, column, bar_bottom, BORDER_COLOR);
            }
            for row in bar_top..=bar_bottom {
                put(&mut picture, bar_left, row, BORDER_COLOR);
                put(&mut picture, bar_right, row, BORDER_COLOR);
            }
            for offset in 0..inner_width {
                let position = offset as f32 / inner_width as f32;
                let color = if offset < filled {
                    let shimmer = 0.7 + 0.3 * ((position * 2.0 - time) * TAU).sin();
                    scale(rainbow(GREEN_HUE * (1.0 - position)), shimmer)
                } else {
                    EMPTY_COLOR
                };
                for row in bar_top + 1..bar_bottom {
                    put(&mut picture, bar_left + 1 + offset, row, color);
                }
            }
            AnimationFrame {
                picture,
                duration: FRAME_DURATION,
            }
        })
        .collect()
}

fn put(picture: &mut RgbImage, column: u32, row: u32, color: Rgb<u8>) {
    if column < picture.width() && row < picture.height() {
        picture.put_pixel(column, row, color);
    }
}

fn scale(color: Rgb<u8>, factor: f32) -> Rgb<u8> {
    Rgb(color
        .0
        .map(|channel| (f32::from(channel) * factor).round() as u8))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn load_counts_iowait_as_idle() {
        let before = CpuTimes::parse("cpu  100 0 100 700 100 0 0 0 0 0\n").expect("parses");
        let after = CpuTimes::parse("cpu  150 0 150 800 100 0 0 0 0 0\n").expect("parses");
        assert!((after.load_since(&before) - 0.5).abs() < 1e-6);
    }
}
