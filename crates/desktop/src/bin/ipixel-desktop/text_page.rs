//! Text: typed, rendered on the computer, previewed as LEDs, then shown or stored.

use std::cell::RefCell;
use std::rc::Rc;

use adw::prelude::*;
use image::Rgb;
use ipixel_desktop::content::{TextProgram, render_text, text_preview};
use ipixel_desktop::media;
use ipixel_desktop::sine_scroller::{SineScrollerOptions, WaveColors, WavePalette, sine_scroller};
use ipixel_desktop::text_render::{FontChoice, TextRenderer};
use ipixel_protocol::command::{Color, Command};
use ipixel_protocol::text::TextEffect;
use ipixel_protocol::upload::UploadKind;

use crate::i18n::{tr, tr_with};
use crate::led_view::LedView;
use crate::state::{SharedState, upload_target};
use crate::widgets::{
    Debouncer, LIVE_DELAY, SendControls, color_button, color_from_rgba, combo_row, led_frame,
    page_column,
};

const DEFAULT_TEXT: &str = "Hello :cool:";
const DEFAULT_FONT_FAMILY: &str = "DejaVu Sans";
const DEFAULT_COLOR: Color = Color::new(0x00, 0xC8, 0xFF);
const DEFAULT_SPEED: f64 = 80.0;
const MAXIMUM_SPEED: f64 = 100.0;
const SCROLL_LEFT_INDEX: u32 = 1;
/// Labels in the order of [`TextEffect::ALL`].
const EFFECT_LABELS: [&str; 10] = [
    "Still",
    "Scroll left",
    "Scroll right",
    "Scroll up",
    "Scroll down",
    "Blink",
    "Breathe",
    "Snowflakes",
    "Laser",
    "Sine wave",
];
/// Position of "Sine wave": our sine scroller, not one of the display's effects.
const SINE_WAVE_INDEX: u32 = 9;
/// Wave colour choices: the palettes of [`WavePalette::ALL`], then these two.
const WAVE_COLOR_LABELS: [&str; 8] = [
    "Rainbow",
    "Fire",
    "Ocean",
    "Candy",
    "Neon",
    "Forest",
    "Text colour",
    "Text colour to second colour",
];
const TEXT_COLOR_INDEX: u32 = 6;
const GRADIENT_INDEX: u32 = 7;
const DEFAULT_SECOND_COLOR: Color = Color::new(0xFF, 0x30, 0xC0);

struct TextControls {
    entry: adw::EntryRow,
    color: gtk::ColorDialogButton,
    background: gtk::ColorDialogButton,
    effect: adw::ComboRow,
    speed: adw::SpinRow,
    font: gtk::DropDown,
    bold: adw::SwitchRow,
    wave_colors: adw::ComboRow,
    second_color: gtk::ColorDialogButton,
    second_color_row: adw::ActionRow,
    preview: LedView,
    renderer: RefCell<Option<(String, TextRenderer)>>,
}

impl TextControls {
    fn program(&self) -> TextProgram {
        let effect_index = usize::try_from(self.effect.selected()).unwrap_or(0);
        TextProgram {
            text: self.entry.text().to_string(),
            color: color_from_rgba(&self.color.rgba()),
            background: color_from_rgba(&self.background.rgba()),
            effect: TextEffect::ALL
                .get(effect_index)
                .copied()
                .unwrap_or(TextEffect::Fixed),
            speed: self.speed.value().round().clamp(0.0, MAXIMUM_SPEED) as u8,
        }
    }

    fn is_sine_wave(&self) -> bool {
        self.effect.selected() == SINE_WAVE_INDEX
    }

    fn wave_options(&self) -> SineScrollerOptions {
        let rgb = |color: Color| Rgb([color.red, color.green, color.blue]);
        let text_color = rgb(color_from_rgba(&self.color.rgba()));
        let selected = self.wave_colors.selected();
        let colors = match selected {
            TEXT_COLOR_INDEX => WaveColors::Cycle(vec![text_color]),
            GRADIENT_INDEX => WaveColors::Cycle(vec![
                text_color,
                rgb(color_from_rgba(&self.second_color.rgba())),
            ]),
            _ => WavePalette::ALL
                .get(usize::try_from(selected).unwrap_or(0))
                .copied()
                .unwrap_or(WavePalette::Rainbow)
                .colors(),
        };
        SineScrollerOptions {
            colors,
            ..Default::default()
        }
    }

    fn font_choice(&self) -> FontChoice {
        FontChoice {
            family: self
                .font
                .selected_item()
                .and_downcast::<gtk::StringObject>()
                .map(|family| family.string().to_string())
                .unwrap_or_else(|| FontChoice::default().family),
            bold: self.bold.is_active(),
        }
    }

