//! Notifications sent back by the display.

use crate::frame::CommandCode;
use crate::panel::LedTypeCode;

/// Status byte of a 5-byte acknowledgement.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AcknowledgementStatus {
    /// Invalid command or CRC failure.
    Rejected,
    /// Chunk or command accepted; send the next chunk.
    Accepted,
    /// No space left on the display.
    StorageFull,
    /// Whole transfer complete.
    Complete,
    Other(u8),
}

impl From<u8> for AcknowledgementStatus {
    fn from(value: u8) -> Self {
        match value {
            0 => Self::Rejected,
            1 => Self::Accepted,
            2 => Self::StorageFull,
            3 => Self::Complete,
            other => Self::Other(other),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HardwareInfo {
    /// The app's `mcuVersion`, e.g. 2110; selects the text glyph format.
    pub microcontroller_version: u32,
    /// The app's `mcu` byte; 2 means a WiFi model.
    pub microcontroller_kind: u8,
    /// Second module version, shown as `major.minor`.
    pub module_version: (u8, u8),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Notification {
    Acknowledgement {
        command: CommandCode,
        status: AcknowledgementStatus,
    },
    LedType {
        code: LedTypeCode,
        password_required: bool,
    },
    HardwareInfo(HardwareInfo),
    Unknown(Vec<u8>),
}

const ACKNOWLEDGEMENT_LENGTH: usize = 5;
const LED_TYPE_MINIMUM_LENGTH: usize = 10;
const LED_TYPE_PASSWORD_FLAG_INDEX: usize = 10;
const HARDWARE_INFO_LENGTH: usize = 8;

impl Notification {
    pub fn parse(bytes: &[u8]) -> Self {
        let Some(command) = bytes.get(2..4).map(|code| CommandCode([code[0], code[1]])) else {
            return Self::Unknown(bytes.to_vec());
        };
        if bytes.len() == ACKNOWLEDGEMENT_LENGTH && bytes[0] == 0x05 {
            return Self::Acknowledgement {
                command,
                status: AcknowledgementStatus::from(bytes[4]),
            };
        }
        if command == CommandCode::LED_TYPE && bytes.len() >= LED_TYPE_MINIMUM_LENGTH {
            return Self::LedType {
                code: LedTypeCode(bytes[4]),
                password_required: bytes.get(LED_TYPE_PASSWORD_FLAG_INDEX) == Some(&1),
            };
        }
        if command == CommandCode::HARDWARE_INFO && bytes.len() >= HARDWARE_INFO_LENGTH {
            let major = u32::from(bytes[4]);
            let minor = u32::from(bytes[5]);
            // The app concatenates the decimal strings: 21 and 10 give 2110.
            let microcontroller_version = if minor < 100 {
                major * 100 + minor
            } else {
                major * 1000 + minor
            };
            return Self::HardwareInfo(HardwareInfo {
                microcontroller_version,
                microcontroller_kind: bytes[4],
                module_version: (bytes[6], bytes[7]),
            });
        }
        Self::Unknown(bytes.to_vec())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn acknowledgement() {
        assert_eq!(
            Notification::parse(&[0x05, 0x00, 0x02, 0x00, 0x03]),
            Notification::Acknowledgement {
                command: CommandCode::IMAGE_UPLOAD,
                status: AcknowledgementStatus::Complete,
            }
        );
    }

    #[test]
    fn hardware_info_version() {
        let Notification::HardwareInfo(info) =
            Notification::parse(&[0x08, 0x00, 0x05, 0x80, 0x15, 0x0A, 0x01, 0x02])
        else {
            panic!("expected hardware info");
        };
        assert_eq!(info.microcontroller_version, 2110);
    }
}
