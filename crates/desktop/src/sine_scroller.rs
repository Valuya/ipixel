//! A demo-scene sine scroller: text sliding across the panel, every column riding a sine
//! wave, coloured by a rainbow that cycles. Rendered here as frames, played as a GIF.

use std::f32::consts::{PI, TAU};
use std::time::Duration;

use image::{Rgb, RgbImage};
use ipixel_protocol::command::Color;
use ipixel_protocol::panel::PanelSize;
use ipixel_protocol::text::{Glyph, GlyphFormat};

use crate::media::AnimationFrame;
use crate::pixel_art::{Picture, SPRITE_SIZE, TextPiece, split_pieces};
use crate::text_render::TextRenderer;

#[derive(Debug, Clone)]
pub struct SineScrollerOptions {
    /// Colours the letters cycle through along the text.
    pub colors: WaveColors,
    /// Text height relative to the panel height (the rest is room for the wave).
    pub text_height_ratio: f32,
    /// Columns per sine period.
    pub wavelength: f32,
    /// Sine phase advance per frame, in periods.
    pub wave_speed: f32,
    /// Columns per colour cycle.
    pub color_cycle_length: f32,
    /// Colour cycle advance per frame, in cycles.
    pub color_speed: f32,
    /// Pixels scrolled per frame.
    pub scroll_step: u32,
    pub frame_duration: Duration,
    /// The path the wave follows.
    pub path: WavePath,
}

