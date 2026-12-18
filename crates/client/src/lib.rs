//! A session with one display: the app's handshake, single commands, and uploads paced by
//! the display's acknowledgements.

use std::time::Duration;

use chrono::{Datelike, Local, Timelike};
use ipixel_bluetooth::{Bluetooth, BluetoothError, DiscoveredDisplay, DisplayAddress, DisplayLink};
use ipixel_protocol::ProtocolError;
use ipixel_protocol::command::{Command, DisplayLanguage, LocalDateTime, Slot, Weekday};
use ipixel_protocol::frame::{CommandCode, Frame};
use ipixel_protocol::panel::{LedTypeCode, Panel, ProductIdentity};
use ipixel_protocol::response::{AcknowledgementStatus, HardwareInfo, Notification};
use ipixel_protocol::text::GlyphFormat;
use ipixel_protocol::upload::{UploadKind, UploadTarget, upload_frames};
use tokio::sync::{Mutex, mpsc};

const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(5);
const FIRST_CHUNK_TIMEOUT: Duration = Duration::from_secs(3);
const FOLLOWING_CHUNK_TIMEOUT: Duration = Duration::from_secs(2);
const CHUNK_ATTEMPTS: usize = 3;
/// Displays whose microcontroller kind is above this want a slot announcement before uploads.
const PLAYLIST_MICROCONTROLLER_KIND: u8 = 4;
/// Company and products for which the handshake carries the weekday.
const WEEKDAY_HANDSHAKE_COMPANY: u16 = 1;
const WEEKDAY_HANDSHAKE_PRODUCTS: [u8; 4] = [54, 55, 56, 57];

#[derive(Debug, thiserror::Error)]
pub enum ClientError {
    #[error(transparent)]
    Bluetooth(#[from] BluetoothError),
    #[error(transparent)]
    Protocol(#[from] ProtocolError),
    #[error("the display did not answer {0:02x?} in time")]
    NoAnswer(CommandCode),
    #[error("unknown LED type {0:#04x}")]
    UnknownPanel(u8),
    #[error("the display asks for a password, which is not supported yet")]
    PasswordRequired,
    #[error("the display rejected the data (invalid command or checksum)")]
    Rejected,
    #[error("the display has no space left")]
    StorageFull,
    #[error("the display refused slot {0}")]
    SlotRefused(u8),
    #[error("the connection closed")]
    Disconnected,
}

pub type ClientResult<T> = Result<T, ClientError>;

/// Upload progress, reported after every acknowledged chunk.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UploadProgress {
    pub sent_chunks: usize,
    pub total_chunks: usize,
}

/// What the progress callback wants next.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UploadControl {
    Continue,
    /// Stop after this chunk: something newer replaces the upload.
    Stop,
}

/// How an upload ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UploadOutcome {
    Completed,
    Stopped,
}

/// A connected display, after the handshake.
pub struct DisplayClient {
    link: DisplayLink,
    notifications: Mutex<mpsc::UnboundedReceiver<Vec<u8>>>,
    panel: Panel,
    hardware_info: Option<HardwareInfo>,
}

