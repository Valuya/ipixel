//! Wave colours: ready-made palettes shown as swatches, and an editable custom palette.

use std::cell::RefCell;
use std::rc::Rc;

use adw::prelude::*;
use image::Rgb;
use ipixel_desktop::sine_scroller::WavePalette;
use ipixel_protocol::command::Color;

use crate::i18n::tr;
use crate::widgets::{color_button, color_from_rgba};

const SWATCH_WIDTH: i32 = 72;
const SWATCH_HEIGHT: i32 = 18;
const MINIMUM_COLORS: usize = 1;
const MAXIMUM_COLORS: usize = 8;
/// Colour added by the "+" button.
const NEW_COLOR: Rgb<u8> = Rgb([255, 255, 255]);

type Listener = Box<dyn Fn()>;

struct Inner {
    colors: RefCell<Vec<Rgb<u8>>>,
    listeners: RefCell<Vec<Listener>>,
    color_row: gtk::Box,
    custom_toggle: gtk::ToggleButton,
    custom_swatch: gtk::DrawingArea,
    remove_button: gtk::Button,
    add_button: gtk::Button,
}

/// The palette picker; `colors()` is what the wave should cycle through.
#[derive(Clone)]
pub struct PaletteEditor {
    pub widget: gtk::Box,
    inner: Rc<Inner>,
}

impl PaletteEditor {
    pub fn new() -> Self {
        let swatches = gtk::FlowBox::builder()
            .selection_mode(gtk::SelectionMode::None)
            .column_spacing(6)
            .row_spacing(6)
            .max_children_per_line(7)
            .homogeneous(true)
            .build();
        let custom_swatch = swatch(Rc::new(RefCell::new(Vec::new())));
        let custom_toggle = palette_toggle(tr("Custom"), &custom_swatch);

        let color_row = gtk::Box::builder().spacing(6).build();
        let remove_button = gtk::Button::builder()
            .icon_name("list-remove-symbolic")
            .tooltip_text(tr("Remove the last colour"))
            .valign(gtk::Align::Center)
            .build();
        let add_button = gtk::Button::builder()
            .icon_name("list-add-symbolic")
            .tooltip_text(tr("Add a colour"))
            .valign(gtk::Align::Center)
            .build();
        let editor_row = gtk::Box::builder().spacing(12).build();
        editor_row.append(&color_row);
        editor_row.append(&remove_button);
        editor_row.append(&add_button);

        let widget = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(12)
            .margin_top(6)
            .margin_bottom(6)
            .build();
        widget.append(&swatches);
        widget.append(&editor_row);

        let inner = Rc::new(Inner {
            colors: RefCell::new(WavePalette::Rainbow.color_list()),
            listeners: RefCell::new(Vec::new()),
            color_row,
            custom_toggle: custom_toggle.clone(),
            custom_swatch,
            remove_button: remove_button.clone(),
            add_button: add_button.clone(),
        });
        let editor = Self { widget, inner };

        let mut first_toggle: Option<gtk::ToggleButton> = None;
        for palette in WavePalette::ALL {
            let colors = Rc::new(RefCell::new(palette.color_list()));
            let toggle = palette_toggle(tr(palette_label(palette)), &swatch(colors));
            match &first_toggle {
                Some(first) => toggle.set_group(Some(first)),
                None => first_toggle = Some(toggle.clone()),
            }
            let editor_for_toggle = editor.clone();
            toggle.connect_toggled(move |toggle| {
                if toggle.is_active() {
                    editor_for_toggle.load(palette.color_list());
                }
            });
            swatches.append(&toggle);
        }
        custom_toggle.set_group(first_toggle.as_ref());
        swatches.append(&custom_toggle);
        if let Some(first) = &first_toggle {
            first.set_active(true);
        }
        editor.rebuild_color_buttons();

        {
            let editor = editor.clone();
            remove_button.connect_clicked(move |_| {
                let removed = {
                    let mut colors = editor.inner.colors.borrow_mut();
                    colors.len() > MINIMUM_COLORS && colors.pop().is_some()
                };
                if removed {
                    editor.edited();
                    editor.rebuild_color_buttons();
                }
            });
        }
        {
            let editor = editor.clone();
            add_button.connect_clicked(move |_| {
                let added = {
                    let mut colors = editor.inner.colors.borrow_mut();
                    let room = colors.len() < MAXIMUM_COLORS;
                    if room {
                        colors.push(NEW_COLOR);
                    }
                    room
                };
                if added {
                    editor.edited();
                    editor.rebuild_color_buttons();
                }
            });
        }
        editor
    }

