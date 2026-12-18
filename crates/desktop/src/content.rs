//! Builds what is uploaded for a text program, and how it will look on the panel.

use image::{Rgb, RgbImage};
use ipixel_protocol::ProtocolError;
use ipixel_protocol::command::Color;
use ipixel_protocol::panel::Panel;
use ipixel_protocol::text::{
    Glyph, GlyphFormat, HorizontalAlignment, TextColoring, TextEffect, TextStyle,
    VerticalAlignment, encode_text,
};

use crate::text_render::TextRenderer;

/// What the user chose for a text program.
#[derive(Debug, Clone)]
pub struct TextProgram {
    pub text: String,
    pub color: Color,
    pub background: Color,
    pub effect: TextEffect,
    pub speed: u8,
}

pub struct RenderedText {
    pub glyphs: Vec<Glyph>,
    pub blob: Vec<u8>,
}

pub fn render_text(
    program: &TextProgram,
    renderer: &TextRenderer,
    panel: Panel,
    format: GlyphFormat,
) -> Result<RenderedText, ProtocolError> {
    let glyphs = renderer.render(
        &program.text,
        panel.default_glyph_height,
        program.color,
        format,
    );
    let style = TextStyle {
        horizontal_alignment: HorizontalAlignment::Center,
        vertical_alignment: VerticalAlignment::Center,
        effect: program.effect,
        speed: program.speed,
        coloring: TextColoring::Solid(program.color),
        background: program.background,
    };
    let border = panel.has_text_border.then(Default::default);
    let blob = encode_text(&style, border, &glyphs, format)?;
    Ok(RenderedText { glyphs, blob })
}

/// The first screen of a text program: glyphs side by side, centred when they fit,
/// starting at the left edge otherwise (where a scroll begins).
pub fn text_preview(glyphs: &[Glyph], panel: Panel, background: Color) -> RgbImage {
    let width = u32::from(panel.size.width);
    let height = u32::from(panel.size.height);
    let background_pixel = Rgb(background.to_bytes());
    let mut preview = RgbImage::from_pixel(width, height, background_pixel);
    let text_width: u32 = glyphs.iter().map(|glyph| u32::from(glyph.width)).sum();
    let mut left = width.saturating_sub(text_width) / 2;
    for glyph in glyphs {
        let top = height.saturating_sub(u32::from(glyph.height)) / 2;
        for (index, lit) in glyph.pixels.iter().enumerate() {
            if !lit {
                continue;
            }
            let column = left + u32::try_from(index % usize::from(glyph.width)).unwrap_or(0);
            let row = top + u32::try_from(index / usize::from(glyph.width)).unwrap_or(0);
            if column < width && row < height {
                preview.put_pixel(column, row, Rgb(glyph.color.to_bytes()));
            }
        }
        left += u32::from(glyph.width);
        if left >= width {
            break;
        }
    }
    preview
}
