//! Renders text into the 1-bit glyphs the display expects (it has no font of its own).

use anyhow::Context;
use fontdb::{Database, Family, Query, Weight};
use fontdue::{Font, FontSettings};
use ipixel_protocol::command::Color;
use ipixel_protocol::text::{Glyph, GlyphFormat};

/// Coverage above which a pixel is lit.
const LIT_COVERAGE: f32 = 0.45;
/// Font size relative to the glyph cell height.
const FONT_SIZE_RATIO: f32 = 0.92;
/// Fixed cell widths available to the size-class format, for a given height.
const NARROW_CELL_WIDTH_RATIO: u8 = 2;

pub struct TextRenderer {
    font: Font,
}

/// Which system font to use.
#[derive(Debug, Clone)]
pub struct FontChoice {
    pub family: String,
    pub bold: bool,
}

impl Default for FontChoice {
    fn default() -> Self {
        Self {
            family: "DejaVu Sans".to_owned(),
            bold: true,
        }
    }
}

impl TextRenderer {
    pub fn new(choice: &FontChoice) -> anyhow::Result<Self> {
        let mut database = Database::new();
        database.load_system_fonts();
        let weight = if choice.bold {
            Weight::BOLD
        } else {
            Weight::NORMAL
        };
        let families = [Family::Name(&choice.family), Family::SansSerif];
        let face_id = database
            .query(&Query {
                families: &families,
                weight,
                ..Query::default()
            })
            .context("no usable system font")?;
        let font = database
            .with_face_data(face_id, |data, face_index| {
                Font::from_bytes(
                    data,
                    FontSettings {
                        collection_index: face_index,
                        ..FontSettings::default()
                    },
                )
            })
            .context("reading the font")?
            .map_err(|message| anyhow::anyhow!("loading the font: {message}"))?;
        Ok(Self { font })
    }

    /// One glyph per character, `cell_height` pixels high.
    pub fn render(
        &self,
        text: &str,
        cell_height: u8,
        color: Color,
        format: GlyphFormat,
    ) -> Vec<Glyph> {
        let font_size = f32::from(cell_height) * FONT_SIZE_RATIO;
        let line_metrics = self.font.horizontal_line_metrics(font_size);
        let ascent = line_metrics.map_or(font_size * 0.8, |metrics| metrics.ascent);
        let descent = line_metrics.map_or(-font_size * 0.2, |metrics| metrics.descent);
        // Centre the line box vertically in the cell.
        let baseline =
            ((f32::from(cell_height) - (ascent - descent)) / 2.0 + ascent).round() as i32;
        text.chars()
            .map(|character| {
                self.render_character(character, cell_height, baseline, font_size, color, format)
            })
            .collect()
    }

    fn render_character(
        &self,
        character: char,
        cell_height: u8,
        baseline: i32,
        font_size: f32,
        color: Color,
        format: GlyphFormat,
    ) -> Glyph {
        let (metrics, coverage) = self.font.rasterize(character, font_size);
        let advance = metrics.advance_width.ceil().max(1.0) as u8;
        let cell_width = match format {
            GlyphFormat::Sized => advance.max(1),
            GlyphFormat::SizeClass => {
                let narrow = cell_height / NARROW_CELL_WIDTH_RATIO;
                if advance <= narrow {
                    narrow
                } else {
                    cell_height
                }
            }
        };
        let mut pixels = vec![false; usize::from(cell_width) * usize::from(cell_height)];
        // Centre the ink horizontally in a fixed-width cell.
        let horizontal_offset = match format {
            GlyphFormat::Sized => metrics.xmin,
            GlyphFormat::SizeClass => (i32::from(cell_width) - metrics.width as i32) / 2,
        };
        let top = baseline - metrics.height as i32 - metrics.ymin;
        for row in 0..metrics.height {
            for column in 0..metrics.width {
                if coverage[row * metrics.width + column] < (LIT_COVERAGE * 255.0) as u8 {
                    continue;
                }
                let cell_column = horizontal_offset + column as i32;
                let cell_row = top + row as i32;
                if (0..i32::from(cell_width)).contains(&cell_column)
                    && (0..i32::from(cell_height)).contains(&cell_row)
                {
                    let index = cell_row as usize * usize::from(cell_width) + cell_column as usize;
                    pixels[index] = true;
                }
            }
        }
        Glyph {
            width: cell_width,
            height: cell_height,
            pixels,
            color,
        }
    }
}
