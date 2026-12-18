//! Building blocks shared by the pages.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use adw::prelude::*;
use gtk::glib;
use ipixel_protocol::command::Color;

use crate::i18n::tr;

use crate::led_view::LedView;

const PAGE_MAXIMUM_WIDTH: i32 = 960;
const PAGE_MARGIN: i32 = 24;
const PAGE_SPACING: i32 = 18;
/// Slots go from 1 to 100 (0x65 means "show without storing").
const LAST_SLOT: f64 = 100.0;

/// A scrollable, centred column; returns the scroller (the page) and the column.
pub fn page_column() -> (gtk::ScrolledWindow, gtk::Box) {
    let column = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(PAGE_SPACING)
        .margin_top(PAGE_MARGIN)
        .margin_bottom(PAGE_MARGIN)
        .margin_start(PAGE_MARGIN)
        .margin_end(PAGE_MARGIN)
        .build();
    let clamp = adw::Clamp::builder()
        .maximum_size(PAGE_MAXIMUM_WIDTH)
        .child(&column)
        .build();
    let scroller = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .vexpand(true)
        .child(&clamp)
        .build();
    (scroller, column)
}

/// The LED preview in its dark bezel.
pub fn led_frame(view: &LedView) -> gtk::Box {
    let frame = gtk::Box::builder().css_classes(["led-frame"]).build();
    frame.append(view.widget());
    frame
}

/// "Show now" and "Save in slot" controls under a page, with the live switch.
pub struct SendControls {
    pub container: gtk::Box,
    /// When on, every change is shown on the display right away.
    pub live: gtk::Switch,
    pub show_button: gtk::Button,
    pub save_button: gtk::Button,
    pub slot: gtk::SpinButton,
}

impl SendControls {
    pub fn new(show_label: &str) -> Self {
        let show_button = gtk::Button::builder()
            .label(show_label)
            .css_classes(["suggested-action", "pill"])
            .build();
        let slot = gtk::SpinButton::with_range(1.0, LAST_SLOT, 1.0);
        slot.set_valign(gtk::Align::Center);
        slot.set_tooltip_text(Some(tr("Program slot")));
        let save_button = gtk::Button::builder()
            .label(tr("Save in slot"))
            .css_classes(["pill"])
            .build();
        let container = gtk::Box::builder()
            .spacing(12)
            .halign(gtk::Align::Center)
            .build();
        let live = gtk::Switch::builder()
            .active(true)
            .valign(gtk::Align::Center)
            .tooltip_text(tr("Show every change on the display right away"))
            .build();
        let live_label = gtk::Label::new(Some(tr("Live")));
        show_button.set_sensitive(false);
        {
            let show_button = show_button.clone();
            live.connect_active_notify(move |live| show_button.set_sensitive(!live.is_active()));
        }
        container.append(&live_label);
        container.append(&live);
        container.append(&show_button);
        container.append(&save_button);
        container.append(&slot);
        Self {
            container,
            live,
            show_button,
            save_button,
            slot,
        }
    }
}

pub fn color_button(initial: Color) -> gtk::ColorDialogButton {
    let dialog = gtk::ColorDialog::builder().with_alpha(false).build();
    let button = gtk::ColorDialogButton::new(Some(dialog));
    button.set_rgba(&rgba_from_color(initial));
    button.set_valign(gtk::Align::Center);
    button
}

pub fn color_from_rgba(rgba: &gtk::gdk::RGBA) -> Color {
    let channel = |value: f32| (value.clamp(0.0, 1.0) * 255.0).round() as u8;
    Color::new(
        channel(rgba.red()),
        channel(rgba.green()),
        channel(rgba.blue()),
    )
}

pub fn rgba_from_color(color: Color) -> gtk::gdk::RGBA {
    let channel = |value: u8| f32::from(value) / 255.0;
    gtk::gdk::RGBA::new(
        channel(color.red),
        channel(color.green),
        channel(color.blue),
        1.0,
    )
}

/// A combo row over a fixed list of labels.
pub fn combo_row(title: &str, labels: &[&str], selected: u32) -> adw::ComboRow {
    let model = gtk::StringList::new(labels);
    adw::ComboRow::builder()
        .title(title)
        .model(&model)
        .selected(selected)
        .build()
}

/// Runs an action once changes have stopped for a moment, so typing does not flood the
/// Bluetooth link.
#[derive(Clone, Default)]
pub struct Debouncer {
    pending: Rc<RefCell<Option<glib::SourceId>>>,
}

impl Debouncer {
    pub fn schedule(&self, delay: Duration, action: impl FnOnce() + 'static) {
        if let Some(previous) = self.pending.borrow_mut().take() {
            previous.remove();
        }
        let pending = Rc::clone(&self.pending);
        let source = glib::timeout_add_local_once(delay, move || {
            // Already fired: forget it without removing it.
            pending.borrow_mut().take();
            action();
        });
        self.pending.borrow_mut().replace(source);
    }
}

/// Pause after the last change before a live send.
pub const LIVE_DELAY: Duration = Duration::from_millis(600);
