//! Pixel drawing: every stroke goes to the display as it is drawn.

use std::cell::Cell;
use std::rc::Rc;

use adw::prelude::*;
use image::{Rgb, RgbImage};
use ipixel_protocol::command::{Color, Command, DrawingMode, PixelPosition};
use ipixel_protocol::upload::{UploadKind, UploadTarget};

use crate::i18n::tr;
use crate::led_view::LedView;
use crate::session::Request;
use crate::state::SharedState;
use crate::widgets::{color_button, color_from_rgba, led_frame, page_column};

const DEFAULT_PEN_COLOR: Color = Color::new(0xFF, 0x30, 0x60);
const CANVAS_HEIGHT: i32 = 280;

struct Canvas {
    view: LedView,
    pen: gtk::ColorDialogButton,
    eraser: gtk::ToggleButton,
    /// The display is in drawing mode.
    drawing: Cell<bool>,
    last_pixel: Cell<Option<(u32, u32)>>,
    stroke_start: Cell<(f64, f64)>,
}

impl Canvas {
    fn pen_color(&self) -> Color {
        if self.eraser.is_active() {
            Color::BLACK
        } else {
            color_from_rgba(&self.pen.rgba())
        }
    }

    fn paint(&self, state: &SharedState, x: f64, y: f64) {
        let Some((column, row)) = self.view.pixel_at(x, y) else {
            return;
        };
        if self.last_pixel.get() == Some((column, row)) {
            return;
        }
        self.last_pixel.set(Some((column, row)));
        let color = self.pen_color();
        self.view
            .update(|frame| frame.put_pixel(column, row, Rgb(color.to_bytes())));
        if !self.drawing.get() {
            // Entering without clearing keeps what the display showed under the canvas
            // out of sync; clear both instead.
            self.drawing.set(true);
            state.request(Request::Send(Command::DrawingMode(
                DrawingMode::EnterClearing,
            )));
            self.redraw_on_display(state);
            return;
        }
        let (Ok(column), Ok(row)) = (u8::try_from(column), u8::try_from(row)) else {
            return;
        };
        state.request(Request::Send(Command::DrawPixels {
            color,
            positions: vec![PixelPosition { column, row }],
        }));
    }

    /// Sends every lit pixel, grouped by colour.
    fn redraw_on_display(&self, state: &SharedState) {
        let Some(frame) = self.view.frame() else {
            return;
        };
        let mut by_color: Vec<(Color, Vec<PixelPosition>)> = Vec::new();
        for (column, row, pixel) in frame.enumerate_pixels() {
            let color = Color::new(pixel[0], pixel[1], pixel[2]);
            if color == Color::BLACK {
                continue;
            }
            let (Ok(column), Ok(row)) = (u8::try_from(column), u8::try_from(row)) else {
                continue;
            };
            let position = PixelPosition { column, row };
            match by_color.iter_mut().find(|(known, _)| *known == color) {
                Some((_, positions)) => positions.push(position),
                None => by_color.push((color, vec![position])),
            }
        }
        for (color, positions) in by_color {
            state.request(Request::Send(Command::DrawPixels { color, positions }));
        }
    }

    fn clear(&self, state: &SharedState) {
        self.view.update(|frame| {
            for pixel in frame.pixels_mut() {
                *pixel = Rgb([0, 0, 0]);
            }
        });
        if self.drawing.get() {
            state.request(Request::Send(Command::DrawingMode(
                DrawingMode::EnterClearing,
            )));
        }
    }
}

pub fn build(state: &SharedState) -> gtk::ScrolledWindow {
    let (page, column) = page_column();
    let view = LedView::new();
    view.widget().set_content_height(CANVAS_HEIGHT);
    view.widget().set_cursor_from_name(Some("crosshair"));
    column.append(&led_frame(&view));

    let pen = color_button(DEFAULT_PEN_COLOR);
    let eraser = gtk::ToggleButton::builder()
        .icon_name("edit-clear-symbolic")
        .tooltip_text(tr("Eraser"))
        .valign(gtk::Align::Center)
        .build();
    let clear_button = gtk::Button::builder()
        .label(tr("Clear all"))
        .valign(gtk::Align::Center)
        .build();
    let keep_button = gtk::Button::builder()
        .label(tr("Keep on the display"))
        .css_classes(["suggested-action", "pill"])
        .build();
    let send_button = gtk::Button::builder()
        .label(tr("Send as a picture"))
        .css_classes(["pill"])
        .build();

    let tools = adw::PreferencesGroup::builder()
        .title(tr("Tools"))
        .description(tr(
            "Draw with the mouse: every pixel goes to the display right away.",
        ))
        .build();
    let pen_row = adw::ActionRow::builder().title(tr("Colour")).build();
    pen_row.add_suffix(&eraser);
    pen_row.add_suffix(&pen);
    let clear_row = adw::ActionRow::builder().title(tr("Canvas")).build();
    clear_row.add_suffix(&clear_button);
    tools.add(&pen_row);
    tools.add(&clear_row);
    column.append(&tools);

    let actions = gtk::Box::builder()
        .spacing(12)
        .halign(gtk::Align::Center)
        .build();
    actions.append(&keep_button);
    actions.append(&send_button);
    column.append(&actions);

    let canvas = Rc::new(Canvas {
        view,
        pen,
        eraser,
        drawing: Cell::new(false),
        last_pixel: Cell::new(None),
        stroke_start: Cell::new((0.0, 0.0)),
    });

    {
        let canvas = Rc::clone(&canvas);
        state.on_display(move |display| {
            let size = display.panel.size;
            canvas
                .view
                .show(RgbImage::new(u32::from(size.width), u32::from(size.height)));
            canvas.view.widget().set_content_height(CANVAS_HEIGHT);
            canvas.drawing.set(false);
        });
    }

    let drag = gtk::GestureDrag::new();
    {
        let canvas = Rc::clone(&canvas);
        let state = Rc::clone(state);
        drag.connect_drag_begin(move |_, x, y| {
            canvas.stroke_start.set((x, y));
            canvas.last_pixel.set(None);
            canvas.paint(&state, x, y);
        });
    }
    {
        let canvas = Rc::clone(&canvas);
        let state = Rc::clone(state);
        drag.connect_drag_update(move |_, offset_x, offset_y| {
            let (start_x, start_y) = canvas.stroke_start.get();
            canvas.paint(&state, start_x + offset_x, start_y + offset_y);
        });
    }
    canvas.view.widget().add_controller(drag);

    {
        let canvas = Rc::clone(&canvas);
        let state = Rc::clone(state);
        clear_button.connect_clicked(move |_| canvas.clear(&state));
    }
    {
        let canvas = Rc::clone(&canvas);
        let state = Rc::clone(state);
        keep_button.connect_clicked(move |_| {
            if canvas.drawing.replace(false) {
                state.request(Request::Send(Command::DrawingMode(
                    DrawingMode::LeaveKeeping,
                )));
                state.toast(tr("Drawing kept on the display"));
            }
        });
    }
    {
        let canvas = Rc::clone(&canvas);
        let state = Rc::clone(state);
        send_button.connect_clicked(move |_| {
            let Some(frame) = canvas.view.frame() else {
                return;
            };
            if canvas.drawing.replace(false) {
                state.request(Request::Send(Command::DrawingMode(
                    DrawingMode::LeaveDiscarding,
                )));
            }
            state.upload(UploadKind::Image, frame.into_raw(), UploadTarget::Preview);
        });
    }
    page
}