impl Default for SineScrollerOptions {
    fn default() -> Self {
        Self {
            text_height_ratio: 0.72,
            wavelength: 60.0,
            wave_speed: 0.07,
            colors: WaveColors::Rainbow,
            color_cycle_length: 48.0,
            color_speed: 0.03,
            scroll_step: 2,
            frame_duration: Duration::from_millis(45),
            path: WavePath::Flat,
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
                TextPiece::Picture(picture) => strip.push_picture(&picture),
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

    fn push_picture(&mut self, picture: &Picture) {
        // Sprites keep their drawn size; other emojis fill the text height.
        let size = match picture {
            Picture::Sprite(_) => SPRITE_SIZE,
            Picture::Emoji(_) => self.height.saturating_sub(2).max(SPRITE_SIZE),
        };
        let Some(image) = picture.image(size) else {
            return;
        };
        let top = i64::from(self.height.saturating_sub(size) / 2);
        self.columns
            .push(vec![StripPixel::Dark; self.height as usize]);
        for column in 0..size {
            let pixels = (0..i64::from(self.height))
                .map(|row| {
                    u32::try_from(row - top)
                        .ok()
                        .and_then(|image_row| image.get_pixel_checked(column, image_row))
                        .filter(|pixel| pixel.0[3] > 0)
                        .map_or(StripPixel::Dark, |pixel| {
                            StripPixel::Painted(Rgb([pixel.0[0], pixel.0[1], pixel.0[2]]))
                        })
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

/// The path the text rides along, on top of its sine wave.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum WavePath {
    /// A flat sine wave.
    #[default]
    Flat,
    /// A half turn around a vertical drum: in along its front, away along its back.
    Cylinder,
    /// A ribbon twisting around the horizontal axis.
    Twister,
    /// A wave running through the depth: letters swell as they come close.
    DepthWave,
}

impl WavePath {
    pub const ALL: [WavePath; 4] = [
        WavePath::Flat,
        WavePath::Cylinder,
        WavePath::Twister,
        WavePath::DepthWave,
    ];
}

/// Drum radius and position of its axis, relative to the panel width.
const DRUM_RADIUS_RATIO: f32 = 0.22;
const DRUM_AXIS_RATIO: f32 = 0.25;
/// Letters are smaller on the drum path, so its front and its back fit above each other.
const DRUM_TEXT_HEIGHT_RATIO: f32 = 0.62;
/// Middle of the letters in front of the drum and behind it, relative to the panel height.
const DRUM_FRONT_ROW_RATIO: f32 = 0.63;
const DRUM_BACK_ROW_RATIO: f32 = 0.21;
/// Share of the sine wave kept on the drum path.
const DRUM_WAVE_SHARE: f32 = 0.35;
/// Size and brightness of the letters behind the drum.
const DRUM_BACK_SCALE: f32 = 0.6;
const DRUM_BACK_BRIGHTNESS: f32 = 0.35;
/// Columns per twister turn, and turns per frame.
const TWIST_LENGTH: f32 = 220.0;
const TWIST_SPEED: f32 = 0.014;
/// How long the ribbon lingers face on (0 turns evenly, below 1).
const TWIST_LINGER: f32 = 0.85;
/// Below this, the twisted ribbon is seen edge-on and shows nothing.
const EDGE_ON: f32 = 0.2;
/// Columns per depth wave, how much the letters swell, and periods per frame.
const DEPTH_WAVELENGTH: f32 = 72.0;
const DEPTH_SWELL: f32 = 0.3;
const DEPTH_SPEED: f32 = 0.025;
/// Brightness of what is furthest away.
const FAR_BRIGHTNESS: f32 = 0.4;

/// Where one strip column lands on the panel.
struct ColumnPlacement {
    strip_column: i64,
    center_x: f32,
    width: f32,
    center_y: f32,
    /// Height of the letters relative to the strip; negative shows them upside down.
    vertical_scale: f32,
    brightness: f32,
    /// Further away is lower: drawn first, hidden by what is in front.
    depth: f32,
}

/// The half turn around the drum, seen from a little above.
struct DrumPath {
    axis: f32,
    radius: f32,
    /// Columns from the right edge of the panel to the drum.
    approach: f32,
}

impl DrumPath {
    fn new(panel: PanelSize) -> Self {
        let panel_width = f32::from(panel.width);
        let axis = panel_width * DRUM_AXIS_RATIO;
        Self {
            axis,
            radius: panel_width * DRUM_RADIUS_RATIO,
            approach: panel_width - axis,
        }
    }

    /// Columns travelled from entering the panel to leaving it.
    fn length(&self) -> f32 {
        self.approach + PI * self.radius + self.approach / DRUM_BACK_SCALE
    }

    /// Angle around the drum after `travelled` columns: 0 in front, half a turn behind.
    fn angle(&self, travelled: f32) -> f32 {
        ((travelled - self.approach) / self.radius).clamp(0.0, PI)
    }

    /// From 0 behind the drum to 1 in front of it.
    fn nearness(&self, travelled: f32) -> f32 {
        (1.0 + self.angle(travelled).cos()) / 2.0
    }

    fn scale(&self, travelled: f32) -> f32 {
        between(DRUM_BACK_SCALE, 1.0, self.nearness(travelled))
    }

    fn center_x(&self, travelled: f32) -> f32 {
        let past_drum = travelled - self.approach - PI * self.radius;
        if travelled < self.approach {
            self.axis + self.approach - travelled
        } else if past_drum > 0.0 {
            self.axis + past_drum * DRUM_BACK_SCALE
        } else {
            self.axis - self.radius * self.angle(travelled).sin() * self.scale(travelled)
        }
    }
}

/// The value `share` of the way from `start` to `end`.
fn between(start: f32, end: f32, share: f32) -> f32 {
    start + (end - start) * share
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
    let (text_height_ratio, path_length) = match options.path {
        WavePath::Cylinder => (DRUM_TEXT_HEIGHT_RATIO, DrumPath::new(panel).length()),
        _ => (options.text_height_ratio, panel_width as f32),
    };
    let text_height = ((panel_height as f32 * text_height_ratio).round() as u32).max(5);
    let strip = PictureStrip::build(text, renderer, text_height);
    let amplitude = (panel_height - text_height) as f32 / 2.0;
    let travel = strip.width() as f32 + path_length;
    let step = options.scroll_step.max(1) as f32;

    let mut frames = Vec::new();
    let mut scroll = 0.0_f32;
    while scroll < travel {
        let time = frames.len() as f32;
        let mut placements: Vec<ColumnPlacement> = (0..i64::from(strip.width()))
            .filter_map(|strip_column| {
                let flat_x = strip_column as f32 + panel_width as f32 - scroll;
                let phase = strip_column as f32 / options.wavelength + time * options.wave_speed;
                let wave_offset = amplitude * (phase * TAU).sin();
                place_column(options.path, strip_column, flat_x, wave_offset, time, panel)
            })
            .collect();
        placements.sort_by(|first, second| first.depth.total_cmp(&second.depth));

        let mut picture = RgbImage::new(panel_width, panel_height);
        for placement in &placements {
            draw_column(&mut picture, &strip, placement, text_height, time, &options);
        }
        frames.push(AnimationFrame {
            picture,
            duration: options.frame_duration,
        });
        scroll += step;
    }
    frames
}

fn place_column(
    path: WavePath,
    strip_column: i64,
    flat_x: f32,
    wave_offset: f32,
    time: f32,
    panel: PanelSize,
) -> Option<ColumnPlacement> {
    let panel_width = f32::from(panel.width);
    let panel_height = f32::from(panel.height);
    let flat = ColumnPlacement {
        strip_column,
        center_x: flat_x + 0.5,
        width: 1.0,
        center_y: panel_height / 2.0 + wave_offset,
        vertical_scale: 1.0,
        brightness: 1.0,
        depth: 0.0,
    };
    let placement = match path {
        WavePath::Flat => flat,
        WavePath::Cylinder => {
            let drum = DrumPath::new(panel);
            let travelled = panel_width - flat.center_x;
            let nearness = drum.nearness(travelled);
            let row_ratio = between(DRUM_BACK_ROW_RATIO, DRUM_FRONT_ROW_RATIO, nearness);
            let scale = drum.scale(travelled);
            ColumnPlacement {
                center_x: drum.center_x(travelled),
                width: (drum.center_x(travelled + 0.5) - drum.center_x(travelled - 0.5)).abs(),
                center_y: panel_height * row_ratio + wave_offset * DRUM_WAVE_SHARE * scale,
                vertical_scale: scale,
                brightness: between(DRUM_BACK_BRIGHTNESS, 1.0, nearness),
                depth: nearness,
                ..flat
            }
        }
        WavePath::Twister => {
            let turn = strip_column as f32 / TWIST_LENGTH + time * TWIST_SPEED;
            // The ribbon lingers face on and flips quickly through its back.
            let lingering_turn = turn - TWIST_LINGER * (turn * TAU).sin() / TAU;
            let facing = (lingering_turn * TAU).cos();
            if facing.abs() < EDGE_ON {
                return None;
            }
            // The back of the ribbon is a little darker than its front.
            let side = if facing > 0.0 { 1.0 } else { 0.75 };
            ColumnPlacement {
                vertical_scale: facing,
                brightness: far_to_near(facing.abs()) * side,
                ..flat
            }
        }
        WavePath::DepthWave => {
            let wave_number = TAU / DEPTH_WAVELENGTH;
            let argument = flat_x * wave_number + time * DEPTH_SPEED * TAU;
            let swell = 1.0 + DEPTH_SWELL * argument.sin();
            // Positions integrate the swell, so near letters spread out and far ones bunch up.
            ColumnPlacement {
                center_x: flat.center_x - DEPTH_SWELL / wave_number * argument.cos(),
                width: swell,
                vertical_scale: swell,
                brightness: far_to_near((swell - 1.0 + DEPTH_SWELL) / (2.0 * DEPTH_SWELL)),
                depth: swell,
                ..flat
            }
        }
    };
    let half_width = placement.width / 2.0;
    let on_panel =
        placement.center_x + half_width >= 0.0 && placement.center_x - half_width <= panel_width;
    on_panel.then_some(placement)
}

/// Brightness for `nearness` from 0 (furthest) to 1 (nearest).
fn far_to_near(nearness: f32) -> f32 {
    FAR_BRIGHTNESS + (1.0 - FAR_BRIGHTNESS) * nearness.clamp(0.0, 1.0)
}

fn draw_column(
    picture: &mut RgbImage,
    strip: &PictureStrip,
    placement: &ColumnPlacement,
    text_height: u32,
    time: f32,
    options: &SineScrollerOptions,
) {
    let half_width = placement.width / 2.0;
    let first = (placement.center_x - half_width).round() as i64;
    let last = ((placement.center_x + half_width).round() as i64 - 1).max(first);
    let cycle =
        placement.strip_column as f32 / options.color_cycle_length + time * options.color_speed;
    let text_color = dimmed(options.colors.color_at(cycle), placement.brightness);
    let middle_row = text_height as f32 / 2.0;
    for panel_column in first..=last {
        let Ok(panel_column) = u32::try_from(panel_column) else {
            continue;
        };
        if panel_column >= picture.width() {
            continue;
        }
        for panel_row in 0..picture.height() {
            let offset = panel_row as f32 + 0.5 - placement.center_y;
            let strip_row = (offset / placement.vertical_scale + middle_row - 0.5).round() as i64;
            match strip.pixel(placement.strip_column, strip_row) {
                StripPixel::Dark => {}
                StripPixel::Text => picture.put_pixel(panel_column, panel_row, text_color),
                StripPixel::Painted(color) => {
                    picture.put_pixel(panel_column, panel_row, dimmed(color, placement.brightness))
                }
            }
        }
    }
}

fn dimmed(color: Rgb<u8>, brightness: f32) -> Rgb<u8> {
    Rgb(color
        .0
        .map(|channel| (f32::from(channel) * brightness).round().clamp(0.0, 255.0) as u8))
}

/// How the letters of a wave are coloured.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WaveColors {
    /// Every hue, in turn.
    Rainbow,
    /// These colours in turn, blended into each other (one colour: plain).
    Cycle(Vec<Rgb<u8>>),
}

impl WaveColors {
    /// The colour `cycle` cycles along (only the fractional part matters).
    pub fn color_at(&self, cycle: f32) -> Rgb<u8> {
        let position = cycle.rem_euclid(1.0);
        match self {
            WaveColors::Rainbow => rainbow(position),
            WaveColors::Cycle(colors) => match colors.as_slice() {
                [] => Rgb([255, 255, 255]),
                [only] => *only,
                colors => {
                    let scaled = position * colors.len() as f32;
                    let index = (scaled as usize).min(colors.len() - 1);
                    let next = colors[(index + 1) % colors.len()];
                    blend(colors[index], next, scaled.fract())
                }
            },
        }
    }
}

/// Ready-made colour sets for the wave.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WavePalette {
    Rainbow,
    Fire,
    Ocean,
    Candy,
    Neon,
    Forest,
}

impl WavePalette {
    pub const ALL: [WavePalette; 6] = [
        WavePalette::Rainbow,
        WavePalette::Fire,
        WavePalette::Ocean,
        WavePalette::Candy,
        WavePalette::Neon,
        WavePalette::Forest,
    ];

    pub fn name(self) -> &'static str {
        match self {
            WavePalette::Rainbow => "rainbow",
            WavePalette::Fire => "fire",
            WavePalette::Ocean => "ocean",
            WavePalette::Candy => "candy",
            WavePalette::Neon => "neon",
            WavePalette::Forest => "forest",
        }
    }

    pub fn from_name(name: &str) -> Option<WavePalette> {
        Self::ALL.into_iter().find(|palette| palette.name() == name)
    }

    /// The palette's colours, in the order the letters cycle through them.
    pub fn color_list(self) -> Vec<Rgb<u8>> {
        let colors: &[[u8; 3]] = match self {
            // Blending these six gives the whole hue wheel.
            WavePalette::Rainbow => &[
                [255, 0, 0],
                [255, 255, 0],
                [0, 255, 0],
                [0, 255, 255],
                [0, 0, 255],
                [255, 0, 255],
            ],
            WavePalette::Fire => &[[255, 20, 0], [255, 120, 0], [255, 220, 0], [255, 90, 0]],
            WavePalette::Ocean => &[[0, 40, 255], [0, 170, 255], [0, 255, 200], [0, 110, 255]],
            WavePalette::Candy => &[
                [255, 60, 170],
                [255, 170, 220],
                [170, 90, 255],
                [255, 255, 255],
            ],
            WavePalette::Neon => &[[255, 0, 255], [0, 255, 255], [180, 255, 0], [255, 0, 120]],
            WavePalette::Forest => &[[0, 180, 40], [140, 255, 0], [255, 200, 0], [0, 255, 120]],
        };
        colors.iter().map(|rgb| Rgb(*rgb)).collect()
    }

    pub fn colors(self) -> WaveColors {
        match self {
            WavePalette::Rainbow => WaveColors::Rainbow,
            palette => WaveColors::Cycle(palette.color_list()),
        }
    }
}

pub(crate) fn blend(from: Rgb<u8>, to: Rgb<u8>, share: f32) -> Rgb<u8> {
    let mut mixed = [0; 3];
    for (channel, value) in mixed.iter_mut().enumerate() {
        let start = f32::from(from.0[channel]);
        let end = f32::from(to.0[channel]);
        *value = (start + (end - start) * share).round() as u8;
    }
    Rgb(mixed)
}

/// Fully saturated colour at `hue` (0 to 1).
pub fn rainbow(hue: f32) -> Rgb<u8> {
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

    const PANEL: PanelSize = PanelSize {
        width: 64,
        height: 16,
    };

    #[test]
    fn the_drum_turns_the_text_once_and_never_backwards() {
        let drum = DrumPath::new(PANEL);
        let positions: Vec<f32> = (0..=drum.length() as u32)
            .map(|travelled| drum.center_x(travelled as f32))
            .collect();
        let leftmost = positions
            .iter()
            .enumerate()
            .min_by(|(_, first), (_, second)| first.total_cmp(second))
            .map(|(index, _)| index)
            .expect("the path is not empty");
        assert!(positions[..=leftmost].is_sorted_by(|before, after| before > after));
        assert!(positions[leftmost..].is_sorted_by(|before, after| before < after));
        assert!(positions[leftmost] >= 0.0);
        assert!(positions[0] >= 63.9 && positions[positions.len() - 1] >= 62.0);
    }

    #[test]
    fn the_back_of_the_drum_is_small_dim_and_higher() {
        let place = |travelled: f32| {
            place_column(WavePath::Cylinder, 0, 63.5 - travelled, 0.0, 0.0, PANEL)
                .expect("on the panel")
        };
        let front = place(20.0);
        let back = place(DrumPath::new(PANEL).length() - 20.0);
        assert_eq!((front.vertical_scale, front.brightness), (1.0, 1.0));
        assert!(back.vertical_scale < front.vertical_scale && back.brightness < front.brightness);
        assert!(back.center_y < front.center_y && back.depth < front.depth);
    }

    #[test]
    fn the_twister_turns_the_text_upside_down_and_back() {
        let facings: Vec<f32> = (0..200)
            .filter_map(|column| place_column(WavePath::Twister, column, 10.0, 0.0, 0.0, PANEL))
            .map(|placement| placement.vertical_scale)
            .collect();
        assert!(facings.iter().any(|facing| *facing > 0.99));
        assert!(facings.iter().any(|facing| *facing < -0.9));
    }

    #[test]
    fn the_flat_path_keeps_every_column_in_place() {
        let placement =
            place_column(WavePath::Flat, 7, 12.0, 0.0, 3.0, PANEL).expect("on the panel");
        assert_eq!(placement.center_x, 12.5);
        assert_eq!(placement.width, 1.0);
        assert_eq!(placement.vertical_scale, 1.0);
        assert!(place_column(WavePath::Flat, 7, 70.0, 0.0, 3.0, PANEL).is_none());
    }

    #[test]
    fn rainbow_starts_red_and_passes_through_green() {
        assert_eq!(rainbow(0.0), Rgb([255, 0, 0]));
        assert_eq!(rainbow(2.0 / 6.0), Rgb([0, 255, 0]));
    }

    #[test]
    fn colour_cycles_blend_and_wrap() {
        let colors = WaveColors::Cycle(vec![Rgb([0, 0, 0]), Rgb([200, 100, 0])]);
        assert_eq!(colors.color_at(0.25), Rgb([100, 50, 0]));
        assert_eq!(colors.color_at(1.0), Rgb([0, 0, 0]));
        assert_eq!(
            WaveColors::Cycle(vec![Rgb([1, 2, 3])]).color_at(0.7),
            Rgb([1, 2, 3])
        );
    }
}
