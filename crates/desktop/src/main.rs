//! `ipixel`: drive an iPixel Color LED display from the command line.

use ipixel_desktop::content::{LetterColors, TextProgram, render_text};
use ipixel_desktop::demo::{self, Demo};
use ipixel_desktop::sine_scroller::{SineScrollerOptions, WaveColors, WavePalette, WavePath};
use ipixel_desktop::{cpu_gauge, media, music, text_render};
use ipixel_protocol::panel::PanelSize;

use std::path::PathBuf;
use std::time::Duration;

use anyhow::Context;
use clap::{Parser, Subcommand, ValueEnum};
use ipixel_bluetooth::{Bluetooth, DisplayAddress};
use ipixel_client::{DisplayClient, UploadControl, UploadProgress, local_now};
use ipixel_protocol::command::{
    Brightness, ClockStyle, Color, Command, EqualizerStyle, HourFormat, PowerState, Slot,
    TimerAction, Weekday, WeekdaySet,
};
use ipixel_protocol::text::TextEffect;
use ipixel_protocol::upload::{UploadKind, UploadTarget};

const SCAN_DURATION: Duration = Duration::from_secs(5);
const LINGER_BEFORE_DISCONNECT: Duration = Duration::from_millis(800);
/// The panel this tool was made for, for animations written without a display connected.
const DEFAULT_PANEL: PanelSize = PanelSize {
    width: 64,
    height: 16,
};

#[derive(Parser)]
#[command(version, about = "Drive an iPixel Color LED display over Bluetooth")]
struct Arguments {
    /// Display address (AA:BB:CC:DD:EE:FF); the first display found otherwise.
    #[arg(long, global = true)]
    address: Option<String>,
    #[command(subcommand)]
    action: Action,
}

