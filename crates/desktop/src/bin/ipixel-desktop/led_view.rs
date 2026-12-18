//! A drawing area that shows an RGB frame the way the panel does: one round LED per pixel.

use std::cell::{Cell, RefCell};
use std::f64::consts::TAU;
use std::rc::Rc;

use gtk::prelude::*;
use image::RgbImage;
use ipixel_desktop::media::AnimationFrame;

/// Radius of a LED relative to its cell.
const LED_RADIUS_RATIO: f64 = 0.42;
/// Unlit LEDs stay faintly visible, like on the real panel.
const UNLIT_LEVEL: f64 = 0.13;
const BACKGROUND_LEVEL: f64 = 0.05;
/// Below this sum of channels a LED counts as off.
const UNLIT_THRESHOLD: u16 = 8;

#[derive(Clone)]
pub struct LedView {
    area: gtk::DrawingArea,
    frame: Rc<RefCell<Option<RgbImage>>>,
    /// Bumped by every new content so an older animation stops.
    generation: Rc<Cell<u64>>,
}

impl LedView {
    pub fn new() -> Self {
        let area = gtk::DrawingArea::builder()
            .hexpand(true)
            .height_request(120)
            .css_classes(["led-view"])
            .build();
        let frame: Rc<RefCell<Option<RgbImage>>> = Rc::new(RefCell::new(None));
        let drawn_frame = Rc::clone(&frame);
        area.set_draw_func(move |_, context, width, height| {
            draw(context, width, height, drawn_frame.borrow().as_ref());
        });
        Self {
            area,
            frame,
            generation: Rc::new(Cell::new(0)),
        }
    }

    pub fn widget(&self) -> &gtk::DrawingArea {
        &self.area
    }

    /// Shows a still frame (stops any animation).
    pub fn show(&self, frame: RgbImage) {
        self.generation.set(self.generation.get() + 1);
        self.display_frame(frame);
    }

    /// Loops over the frames until other content is shown.
    pub fn play(&self, frames: Vec<AnimationFrame>) {
        let generation = self.generation.get() + 1;
        self.generation.set(generation);
        let frames = Rc::new(frames);
        self.play_from(frames, 0, generation);
    }

    fn play_from(&self, frames: Rc<Vec<AnimationFrame>>, index: usize, generation: u64) {
        let Some(frame) = frames.get(index % frames.len().max(1)).cloned() else {
            return;
        };
        self.display_frame(frame.picture);
        let view = self.clone();
        gtk::glib::timeout_add_local_once(frame.duration, move || {
            if view.generation.get() == generation {
                view.play_from(frames, index + 1, generation);
            }
        });
    }

    fn display_frame(&self, frame: RgbImage) {
        let (frame_width, frame_height) = frame.dimensions();
        self.frame.replace(Some(frame));
        // Keep the panel's aspect ratio for the widget's natural height.
        let available_width = self.area.width().max(480);
        let natural_height = i32::try_from(
            u64::from(frame_height) * u64::try_from(available_width).unwrap_or(480)
                / u64::from(frame_width.max(1)),
        )
        .unwrap_or(120);
        self.area.set_content_height(natural_height.clamp(60, 360));
        self.area.queue_draw();
    }

    pub fn frame(&self) -> Option<RgbImage> {
        self.frame.borrow().clone()
    }

    pub fn update(&self, change: impl FnOnce(&mut RgbImage)) {
        if let Some(frame) = self.frame.borrow_mut().as_mut() {
            change(frame);
        }
        self.area.queue_draw();
    }

    /// Panel pixel under a point of the widget, if any.
    pub fn pixel_at(&self, x: f64, y: f64) -> Option<(u32, u32)> {
        let frame = self.frame.borrow();
        let frame = frame.as_ref()?;
        let layout = Layout::new(self.area.width(), self.area.height(), frame);
        let column = ((x - layout.left) / layout.cell).floor();
        let row = ((y - layout.top) / layout.cell).floor();
        let inside = column >= 0.0
            && row >= 0.0
            && column < f64::from(frame.width())
            && row < f64::from(frame.height());
        inside.then_some((column as u32, row as u32))
    }
}

struct Layout {
    cell: f64,
    left: f64,
    top: f64,
}

impl Layout {
    fn new(width: i32, height: i32, frame: &RgbImage) -> Self {
        let columns = f64::from(frame.width().max(1));
        let rows = f64::from(frame.height().max(1));
        let cell = (f64::from(width) / columns).min(f64::from(height) / rows);
        Self {
            cell,
            left: (f64::from(width) - cell * columns) / 2.0,
            top: (f64::from(height) - cell * rows) / 2.0,
        }
    }
}

fn draw(context: &gtk::cairo::Context, width: i32, height: i32, frame: Option<&RgbImage>) {
    context.set_source_rgb(BACKGROUND_LEVEL, BACKGROUND_LEVEL, BACKGROUND_LEVEL);
    let _ = context.paint();
    let Some(frame) = frame else {
        return;
    };
    let layout = Layout::new(width, height, frame);
    let radius = layout.cell * LED_RADIUS_RATIO;
    for (column, row, pixel) in frame.enumerate_pixels() {
        let center_x = layout.left + (f64::from(column) + 0.5) * layout.cell;
        let center_y = layout.top + (f64::from(row) + 0.5) * layout.cell;
        let brightness: u16 = pixel.0.iter().map(|channel| u16::from(*channel)).sum();
        if brightness < UNLIT_THRESHOLD {
            context.set_source_rgb(UNLIT_LEVEL, UNLIT_LEVEL, UNLIT_LEVEL);
        } else {
            let level = |channel: u8| f64::from(channel) / 255.0;
            context.set_source_rgb(level(pixel[0]), level(pixel[1]), level(pixel[2]));
        }
        context.arc(center_x, center_y, radius, 0.0, TAU);
        let _ = context.fill();
    }
}
