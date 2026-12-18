//! Single-frame commands.

use crate::ProtocolError;
use crate::frame::{CommandCode, Frame};

/// Local wall-clock date and time, as the display wants it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LocalDateTime {
    pub year: u16,
    pub month: u8,
    pub day: u8,
    pub weekday: Weekday,
    pub hour: u8,
    pub minute: u8,
    pub second: u8,
}

/// Monday = 1 … Sunday = 7 on the wire.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Weekday {
    Monday = 1,
    Tuesday = 2,
    Wednesday = 3,
    Thursday = 4,
    Friday = 5,
    Saturday = 6,
    Sunday = 7,
}

impl Weekday {
    /// From a day number counted from Monday = 0.
    pub fn from_days_from_monday(days_from_monday: u8) -> Self {
        match days_from_monday % 7 {
            0 => Self::Monday,
            1 => Self::Tuesday,
            2 => Self::Wednesday,
            3 => Self::Thursday,
            4 => Self::Friday,
            5 => Self::Saturday,
            _ => Self::Sunday,
        }
    }
}

/// Language byte of the handshake: the firmware only distinguishes Chinese.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DisplayLanguage {
    Other = 0,
    Chinese = 1,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PowerState {
    Off = 0,
    On = 1,
}

/// Brightness percentage, 0 to 100.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Brightness(u8);

impl Brightness {
    pub const MAXIMUM: u8 = 100;

    pub fn new(percentage: u8) -> Result<Self, ProtocolError> {
        if percentage > Self::MAXIMUM {
            return Err(ProtocolError::OutOfRange {
                field: "brightness",
                value: u32::from(percentage),
                maximum: u32::from(Self::MAXIMUM),
            });
        }
        Ok(Self(percentage))
    }

    pub fn percentage(self) -> u8 {
        self.0
    }
}

/// Raw orientation value: the app's toggle sends 0 (normal) and 1 (rotated 180°);
/// another settings screen sends 2 and 3 as well.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Orientation {
    Normal = 0,
    UpsideDown = 1,
    Third = 2,
    Fourth = 3,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HourFormat {
    TwentyFourHours,
    TwelveHours,
}

/// Built-in clock face number, 1-based as in the app's list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClockStyle(u8);

impl ClockStyle {
    pub const MAXIMUM: u8 = 8;

    pub fn new(number: u8) -> Result<Self, ProtocolError> {
        if number > Self::MAXIMUM {
            return Err(ProtocolError::OutOfRange {
                field: "clock style",
                value: u32::from(number),
                maximum: u32::from(Self::MAXIMUM),
            });
        }
        Ok(Self(number))
    }

    pub fn number(self) -> u8 {
        self.0
    }
}

/// What to do with the stopwatch or the countdown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TimerAction {
    /// Stop and go back to zero (or to the countdown's start).
    Reset = 0,
    Start = 1,
    Pause = 2,
    Resume = 3,
}

/// Weekdays a schedule entry fires on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct WeekdaySet(u8);

impl WeekdaySet {
    /// Bit 0 is always set on the wire; the days follow, Sunday before Saturday.
    const ALWAYS_SET: u8 = 0x01;

    pub fn every_day() -> Self {
        [
            Weekday::Monday,
            Weekday::Tuesday,
            Weekday::Wednesday,
            Weekday::Thursday,
            Weekday::Friday,
            Weekday::Saturday,
            Weekday::Sunday,
        ]
        .into_iter()
        .collect()
    }

    pub fn with(self, weekday: Weekday) -> Self {
        Self(self.0 | Self::bit(weekday))
    }

    pub fn contains(self, weekday: Weekday) -> bool {
        self.0 & Self::bit(weekday) != 0
    }

    fn bit(weekday: Weekday) -> u8 {
        match weekday {
            Weekday::Monday => 0x02,
            Weekday::Tuesday => 0x04,
            Weekday::Wednesday => 0x08,
            Weekday::Thursday => 0x10,
            Weekday::Friday => 0x20,
            Weekday::Sunday => 0x40,
            Weekday::Saturday => 0x80,
        }
    }

    fn wire_byte(self) -> u8 {
        self.0 | Self::ALWAYS_SET
    }
}