#[derive(Subcommand)]
enum Action {
    /// List the displays in range.
    Scan,
    /// Connect and show the panel and firmware.
    Info,
    /// Turn the panel on or off.
    Power { state: PowerArgument },
    /// Set the brightness, 0 to 100.
    Brightness { percentage: u8 },
    /// Show a clock face.
    Clock {
        /// Clock face number, from 1.
        #[arg(default_value_t = 1)]
        style: u8,
        #[arg(long)]
        twelve_hours: bool,
        #[arg(long)]
        hide_date: bool,
    },
    /// Show a picture.
    Image {
        path: PathBuf,
        #[command(flatten)]
        placement: Placement,
    },
    /// Show a GIF animation.
    Animation {
        path: PathBuf,
        #[command(flatten)]
        placement: Placement,
    },
    /// Show a test pattern (gradient with a white border).
    TestPattern {
        #[command(flatten)]
        placement: Placement,
    },
    /// Show text, rendered with a system font.
    Text {
        text: String,
        /// Text colour as RRGGBB.
        #[arg(long, default_value = "FFFFFF")]
        color: String,
        /// Colour the letters with a palette (as for `sine --colors`) instead of one colour.
        #[arg(long)]
        colors: Option<String>,
        #[arg(long, value_enum, default_value_t = EffectArgument::ScrollLeft)]
        effect: EffectArgument,
        /// Animation speed (the app defaults to 80).
        #[arg(long, default_value_t = 80)]
        speed: u8,
        #[arg(long, default_value = "DejaVu Sans")]
        font: String,
        #[command(flatten)]
        placement: Placement,
    },
    /// Demo sine scroller: rainbow text riding a wave.
    Sine {
        text: String,
        /// Palette (rainbow, fire, ocean, candy, neon, forest) or colours as RRGGBB,RRGGBB,…
        #[arg(long, default_value = "rainbow")]
        colors: String,
        #[arg(long, default_value = "DejaVu Sans")]
        font: String,
        /// Path of the wave: flat, half turn around a drum, twisting, or running through the depth.
        #[arg(long, value_enum, default_value = "flat")]
        path: PathArgument,
        /// Write the animation to this GIF file as well.
        #[arg(long)]
        save: Option<PathBuf>,
        /// Only write the GIF (needs --save): no Bluetooth, no display.
        #[arg(long, requires = "save")]
        no_send: bool,
        #[command(flatten)]
        placement: Placement,
    },
    /// A ready-made demo animation: 3D cubes, falling blocks, fire, text spinning in 3D or text revealed by flames.
    Demo {
        #[arg(value_enum)]
        demo: DemoArgument,
        /// Words for the text demos (one per face or per blaze), separated by |.
        #[arg(long, default_value = "iPixel|Hello!")]
        text: String,
        /// Palette for the spinning text (as for `sine --colors`).
        #[arg(long, default_value = "rainbow")]
        colors: String,
        #[arg(long, default_value = "DejaVu Sans")]
        font: String,
        /// Write the animation to this GIF file as well.
        #[arg(long)]
        save: Option<PathBuf>,
        /// Only write the GIF (needs --save): no Bluetooth, no display.
        #[arg(long, requires = "save")]
        no_send: bool,
        #[command(flatten)]
        placement: Placement,
    },
    /// Live CPU gauge, refreshed until interrupted (unless --once).
    Cpu {
        /// Seconds between refreshes.
        #[arg(long, default_value_t = 3)]
        interval: u64,
        /// Show one reading and stop.
        #[arg(long)]
        once: bool,
        #[arg(long, default_value = "DejaVu Sans")]
        font: String,
        #[command(flatten)]
        placement: Placement,
    },
    /// Drive the stopwatch.
    Stopwatch { action: TimerArgument },
    /// Drive the countdown.
    Countdown {
        action: TimerArgument,
        #[arg(default_value_t = 5)]
        minutes: u8,
        #[arg(default_value_t = 0)]
        seconds: u8,
    },
    /// Show a scoreboard.
    Score { left: u16, right: u16 },
    /// Set a weekly schedule entry (every day when no day is given).
    Schedule {
        /// Entry number, from 0.
        index: u8,
        /// Time as HH:MM.
        time: String,
        #[arg(long, value_enum)]
        day: Vec<DayArgument>,
        /// Disable this entry.
        #[arg(long)]
        off: bool,
    },
    /// Shows each built-in equaliser style in turn with a moving test signal.
    EqualizerDemo {
        /// Seconds per style.
        #[arg(long, default_value_t = 6)]
        seconds: u64,
    },
    /// Music visualiser: what the computer plays, on the built-in equaliser.
    Music {
        /// Equaliser style, 0 to 4.
        #[arg(long, default_value_t = 0)]
        style: u8,
    },
    /// Play stored slots in turn.
    Play { slots: Vec<u8> },
    /// Delete every stored program.
    DeleteAll,
}

#[derive(Clone, Copy, ValueEnum)]
enum PathArgument {
    Flat,
    Cylinder,
    Twister,
    DepthWave,
}

impl From<PathArgument> for WavePath {
    fn from(argument: PathArgument) -> Self {
        match argument {
            PathArgument::Flat => WavePath::Flat,
            PathArgument::Cylinder => WavePath::Cylinder,
            PathArgument::Twister => WavePath::Twister,
            PathArgument::DepthWave => WavePath::DepthWave,
        }
    }
}

#[derive(Clone, Copy, ValueEnum)]
enum DemoArgument {
    Cubes,
    Blocks,
    Fire,
    SpinningText,
    BurningText,
}

impl From<DemoArgument> for Demo {
    fn from(argument: DemoArgument) -> Self {
        match argument {
            DemoArgument::Cubes => Demo::Cubes,
            DemoArgument::Blocks => Demo::FallingBlocks,
            DemoArgument::Fire => Demo::Fire,
            DemoArgument::SpinningText => Demo::SpinningText,
            DemoArgument::BurningText => Demo::BurningText,
        }
    }
}

#[derive(Clone, Copy, ValueEnum)]
enum EffectArgument {
    Fixed,
    ScrollLeft,
    ScrollRight,
    ScrollUp,
    ScrollDown,
    Blink,
    Breath,
    Snowflakes,
    Laser,
}

