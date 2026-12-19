//! Ready-made animations: 3D cubes, falling blocks, fire, spinning text, words in flames.

use std::cell::RefCell;
use std::rc::Rc;

use adw::prelude::*;
use ipixel_desktop::demo::{Demo, split_words};
use ipixel_desktop::media::{self, AnimationFrame};
use ipixel_desktop::sine_scroller::WavePalette;
use ipixel_desktop::text_render::{FontChoice, TextRenderer};
use ipixel_protocol::upload::{UploadKind, UploadTarget};

use crate::i18n::{tr, tr_with};
use crate::led_view::LedView;
use crate::session::Request;
use crate::state::{SharedState, upload_target};
use crate::widgets::{Debouncer, LIVE_DELAY, SendControls, combo_row, led_frame, page_column};

/// Labels in the order of [`Demo::ALL`].
const DEMO_LABELS: [&str; 5] = [
    "3D cubes",
    "Falling blocks",
    "Fire",
    "Spinning text",
    "Words in flames",
];
/// Labels in the order of [`WavePalette::ALL`].
const PALETTE_LABELS: [&str; 6] = ["Rainbow", "Fire", "Ocean", "Candy", "Neon", "Forest"];
const DEFAULT_WORDS: &str = "Hello!|iPixel";
/// What the display takes in, measured: GIF chunks of 4 KB in about 270 ms.
const UPLOAD_BYTES_PER_SECOND: f64 = 15_000.0;

struct DemoControls {
    demo: adw::ComboRow,
    words: adw::EntryRow,
    palette: adw::ComboRow,
    summary: adw::ActionRow,
    preview: LedView,
    live: gtk::Switch,
    frames: RefCell<Vec<AnimationFrame>>,
    renderer: RefCell<Option<TextRenderer>>,
    debouncer: Debouncer,
}

impl DemoControls {
    fn selected_demo(&self) -> Demo {
        Demo::ALL
            .get(usize::try_from(self.demo.selected()).unwrap_or(0))
            .copied()
            .unwrap_or(Demo::Cubes)
    }

    fn selected_palette(&self) -> WavePalette {
        WavePalette::ALL
            .get(usize::try_from(self.palette.selected()).unwrap_or(0))
            .copied()
            .unwrap_or(WavePalette::Rainbow)
    }
}

pub fn build(state: &SharedState) -> gtk::ScrolledWindow {
    let (page, column) = page_column();
    let preview = LedView::new();
    column.append(&led_frame(&preview));

    let demo_labels = DEMO_LABELS.map(tr);
    let demo = combo_row(tr("Animation"), &demo_labels, 0);
    let words = adw::EntryRow::builder()
        .title(tr("Words, separated by |"))
        .text(DEFAULT_WORDS)
        .build();
    let palette_labels = PALETTE_LABELS.map(tr);
    let palette = combo_row(tr("Colours"), &palette_labels, 0);
    let summary = adw::ActionRow::builder().title(tr("Size")).build();
    let group = adw::PreferencesGroup::builder().title(tr("Demo")).build();
    group.add(&demo);
    group.add(&words);
    group.add(&palette);
    group.add(&summary);
    column.append(&group);

    let send = SendControls::new(tr("Show"));
    // A demo takes seconds to send: only on request.
    send.live.set_active(false);
    column.append(&send.container);

    let controls = Rc::new(DemoControls {
        demo,
        words,
        palette,
        summary,
        preview,
        live: send.live.clone(),
        frames: RefCell::new(Vec::new()),
        renderer: RefCell::new(None),
        debouncer: Debouncer::default(),
    });

    let changed: Rc<dyn Fn()> = {
        let controls = Rc::clone(&controls);
        let state = Rc::clone(state);
        Rc::new(move || {
            let controls_for_later = Rc::clone(&controls);
            let state = Rc::clone(&state);
            controls.debouncer.schedule(LIVE_DELAY, move || {
                refresh(&controls_for_later, &state, true);
            });
        })
    };
    {
        let changed = Rc::clone(&changed);
        controls.demo.connect_selected_notify(move |_| changed());
    }
    {
        let changed = Rc::clone(&changed);
        controls.words.connect_changed(move |_| changed());
    }
    {
        let changed = Rc::clone(&changed);
        controls.palette.connect_selected_notify(move |_| changed());
    }
    {
        let controls = Rc::clone(&controls);
        let state_for_listener = Rc::clone(state);
        state.on_display(move |_| refresh(&controls, &state_for_listener, false));
    }
    let send_content = {
        let controls = Rc::clone(&controls);
        let state = Rc::clone(state);
        let slot = send.slot.clone();
        move |store: bool| send_demo(&controls, &state, store, slot.value())
    };
    let send_now = send_content.clone();
    send.show_button.connect_clicked(move |_| send_now(false));
    send.save_button
        .connect_clicked(move |_| send_content(true));
    refresh(&controls, state, false);
    page
}

