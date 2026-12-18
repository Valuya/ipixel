//! Panel geometry, from the LED type code the display returns in the handshake.

/// LED type code returned by the handshake.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LedTypeCode(pub u8);

/// Product identifiers read from the advertisement; three PIDs remap the type table.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ProductIdentity {
    pub company: u16,
    pub product: u8,
}

/// Width and height in pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PanelSize {
    pub width: u16,
    pub height: u16,
}

impl PanelSize {
    pub fn pixel_count(self) -> usize {
        usize::from(self.width) * usize::from(self.height)
    }
}

/// Everything the client derives from the LED type code.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Panel {
    pub code: LedTypeCode,
    pub size: PanelSize,
    /// Bytes per upload chunk.
    pub upload_chunk_length: usize,
    /// Glyph height the app uses by default for text.
    pub default_glyph_height: u8,
    /// Text header carries three border bytes on these panels.
    pub has_text_border: bool,
}

const LARGE_UPLOAD_CHUNK_LENGTH: usize = 12_288;
const SMALL_UPLOAD_CHUNK_LENGTH: usize = 4_096;
const COMPANY_WITH_REMAPPED_TYPES: u16 = 1;

/// Index → size, from the app's `ledSizeMap`.
const SIZES_BY_INDEX: [(u16, u16); 36] = [
    (64, 64),
    (96, 16),
    (32, 32),
    (64, 16),
    (32, 16),
    (64, 20),
    (128, 32),
    (144, 16),
    (192, 16),
    (48, 24),
    (64, 32),
    (96, 32),
    (128, 32),
    (96, 32),
    (160, 32),
    (192, 32),
    (256, 32),
    (320, 32),
    (384, 32),
    (448, 32),
    (16, 16),
    (32, 32),
    (32, 16),
    (48, 24),
    (64, 64),
    (96, 64),
    (128, 64),
    (160, 64),
    (192, 64),
    (256, 64),
    (320, 64),
    (384, 64),
    (448, 64),
    (512, 64),
    (576, 64),
    (640, 64),
];

impl Panel {
    /// `None` for a code the app does not know (it disconnects in that case).
    pub fn from_code(code: LedTypeCode, identity: ProductIdentity) -> Option<Self> {
        let index = type_index(code, identity)?;
        let (width, height) = *SIZES_BY_INDEX.get(index)?;
        let upload_chunk_length = match code.0 {
            0x00 | 0x80 | 0x81 => LARGE_UPLOAD_CHUNK_LENGTH,
            _ => SMALL_UPLOAD_CHUNK_LENGTH,
        };
        let default_glyph_height = match code.0 {
            0x94 => 16,
            0x89 => 24,
            0x86 | 0x8A..=0x93 => 32,
            0x95.. => 64,
            _ => 16,
        };
        Some(Self {
            code,
            size: PanelSize { width, height },
            upload_chunk_length,
            default_glyph_height,
            has_text_border: (16..=19).contains(&index) || index >= 24,
        })
    }
}

fn type_index(code: LedTypeCode, identity: ProductIdentity) -> Option<usize> {
    let remapped = identity.company == COMPANY_WITH_REMAPPED_TYPES;
    let index = match code.0 {
        0x00 | 0x80 => 0,
        0x81 if remapped && identity.product == 55 => 21,
        0x81 => 2,
        0x82 if remapped && identity.product == 56 => 22,
        0x82 => 4,
        0x83 => 3,
        0x84 => 1,
        0x85..=0x88 => usize::from(code.0 - 0x80),
        0x89 if remapped && identity.product == 57 => 23,
        0x89 => 9,
        0x8A..=0x93 => usize::from(code.0 - 0x80),
        0x94 => 20,
        0x95..=0xA0 => usize::from(code.0 - 0x7D),
        _ => return None,
    };
    Some(index)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn code_eighty_three_is_sixty_four_by_sixteen() {
        let panel =
            Panel::from_code(LedTypeCode(0x83), ProductIdentity::default()).expect("known code");
        assert_eq!(
            panel.size,
            PanelSize {
                width: 64,
                height: 16
            }
        );
        assert_eq!(panel.upload_chunk_length, 4_096);
    }

    #[test]
    fn large_codes_use_the_sixty_four_high_table() {
        let panel =
            Panel::from_code(LedTypeCode(0xA0), ProductIdentity::default()).expect("known code");
        assert_eq!(
            panel.size,
            PanelSize {
                width: 640,
                height: 64
            }
        );
    }

    #[test]
    fn unknown_code() {
        assert!(Panel::from_code(LedTypeCode(0x42), ProductIdentity::default()).is_none());
    }
}
