//! Pictures and GIF animations, fitted to the panel and previewed as LEDs.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use adw::prelude::*;
use ipixel_desktop::media::{self, AnimationFrame, Fit};
use ipixel_protocol::upload::UploadKind;

use crate::i18n::{tr, tr_with};
use crate::led_view::LedView;
use crate::state::{SharedState, upload_target};
use crate::widgets::{SendControls, combo_row, led_frame, page_column};

/// Labels in the order of [`FITS`].
const FIT_LABELS: [&str; 3] = ["Show all", "Fill (crop)", "Stretch"];
const FITS: [Fit; 3] = [Fit::Contain, Fit::Cover, Fit::Stretch];
const PICTURE_SUFFIXES: [&str; 6] = ["png", "jpg", "jpeg", "gif", "webp", "bmp"];

/// Why the picture is loaded again: only the user's own changes are sent live.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ReloadCause {
    UserChange,
    NewDisplay,
}

/// The fitted content currently previewed.
enum Content {
    Picture(image::RgbImage),
    Animation(Vec<AnimationFrame>),
}

struct ImageControls {
    file_row: adw::ActionRow,
    fit: adw::ComboRow,
    preview: LedView,
    live: gtk::Switch,
    path: RefCell<Option<PathBuf>>,
    content: RefCell<Option<Content>>,
}

pub fn build(state: &SharedState) -> gtk::ScrolledWindow {
    let (page, column) = page_column();
    let preview = LedView::new();
    column.append(&led_frame(&preview));

    let choose_button = gtk::Button::builder()
        .label(tr("Choose…"))
        .valign(gtk::Align::Center)
        .build();
    let file_row = adw::ActionRow::builder()
        .title(tr("File"))
        .subtitle(tr("PNG, JPEG, WebP, BMP or animated GIF"))
        .build();
    file_row.add_suffix(&choose_button);
    let fit_labels = FIT_LABELS.map(tr);
    let fit = combo_row(tr("Fit"), &fit_labels, 0);
    let group = adw::PreferencesGroup::builder().title(tr("Image")).build();
    group.add(&file_row);
    group.add(&fit);
    column.append(&group);

    let send = SendControls::new(tr("Show"));
    column.append(&send.container);

    let controls = Rc::new(ImageControls {
        file_row,
        fit,
        preview,
        live: send.live.clone(),
        path: RefCell::new(None),
        content: RefCell::new(None),
    });

    {
        let controls = Rc::clone(&controls);
        let state = Rc::clone(state);
        choose_button.connect_clicked(move |button| choose_file(button, &controls, &state));
    }
    {
        let controls = Rc::clone(&controls);
        let state = Rc::clone(state);
        controls
            .fit
            .clone()
            .connect_selected_notify(move |_| reload(&controls, &state, ReloadCause::UserChange));
    }
    {
        let controls = Rc::clone(&controls);
        let state = Rc::clone(state);
        state
            .clone()
            .on_display(move |_| reload(&controls, &state, ReloadCause::NewDisplay));
    }
    let send_content = {
        let controls = Rc::clone(&controls);
        let state = Rc::clone(state);
        let slot = send.slot.clone();
        move |store: bool| send_content(&controls, &state, store, slot.value())
    };
    let send_now = send_content.clone();
    send.show_button.connect_clicked(move |_| send_now(false));
    send.save_button
        .connect_clicked(move |_| send_content(true));
    page
}

fn choose_file(button: &gtk::Button, controls: &Rc<ImageControls>, state: &SharedState) {
    let filter = gtk::FileFilter::new();
    filter.set_name(Some("Images"));
    for suffix in PICTURE_SUFFIXES {
        filter.add_suffix(suffix);
    }
    let filters = gtk::gio::ListStore::new::<gtk::FileFilter>();
    filters.append(&filter);
    let dialog = gtk::FileDialog::builder()
        .title(tr("Choose a picture"))
        .filters(&filters)
        .default_filter(&filter)
        .build();
    let window = button.root().and_downcast::<gtk::Window>();
    let controls = Rc::clone(controls);
    let state = Rc::clone(state);
    dialog.open(
        window.as_ref(),
        gtk::gio::Cancellable::NONE,
        move |result| {
            let Ok(file) = result else {
                return;
            };
            let Some(path) = file.path() else {
                return;
            };
            controls.file_row.set_subtitle(&display_name(&path));
            controls.path.replace(Some(path));
            reload(&controls, &state, ReloadCause::UserChange);
        },
    );
}

fn display_name(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default()
}

fn selected_fit(controls: &ImageControls) -> Fit {
    FITS.get(usize::try_from(controls.fit.selected()).unwrap_or(0))
        .copied()
        .unwrap_or_default()
}

fn is_animation(path: &Path) -> bool {
    path.extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("gif"))
}

fn reload(controls: &Rc<ImageControls>, state: &SharedState, cause: ReloadCause) {
    let (Some(display), Some(path)) = (state.display(), controls.path.borrow().clone()) else {
        return;
    };
    let fit = selected_fit(controls);
    let panel_size = display.panel.size;
    let loaded = if is_animation(&path) {
        media::animation_frames(&path, panel_size, fit).map(|frames| {
            if frames.len() == 1 {
                Content::Picture(frames[0].picture.clone())
            } else {
                Content::Animation(frames)
            }
        })
    } else {
        media::still_image(&path, panel_size, fit).map(Content::Picture)
    };
    match loaded {
        Ok(content) => {
            controls.content.replace(Some(content));
            start_preview(controls);
            if cause == ReloadCause::UserChange && controls.live.is_active() {
                send_content(controls, state, false, 0.0);
            }
        }
        Err(error) => state.toast(&tr_with(
            "Unreadable picture: {0}",
            &[&format!("{error:#}")],
        )),
    }
}

fn start_preview(controls: &Rc<ImageControls>) {
    match controls.content.borrow().as_ref() {
        Some(Content::Picture(picture)) => controls.preview.show(picture.clone()),
        Some(Content::Animation(frames)) => controls.preview.play(frames.clone()),
        None => {}
    }
}

fn send_content(controls: &ImageControls, state: &SharedState, store: bool, slot_number: f64) {
    let target = match upload_target(store, slot_number) {
        Ok(target) => target,
        Err(message) => return state.toast(&message),
    };
    match controls.content.borrow().as_ref() {
        Some(Content::Picture(picture)) => {
            state.upload(UploadKind::Image, picture.as_raw().clone(), target);
        }
        Some(Content::Animation(frames)) => match media::encode_animation(frames) {
            Ok(gif) => state.upload(UploadKind::Animation, gif, target),
            Err(error) => state.toast(&tr_with(
                "GIF encoding failed: {0}",
                &[&format!("{error:#}")],
            )),
        },
        None => state.toast(tr("Choose a picture first")),
    }
}
