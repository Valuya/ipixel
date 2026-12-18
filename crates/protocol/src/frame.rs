//! The common frame: `[length LE16][command, 2 bytes][payload]`, length counting itself.

use crate::ProtocolError;

/// Size of the length field plus the command code.
pub const FRAME_HEADER_LENGTH: usize = 4;

/// A command code, in wire order (e.g. `04 80` for brightness).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct CommandCode(pub [u8; 2]);

impl CommandCode {
    pub const LED_TYPE: Self = Self([0x01, 0x80]);
    pub const DELETE_ALL_PROGRAMS: Self = Self([0x03, 0x80]);
    pub const BRIGHTNESS: Self = Self([0x04, 0x80]);
    pub const HARDWARE_INFO: Self = Self([0x05, 0x80]);
    pub const ORIENTATION: Self = Self([0x06, 0x80]);
    pub const SELECT_PROGRAMS: Self = Self([0x08, 0x80]);
    pub const STOPWATCH: Self = Self([0x09, 0x80]);
    pub const SCOREBOARD: Self = Self([0x0A, 0x80]);
    pub const COUNTDOWN: Self = Self([0x0D, 0x80]);
    pub const SCHEDULE: Self = Self([0x11, 0x80]);
    pub const WEEKDAY: Self = Self([0x12, 0x80]);
    pub const EXIT_MODE: Self = Self([0x01, 0x01]);
    pub const DELETE_PROGRAMS: Self = Self([0x02, 0x01]);
    pub const TEXT_SPEED: Self = Self([0x03, 0x01]);
    pub const DRAWING_MODE: Self = Self([0x04, 0x01]);
    pub const DRAWING_PIXELS: Self = Self([0x05, 0x01]);
    pub const CLOCK: Self = Self([0x06, 0x01]);
    pub const POWER: Self = Self([0x07, 0x01]);
    pub const RHYTHM: Self = Self([0x00, 0x02]);
    pub const RHYTHM_CHART: Self = Self([0x01, 0x02]);
    pub const IMAGE_UPLOAD: Self = Self([0x02, 0x00]);
    pub const ANIMATION_UPLOAD: Self = Self([0x03, 0x00]);
    pub const TEXT_UPLOAD: Self = Self([0x00, 0x01]);
}

/// One protocol frame, ready to be written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frame {
    bytes: Vec<u8>,
}

impl Frame {
    pub fn new(command: CommandCode, payload: &[u8]) -> Result<Self, ProtocolError> {
        let total_length = FRAME_HEADER_LENGTH + payload.len();
        let length_field =
            u16::try_from(total_length).map_err(|_| ProtocolError::FrameTooLong(total_length))?;
        let mut bytes = Vec::with_capacity(total_length);
        bytes.extend_from_slice(&length_field.to_le_bytes());
        bytes.extend_from_slice(&command.0);
        bytes.extend_from_slice(payload);
        Ok(Self { bytes })
    }

    pub fn command(&self) -> CommandCode {
        CommandCode([self.bytes[2], self.bytes[3]])
    }

    pub fn as_bytes(&self) -> &[u8] {
        &self.bytes
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn length_counts_the_whole_frame() {
        let frame = Frame::new(CommandCode::BRIGHTNESS, &[0x50]).expect("short frame");
        assert_eq!(frame.as_bytes(), &[0x05, 0x00, 0x04, 0x80, 0x50]);
    }
}
