//! Uploads of images, animations and text, cut into acknowledged chunks.

use crate::ProtocolError;
use crate::command::Slot;
use crate::frame::{CommandCode, Frame};

/// What the uploaded bytes are.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UploadKind {
    /// Raw RGB888 frame (or an encoded image file).
    Image,
    /// A GIF file scaled to the panel.
    Animation,
    /// Text header and glyph blocks (see [`crate::text`]).
    Text,
}

impl UploadKind {
    pub fn command(self) -> CommandCode {
        match self {
            Self::Image => CommandCode::IMAGE_UPLOAD,
            Self::Animation => CommandCode::ANIMATION_UPLOAD,
            Self::Text => CommandCode::TEXT_UPLOAD,
        }
    }

    fn sub_type(self) -> u8 {
        match self {
            Self::Image | Self::Text => 0x00,
            Self::Animation => 0x02,
        }
    }
}

/// Where the upload goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UploadTarget {
    /// Stored in a program slot.
    Stored(Slot),
    /// Shown at once without being stored (the app's "send now").
    Preview,
}

impl UploadTarget {
    fn slot_byte(self) -> u8 {
        match self {
            Self::Stored(slot) => slot.number(),
            Self::Preview => Slot::PREVIEW_MARKER,
        }
    }
}

/// Option byte: first chunk, then every following one.
const FIRST_CHUNK: u8 = 0x00;
const FOLLOWING_CHUNK: u8 = 0x02;
/// The text blob may not exceed this length.
pub const MAXIMUM_TEXT_LENGTH: usize = 102_400;

/// Builds the frames of one upload; send them in order, each after the previous ack.
pub fn upload_frames(
    kind: UploadKind,
    data: &[u8],
    target: UploadTarget,
    chunk_length: usize,
) -> Result<Vec<Frame>, ProtocolError> {
    if data.is_empty() {
        return Err(ProtocolError::EmptyUpload);
    }
    if kind == UploadKind::Text && data.len() > MAXIMUM_TEXT_LENGTH {
        return Err(ProtocolError::FrameTooLong(data.len()));
    }
    let total_length =
        u32::try_from(data.len()).map_err(|_| ProtocolError::FrameTooLong(data.len()))?;
    let checksum = crc32fast::hash(data);
    data.chunks(chunk_length.max(1))
        .enumerate()
        .map(|(chunk_index, chunk)| {
            let mut payload = Vec::with_capacity(11 + chunk.len());
            payload.push(if chunk_index == 0 {
                FIRST_CHUNK
            } else {
                FOLLOWING_CHUNK
            });
            payload.extend_from_slice(&total_length.to_le_bytes());
            payload.extend_from_slice(&checksum.to_le_bytes());
            payload.push(kind.sub_type());
            payload.push(target.slot_byte());
            payload.extend_from_slice(chunk);
            Frame::new(kind.command(), &payload)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_pixel_image_in_slot_one() {
        let slot = Slot::new(1).expect("slot 1");
        let frames = upload_frames(
            UploadKind::Image,
            &[0xFF, 0x00, 0x00, 0x00, 0x00, 0xFF],
            UploadTarget::Stored(slot),
            4_096,
        )
        .expect("small upload");
        assert_eq!(frames.len(), 1);
        assert_eq!(
            frames[0].as_bytes(),
            [
                0x15, 0x00, 0x02, 0x00, 0x00, 0x06, 0x00, 0x00, 0x00, 0xE2, 0xE5, 0x04, 0x78, 0x00,
                0x01, 0xFF, 0x00, 0x00, 0x00, 0x00, 0xFF
            ]
        );
    }

    #[test]
    fn following_chunks_are_marked() {
        let frames = upload_frames(UploadKind::Animation, &[7; 10], UploadTarget::Preview, 4)
            .expect("small upload");
        assert_eq!(frames.len(), 3);
        assert_eq!(frames[0].as_bytes()[4], FIRST_CHUNK);
        assert_eq!(frames[2].as_bytes()[4], FOLLOWING_CHUNK);
        assert_eq!(frames[2].as_bytes()[14], 0x65);
        assert_eq!(frames[2].as_bytes().len(), 15 + 2);
    }
}