    /// Reloads the font only when the choice changed.
    fn with_renderer<T>(&self, use_renderer: impl FnOnce(&TextRenderer) -> T) -> Option<T> {
        let choice = self.font_choice();
        let key = format!("{}:{}", choice.family, choice.bold);
        let mut cached = self.renderer.borrow_mut();
        let stale = cached
            .as_ref()
            .is_none_or(|(cached_key, _)| *cached_key != key);
        if stale {
            match TextRenderer::new(&choice) {
                Ok(renderer) => *cached = Some((key, renderer)),
                Err(error) => {
                    tracing::warn!(%error, "font unavailable");
                    return None;
                }
            }
        }
        cached.as_ref().map(|(_, renderer)| use_renderer(renderer))
    }
}

pub fn build(state: &SharedState) -> gtk::ScrolledWindow {
    let (page, column) = page_column();
    let preview = LedView::new();
    column.append(&led_frame(&preview));

    let entry = adw::EntryRow::builder()
        .title(tr("Text"))
        .text(DEFAULT_TEXT)
        .build();
    let color = color_button(DEFAULT_COLOR);
    let color_row = adw::ActionRow::builder().title(tr("Text colour")).build();
    color_row.add_suffix(&color);
    let background = color_button(Color::BLACK);
    let background_row = adw::ActionRow::builder().title(tr("Background")).build();
    background_row.add_suffix(&background);
    let font = font_drop_down();
    let font_row = adw::ActionRow::builder()
        .title(tr("Font"))
        .subtitle(tr("The display has no font: the text is drawn here"))
        .build();
    font_row.add_suffix(&font);
    let bold = adw::SwitchRow::builder()
        .title(tr("Bold"))
        .active(true)
        .build();

    let appearance = adw::PreferencesGroup::builder()
        .title(tr("Text"))
        .description(tr(
            "With the sine wave effect, :cool:, :heart:, :star: and :ghost: become pictures",
        ))
        .build();
    appearance.add(&entry);
    appearance.add(&color_row);
    appearance.add(&background_row);
    appearance.add(&font_row);
    appearance.add(&bold);
    column.append(&appearance);

    let effect_labels = EFFECT_LABELS.map(tr);
    let effect = combo_row(tr("Effect"), &effect_labels, SCROLL_LEFT_INDEX);
    let speed = adw::SpinRow::with_range(1.0, MAXIMUM_SPEED, 1.0);
    speed.set_title(tr("Speed"));
    speed.set_value(DEFAULT_SPEED);
    let animation = adw::PreferencesGroup::builder()
        .title(tr("Animation"))
        .build();
    animation.add(&effect);
    animation.add(&speed);
    let wave_color_labels = WAVE_COLOR_LABELS.map(tr);
    let wave_colors = combo_row(tr("Wave colours"), &wave_color_labels, 0);
    let second_color = color_button(DEFAULT_SECOND_COLOR);
    let second_color_row = adw::ActionRow::builder().title(tr("Second colour")).build();
    second_color_row.add_suffix(&second_color);
    animation.add(&wave_colors);
    animation.add(&second_color_row);
    column.append(&animation);

    let send = SendControls::new(tr("Show"));
    column.append(&send.container);

    let controls = Rc::new(TextControls {
        entry,
        color,
        background,
        effect,
        speed,
        font,
        bold,
        wave_colors,
        second_color,
        second_color_row,
        preview,
        renderer: RefCell::new(None),
    });

    let refresh = {
        let controls = Rc::clone(&controls);
        let state = Rc::clone(state);
        Rc::new(move || refresh_preview(&controls, &state))
    };
    // Every change also goes to the display once typing pauses, while "Live" is on.
    let changed = {
        let refresh = Rc::clone(&refresh);
        let controls = Rc::clone(&controls);
        let state = Rc::clone(state);
        let live = send.live.clone();
        let debouncer = Debouncer::default();
        Rc::new(move || {
            refresh();
            if live.is_active() && !controls.entry.text().trim().is_empty() {
                let controls = Rc::clone(&controls);
                let state = Rc::clone(&state);
                debouncer.schedule(LIVE_DELAY, move || {
                    send_text(&controls, &state, false, 0.0);
                });
            }
        })
    };
    {
        let changed = Rc::clone(&changed);
        controls.entry.connect_changed(move |_| changed());
    }
    {
        let changed = Rc::clone(&changed);
        controls.color.connect_rgba_notify(move |_| changed());
    }
    {
        let changed = Rc::clone(&changed);
        controls.background.connect_rgba_notify(move |_| changed());
    }
    {
        let changed = Rc::clone(&changed);
        controls.font.connect_selected_notify(move |_| changed());
    }
    {
        let changed = Rc::clone(&changed);
        controls.bold.connect_active_notify(move |_| changed());
    }
    {
        let changed = Rc::clone(&changed);
        let speed = controls.speed.clone();
        controls.effect.connect_selected_notify(move |effect| {
            // The display's own speed does not apply to the sine wave.
            speed.set_sensitive(effect.selected() != SINE_WAVE_INDEX);
            changed();
        });
    }
    {
        let changed = Rc::clone(&changed);
        controls
            .wave_colors
            .connect_selected_notify(move |_| changed());
    }
    {
        let changed = Rc::clone(&changed);
        controls
            .second_color
            .connect_rgba_notify(move |_| changed());
    }
    {
        // Wave colours only matter for the sine wave, the second colour only for a gradient.
        let controls_for_visibility = Rc::clone(&controls);
        let update_visibility = move || {
            let wave = controls_for_visibility.is_sine_wave();
            controls_for_visibility.wave_colors.set_visible(wave);
            controls_for_visibility.second_color_row.set_visible(
                wave && controls_for_visibility.wave_colors.selected() == GRADIENT_INDEX,
            );
        };
        update_visibility();
        let update_on_effect = Rc::new(update_visibility);
        let update_on_colors = Rc::clone(&update_on_effect);
        controls
            .effect
            .connect_selected_notify(move |_| update_on_effect());
        controls
            .wave_colors
            .connect_selected_notify(move |_| update_on_colors());
    }
    {
        let refresh = Rc::clone(&refresh);
        state.on_display(move |_| refresh());
    }

    let send_text_now = {
        let controls = Rc::clone(&controls);
        let state = Rc::clone(state);
        let slot = send.slot.clone();
        move |store: bool| send_text(&controls, &state, store, slot.value())
    };
    let show_now = send_text_now.clone();
    send.show_button.connect_clicked(move |_| show_now(false));
    send.save_button
        .connect_clicked(move |_| send_text_now(true));
    {
        // Speed changes apply live to the text on screen.
        let state = Rc::clone(state);
        controls.speed.connect_value_notify(move |speed| {
            let value = speed.value().round().clamp(0.0, MAXIMUM_SPEED) as u8;
            if state.display().is_some() {
                state.request(crate::session::Request::Send(Command::TextSpeed(value)));
            }
        });
    }
    page
}

