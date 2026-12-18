//! Music: what the computer plays, shown on the display's built-in equaliser.

use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use adw::prelude::*;
use gtk::glib;
use image::{Rgb, RgbImage};
use ipixel_desktop::music::{BandAnalyzer, SystemAudio};
use ipixel_desktop::sine_scroller::rainbow;
use ipixel_protocol::command::{
    Command, EQUALIZER_BAND_COUNT, EQUALIZER_MAXIMUM_LEVEL, EqualizerStyle,
};
use ipixel_protocol::panel::PanelSize;

use crate::i18n::{tr, tr_with};
use crate::led_view::LedView;
use crate::session::Request;
use crate::state::SharedState;
use crate::widgets::{led_frame, page_column};

type Levels = [u8; EQUALIZER_BAND_COUNT];

/// Panel size used for the preview until a display is connected.
const DEFAULT_PANEL: PanelSize = PanelSize {
    width: 64,
    height: 16,
};

/// The running listener; dropping it stops the audio thread.
struct Listener {
    stop: Arc<AtomicBool>,
}

impl Drop for Listener {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

pub fn build(state: &SharedState) -> gtk::ScrolledWindow {
    let (page, column) = page_column();
    let preview = LedView::new();
    preview.show(equalizer_picture(&[0; EQUALIZER_BAND_COUNT], DEFAULT_PANEL));
    column.append(&led_frame(&preview));

    let listen = adw::SwitchRow::builder()
        .title(tr("Listen to the computer"))
        .subtitle(tr(
            "Whatever plays on this computer drives the display's equaliser",
        ))
        .build();
    let style = adw::SpinRow::with_range(0.0, f64::from(EqualizerStyle::MAXIMUM), 1.0);
    style.set_title(tr("Style"));
    let group = adw::PreferencesGroup::builder().title(tr("Music")).build();
    group.add(&listen);
    group.add(&style);
    column.append(&group);

    let listener: Rc<std::cell::RefCell<Option<Listener>>> = Rc::default();
    let state = Rc::clone(state);
    listen.connect_active_notify(move |listen| {
        if !listen.is_active() {
            listener.replace(None);
            return;
        }
        let (level_sender, level_receiver) = async_channel::bounded::<Levels>(2);
        let stop = Arc::new(AtomicBool::new(false));
        let audio_stop = Arc::clone(&stop);
        let failure_sender = level_sender.clone();
        std::thread::Builder::new()
            .name("music".to_owned())
            .spawn(move || {
                if let Err(error) = listen_to_audio(&level_sender, &audio_stop) {
                    tracing::warn!(error = %format!("{error:#}"), "music listener stopped");
                    failure_sender.close();
                }
            })
            .ok();
        listener.replace(Some(Listener { stop }));

        let state = Rc::clone(&state);
        let preview = preview.clone();
        let style = style.clone();
        let listen = listen.clone();
        glib::spawn_future_local(async move {
            while let Ok(levels) = level_receiver.recv().await {
                let panel = state
                    .display()
                    .map_or(DEFAULT_PANEL, |display| display.panel.size);
                preview.show(equalizer_picture(&levels, panel));
                let style_number = style.value().round() as u8;
                if let (Some(_), Ok(style)) = (state.display(), EqualizerStyle::new(style_number)) {
                    state.request(Request::Send(Command::Equalizer { style, levels }));
                }
            }
            if listen.is_active() {
                listen.set_active(false);
                state.toast(&tr_with(
                    "No sound to listen to: {0}",
                    &[tr("is PipeWire running?")],
                ));
            }
        });
    });
    page
}

fn listen_to_audio(
    level_sender: &async_channel::Sender<Levels>,
    stop: &AtomicBool,
) -> anyhow::Result<()> {
    let mut audio = SystemAudio::open()?;
    let mut analyzer = BandAnalyzer::new();
    while !stop.load(Ordering::Relaxed) {
        let levels = analyzer.levels(&audio.read_window()?);
        // A full channel means the window is busy: drop this window rather than lag.
        match level_sender.try_send(levels) {
            Ok(()) | Err(async_channel::TrySendError::Full(_)) => {}
            Err(async_channel::TrySendError::Closed(_)) => break,
        }
    }
    Ok(())
}

/// The bars as the display draws them, roughly, for the preview.
fn equalizer_picture(levels: &Levels, panel: PanelSize) -> RgbImage {
    let width = u32::from(panel.width);
    let height = u32::from(panel.height);
    let band_width = (width / EQUALIZER_BAND_COUNT as u32).max(1);
    let left_margin = (width - band_width * EQUALIZER_BAND_COUNT as u32) / 2;
    let mut picture = RgbImage::new(width, height);
    for (band, level) in levels.iter().enumerate() {
        let lit_rows = (u32::from(*level) * height)
            .div_ceil(u32::from(EQUALIZER_MAXIMUM_LEVEL))
            .min(height);
        let color: Rgb<u8> = rainbow(band as f32 / EQUALIZER_BAND_COUNT as f32);
        let left = left_margin + band as u32 * band_width;
        for column in left..left + band_width.saturating_sub(1) {
            for row in height - lit_rows..height {
                picture.put_pixel(column, row, color);
            }
        }
    }
    picture
}