impl From<EffectArgument> for TextEffect {
    fn from(effect: EffectArgument) -> Self {
        match effect {
            EffectArgument::Fixed => Self::Fixed,
            EffectArgument::ScrollLeft => Self::ScrollLeft,
            EffectArgument::ScrollRight => Self::ScrollRight,
            EffectArgument::ScrollUp => Self::ScrollUp,
            EffectArgument::ScrollDown => Self::ScrollDown,
            EffectArgument::Blink => Self::Blink,
            EffectArgument::Breath => Self::Breath,
            EffectArgument::Snowflakes => Self::Snowflakes,
            EffectArgument::Laser => Self::Laser,
        }
    }
}

#[derive(Clone, Copy, ValueEnum)]
enum PowerArgument {
    On,
    Off,
}

#[derive(Clone, Copy, ValueEnum, Default)]
enum FitArgument {
    #[default]
    Contain,
    Cover,
    Stretch,
}

#[derive(clap::Args)]
struct Placement {
    /// Store in this slot instead of only showing it.
    #[arg(long)]
    slot: Option<u8>,
    #[arg(long, value_enum, default_value_t)]
    fit: FitArgument,
}

impl Placement {
    fn target(&self) -> anyhow::Result<UploadTarget> {
        Ok(match self.slot {
            Some(number) => UploadTarget::Stored(Slot::new(number)?),
            None => UploadTarget::Preview,
        })
    }

    fn fit(&self) -> media::Fit {
        match self.fit {
            FitArgument::Contain => media::Fit::Contain,
            FitArgument::Cover => media::Fit::Cover,
            FitArgument::Stretch => media::Fit::Stretch,
        }
    }
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
        .init();
    let arguments = Arguments::parse();
    if let Action::Demo {
        demo,
        text,
        colors,
        font,
        save: Some(path),
        no_send: true,
        ..
    } = &arguments.action
    {
        let frames = demo_frames((*demo).into(), text, colors, font, DEFAULT_PANEL)?;
        let gif = media::encode_animation(&frames)?;
        eprintln!("{} frames, {} bytes", frames.len(), gif.len());
        std::fs::write(path, &gif)?;
        return Ok(());
    }
    if let Action::Sine {
        text,
        colors,
        font,
        path: wave_path,
        save: Some(path),
        no_send: true,
        ..
    } = &arguments.action
    {
        let frames = sine_frames(text, colors, font, (*wave_path).into(), DEFAULT_PANEL)?;
        let gif = media::encode_animation(&frames)?;
        eprintln!("{} frames, {} bytes", frames.len(), gif.len());
        std::fs::write(path, &gif)?;
        return Ok(());
    }
    let bluetooth = Bluetooth::open().await.context("opening Bluetooth")?;

    if let Action::Scan = arguments.action {
        for display in bluetooth.scan(SCAN_DURATION).await? {
            println!("{}  {}", display.address, display.name);
        }
        return Ok(());
    }

    let address = match &arguments.address {
        Some(address) => DisplayAddress::new(address.as_str()),
        None => {
            let displays = bluetooth.scan(SCAN_DURATION).await?;
            displays
                .first()
                .map(|display| display.address.clone())
                .context("no display in range (is the phone app still connected?)")?
        }
    };
    let client = DisplayClient::connect(&bluetooth, &address).await?;
    let outcome = run(&client, arguments.action).await;
    // Let the display act on the last write before the link drops.
    tokio::time::sleep(LINGER_BEFORE_DISCONNECT).await;
    client.disconnect().await?;
    outcome
}

