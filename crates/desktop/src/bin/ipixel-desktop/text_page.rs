//! Text: typed, rendered on the computer, previewed as LEDs, then shown or stored.

use std::cell::RefCell;
use std::rc::Rc;

use adw::prelude::*;
use ipixel_desktop::content::{TextProgram, render_text, text_preview};
use ipixel_desktop::media;
use ipixel_desktop::sine_scroller::sine_scroller;
use ipixel_desktop::text_render::{FontChoice, TextRenderer};
use ipixel_protocol::command::{Color, Command};
use ipixel_protocol::text::TextEffect;
use ipixel_protocol::upload::UploadKind;

use crate::led_view::LedView;
use crate::state::{SharedState, upload_target};
use crate::widgets::{
    SendControls, color_button, color_from_rgba, combo_row, led_frame, page_column,
};

const DEFAULT_TEXT: &str = "Bonjour !";
const DEFAULT_FONT: &str = "DejaVu Sans Bold 12";
const DEFAULT_COLOR: Color = Color::new(0x00, 0xC8, 0xFF);
const DEFAULT_SPEED: f64 = 80.0;
const MAXIMUM_SPEED: f64 = 100.0;
const SCROLL_LEFT_INDEX: u32 = 1;
/// Labels in the order of [`TextEffect::ALL`].
const EFFECT_LABELS: [&str; 9] = [
    "Fixe",
    "Défile vers la gauche",
    "Défile vers la droite",
    "Monte",
    "Descend",
    "Clignote",
    "Respire",
    "Flocons",
    "Laser",
];

struct TextControls {
    entry: adw::EntryRow,
    color: gtk::ColorDialogButton,
    background: gtk::ColorDialogButton,
    effect: adw::ComboRow,
    speed: adw::SpinRow,
    font: gtk::FontDialogButton,
    preview: LedView,
    renderer: RefCell<Option<(String, TextRenderer)>>,
    /// Rainbow sine scroller instead of the display's own text effects.
    wave: adw::SwitchRow,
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

    fn font_choice(&self) -> FontChoice {
        let description = self
            .font
            .font_desc()
            .unwrap_or_else(|| gtk::pango::FontDescription::from_string(DEFAULT_FONT));
        FontChoice {
            family: description
                .family()
                .map(|family| family.to_string())
                .unwrap_or_else(|| FontChoice::default().family),
            bold: description.weight() >= gtk::pango::Weight::Semibold,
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
        .title("Texte")
        .text(DEFAULT_TEXT)
        .build();
    let color = color_button(DEFAULT_COLOR);
    let color_row = adw::ActionRow::builder().title("Couleur du texte").build();
    color_row.add_suffix(&color);
    let background = color_button(Color::BLACK);
    let background_row = adw::ActionRow::builder().title("Fond").build();
    background_row.add_suffix(&background);
    let font = gtk::FontDialogButton::new(Some(gtk::FontDialog::new()));
    font.set_level(gtk::FontLevel::Face);
    font.set_font_desc(&gtk::pango::FontDescription::from_string(DEFAULT_FONT));
    font.set_valign(gtk::Align::Center);
    let font_row = adw::ActionRow::builder()
        .title("Police")
        .subtitle("Le display n'a pas de police : le texte est dessiné ici")
        .build();
    font_row.add_suffix(&font);

    let appearance = adw::PreferencesGroup::builder().title("Texte").build();
    appearance.add(&entry);
    appearance.add(&color_row);
    appearance.add(&background_row);
    appearance.add(&font_row);
    column.append(&appearance);

    let effect = combo_row("Effet", &EFFECT_LABELS, SCROLL_LEFT_INDEX);
    let speed = adw::SpinRow::with_range(1.0, MAXIMUM_SPEED, 1.0);
    speed.set_title("Vitesse");
    speed.set_value(DEFAULT_SPEED);
    let animation = adw::PreferencesGroup::builder().title("Animation").build();
    animation.add(&effect);
    animation.add(&speed);
    let wave = adw::SwitchRow::builder()
        .title("Vague arc-en-ciel")
        .subtitle("Scroller sinus dessiné ici et envoyé comme animation")
        .build();
    animation.add(&wave);
    column.append(&animation);

    let send = SendControls::new("Afficher");
    column.append(&send.container);

    let controls = Rc::new(TextControls {
        entry,
        color,
        background,
        effect,
        speed,
        font,
        preview,
        renderer: RefCell::new(None),
        wave,
    });

    let refresh = {
        let controls = Rc::clone(&controls);
        let state = Rc::clone(state);
        Rc::new(move || refresh_preview(&controls, &state))
    };
    {
        let refresh = Rc::clone(&refresh);
        controls.entry.connect_changed(move |_| refresh());
    }
    {
        let refresh = Rc::clone(&refresh);
        controls.color.connect_rgba_notify(move |_| refresh());
    }
    {
        let refresh = Rc::clone(&refresh);
        controls.background.connect_rgba_notify(move |_| refresh());
    }
    {
        let refresh = Rc::clone(&refresh);
        controls.font.connect_font_desc_notify(move |_| refresh());
    }
    {
        let refresh = Rc::clone(&refresh);
        let effect = controls.effect.clone();
        let speed = controls.speed.clone();
        controls.wave.connect_active_notify(move |wave| {
            // The display's own effect and speed do not apply to the wave.
            effect.set_sensitive(!wave.is_active());
            speed.set_sensitive(!wave.is_active());
            refresh();
        });
    }
    {
        let refresh = Rc::clone(&refresh);
        state.on_display(move |_| refresh());
    }

    let send_text = {
        let controls = Rc::clone(&controls);
        let state = Rc::clone(state);
        let slot = send.slot.clone();
        move |store: bool| send_text(&controls, &state, store, slot.value())
    };
    let send_text_now = send_text.clone();
    send.show_button
        .connect_clicked(move |_| send_text_now(false));
    send.save_button.connect_clicked(move |_| send_text(true));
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
    if controls.wave.is_active() {
        if let Some(frames) = controls.with_renderer(|renderer| {
            sine_scroller(
                &program.text,
                renderer,
                display.panel.size,
                Default::default(),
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
        state.toast("Rien à afficher");
        return;
    }
    let target = match upload_target(store, slot_number) {
        Ok(target) => target,
        Err(message) => return state.toast(&message),
    };
    if controls.wave.is_active() {
        let animation = controls.with_renderer(|renderer| {
            let frames = sine_scroller(
                &program.text,
                renderer,
                display.panel.size,
                Default::default(),
            );
            media::encode_animation(&frames)
        });
        match animation {
            Some(Ok(gif)) => state.upload(UploadKind::Animation, gif, target),
            Some(Err(error)) => state.toast(&format!("Animation impossible : {error:#}")),
            None => state.toast("Police introuvable"),
        }
        return;
    }
    let rendered = controls.with_renderer(|renderer| {
        render_text(&program, renderer, display.panel, display.glyph_format)
    });
    match rendered {
        Some(Ok(rendered)) => state.upload(UploadKind::Text, rendered.blob, target),
        Some(Err(error)) => state.toast(&error.to_string()),
        None => state.toast("Police introuvable"),
    }
}
