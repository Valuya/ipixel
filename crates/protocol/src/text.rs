//! Text programs: a header followed by one bitmap block per character.
//!
//! The display has no font: the client renders every glyph and sends it as a 1-bit bitmap.

use crate::ProtocolError;
use crate::command::Color;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HorizontalAlignment {
    Left = 0,
    Center = 1,
    Right = 2,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VerticalAlignment {
    Top = 3,
    Center = 4,
    Bottom = 5,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextEffect {
    Fixed = 0,
    ScrollLeft = 1,
    ScrollRight = 2,
    ScrollUp = 3,
    ScrollDown = 4,
    Blink = 5,
    Breath = 6,
    Snowflakes = 7,
    Laser = 8,
}

impl TextEffect {
    pub const ALL: [Self; 9] = [
        Self::Fixed,
        Self::ScrollLeft,
        Self::ScrollRight,
        Self::ScrollUp,
        Self::ScrollDown,
        Self::Blink,
        Self::Breath,
        Self::Snowflakes,
        Self::Laser,
    ];
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextColoring {
    White,
    Solid(Color),
    /// One of the firmware's gradient presets, 2 to 9.
    Gradient(GradientPreset),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GradientPreset(u8);

impl GradientPreset {
    pub const FIRST: u8 = 2;
    pub const LAST: u8 = 9;

    pub fn new(number: u8) -> Result<Self, ProtocolError> {
        if !(Self::FIRST..=Self::LAST).contains(&number) {
            return Err(ProtocolError::OutOfRange {
                field: "gradient preset",
                value: u32::from(number),
                maximum: u32::from(Self::LAST),
            });
        }
        Ok(Self(number))
    }
}

/// Border bytes some panels expect after the header.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct TextBorder {
    pub kind: u8,
    pub speed: u8,
    pub effect: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TextStyle {
    pub horizontal_alignment: HorizontalAlignment,
    pub vertical_alignment: VerticalAlignment,
    pub effect: TextEffect,
    /// The app's default is 80.
    pub speed: u8,
    pub coloring: TextColoring,
    pub background: Color,
}

/// A rendered character: `height` rows of `width` lit/unlit pixels.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Glyph {
    pub width: u8,
    pub height: u8,
    /// Row-major, `width × height` entries.
    pub pixels: Vec<bool>,
    pub color: Color,
}

/// A small colour picture inside text, sent as a JPEG "emoji" block. It is square: as tall
/// as the glyphs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PictureGlyph {
    pub size: u8,
    /// Row-major, `size × size` colours, for previews.
    pub pixels: Vec<Color>,
    /// The same picture as JPEG, what the display receives.
    pub jpeg: Vec<u8>,
}

/// One element of a text: a letter drawn in one colour, or a picture.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TextCharacter {
    Letter(Glyph),
    Picture(PictureGlyph),
}

impl TextCharacter {
    pub fn width(&self) -> u8 {
        match self {
            TextCharacter::Letter(glyph) => glyph.width,
            TextCharacter::Picture(picture) => picture.size,
        }
    }

    pub fn height(&self) -> u8 {
        match self {
            TextCharacter::Letter(glyph) => glyph.height,
            TextCharacter::Picture(picture) => picture.size,
        }
    }

    /// Colour of the pixel, `None` where nothing is drawn.
    pub fn pixel(&self, column: u8, row: u8) -> Option<Color> {
        let width = usize::from(self.width());
        let index = usize::from(row) * width + usize::from(column);
        match self {
            TextCharacter::Letter(glyph) => glyph
                .pixels
                .get(index)
                .copied()
                .unwrap_or(false)
                .then_some(glyph.color),
            TextCharacter::Picture(picture) => picture.pixels.get(index).copied(),
        }
    }
}

/// How glyphs are encoded; it depends on the firmware version.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GlyphFormat {
    /// `80 R G B width height bitmap`.
    Sized,
    /// `size-class R G B bitmap`, fixed sizes only.
    SizeClass,
}

impl GlyphFormat {
    pub fn for_microcontroller_version(version: u32) -> Self {
        let sized = matches!(version, 1412..=1499 | 1809..=1899 | 2100..=2699 | 2800..=5999);
        if sized { Self::Sized } else { Self::SizeClass }
    }
}

const SIZED_GLYPH_MARKER: u8 = 0x80;
/// (width, height) of the fixed glyph sizes, indexed by size class.
const SIZE_CLASSES: [(u8, u8); 8] = [
    (8, 16),
    (16, 16),
    (16, 32),
    (32, 32),
    (24, 48),
    (48, 48),
    (32, 64),
    (64, 64),
];

