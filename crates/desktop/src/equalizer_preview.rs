//! What the display's built-in equaliser draws, so the app can show the same thing.
//!
//! Filmed on firmware 1402: the 11 bands become 21 bars mirrored around the centre, the
//! lowest band in the middle and the highest at both edges. Each bar is 2 LEDs wide with
//! a 1 LED gap, except in the filled style. Each style has its own colours.

use image::{Rgb, RgbImage};
use ipixel_protocol::command::{EQUALIZER_BAND_COUNT, EQUALIZER_MAXIMUM_LEVEL, EqualizerStyle};
use ipixel_protocol::panel::PanelSize;

use crate::sine_scroller::rainbow;

/// Bars from the centre outwards, per side, plus the centre bar.
const BAR_COUNT: u32 = 2 * EQUALIZER_BAND_COUNT as u32 - 1;
const LIT_COLUMNS_PER_BAR: u32 = 2;

/// How a style lays its bars out and colours them.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Look {
    /// Bars centred in height, coloured by band: hue at the centre band, plus a step per band.
    CentredBars { centre_hue: f32, hue_step: f32 },
    /// Bars standing on the bottom row, coloured by band.
    StandingBars { centre_hue: f32, hue_step: f32 },
    /// One filled shape centred in height, coloured by distance from the middle row.
    FilledByRow,
}

fn look(style: EqualizerStyle) -> Look {
    match style.number() {
        0 => Look::CentredBars {
            centre_hue: 0.0,
            hue_step: 0.08,
        },
        1 => Look::FilledByRow,
        2 => Look::CentredBars {
            centre_hue: 0.5,
            hue_step: 0.07,
        },
        3 => Look::StandingBars {
            centre_hue: 0.14,
            hue_step: -0.065,
        },
        _ => Look::CentredBars {
            centre_hue: 0.84,
            hue_step: -0.045,
        },
    }
}

/// The display's equaliser for these levels, as the panel shows it.
pub fn equalizer_picture(
    levels: &[u8; EQUALIZER_BAND_COUNT],
    style: EqualizerStyle,
    panel: PanelSize,
) -> RgbImage {
    let width = u32::from(panel.width);
    let height = u32::from(panel.height);
    let look = look(style);
    let bar_pitch = (width / BAR_COUNT).max(1);
    let left_margin = width.saturating_sub(bar_pitch * BAR_COUNT) / 2;
    let centre_bar = BAR_COUNT / 2;
    let mut picture = RgbImage::new(width, height);
    for bar in 0..BAR_COUNT {
        let band = bar.abs_diff(centre_bar) as usize;
        let level = u32::from(levels[band].min(EQUALIZER_MAXIMUM_LEVEL));
        let lit_rows = (level * height)
            .div_ceil(u32::from(EQUALIZER_MAXIMUM_LEVEL))
            .clamp(1, height);
        let (top, bottom) = match look {
            Look::StandingBars { .. } => (height - lit_rows, height),
            Look::CentredBars { .. } | Look::FilledByRow => {
                let top = (height - lit_rows) / 2;
                (top, top + lit_rows)
            }
        };
        let lit_columns = match look {
            Look::FilledByRow => bar_pitch,
            Look::CentredBars { .. } | Look::StandingBars { .. } => {
                LIT_COLUMNS_PER_BAR.min(bar_pitch)
            }
        };
        let left = left_margin + bar * bar_pitch;
        for column in left..(left + lit_columns).min(width) {
            for row in top..bottom {
                let color = match look {
                    Look::CentredBars {
                        centre_hue,
                        hue_step,
                    }
                    | Look::StandingBars {
                        centre_hue,
                        hue_step,
                    } => rainbow((centre_hue + hue_step * band as f32).rem_euclid(1.0)),
                    Look::FilledByRow => row_color(row, height),
                };
                picture.put_pixel(column, row, color);
            }
        }
    }
    picture
}

/// Orange on the middle rows, through yellow, green and cyan, to blue at the top and bottom.
fn row_color(row: u32, height: u32) -> Rgb<u8> {
    let middle = (height as f32 - 1.0) / 2.0;
    let distance = (row as f32 - middle).abs() / middle.max(1.0);
    rainbow(0.08 + distance * 0.58)
}

#[cfg(test)]
mod tests {
    use super::*;

    const PANEL: PanelSize = PanelSize {
        width: 64,
        height: 16,
    };

    fn lit(picture: &RgbImage, column: u32, row: u32) -> bool {
        picture.get_pixel(column, row).0 != [0, 0, 0]
    }

    #[test]
    fn low_band_in_the_middle_high_bands_at_both_edges() {
        let mut levels = [1; EQUALIZER_BAND_COUNT];
        levels[0] = EQUALIZER_MAXIMUM_LEVEL;
        let style = EqualizerStyle::new(0).expect("valid style");
        let picture = equalizer_picture(&levels, style, PANEL);
        // 21 bars of 3 columns from column 0: the centre bar starts at column 30.
        assert!(lit(&picture, 30, 0) && lit(&picture, 31, 15));
        assert!(!lit(&picture, 32, 7), "gap after each bar");
        assert!(!lit(&picture, 0, 0) && lit(&picture, 0, 7) && lit(&picture, 61, 7));
    }

    #[test]
    fn standing_bars_rise_from_the_bottom() {
        let mut levels = [1; EQUALIZER_BAND_COUNT];
        levels[0] = 8;
        let style = EqualizerStyle::new(3).expect("valid style");
        let picture = equalizer_picture(&levels, style, PANEL);
        assert!(lit(&picture, 30, 15) && !lit(&picture, 30, 0));
    }
}