    pub fn colors(&self) -> Vec<Rgb<u8>> {
        self.inner.colors.borrow().clone()
    }

    pub fn connect_changed(&self, listener: impl Fn() + 'static) {
        self.inner.listeners.borrow_mut().push(Box::new(listener));
    }

    fn notify(&self) {
        for listener in self.inner.listeners.borrow().iter() {
            listener();
        }
    }

    /// A ready-made palette was picked: its colours become the editable ones.
    fn load(&self, colors: Vec<Rgb<u8>>) {
        self.inner.colors.replace(colors);
        self.rebuild_color_buttons();
        self.notify();
    }

    /// The user changed a colour: this is now the custom palette.
    fn edited(&self) {
        if !self.inner.custom_toggle.is_active() {
            // Activating the custom toggle loads nothing: it keeps the edited colours.
            self.inner.custom_toggle.set_active(true);
        }
        self.inner.custom_swatch.queue_draw();
        self.notify();
    }

    fn rebuild_color_buttons(&self) {
        while let Some(child) = self.inner.color_row.first_child() {
            self.inner.color_row.remove(&child);
        }
        let colors = self.colors();
        for (index, color) in colors.iter().enumerate() {
            let button = color_button(Color::new(color.0[0], color.0[1], color.0[2]));
            let editor = self.clone();
            button.connect_rgba_notify(move |button| {
                let picked = color_from_rgba(&button.rgba());
                if let Some(slot) = editor.inner.colors.borrow_mut().get_mut(index) {
                    *slot = Rgb([picked.red, picked.green, picked.blue]);
                }
                editor.edited();
            });
            self.inner.color_row.append(&button);
        }
        self.inner
            .remove_button
            .set_sensitive(colors.len() > MINIMUM_COLORS);
        self.inner
            .add_button
            .set_sensitive(colors.len() < MAXIMUM_COLORS);
        // The custom swatch shows whatever is being edited.
        let shown = Rc::clone(&self.inner);
        self.inner
            .custom_swatch
            .set_draw_func(move |_, context, width, height| {
                draw_gradient(context, &shown.colors.borrow(), width, height);
            });
        self.inner.custom_swatch.queue_draw();
    }
}

fn palette_label(palette: WavePalette) -> &'static str {
    match palette {
        WavePalette::Rainbow => "Rainbow",
        WavePalette::Fire => "Fire",
        WavePalette::Ocean => "Ocean",
        WavePalette::Candy => "Candy",
        WavePalette::Neon => "Neon",
        WavePalette::Forest => "Forest",
    }
}

fn palette_toggle(label: &str, swatch: &gtk::DrawingArea) -> gtk::ToggleButton {
    let content = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(4)
        .build();
    content.append(swatch);
    content.append(&gtk::Label::new(Some(label)));
    gtk::ToggleButton::builder()
        .child(&content)
        .css_classes(["flat"])
        .build()
}

fn swatch(colors: Rc<RefCell<Vec<Rgb<u8>>>>) -> gtk::DrawingArea {
    let area = gtk::DrawingArea::builder()
        .content_width(SWATCH_WIDTH)
        .content_height(SWATCH_HEIGHT)
        .css_classes(["palette-swatch"])
        .build();
    area.set_draw_func(move |_, context, width, height| {
        draw_gradient(context, &colors.borrow(), width, height);
    });
    area
}

/// The colours blended left to right, back to the first one, as the wave cycles them.
fn draw_gradient(context: &gtk::cairo::Context, colors: &[Rgb<u8>], width: i32, height: i32) {
    if colors.is_empty() {
        return;
    }
    let gradient = gtk::cairo::LinearGradient::new(0.0, 0.0, f64::from(width), 0.0);
    let stops = colors.iter().chain(colors.first());
    let last_stop = colors.len() as f64;
    for (index, color) in stops.enumerate() {
        let channel = |value: u8| f64::from(value) / 255.0;
        gradient.add_color_stop_rgb(
            index as f64 / last_stop,
            channel(color.0[0]),
            channel(color.0[1]),
            channel(color.0[2]),
        );
    }
    context.rectangle(0.0, 0.0, f64::from(width), f64::from(height));
    if context.set_source(&gradient).is_ok() {
        let _ = context.fill();
    }
}