async fn run(client: &DisplayClient, action: Action) -> anyhow::Result<()> {
    let panel = client.panel();
    match action {
        Action::Scan => {}
        Action::Info => {
            println!(
                "display: {} ({})",
                client.display().name,
                client.display().address
            );
            println!(
                "panel: {}x{} (LED type {:#04x}, chunks of {} bytes)",
                panel.size.width, panel.size.height, panel.code.0, panel.upload_chunk_length
            );
            if let Some(info) = client.hardware_info() {
                println!(
                    "firmware: {} (kind {}), module {}.{:02}",
                    info.microcontroller_version,
                    info.microcontroller_kind,
                    info.module_version.0,
                    info.module_version.1
                );
            }
            println!("glyph format: {:?}", client.glyph_format());
        }
        Action::Power { state } => {
            let state = match state {
                PowerArgument::On => PowerState::On,
                PowerArgument::Off => PowerState::Off,
            };
            client.send(&Command::Power(state)).await?;
        }
        Action::Brightness { percentage } => {
            client
                .send(&Command::Brightness(Brightness::new(percentage)?))
                .await?;
        }
        Action::Clock {
            style,
            twelve_hours,
            hide_date,
        } => {
            let hour_format = if twelve_hours {
                HourFormat::TwelveHours
            } else {
                HourFormat::TwentyFourHours
            };
            client
                .send(&Command::Clock {
                    style: ClockStyle::new(style)?,
                    hour_format,
                    show_date: !hide_date,
                    today: local_now(),
                })
                .await?;
        }
        Action::Image { path, placement } => {
            let picture = media::still_image(&path, panel.size, placement.fit())?;
            upload(
                client,
                UploadKind::Image,
                picture.as_raw(),
                placement.target()?,
            )
            .await?;
        }
        Action::Animation { path, placement } => {
            let gif = media::animation(&path, panel.size, placement.fit())?;
            upload(client, UploadKind::Animation, &gif, placement.target()?).await?;
        }
        Action::Cpu {
            interval,
            once,
            font,
            placement,
        } => {
            let renderer = text_render::TextRenderer::new(&text_render::FontChoice {
                family: font,
                bold: true,
            })?;
            let target = placement.target()?;
            let mut earlier = cpu_gauge::CpuTimes::read()?;
            loop {
                tokio::time::sleep(std::time::Duration::from_secs(interval.max(1))).await;
                let now = cpu_gauge::CpuTimes::read()?;
                let load = now.load_since(&earlier);
                earlier = now;
                println!("CPU {:.0} %", load * 100.0);
                let frames = cpu_gauge::cpu_gauge(load, &renderer, panel.size);
                let gif = media::encode_animation(&frames)?;
                upload(client, UploadKind::Animation, &gif, target).await?;
                if once {
                    break;
                }
            }
        }
        Action::TestPattern { placement } => {
            let picture = media::test_pattern(panel.size);
            upload(
                client,
                UploadKind::Image,
                picture.as_raw(),
                placement.target()?,
            )
            .await?;
        }
        Action::Text {
            text,
            color,
            colors,
            effect,
            speed,
            font,
            placement,
        } => {
            let color = parse_color(&color)?;
            let renderer = text_render::TextRenderer::new(&text_render::FontChoice {
                family: font,
                bold: true,
            })?;
            let letter_colors = match colors {
                Some(colors) => LetterColors::Palette(parse_wave_colors(&colors)?),
                None => LetterColors::Plain,
            };
            let program = TextProgram {
                text,
                color,
                background: Color::BLACK,
                effect: effect.into(),
                speed,
                letter_colors,
            };
            let rendered = render_text(&program, &renderer, panel, client.glyph_format())?;
            upload(
                client,
                UploadKind::Text,
                &rendered.blob,
                placement.target()?,
            )
            .await?;
        }
        Action::Sine {
            text,
            colors,
            font,
            path: wave_path,
            save,
            no_send: _,
            placement,
        } => {
            let frames = sine_frames(&text, &colors, &font, wave_path.into(), panel.size)?;
            let gif = media::encode_animation(&frames)?;
            eprintln!("{} frames, {} bytes", frames.len(), gif.len());
            if let Some(path) = save {
                std::fs::write(&path, &gif)?;
            }
            upload(client, UploadKind::Animation, &gif, placement.target()?).await?;
        }
        Action::Demo {
            demo,
            text,
            colors,
            font,
            save,
            no_send: _,
            placement,
        } => {
            let frames = demo_frames(demo.into(), &text, &colors, &font, panel.size)?;
            let gif = media::encode_animation(&frames)?;
            eprintln!("{} frames, {} bytes", frames.len(), gif.len());
            if let Some(path) = save {
                std::fs::write(&path, &gif)?;
            }
            upload(client, UploadKind::Animation, &gif, placement.target()?).await?;
        }
        Action::Play { slots } => {
            let slots = slots
                .into_iter()
                .map(Slot::new)
                .collect::<Result<Vec<_>, _>>()?;
            client.send(&Command::SelectPrograms(slots)).await?;
        }
        Action::DeleteAll => client.send(&Command::DeleteAllPrograms).await?,
        Action::Stopwatch { action } => client.send(&Command::Stopwatch(action.into())).await?,
        Action::Countdown {
            action,
            minutes,
            seconds,
        } => {
            client
                .send(&Command::Countdown {
                    action: action.into(),
                    minutes,
                    seconds,
                })
                .await?;
        }
        Action::Score { left, right } => {
            client
                .send(&Command::Scoreboard {
                    left_score: left,
                    right_score: right,
                })
                .await?;
        }
        Action::Schedule {
            index,
            time,
            day,
            off,
        } => {
            let (hour, minute) = parse_time(&time)?;
            let days = if day.is_empty() {
                WeekdaySet::every_day()
            } else {
                day.into_iter().map(Weekday::from).collect()
            };
            client
                .send(&Command::Schedule {
                    index,
                    enabled: !off,
                    days,
                    hour,
                    minute,
                })
                .await?;
        }
        Action::EqualizerDemo { seconds } => {
            const FRAME_INTERVAL: Duration = Duration::from_millis(50);
            let frames_per_style = seconds * 1000 / FRAME_INTERVAL.as_millis() as u64;
            for style_number in 0..=EqualizerStyle::MAXIMUM {
                eprintln!("style {style_number}");
                let style = EqualizerStyle::new(style_number)?;
                for step in 0..frames_per_style {
                    let mut levels = [0u8; ipixel_protocol::command::EQUALIZER_BAND_COUNT];
                    // Low bands loud, high bands quiet, all breathing: easy to tell apart.
                    for (band, level) in levels.iter_mut().enumerate() {
                        let slope = 15.0 - band as f32 * 1.2;
                        let breathing = 0.6 + 0.4 * (step as f32 * 0.25 + band as f32 * 0.5).sin();
                        *level = (slope * breathing).round().clamp(1.0, 15.0) as u8;
                    }
                    client.send(&Command::Equalizer { style, levels }).await?;
                    tokio::time::sleep(FRAME_INTERVAL).await;
                }
            }
        }
        Action::Music { style } => {
            let style = EqualizerStyle::new(style)?;
            let (level_sender, mut level_receiver) = tokio::sync::mpsc::channel(4);
            std::thread::spawn(move || -> anyhow::Result<()> {
                let mut audio = music::SystemAudio::open()?;
                let mut analyzer = music::BandAnalyzer::new();
                loop {
                    let levels = analyzer.levels(&audio.read_window()?);
                    if level_sender.blocking_send(levels).is_err() {
                        return Ok(());
                    }
                }
            });
            eprintln!("Listening to the computer, Ctrl+C to stop.");
            while let Some(mut levels) = level_receiver.recv().await {
                // Skip windows that piled up while the display was busy.
                while let Ok(newer) = level_receiver.try_recv() {
                    levels = newer;
                }
                client.send(&Command::Equalizer { style, levels }).await?;
            }
        }
    }
    Ok(())
}

