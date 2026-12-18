//! Command encoding for iPixel Color LED displays, without any I/O.
//!
//! Byte layouts come from `docs/PROTOCOL.md`.

pub mod command;
pub mod frame;
pub mod panel;
pub mod response;
pub mod text;
pub mod upload;

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum ProtocolError {
    #[error("frame of {0} bytes is too long")]
    FrameTooLong(usize),
    #[error("{field} {value} is out of range (maximum {maximum})")]
    OutOfRange {
        field: &'static str,
        value: u32,
        maximum: u32,
    },
    #[error("nothing to upload")]
    EmptyUpload,
    #[error("glyph pixel count does not match its size")]
    GlyphSizeMismatch,
    #[error("this firmware only accepts fixed glyph sizes, not {width}x{height}")]
    UnsupportedGlyphSize { width: u8, height: u8 },
}