fn refresh_preview(controls: &TextControls, state: &SharedState) {
    let Some(display) = state.display() else {
        return;
    };
    let program = controls.program();
    if controls.is_sine_wave() {
        if let Some(frames) = controls.with_renderer(|renderer| {
            sine_scroller(
                &program.text,
                renderer,
                display.panel.size,
                controls.wave_options(),
            )
        }) {
            controls.preview.play(frames);
        }
        return;
    }
    let rendered = controls.with_renderer(|renderer| {
        render_text(&program, renderer, display.panel, display.glyph_format)
    });
    if let Some(Ok(rendered)) = rendered {
        controls.preview.show(text_preview(
            &rendered.glyphs,
            display.panel,
            program.background,
        ));
    }
}

fn send_text(controls: &TextControls, state: &SharedState, store: bool, slot_number: f64) {
    let Some(display) = state.display() else {
        return;
    };
    let program = controls.program();
    if program.text.trim().is_empty() {
        state.toast(tr("Nothing to show"));
        return;
    }
    let target = match upload_target(store, slot_number) {
        Ok(target) => target,
        Err(message) => return state.toast(&message),
    };
    if controls.is_sine_wave() {
        let animation = controls.with_renderer(|renderer| {
            let frames = sine_scroller(
                &program.text,
                renderer,
                display.panel.size,
                controls.wave_options(),
            );
            media::encode_animation(&frames)
        });
        match animation {
            Some(Ok(gif)) => state.upload(UploadKind::Animation, gif, target),
            Some(Err(error)) => {
                state.toast(&tr_with("Animation failed: {0}", &[&format!("{error:#}")]))
            }
            None => state.toast(tr("Font not found")),
        }
        return;
    }
    let rendered = controls.with_renderer(|renderer| {
        render_text(&program, renderer, display.panel, display.glyph_format)
    });
    match rendered {
        Some(Ok(rendered)) => state.upload(UploadKind::Text, rendered.blob, target),
        Some(Err(error)) => state.toast(&error.to_string()),
        None => state.toast(tr("Font not found")),
    }
}

/// A searchable list of the installed font families: plain names, so scrolling stays
/// fast (the GTK font dialog draws a sample of every font).
fn font_drop_down() -> gtk::DropDown {
    let context = gtk::Label::new(None).pango_context();
    let mut families: Vec<String> = context
        .list_families()
        .iter()
        .map(|family| family.name().to_string())
        .collect();
    families.sort_by_key(|family| family.to_lowercase());
    families.dedup();
    let names: Vec<&str> = families.iter().map(String::as_str).collect();
    let model = gtk::StringList::new(&names);
    let expression = gtk::PropertyExpression::new(
        gtk::StringObject::static_type(),
        None::<gtk::Expression>,
        "string",
    );
    let drop_down = gtk::DropDown::new(Some(model), Some(expression));
    drop_down.set_enable_search(true);
    drop_down.set_search_match_mode(gtk::StringFilterMatchMode::Substring);
    drop_down.set_valign(gtk::Align::Center);
    if let Some(position) = families
        .iter()
        .position(|family| family == DEFAULT_FONT_FAMILY)
    {
        drop_down.set_selected(u32::try_from(position).unwrap_or(0));
    }
    drop_down
}