impl DisplayClient {
    /// Connects and runs the app's handshake: LED type (which also sets the clock), hardware
    /// info, weekday.
    pub async fn connect(bluetooth: &Bluetooth, address: &DisplayAddress) -> ClientResult<Self> {
        let link = bluetooth.connect(address).await?;
        let identity = product_identity(link.display());
        let notifications = Mutex::new(link.notifications().await?);
        let mut client = Self {
            link,
            notifications,
            panel: Panel::from_code(LedTypeCode(0x80), identity)
                .ok_or(ClientError::UnknownPanel(0x80))?,
            hardware_info: None,
        };
        let now = local_now();
        let with_weekday = identity.company == WEEKDAY_HANDSHAKE_COMPANY
            && WEEKDAY_HANDSHAKE_PRODUCTS.contains(&identity.product);
        let led_type = client
            .request(
                &Command::LedType {
                    now,
                    language: DisplayLanguage::Other,
                    with_weekday,
                },
                HANDSHAKE_TIMEOUT,
                |notification| matches!(notification, Notification::LedType { .. }),
            )
            .await?;
        if let Notification::LedType {
            code,
            password_required,
        } = led_type
        {
            if password_required {
                return Err(ClientError::PasswordRequired);
            }
            client.panel =
                Panel::from_code(code, identity).ok_or(ClientError::UnknownPanel(code.0))?;
        }
        let hardware_info = client
            .request(&Command::HardwareInfo, HANDSHAKE_TIMEOUT, |notification| {
                matches!(notification, Notification::HardwareInfo(_))
            })
            .await;
        if let Ok(Notification::HardwareInfo(info)) = hardware_info {
            client.hardware_info = Some(info);
        }
        client.send(&Command::Weekday(now.weekday)).await?;
        tracing::info!(panel = ?client.panel, hardware = ?client.hardware_info, "handshake done");
        Ok(client)
    }

    pub fn display(&self) -> &DiscoveredDisplay {
        self.link.display()
    }

    pub fn panel(&self) -> Panel {
        self.panel
    }

    pub fn hardware_info(&self) -> Option<HardwareInfo> {
        self.hardware_info
    }

    pub fn glyph_format(&self) -> GlyphFormat {
        self.hardware_info
            .map(|info| GlyphFormat::for_microcontroller_version(info.microcontroller_version))
            .unwrap_or(GlyphFormat::Sized)
    }

    /// Sends a command without waiting for an answer.
    pub async fn send(&self, command: &Command) -> ClientResult<()> {
        self.write_frame(&command.to_frame()?).await
    }

    /// Uploads an image, animation or text and waits for the display to confirm it. The
    /// callback runs after every acknowledged chunk and may stop the upload there.
    pub async fn upload(
        &self,
        kind: UploadKind,
        data: &[u8],
        target: UploadTarget,
        mut on_progress: impl FnMut(UploadProgress) -> UploadControl,
    ) -> ClientResult<UploadOutcome> {
        if let UploadTarget::Stored(slot) = target {
            self.announce_slot(slot).await?;
        }
        let frames = upload_frames(kind, data, target, self.panel.upload_chunk_length)?;
        let total_chunks = frames.len();
        self.drain_notifications().await;
        for (chunk_index, frame) in frames.iter().enumerate() {
            let timeout = if chunk_index == 0 {
                FIRST_CHUNK_TIMEOUT
            } else {
                FOLLOWING_CHUNK_TIMEOUT
            };
            let status = self.send_chunk(frame, timeout).await?;
            let control = on_progress(UploadProgress {
                sent_chunks: chunk_index + 1,
                total_chunks,
            });
            if status == AcknowledgementStatus::Complete {
                break;
            }
            if control == UploadControl::Stop {
                return Ok(UploadOutcome::Stopped);
            }
        }
        if let UploadTarget::Stored(slot) = target {
            self.send(&Command::SelectPrograms(vec![slot])).await?;
        }
        Ok(UploadOutcome::Completed)
    }

    pub async fn disconnect(&self) -> ClientResult<()> {
        self.link.disconnect().await?;
        Ok(())
    }

    async fn announce_slot(&self, slot: Slot) -> ClientResult<()> {
        let wants_announcement = self
            .hardware_info
            .is_some_and(|info| info.microcontroller_kind > PLAYLIST_MICROCONTROLLER_KIND);
        if !wants_announcement {
            return Ok(());
        }
        let answer = self
            .request(
                &Command::SelectPrograms(vec![slot]),
                HANDSHAKE_TIMEOUT,
                |notification| {
                    matches!(
                        notification,
                        Notification::Acknowledgement { command, .. }
                            if *command == CommandCode::SELECT_PROGRAMS
                    )
                },
            )
            .await?;
        match answer {
            Notification::Acknowledgement {
                status: AcknowledgementStatus::Accepted,
                ..
            } => Ok(()),
            _ => Err(ClientError::SlotRefused(slot.number())),
        }
    }

