//! Self-contained demo animations, computed frame by frame and played as looping GIFs:
//! spinning cubes, falling blocks, fire, and text turning in 3D.

mod cubes;
mod falling_blocks;
mod fire;
mod spinning_text;

pub use cubes::spinning_cubes;
pub use falling_blocks::falling_blocks;
pub use fire::{burning_text, fire};
pub use spinning_text::spinning_text;

use image::Rgb;
use ipixel_protocol::panel::PanelSize;

use crate::media::AnimationFrame;
use crate::sine_scroller::{PictureStrip, WaveColors};
use crate::text_render::TextRenderer;

/// Every demo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Demo {
    Cubes,
    FallingBlocks,
    Fire,
    SpinningText,
    BurningText,
}

impl Demo {
    pub const ALL: [Demo; 5] = [
        Demo::Cubes,
        Demo::FallingBlocks,
        Demo::Fire,
        Demo::SpinningText,
        Demo::BurningText,
    ];

    /// Whether the demo shows words of the user's.
    pub fn uses_words(self) -> bool {
        matches!(self, Demo::SpinningText | Demo::BurningText)
    }

    /// Whether the demo colours its letters with a palette.
    pub fn uses_palette(self) -> bool {
        self == Demo::SpinningText
    }

    /// The demo's frames; `words` and `colors` only matter to the demos that use them.
    pub fn frames(
        self,
        words: &[String],
        colors: &WaveColors,
        renderer: &TextRenderer,
        panel: PanelSize,
    ) -> Vec<AnimationFrame> {
        match self {
            Demo::Cubes => spinning_cubes(panel),
            Demo::FallingBlocks => falling_blocks(panel),
            Demo::Fire => fire(panel),
            Demo::SpinningText => spinning_text(words, renderer, panel, colors),
            Demo::BurningText => burning_text(words, renderer, panel),
        }
    }
}

/// Words typed as one text, separated by `|`, empty ones dropped.
pub fn split_words(text: &str) -> Vec<String> {
    text.split('|')
        .map(str::trim)
        .filter(|word| !word.is_empty())
        .map(str::to_owned)
        .collect()
}

/// A small deterministic random source, so a demo looks the same every time it is made.
pub(crate) struct SeededRandom {
    state: u64,
}

impl SeededRandom {
    pub(crate) fn new(seed: u64) -> Self {
        Self { state: seed.max(1) }
    }

    /// xorshift64*.
    pub(crate) fn next_value(&mut self) -> u64 {
        self.state ^= self.state >> 12;
        self.state ^= self.state << 25;
        self.state ^= self.state >> 27;
        self.state.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    /// A whole number in `0..bound` (`bound` must not be zero).
    pub(crate) fn below(&mut self, bound: u32) -> u32 {
        ((self.next_value() >> 32) % u64::from(bound)) as u32
    }

    /// A number in `0.0..1.0`.
    pub(crate) fn unit(&mut self) -> f32 {
        (self.next_value() >> 40) as f32 / (1u64 << 24) as f32
    }
}

/// A word laid out as large as possible up to `tallest` rows, narrow enough for the panel.
pub(crate) struct FittedWord {
    pub(crate) strip: PictureStrip,
    pub(crate) height: u32,
}

impl FittedWord {
    /// Columns kept free on each side of the panel.
    const SIDE_MARGIN: u32 = 2;
    const SMALLEST_HEIGHT: u32 = 7;

    pub(crate) fn build(
        word: &str,
        renderer: &TextRenderer,
        panel: PanelSize,
        tallest: u32,
    ) -> Self {
        let room = u32::from(panel.width).saturating_sub(2 * Self::SIDE_MARGIN);
        let mut height = tallest;
        loop {
            let strip = PictureStrip::build(word, renderer, height);
            if strip.width() <= room || height <= Self::SMALLEST_HEIGHT {
                return Self { strip, height };
            }
            height -= 1;
        }
    }
}

/// `color` with every channel multiplied by `factor` (clamped to the channel range).
pub(crate) fn scaled(color: Rgb<u8>, factor: f32) -> Rgb<u8> {
    Rgb(color
        .0
        .map(|channel| (f32::from(channel) * factor).round().clamp(0.0, 255.0) as u8))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seeded_random_repeats_and_stays_in_range() {
        let mut first = SeededRandom::new(7);
        let mut second = SeededRandom::new(7);
        for _ in 0..100 {
            let value = first.below(5);
            assert_eq!(value, second.below(5));
            assert!(value < 5);
            let unit = first.unit();
            second.unit();
            assert!((0.0..1.0).contains(&unit));
        }
    }
}