/// Builds the text blob uploaded with [`crate::upload::UploadKind::Text`].
pub fn encode_text(
    style: &TextStyle,
    border: Option<TextBorder>,
    characters: &[TextCharacter],
    format: GlyphFormat,
) -> Result<Vec<u8>, ProtocolError> {
    let glyph_count = u16::try_from(characters.len())
        .map_err(|_| ProtocolError::FrameTooLong(characters.len()))?;
    let (coloring_mode, text_color) = match style.coloring {
        TextColoring::White => (0, Color::WHITE),
        TextColoring::Solid(color) => (1, color),
        TextColoring::Gradient(preset) => (preset.0, Color::WHITE),
    };
    let mut blob = Vec::new();
    blob.extend_from_slice(&glyph_count.to_le_bytes());
    blob.push(style.horizontal_alignment as u8);
    blob.push(style.vertical_alignment as u8);
    blob.push(style.effect as u8);
    blob.push(style.speed);
    blob.push(coloring_mode);
    blob.extend_from_slice(&text_color.to_bytes());
    blob.push(u8::from(style.background != Color::BLACK));
    blob.extend_from_slice(&style.background.to_bytes());
    if let Some(border) = border {
        blob.extend_from_slice(&[border.kind, border.speed, border.effect]);
    }
    for character in characters {
        match character {
            TextCharacter::Letter(glyph) => encode_glyph(glyph, format, &mut blob)?,
            TextCharacter::Picture(picture) => encode_picture(picture, &mut blob)?,
        }
    }
    Ok(blob)
}

/// `code  length (LE24)  JPEG`; the code depends on the picture height.
fn encode_picture(picture: &PictureGlyph, blob: &mut Vec<u8>) -> Result<(), ProtocolError> {
    let code = match picture.size {
        16 => 8,
        20 => 12,
        24 => 11,
        32 => 9,
        64 => 10,
        _ => {
            return Err(ProtocolError::UnsupportedGlyphSize {
                width: picture.size,
                height: picture.size,
            });
        }
    };
    let length = u32::try_from(picture.jpeg.len())
        .ok()
        .filter(|length| *length < 1 << 24)
        .ok_or(ProtocolError::FrameTooLong(picture.jpeg.len()))?;
    blob.push(code);
    blob.extend_from_slice(&length.to_le_bytes()[..3]);
    blob.extend_from_slice(&picture.jpeg);
    Ok(())
}

fn encode_glyph(
    glyph: &Glyph,
    format: GlyphFormat,
    blob: &mut Vec<u8>,
) -> Result<(), ProtocolError> {
    let expected_pixels = usize::from(glyph.width) * usize::from(glyph.height);
    if glyph.pixels.len() != expected_pixels {
        return Err(ProtocolError::GlyphSizeMismatch);
    }
    match format {
        GlyphFormat::Sized => {
            blob.push(SIZED_GLYPH_MARKER);
            blob.extend_from_slice(&glyph.color.to_bytes());
            blob.push(glyph.width);
            blob.push(glyph.height);
        }
        GlyphFormat::SizeClass => {
            let size_class = SIZE_CLASSES
                .iter()
                .position(|&(width, height)| width == glyph.width && height == glyph.height)
                .ok_or(ProtocolError::UnsupportedGlyphSize {
                    width: glyph.width,
                    height: glyph.height,
                })?;
            blob.push(u8::try_from(size_class).map_err(|_| ProtocolError::GlyphSizeMismatch)?);
            blob.extend_from_slice(&glyph.color.to_bytes());
        }
    }
    let bytes_per_row = usize::from(glyph.width).div_ceil(8);
    for row in glyph.pixels.chunks(usize::from(glyph.width).max(1)) {
        let mut row_bytes = vec![0_u8; bytes_per_row];
        for (column, lit) in row.iter().enumerate() {
            if *lit {
                row_bytes[column / 8] |= 1 << (column % 8);
            }
        }
        blob.extend_from_slice(&row_bytes);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn header_and_one_sized_glyph() {
        let style = TextStyle {
            horizontal_alignment: HorizontalAlignment::Left,
            vertical_alignment: VerticalAlignment::Top,
            effect: TextEffect::Fixed,
            speed: 80,
            coloring: TextColoring::Solid(Color::new(0xFF, 0, 0)),
            background: Color::BLACK,
        };
        let mut pixels = vec![false; 8 * 16];
        pixels[0] = true;
        pixels[8 + 7] = true;
        let glyph = Glyph {
            width: 8,
            height: 16,
            pixels,
            color: Color::new(0xFF, 0, 0),
        };
        let blob = encode_text(
            &style,
            None,
            &[TextCharacter::Letter(glyph)],
            GlyphFormat::Sized,
        )
        .expect("valid text");
        assert_eq!(
            &blob[..14],
            [
                0x01, 0x00, 0x00, 0x03, 0x00, 0x50, 0x01, 0xFF, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00
            ]
        );
        assert_eq!(&blob[14..20], [0x80, 0xFF, 0x00, 0x00, 0x08, 0x10]);
        assert_eq!(blob[20], 0b0000_0001);
        assert_eq!(blob[21], 0b1000_0000);
        assert_eq!(blob.len(), 20 + 16);
    }

    #[test]
    fn picture_is_an_emoji_block() {
        let picture = PictureGlyph {
            size: 16,
            pixels: vec![Color::BLACK; 256],
            jpeg: vec![0xFF, 0xD8, 0xFF, 0xD9],
        };
        let mut blob = Vec::new();
        encode_picture(&picture, &mut blob).expect("supported size");
        assert_eq!(blob, [8, 4, 0, 0, 0xFF, 0xD8, 0xFF, 0xD9]);
    }

    #[test]
    fn firmware_2110_uses_sized_glyphs() {
        assert_eq!(
            GlyphFormat::for_microcontroller_version(2110),
            GlyphFormat::Sized
        );
        assert_eq!(
            GlyphFormat::for_microcontroller_version(2710),
            GlyphFormat::SizeClass
        );
    }
}