/// Computes the selected demo again, previews it, and sends it when live.
fn refresh(controls: &Rc<DemoControls>, state: &SharedState, user_change: bool) {
    let demo = controls.selected_demo();
    controls.words.set_visible(demo.uses_words());
    controls.palette.set_visible(demo.uses_palette());
    let panel = state.display().map(|display| display.panel.size).unwrap_or(
        ipixel_protocol::panel::PanelSize {
            width: 64,
            height: 16,
        },
    );
    if controls.renderer.borrow().is_none() {
        let choice = FontChoice {
            bold: true,
            ..FontChoice::default()
        };
        match TextRenderer::new(&choice) {
            Ok(renderer) => {
                controls.renderer.replace(Some(renderer));
            }
            Err(error) => {
                return state.toast(&tr_with("Font not found: {0}", &[&format!("{error:#}")]));
            }
        }
    }
    let words = split_words(&controls.words.text());
    let frames = controls.renderer.borrow().as_ref().map(|renderer| {
        demo.frames(
            &words,
            &controls.selected_palette().colors(),
            renderer,
            panel,
        )
    });
    let Some(frames) = frames.filter(|frames| !frames.is_empty()) else {
        controls.frames.replace(Vec::new());
        controls.summary.set_subtitle(tr("Nothing to show"));
        return;
    };
    let duration: f64 = frames
        .iter()
        .map(|frame| frame.duration.as_secs_f64())
        .sum();
    match media::encode_animation(&frames) {
        Ok(gif) => controls.summary.set_subtitle(&tr_with(
            "{0} s of animation, {1} KB, about {2} s to send",
            &[
                &format!("{duration:.0}"),
                &format!("{}", gif.len().div_ceil(1000)),
                &format!("{:.0}", gif.len() as f64 / UPLOAD_BYTES_PER_SECOND),
            ],
        )),
        Err(error) => controls.summary.set_subtitle(&format!("{error:#}")),
    }
    controls.preview.play(frames.clone());
    controls.frames.replace(frames);
    if user_change && controls.live.is_active() {
        send_demo(controls, state, false, 0.0);
    }
}

fn send_demo(controls: &DemoControls, state: &SharedState, store: bool, slot_number: f64) {
    let target = match upload_target(store, slot_number) {
        Ok(target) => target,
        Err(message) => return state.toast(&message),
    };
    let frames = controls.frames.borrow();
    let Some(first) = frames.first() else {
        return state.toast(tr("Nothing to show"));
    };
    match media::encode_animation(&frames) {
        // Shown now: a still frame at once, the animation once it is all there.
        Ok(gif) if target == UploadTarget::Preview => state.request(Request::ShowAnimation {
            first_frame: first.picture.as_raw().clone(),
            animation: gif,
        }),
        Ok(gif) => state.upload(UploadKind::Animation, gif, target),
        Err(error) => state.toast(&tr_with(
            "GIF encoding failed: {0}",
            &[&format!("{error:#}")],
        )),
    }
}