async fn upload(
    client: &DisplayClient,
    kind: UploadKind,
    data: &[u8],
    target: UploadTarget,
) -> anyhow::Result<()> {
    client
        .upload(kind, data, target, |progress: UploadProgress| {
            eprintln!("chunk {}/{}", progress.sent_chunks, progress.total_chunks);
            UploadControl::Continue
        })
        .await?;
    Ok(())
}

fn parse_color(hexadecimal: &str) -> anyhow::Result<Color> {
    let digits = hexadecimal.trim_start_matches('#');
    anyhow::ensure!(
        digits.len() == 6,
        "colour must be RRGGBB, got {hexadecimal}"
    );
    let channel = |range: std::ops::Range<usize>| u8::from_str_radix(&digits[range], 16);
    Ok(Color::new(channel(0..2)?, channel(2..4)?, channel(4..6)?))
}

#[derive(Clone, Copy, ValueEnum)]
enum TimerArgument {
    Reset,
    Start,
    Pause,
    Resume,
}

impl From<TimerArgument> for TimerAction {
    fn from(argument: TimerArgument) -> Self {
        match argument {
            TimerArgument::Reset => TimerAction::Reset,
            TimerArgument::Start => TimerAction::Start,
            TimerArgument::Pause => TimerAction::Pause,
            TimerArgument::Resume => TimerAction::Resume,
        }
    }
}