impl FromIterator<Weekday> for WeekdaySet {
    fn from_iter<Iterator: IntoIterator<Item = Weekday>>(weekdays: Iterator) -> Self {
        weekdays
            .into_iter()
            .fold(Self::default(), |set, weekday| set.with(weekday))
    }
}

/// Visual style of the built-in music equaliser, 0 to 4.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct EqualizerStyle(u8);

impl EqualizerStyle {
    pub const MAXIMUM: u8 = 4;

    pub fn new(number: u8) -> Result<Self, ProtocolError> {
        if number > Self::MAXIMUM {
            return Err(ProtocolError::OutOfRange {
                field: "equaliser style",
                value: u32::from(number),
                maximum: u32::from(Self::MAXIMUM),
            });
        }
        Ok(Self(number))
    }

    pub fn number(self) -> u8 {
        self.0
    }
}

/// Number of bands the built-in equaliser draws.
pub const EQUALIZER_BAND_COUNT: usize = 11;
/// Highest band level; the firmware shows 0 as 1.
pub const EQUALIZER_MAXIMUM_LEVEL: u8 = 15;

/// A stored program slot, 1-based.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Slot(u8);

impl Slot {
    /// Value the app writes in the slot byte to show content without storing it.
    pub(crate) const PREVIEW_MARKER: u8 = 0x65;

    pub fn new(number: u8) -> Result<Self, ProtocolError> {
        if number == 0 || number >= Self::PREVIEW_MARKER {
            return Err(ProtocolError::OutOfRange {
                field: "slot",
                value: u32::from(number),
                maximum: u32::from(Self::PREVIEW_MARKER - 1),
            });
        }
        Ok(Self(number))
    }

    pub fn number(self) -> u8 {
        self.0
    }
}

/// Drawing mode transitions (the app's `DiyImageFun`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DrawingMode {
    LeaveDiscarding = 0,
    EnterClearing = 1,
    LeaveKeeping = 2,
    EnterKeeping = 3,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Color {
    pub red: u8,
    pub green: u8,
    pub blue: u8,
}

impl Color {
    pub const BLACK: Self = Self::new(0, 0, 0);
    pub const WHITE: Self = Self::new(0xFF, 0xFF, 0xFF);

    pub const fn new(red: u8, green: u8, blue: u8) -> Self {
        Self { red, green, blue }
    }

