//! Music: what the computer plays, shown on the display's built-in equaliser.

use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use adw::prelude::*;
use gtk::glib;
use ipixel_desktop::equalizer_preview::equalizer_picture;
use ipixel_desktop::music::{BandAnalyzer, SystemAudio};
use ipixel_protocol::command::{Command, EQUALIZER_BAND_COUNT, EqualizerStyle};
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
    preview.show(equalizer_picture(
        &SAMPLE_LEVELS,
        EqualizerStyle::default(),
        DEFAULT_PANEL,
    ));
    column.append(&led_frame(&preview));

    let listen = adw::SwitchRow::builder()
        .title(tr("Listen to the computer"))
        .subtitle(tr(
            "Whatever plays on this computer drives the display's equaliser",
        ))
        .build();
    let style = StylePicker::new();
    let group = adw::PreferencesGroup::builder().title(tr("Music")).build();
    group.add(&listen);
    column.append(&group);
    let style_group = adw::PreferencesGroup::builder().title(tr("Style")).build();
    style_group.add(&style.widget);
    column.append(&style_group);
    {
        // Picking a style shows it at once, even before listening.
        let preview = preview.clone();
        style.connect_changed(move |style| {
            preview.show(equalizer_picture(&SAMPLE_LEVELS, style, DEFAULT_PANEL));
        });
    }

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
                let style = style.selected();
                preview.show(equalizer_picture(&levels, style, panel));
                if state.display().is_some() {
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

/// Loud lows, quiet highs: what music usually looks like, for the style thumbnails.
const SAMPLE_LEVELS: Levels = [15, 13, 11, 12, 9, 7, 8, 5, 4, 3, 2];
const THUMBNAIL_WIDTH: i32 = 128;
const THUMBNAIL_HEIGHT: i32 = 32;

type StyleListener = Box<dyn Fn(EqualizerStyle)>;

/// The five equaliser styles as thumbnails; one is picked at a time.
#[derive(Clone)]
struct StylePicker {
    widget: gtk::FlowBox,
    selected: Rc<std::cell::Cell<EqualizerStyle>>,
    listeners: Rc<std::cell::RefCell<Vec<StyleListener>>>,
}

impl StylePicker {
    fn new() -> Self {
        let picker = Self {
            widget: gtk::FlowBox::builder()
                .selection_mode(gtk::SelectionMode::None)
                .column_spacing(6)
                .row_spacing(6)
                .max_children_per_line(5)
                .homogeneous(true)
                .margin_top(6)
                .margin_bottom(6)
                .build(),
            selected: Rc::new(std::cell::Cell::new(EqualizerStyle::default())),
            listeners: Rc::default(),
        };
        let mut first_toggle: Option<gtk::ToggleButton> = None;
        for number in 0..=EqualizerStyle::MAXIMUM {
            let Ok(style) = EqualizerStyle::new(number) else {
                continue;
            };
            let toggle = gtk::ToggleButton::builder()
                .child(&style_thumbnail(style))
                .css_classes(["flat"])
                .tooltip_text(tr_with("Style {0}", &[&number.to_string()]))
                .build();
            match &first_toggle {
                Some(first) => toggle.set_group(Some(first)),
                None => {
                    toggle.set_active(true);
                    first_toggle = Some(toggle.clone());
                }
            }
            let picker_for_toggle = picker.clone();
            toggle.connect_toggled(move |toggle| {
                if toggle.is_active() {
                    picker_for_toggle.selected.set(style);
                    for listener in picker_for_toggle.listeners.borrow().iter() {
                        listener(style);
                    }
                }
            });
            picker.widget.append(&toggle);
        }
        picker
    }

    fn selected(&self) -> EqualizerStyle {
        self.selected.get()
    }

    fn connect_changed(&self, listener: impl Fn(EqualizerStyle) + 'static) {
        self.listeners.borrow_mut().push(Box::new(listener));
    }
}

/// The style drawn with sample levels, one dot per LED.
fn style_thumbnail(style: EqualizerStyle) -> gtk::DrawingArea {
    let picture = equalizer_picture(&SAMPLE_LEVELS, style, DEFAULT_PANEL);
    let area = gtk::DrawingArea::builder()
        .content_width(THUMBNAIL_WIDTH)
        .content_height(THUMBNAIL_HEIGHT)
        .build();
    area.set_draw_func(move |_, context, width, height| {
        let cell = (f64::from(width) / f64::from(picture.width()))
            .min(f64::from(height) / f64::from(picture.height()));
        context.set_source_rgb(0.08, 0.08, 0.08);
        context.rectangle(0.0, 0.0, f64::from(width), f64::from(height));
        let _ = context.fill();
        for (column, row, pixel) in picture.enumerate_pixels() {
            if pixel.0 == [0, 0, 0] {
                continue;
            }
            let channel = |value: u8| f64::from(value) / 255.0;
            context.set_source_rgb(
                channel(pixel.0[0]),
                channel(pixel.0[1]),
                channel(pixel.0[2]),
            );
            context.rectangle(
                f64::from(column) * cell,
                f64::from(row) * cell,
                cell * 0.85,
                cell * 0.85,
            );
            let _ = context.fill();
        }
    });
    area
}