#[derive(Clone, Copy, ValueEnum)]
enum DayArgument {
    Monday,
    Tuesday,
    Wednesday,
    Thursday,
    Friday,
    Saturday,
    Sunday,
}

impl From<DayArgument> for Weekday {
    fn from(argument: DayArgument) -> Self {
        match argument {
            DayArgument::Monday => Weekday::Monday,
            DayArgument::Tuesday => Weekday::Tuesday,
            DayArgument::Wednesday => Weekday::Wednesday,
            DayArgument::Thursday => Weekday::Thursday,
            DayArgument::Friday => Weekday::Friday,
            DayArgument::Saturday => Weekday::Saturday,
            DayArgument::Sunday => Weekday::Sunday,
        }
    }
}

fn parse_time(text: &str) -> anyhow::Result<(u8, u8)> {
    let (hour, minute) = text.split_once(':').context("time must be HH:MM")?;
    let hour: u8 = hour.parse().context("hour")?;
    let minute: u8 = minute.parse().context("minute")?;
    anyhow::ensure!(hour < 24 && minute < 60, "no such time: {text}");
    Ok((hour, minute))
}

/// The frames of a demo; only the spinning text uses the words, palette and font.
fn demo_frames(
    demo: Demo,
    text: &str,
    colors: &str,
    font: &str,
    panel: PanelSize,
) -> anyhow::Result<Vec<media::AnimationFrame>> {
    let renderer = text_render::TextRenderer::new(&text_render::FontChoice {
        family: font.to_owned(),
        bold: true,
    })?;
    Ok(demo.frames(
        &demo::split_words(text),
        &parse_wave_colors(colors)?,
        &renderer,
        panel,
    ))
}

fn sine_frames(
    text: &str,
    colors: &str,
    font: &str,
    path: WavePath,
    panel: PanelSize,
) -> anyhow::Result<Vec<media::AnimationFrame>> {
    let renderer = text_render::TextRenderer::new(&text_render::FontChoice {
        family: font.to_owned(),
        bold: true,
    })?;
    Ok(ipixel_desktop::sine_scroller::sine_scroller(
        text,
        &renderer,
        panel,
        SineScrollerOptions {
            colors: parse_wave_colors(colors)?,
            path,
            ..Default::default()
        },
    ))
}

fn parse_wave_colors(text: &str) -> anyhow::Result<WaveColors> {
    if let Some(palette) = WavePalette::from_name(text) {
        return Ok(palette.colors());
    }
    let colors = text
        .split(',')
        .map(|part| {
            let color = parse_color(part.trim())?;
            Ok(image::Rgb([color.red, color.green, color.blue]))
        })
        .collect::<anyhow::Result<Vec<_>>>()?;
    Ok(WaveColors::Cycle(colors))
}