    pub fn to_bytes(self) -> [u8; 3] {
        [self.red, self.green, self.blue]
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PixelPosition {
    pub column: u8,
    pub row: u8,
}

/// Every single-frame command the client sends.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    /// Handshake: asks for the panel type and sets the clock.
    LedType {
        now: LocalDateTime,
        language: DisplayLanguage,
        with_weekday: bool,
    },
    HardwareInfo,
    Power(PowerState),
    Brightness(Brightness),
    Orientation(Orientation),
    Weekday(Weekday),
    Clock {
        style: ClockStyle,
        hour_format: HourFormat,
        show_date: bool,
        today: LocalDateTime,
    },
    DeleteAllPrograms,
    DeletePrograms(Vec<Slot>),
    /// Plays these stored slots in turn (a single slot shows it).
    SelectPrograms(Vec<Slot>),
    TextSpeed(u8),
    ExitMode,
    DrawingMode(DrawingMode),
    DrawPixels {
        color: Color,
        positions: Vec<PixelPosition>,
    },
    Scoreboard {
        left_score: u16,
        right_score: u16,
    },
    Stopwatch(TimerAction),
    Countdown {
        action: TimerAction,
        minutes: u8,
        seconds: u8,
    },
    /// One entry of the display's weekly schedule (the app numbers entries from 0).
    Schedule {
        index: u8,
        enabled: bool,
        days: WeekdaySet,
        hour: u8,
        minute: u8,
    },
    /// One frame of the built-in equaliser: levels 0 to 15, low to high frequencies.
    Equalizer {
        style: EqualizerStyle,
        levels: [u8; EQUALIZER_BAND_COUNT],
    },
}

/// Moving effect byte of [`Command::DrawPixels`]: plain drawing.
const DRAWING_NO_EFFECT: u8 = 0;

impl Command {
    pub fn to_frame(&self) -> Result<Frame, ProtocolError> {
        match self {
            Self::LedType {
                now,
                language,
                with_weekday,
            } => {
                let mut payload = vec![now.hour, now.minute, now.second, *language as u8];
                if *with_weekday {
                    payload.push(now.weekday as u8);
                }
                Frame::new(CommandCode::LED_TYPE, &payload)
            }
            Self::HardwareInfo => Frame::new(CommandCode::HARDWARE_INFO, &[]),
            Self::Power(state) => Frame::new(CommandCode::POWER, &[*state as u8]),
            Self::Brightness(brightness) => {
                Frame::new(CommandCode::BRIGHTNESS, &[brightness.percentage()])
            }
            Self::Orientation(orientation) => {
                Frame::new(CommandCode::ORIENTATION, &[*orientation as u8])
            }
            Self::Weekday(weekday) => Frame::new(CommandCode::WEEKDAY, &[*weekday as u8]),
            Self::Clock {
                style,
                hour_format,
                show_date,
                today,
            } => {
                let twelve_hours = matches!(hour_format, HourFormat::TwelveHours);
                let year_in_century = u8::try_from(today.year.saturating_sub(2000) % 100)
                    .map_err(|_| ProtocolError::FrameTooLong(usize::from(today.year)))?;
                Frame::new(
                    CommandCode::CLOCK,
                    &[
                        style.number(),
                        // The app sends 0 for 12-hour and 1 for 24-hour.
                        u8::from(!twelve_hours),
                        u8::from(*show_date),
                        year_in_century,
                        today.month,
                        today.day,
                        today.weekday as u8,
                    ],
                )
            }
            Self::DeleteAllPrograms => Frame::new(CommandCode::DELETE_ALL_PROGRAMS, &[]),
            Self::DeletePrograms(slots) => {
                let count = u16::try_from(slots.len())
                    .map_err(|_| ProtocolError::FrameTooLong(slots.len()))?;
                let mut payload = count.to_le_bytes().to_vec();
                payload.extend(slots.iter().map(|slot| slot.number()));
                Frame::new(CommandCode::DELETE_PROGRAMS, &payload)
            }
            Self::SelectPrograms(slots) => {
                let count = u8::try_from(slots.len())
                    .map_err(|_| ProtocolError::FrameTooLong(slots.len()))?;
                let mut payload = vec![count, 0];
                payload.extend(slots.iter().map(|slot| slot.number()));
                Frame::new(CommandCode::SELECT_PROGRAMS, &payload)
            }
            Self::TextSpeed(speed) => Frame::new(CommandCode::TEXT_SPEED, &[*speed]),
            Self::ExitMode => Frame::new(CommandCode::EXIT_MODE, &[]),
            Self::DrawingMode(mode) => Frame::new(CommandCode::DRAWING_MODE, &[*mode as u8]),
            Self::DrawPixels { color, positions } => {
                let mut payload = vec![DRAWING_NO_EFFECT];
                payload.extend_from_slice(&color.to_bytes());
                for position in positions {
                    payload.push(position.column);
                    payload.push(position.row);
                }
                Frame::new(CommandCode::DRAWING_PIXELS, &payload)
            }
            Self::Scoreboard {
                left_score,
                right_score,
            } => {
                let mut payload = left_score.to_le_bytes().to_vec();
                payload.extend_from_slice(&right_score.to_le_bytes());
                Frame::new(CommandCode::SCOREBOARD, &payload)
            }
            Self::Stopwatch(action) => Frame::new(CommandCode::STOPWATCH, &[*action as u8]),
            Self::Countdown {
                action,
                minutes,
                seconds,
            } => Frame::new(CommandCode::COUNTDOWN, &[*action as u8, *minutes, *seconds]),
            Self::Schedule {
                index,
                enabled,
                days,
                hour,
                minute,
            } => Frame::new(
                CommandCode::SCHEDULE,
                &[u8::from(*enabled), *index, days.wire_byte(), *hour, *minute],
            ),
            Self::Equalizer { style, levels } => {
                let mut payload = vec![style.0];
                payload.extend(
                    levels
                        .iter()
                        .map(|level| (*level).clamp(1, EQUALIZER_MAXIMUM_LEVEL)),
                );
                Frame::new(CommandCode::RHYTHM_CHART, &payload)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn friday_afternoon() -> LocalDateTime {
        LocalDateTime {
            year: 2026,
            month: 12,
            day: 18,
            weekday: Weekday::Friday,
            hour: 14,
            minute: 5,
            second: 9,
        }
    }

    fn bytes(command: Command) -> Vec<u8> {
        command
            .to_frame()
            .expect("valid command")
            .as_bytes()
            .to_vec()
    }

    #[test]
    fn led_type_carries_the_time() {
        let command = Command::LedType {
            now: friday_afternoon(),
            language: DisplayLanguage::Other,
            with_weekday: false,
        };
        assert_eq!(
            bytes(command),
            [0x08, 0x00, 0x01, 0x80, 0x0E, 0x05, 0x09, 0x00]
        );
    }

    #[test]
    fn power_off() {
        assert_eq!(
            bytes(Command::Power(PowerState::Off)),
            [0x05, 0x00, 0x07, 0x01, 0x00]
        );
    }

    #[test]
    fn clock_style_one_twenty_four_hours_with_date() {
        let command = Command::Clock {
            style: ClockStyle::new(1).expect("style 1"),
            hour_format: HourFormat::TwentyFourHours,
            show_date: true,
            today: friday_afternoon(),
        };
        assert_eq!(
            bytes(command),
            [
                0x0B, 0x00, 0x06, 0x01, 0x01, 0x01, 0x01, 0x1A, 0x0C, 0x12, 0x05
            ]
        );
    }

    #[test]
    fn select_three_programs() {
        let slots = [1, 2, 3].map(|number| Slot::new(number).expect("valid slot"));
        assert_eq!(
            bytes(Command::SelectPrograms(slots.to_vec())),
            [0x09, 0x00, 0x08, 0x80, 0x03, 0x00, 0x01, 0x02, 0x03]
        );
    }

    #[test]
    fn red_pixel() {
        let command = Command::DrawPixels {
            color: Color::new(0xFF, 0, 0),
            positions: vec![PixelPosition { column: 3, row: 5 }],
        };
        assert_eq!(
            bytes(command),
            [0x0A, 0x00, 0x05, 0x01, 0x00, 0xFF, 0x00, 0x00, 0x03, 0x05]
        );
    }

    #[test]
    fn scoreboard() {
        let command = Command::Scoreboard {
            left_score: 3,
            right_score: 12,
        };
        assert_eq!(
            bytes(command),
            [0x08, 0x00, 0x0A, 0x80, 0x03, 0x00, 0x0C, 0x00]
        );
    }

    #[test]
    fn brightness_above_one_hundred_is_refused() {
        assert!(Brightness::new(101).is_err());
    }

    #[test]
    fn timer_frames_match_the_app() {
        let stopwatch = Command::Stopwatch(TimerAction::Start)
            .to_frame()
            .expect("frame");
        assert_eq!(stopwatch.as_bytes(), [0x05, 0x00, 0x09, 0x80, 0x01]);
        let countdown = Command::Countdown {
            action: TimerAction::Pause,
            minutes: 5,
            seconds: 30,
        }
        .to_frame()
        .expect("frame");
        assert_eq!(
            countdown.as_bytes(),
            [0x07, 0x00, 0x0D, 0x80, 0x02, 0x05, 0x1E]
        );
    }

    #[test]
    fn schedule_days_put_sunday_before_saturday() {
        let weekend: WeekdaySet = [Weekday::Saturday, Weekday::Sunday].into_iter().collect();
        let frame = Command::Schedule {
            index: 0,
            enabled: true,
            days: weekend,
            hour: 7,
            minute: 45,
        }
        .to_frame()
        .expect("frame");
        assert_eq!(
            frame.as_bytes(),
            [0x09, 0x00, 0x11, 0x80, 0x01, 0x00, 0xC1, 0x07, 0x2D]
        );
        assert_eq!(WeekdaySet::every_day().wire_byte(), 0xFF);
    }

    #[test]
    fn equalizer_levels_are_clamped_to_one_to_fifteen() {
        let mut levels = [0; EQUALIZER_BAND_COUNT];
        levels[1] = 200;
        let frame = Command::Equalizer {
            style: EqualizerStyle::new(2).expect("style"),
            levels,
        }
        .to_frame()
        .expect("frame");
        assert_eq!(
            &frame.as_bytes()[..7],
            [0x10, 0x00, 0x01, 0x02, 0x02, 0x01, 0x0F]
        );
    }
}
