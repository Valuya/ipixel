//! Colour emojis, taken from the system's colour emoji font and shrunk to LED size.

use std::sync::OnceLock;

use fontdb::{Database, Family, Query};
use image::imageops::FilterType;
use image::{Rgba, RgbaImage};

const EMOJI_FAMILY: &str = "Noto Color Emoji";
/// Below this opacity a shrunk pixel is left dark: LEDs cannot be half transparent.
const MINIMUM_ALPHA: u8 = 110;

struct EmojiFont {
    data: Vec<u8>,
    face_index: u32,
}

fn emoji_font() -> Option<&'static EmojiFont> {
    static FONT: OnceLock<Option<EmojiFont>> = OnceLock::new();
    FONT.get_or_init(|| {
        let mut database = Database::new();
        database.load_system_fonts();
        let id = database.query(&Query {
            families: &[Family::Name(EMOJI_FAMILY)],
            ..Query::default()
        })?;
        database.with_face_data(id, |data, face_index| EmojiFont {
            data: data.to_vec(),
            face_index,
        })
    })
    .as_ref()
}

/// The emoji drawn in a `size` × `size` square, transparent around it; `None` when no
/// colour emoji font is installed or it has no picture for it. Sequences (skin tones,
/// joined emojis, flags) are drawn from their first character.
pub fn emoji_picture(emoji: &str, size: u32) -> Option<RgbaImage> {
    let font = emoji_font()?;
    let face = ttf_parser::Face::parse(&font.data, font.face_index).ok()?;
    let glyph = face.glyph_index(emoji.chars().next()?)?;
    let raster = face.glyph_raster_image(glyph, u16::MAX)?;
    if raster.format != ttf_parser::RasterImageFormat::PNG {
        return None;
    }
    let picture = image::load_from_memory(raster.data).ok()?.to_rgba8();
    let longest = picture.width().max(picture.height()).max(1);
    let width = (picture.width() * size / longest).max(1);
    let height = (picture.height() * size / longest).max(1);
    let shrunk = image::imageops::resize(&picture, width, height, FilterType::Triangle);
    let mut square = RgbaImage::new(size, size);
    image::imageops::overlay(
        &mut square,
        &shrunk,
        i64::from((size - width) / 2),
        i64::from((size - height) / 2),
    );
    for pixel in square.pixels_mut() {
        *pixel = if pixel.0[3] < MINIMUM_ALPHA {
            Rgba([0, 0, 0, 0])
        } else {
            Rgba([pixel.0[0], pixel.0[1], pixel.0[2], 255])
        };
    }
    Some(square)
}

/// Whether `character` starts an emoji: the emoji blocks, or anything followed by the
/// emoji variation selector.
pub fn starts_emoji(character: char, next: Option<char>) -> bool {
    let code = u32::from(character);
    let emoji_block = matches!(
        code,
        0x1F000..=0x1FAFF | 0x2600..=0x27BF | 0x2B00..=0x2BFF | 0x231A..=0x23FF
    );
    emoji_block || next == Some(EMOJI_PRESENTATION)
}

/// Characters that extend the emoji before them.
pub fn extends_emoji(character: char) -> bool {
    matches!(
        u32::from(character),
        0xFE0F | 0x200D | 0x1F3FB..=0x1F3FF | 0x20E3 | 0xE0020..=0xE007F
    )
}

pub const EMOJI_PRESENTATION: char = '\u{FE0F}';
pub const ZERO_WIDTH_JOINER: char = '\u{200D}';

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cat_emoji_has_colour_pixels_when_the_font_is_installed() {
        let Some(picture) = emoji_picture("🐱", 14) else {
            return;
        };
        assert_eq!(picture.dimensions(), (14, 14));
        assert!(picture.pixels().any(|pixel| pixel.0[3] == 255));
    }
}