    /// Writes one chunk, re-sending it on silence, and returns the acknowledgement status.
    async fn send_chunk(
        &self,
        frame: &Frame,
        timeout: Duration,
    ) -> ClientResult<AcknowledgementStatus> {
        for _attempt in 0..CHUNK_ATTEMPTS {
            self.write_frame(frame).await?;
            let answer = self
                .wait_for(timeout, |notification| {
                    matches!(notification, Notification::Acknowledgement { .. })
                })
                .await;
            match answer {
                Ok(Notification::Acknowledgement { status, .. }) => {
                    return match status {
                        AcknowledgementStatus::Accepted | AcknowledgementStatus::Complete => {
                            Ok(status)
                        }
                        AcknowledgementStatus::StorageFull => Err(ClientError::StorageFull),
                        AcknowledgementStatus::Rejected | AcknowledgementStatus::Other(_) => {
                            Err(ClientError::Rejected)
                        }
                    };
                }
                Ok(_) | Err(ClientError::NoAnswer(_)) => {
                    tracing::debug!("no acknowledgement, sending the chunk again");
                }
                Err(error) => return Err(error),
            }
        }
        Err(ClientError::NoAnswer(frame.command()))
    }

    async fn request(
        &self,
        command: &Command,
        timeout: Duration,
        is_answer: impl Fn(&Notification) -> bool,
    ) -> ClientResult<Notification> {
        let frame = command.to_frame()?;
        self.drain_notifications().await;
        self.write_frame(&frame).await?;
        self.wait_for(timeout, is_answer)
            .await
            .map_err(|error| match error {
                ClientError::NoAnswer(_) => ClientError::NoAnswer(frame.command()),
                other => other,
            })
    }

    async fn wait_for(
        &self,
        timeout: Duration,
        is_answer: impl Fn(&Notification) -> bool,
    ) -> ClientResult<Notification> {
        let mut notifications = self.notifications.lock().await;
        let waiting = async {
            while let Some(bytes) = notifications.recv().await {
                let notification = Notification::parse(&bytes);
                tracing::debug!(?notification, "notification");
                if is_answer(&notification) {
                    return Ok(notification);
                }
            }
            Err(ClientError::Disconnected)
        };
        tokio::time::timeout(timeout, waiting)
            .await
            .map_err(|_| ClientError::NoAnswer(CommandCode([0, 0])))?
    }

    async fn drain_notifications(&self) {
        let mut notifications = self.notifications.lock().await;
        while notifications.try_recv().is_ok() {}
    }

    async fn write_frame(&self, frame: &Frame) -> ClientResult<()> {
        for piece in frame.as_bytes().chunks(self.link.write_payload_length()) {
            self.link.write(piece).await?;
        }
        Ok(())
    }
}

/// Reads company and product from the advertisement the way the app builds its strings:
/// the decimal digits of two bytes, concatenated.
fn product_identity(display: &DiscoveredDisplay) -> ProductIdentity {
    let Some(data) = &display.manufacturer_data else {
        return ProductIdentity::default();
    };
    let byte = |index: usize| data.get(index).copied().unwrap_or(0);
    let company_digits = format!("{}{}", byte(2), byte(3));
    let company = company_digits.parse().unwrap_or(0);
    ProductIdentity {
        company,
        product: byte(4),
    }
}

/// The local date and time in the display's terms.
pub fn local_now() -> LocalDateTime {
    let now = Local::now();
    let days_from_monday = u8::try_from(now.weekday().num_days_from_monday()).unwrap_or(0);
    LocalDateTime {
        year: u16::try_from(now.year()).unwrap_or(2000),
        month: u8::try_from(now.month()).unwrap_or(1),
        day: u8::try_from(now.day()).unwrap_or(1),
        weekday: Weekday::from_days_from_monday(days_from_monday),
        hour: u8::try_from(now.hour()).unwrap_or(0),
        minute: u8::try_from(now.minute()).unwrap_or(0),
        second: u8::try_from(now.second()).unwrap_or(0),
    }
}
