//! Power, brightness, orientation, stored programs, and what the display reported.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use adw::prelude::*;
use ipixel_protocol::command::{Brightness, Command, Orientation, PowerState, Slot};

use crate::i18n::{tr, tr_with};
use crate::session::Request;
use crate::state::SharedState;
use crate::widgets::{combo_row, page_column};

/// Brightness is sent once the slider rests this long.
const BRIGHTNESS_SETTLE_DELAY: Duration = Duration::from_millis(120);
const DEFAULT_BRIGHTNESS: f64 = 80.0;
/// Labels in the order of [`ORIENTATIONS`].
const ORIENTATION_LABELS: [&str; 2] = ["Normal", "Upside down (180°)"];
const ORIENTATIONS: [Orientation; 2] = [Orientation::Normal, Orientation::UpsideDown];

pub fn build(state: &SharedState) -> gtk::ScrolledWindow {
    let (page, column) = page_column();

    let power = adw::SwitchRow::builder()
        .title(tr("On"))
        .active(true)
        .build();
    let brightness = gtk::Scale::with_range(gtk::Orientation::Horizontal, 0.0, 100.0, 1.0);
    brightness.set_value(DEFAULT_BRIGHTNESS);
    brightness.set_hexpand(true);
    brightness.set_draw_value(true);
    brightness.set_value_pos(gtk::PositionType::Right);
    let brightness_row = adw::ActionRow::builder().title(tr("Brightness")).build();
    brightness_row.add_suffix(&brightness);
    let orientation_labels = ORIENTATION_LABELS.map(tr);
    let orientation = combo_row(tr("Orientation"), &orientation_labels, 0);
    let screen = adw::PreferencesGroup::builder().title(tr("Screen")).build();
    screen.add(&power);
    screen.add(&brightness_row);
    screen.add(&orientation);
    column.append(&screen);

    let playlist = adw::EntryRow::builder()
        .title(tr("Slots to cycle through (e.g. 1, 2, 3)"))
        .show_apply_button(true)
        .build();
    let delete_button = gtk::Button::builder()
        .label(tr("Clear all"))
        .css_classes(["destructive-action"])
        .valign(gtk::Align::Center)
        .build();
    let delete_row = adw::ActionRow::builder()
        .title(tr("Stored programs"))
        .subtitle(tr("Deletes every slot of the display"))
        .build();
    delete_row.add_suffix(&delete_button);
    let programs = adw::PreferencesGroup::builder()
        .title(tr("Programs"))
        .build();
    programs.add(&playlist);
    programs.add(&delete_row);
    column.append(&programs);

    let name_row = adw::ActionRow::builder().title("Display").build();
    let panel_row = adw::ActionRow::builder().title(tr("Panel")).build();
    let firmware_row = adw::ActionRow::builder().title("Firmware").build();
    for row in [&name_row, &panel_row, &firmware_row] {
        row.add_css_class("property");
    }
    let about = adw::PreferencesGroup::builder()
        .title(tr("Information"))
        .build();
    about.add(&name_row);
    about.add(&panel_row);
    about.add(&firmware_row);
    column.append(&about);

    state.on_display(move |display| {
        name_row.set_subtitle(&format!(
            "{} ({})",
            display.summary.name, display.summary.address
        ));
        panel_row.set_subtitle(&format!(
            "{}×{} pixels, type {:#04x}",
            display.panel.size.width, display.panel.size.height, display.panel.code.0
        ));
        firmware_row.set_subtitle(
            &display
                .firmware_version
                .map(|version| version.to_string())
                .unwrap_or_else(|| tr("unknown").to_owned()),
        );
    });

    {
        let state = Rc::clone(state);
        power.connect_active_notify(move |power| {
            let power_state = if power.is_active() {
                PowerState::On
            } else {
                PowerState::Off
            };
            state.request(Request::Send(Command::Power(power_state)));
        });
    }
    {
        let state = Rc::clone(state);
        let pending: Rc<RefCell<Option<gtk::glib::SourceId>>> = Rc::new(RefCell::new(None));
        brightness.connect_value_changed(move |scale| {
            if let Some(source) = pending.borrow_mut().take() {
                source.remove();
            }
            let value = scale.value().round().clamp(0.0, 100.0) as u8;
            let state = Rc::clone(&state);
            let finished = Rc::clone(&pending);
            let source = gtk::glib::timeout_add_local_once(BRIGHTNESS_SETTLE_DELAY, move || {
                finished.borrow_mut().take();
                if let Ok(brightness) = Brightness::new(value) {
                    state.request(Request::Send(Command::Brightness(brightness)));
                }
            });
            pending.borrow_mut().replace(source);
        });
    }
    {
        let state = Rc::clone(state);
        orientation.connect_selected_notify(move |row| {
            let index = usize::try_from(row.selected()).unwrap_or(0);
            if let Some(orientation) = ORIENTATIONS.get(index) {
                state.request(Request::Send(Command::Orientation(*orientation)));
            }
        });
    }
    {
        let state = Rc::clone(state);
        playlist.connect_apply(move |entry| match parse_slots(&entry.text()) {
            Ok(slots) if !slots.is_empty() => {
                state.request(Request::Send(Command::SelectPrograms(slots)));
            }
            Ok(_) => state.toast(tr("Give at least one slot")),
            Err(message) => state.toast(&message),
        });
    }
    {
        let state = Rc::clone(state);
        delete_button.connect_clicked(move |button| confirm_delete_all(button, &state));
    }
    page
}

fn parse_slots(text: &str) -> Result<Vec<Slot>, String> {
    text.split([',', ' ', ';'])
        .filter(|part| !part.trim().is_empty())
        .map(|part| {
            let number: u8 = part
                .trim()
                .parse()
                .map_err(|_| tr_with("\"{0}\" is not a slot number", &[part.trim()]))?;
            Slot::new(number).map_err(|error| error.to_string())
        })
        .collect()
}

fn confirm_delete_all(button: &gtk::Button, state: &SharedState) {
    let dialog = adw::AlertDialog::new(
        Some(tr("Delete all programs?")),
        Some(tr(
            "The texts, pictures and animations stored on the display will be lost.",
        )),
    );
    dialog.add_responses(&[("cancel", tr("Cancel")), ("delete", tr("Delete"))]);
    dialog.set_response_appearance("delete", adw::ResponseAppearance::Destructive);
    dialog.set_close_response("cancel");
    let state = Rc::clone(state);
    dialog.connect_response(Some("delete"), move |_, _| {
        state.request(Request::Send(Command::DeleteAllPrograms));
        state.toast(tr("Programs deleted"));
    });
    dialog.present(Some(button));
}
