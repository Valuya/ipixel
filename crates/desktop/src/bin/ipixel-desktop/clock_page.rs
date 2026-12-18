//! The display's built-in clock faces.

use std::rc::Rc;

use adw::prelude::*;
use ipixel_client::local_now;
use ipixel_protocol::command::{ClockStyle, Command, HourFormat};

use crate::i18n::tr;
use crate::session::Request;
use crate::state::SharedState;
use crate::widgets::page_column;

/// The app lists this many faces; the firmware may know more.
const LAST_CLOCK_STYLE: f64 = 8.0;

pub fn build(state: &SharedState) -> gtk::ScrolledWindow {
    let (page, column) = page_column();
    let status = adw::StatusPage::builder()
        .icon_name("preferences-system-time-symbolic")
        .title(tr("Clock"))
        .description(tr(
            "The display draws the clock itself, set to this computer's time.",
        ))
        .build();
    column.append(&status);

    let style = adw::SpinRow::with_range(0.0, LAST_CLOCK_STYLE, 1.0);
    style.set_title(tr("Face"));
    style.set_value(1.0);
    let twenty_four_hours = adw::SwitchRow::builder()
        .title(tr("24-hour format"))
        .active(true)
        .build();
    let show_date = adw::SwitchRow::builder()
        .title(tr("Show the date"))
        .active(true)
        .build();
    let group = adw::PreferencesGroup::new();
    group.add(&style);
    group.add(&twenty_four_hours);
    group.add(&show_date);
    column.append(&group);

    let show_button = gtk::Button::builder()
        .label(tr("Show the clock"))
        .css_classes(["suggested-action", "pill"])
        .halign(gtk::Align::Center)
        .build();
    column.append(&show_button);

    let send_clock = {
        let state = Rc::clone(state);
        let style = style.clone();
        let twenty_four_hours = twenty_four_hours.clone();
        let show_date = show_date.clone();
        Rc::new(move || {
            let style_number = style.value().round().clamp(1.0, LAST_CLOCK_STYLE) as u8;
            let Ok(clock_style) = ClockStyle::new(style_number) else {
                return;
            };
            let hour_format = if twenty_four_hours.is_active() {
                HourFormat::TwentyFourHours
            } else {
                HourFormat::TwelveHours
            };
            state.request(Request::Send(Command::Clock {
                style: clock_style,
                hour_format,
                show_date: show_date.is_active(),
                today: local_now(),
            }));
        })
    };
    {
        let send_clock = Rc::clone(&send_clock);
        show_button.connect_clicked(move |_| send_clock());
    }
    // Browsing faces shows them at once.
    style.connect_value_notify(move |_| send_clock());
    page
}
