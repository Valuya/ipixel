//! Text: typed, rendered on the computer, previewed as LEDs, then shown or stored.

use std::cell::RefCell;
use std::rc::Rc;

use adw::prelude::*;
use ipixel_desktop::content::{LetterColors, TextProgram, render_text, text_preview_animation};
use ipixel_desktop::media;
use ipixel_desktop::pixel_art::replace_shortcodes;
use ipixel_desktop::sine_scroller::{SineScrollerOptions, WaveColors, WavePath, sine_scroller};
use ipixel_desktop::text_render::{FontChoice, TextRenderer};
use ipixel_protocol::command::{Color, Command};
use ipixel_protocol::text::TextEffect;
use ipixel_protocol::upload::{UploadKind, UploadTarget};

use crate::i18n::{tr, tr_with};
use crate::led_view::LedView;
use crate::palette_editor::PaletteEditor;
use crate::saved_message;
use crate::session::Request;
use crate::state::{SharedState, upload_target};
use crate::widgets::{
    Debouncer, LIVE_DELAY, SendControls, color_button, color_from_rgba, combo_row, led_frame,
    page_column,
};

const DEFAULT_TEXT: &str = "Hello 😎";
const DEFAULT_FONT_FAMILY: &str = "DejaVu Sans";
const DEFAULT_COLOR: Color = Color::new(0x00, 0xC8, 0xFF);
const DEFAULT_SPEED: f64 = 80.0;
const MAXIMUM_SPEED: f64 = 100.0;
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
/// Labels in the order of [`WavePath::ALL`].
const PATH_LABELS: [&str; 4] = ["Flat", "Half turn around a drum", "Twister", "Depth wave"];

struct TextControls {
    entry: adw::EntryRow,
    color: gtk::ColorDialogButton,
    background: gtk::ColorDialogButton,
    effect: adw::ComboRow,
    path: adw::ComboRow,
    speed: adw::SpinRow,
    font: gtk::DropDown,
    bold: adw::SwitchRow,
    palette: PaletteEditor,
    use_palette: adw::SwitchRow,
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
            letter_colors: if self.use_palette.is_active() {
                LetterColors::Palette(WaveColors::Cycle(self.palette.colors()))
            } else {
                LetterColors::Plain
            },
        }
    }

    fn is_sine_wave(&self) -> bool {
        self.effect.selected() == SINE_WAVE_INDEX
    }

    fn wave_options(&self) -> SineScrollerOptions {
        SineScrollerOptions {
            colors: WaveColors::Cycle(self.palette.colors()),
            path: WavePath::ALL
                .get(usize::try_from(self.path.selected()).unwrap_or(0))
                .copied()
                .unwrap_or_default(),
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
        .text(saved_message::load().unwrap_or_else(|| DEFAULT_TEXT.to_owned()))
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
            "😎 ❤️ ⭐ 👻 are drawn as pictures; :cool:, :heart:, :star: and :ghost: turn into them",
        ))
        .build();
    appearance.add(&entry);
    appearance.add(&color_row);
    appearance.add(&background_row);
    appearance.add(&font_row);
    appearance.add(&bold);
    column.append(&appearance);

    let effect_labels = EFFECT_LABELS.map(tr);
    let effect = combo_row(tr("Effect"), &effect_labels, SINE_WAVE_INDEX);
    let path_labels = PATH_LABELS.map(tr);
    let path = combo_row(tr("Path"), &path_labels, 0);
    path.set_subtitle(tr("Where the sine wave runs: flat, or along a 3D path"));
    let speed = adw::SpinRow::with_range(1.0, MAXIMUM_SPEED, 1.0);
    speed.set_title(tr("Speed"));
    speed.set_value(DEFAULT_SPEED);
    // The display's own speed does not apply to the default sine wave.
    speed.set_sensitive(false);
    let animation = adw::PreferencesGroup::builder()
        .title(tr("Animation"))
        .build();
    animation.add(&effect);
    animation.add(&path);
    animation.add(&speed);
    column.append(&animation);
    let palette = PaletteEditor::new();
    let palette_group = adw::PreferencesGroup::builder()
        .title(tr("Colours"))
        .description(tr("Pick a palette, or change its colours to make your own"))
        .build();
    let use_palette = adw::SwitchRow::builder()
        .title(tr("Colour the letters with the palette"))
        .subtitle(tr(
            "Otherwise they all take the text colour; the sine wave always uses it",
        ))
        .active(true)
        .build();
    palette_group.add(&use_palette);
    palette_group.add(&palette.widget);
    column.append(&palette_group);

    let send = SendControls::new(tr("Show"));
    column.append(&send.container);

    let controls = Rc::new(TextControls {
        entry,
        color,
        background,
        effect,
        path,
        speed,
        font,
        bold,
        palette,
        use_palette,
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
        controls.entry.connect_changed(move |entry| {
            // Shortcodes turn into their emoji as soon as they are typed.
            let text = entry.text();
            let replaced = replace_shortcodes(&text);
            if replaced != text.as_str() {
                let removed = text.chars().count() - replaced.chars().count();
                let cursor = usize::try_from(entry.position()).unwrap_or(0);
                entry.set_text(&replaced);
                // Setting the text runs this handler again, which refreshes.
                entry.set_position(i32::try_from(cursor.saturating_sub(removed)).unwrap_or(-1));
                return;
            }
            saved_message::save(&text);
            changed();
        });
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
        let path = controls.path.clone();
        controls.effect.connect_selected_notify(move |effect| {
            // The display's own speed does not apply to the sine wave; its path only does.
            let sine_wave = effect.selected() == SINE_WAVE_INDEX;
            speed.set_sensitive(!sine_wave);
            path.set_visible(sine_wave);
            changed();
        });
    }
    {
        let changed = Rc::clone(&changed);
        controls.path.connect_selected_notify(move |_| changed());
    }
    {
        let changed = Rc::clone(&changed);
        controls.palette.connect_changed(move || changed());
    }
    {
        let changed = Rc::clone(&changed);
        controls
            .use_palette
            .connect_active_notify(move |_| changed());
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
        let refresh = Rc::clone(&refresh);
        controls.speed.connect_value_notify(move |speed| {
            refresh();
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
        controls.preview.play(text_preview_animation(
            &rendered.glyphs,
            display.panel,
            program.background,
            program.effect,
            program.speed,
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
            let first_frame = frames
                .first()
                .map(|frame| frame.picture.as_raw().clone())
                .unwrap_or_default();
            media::encode_animation(&frames).map(|gif| (first_frame, gif))
        });
        match animation {
            // Shown now: a still frame at once, the animation once it is all there.
            Some(Ok((first_frame, gif))) if target == UploadTarget::Preview => {
                state.request(Request::ShowAnimation {
                    first_frame,
                    animation: gif,
                });
            }
            Some(Ok((_, gif))) => state.upload(UploadKind::Animation, gif, target),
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
    drop_down.set_list_factory(Some(&font_sample_factory()));
    if let Some(position) = families
        .iter()
        .position(|family| family == DEFAULT_FONT_FAMILY)
    {
        drop_down.set_selected(u32::try_from(position).unwrap_or(0));
    }
    drop_down
}

/// Rows of the font list: the family name written in that family, and the plain name
/// under it (symbol fonts draw no letters). Only visible rows exist, recycled while
/// scrolling, so the list stays fast.
fn font_sample_factory() -> gtk::SignalListItemFactory {
    let factory = gtk::SignalListItemFactory::new();
    factory.connect_setup(|_, item| {
        let Some(item) = item.downcast_ref::<gtk::ListItem>() else {
            return;
        };
        let sample = gtk::Label::builder()
            .xalign(0.0)
            .ellipsize(gtk::pango::EllipsizeMode::End)
            .build();
        let name = gtk::Label::builder()
            .xalign(0.0)
            .css_classes(["caption", "dim-label"])
            .build();
        let row = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .margin_top(2)
            .margin_bottom(2)
            .build();
        row.append(&sample);
        row.append(&name);
        item.set_child(Some(&row));
    });
    factory.connect_bind(|_, item| {
        let Some(item) = item.downcast_ref::<gtk::ListItem>() else {
            return;
        };
        let Some(family) = item.item().and_downcast::<gtk::StringObject>() else {
            return;
        };
        let Some(row) = item.child().and_downcast::<gtk::Box>() else {
            return;
        };
        let family = family.string();
        if let Some(sample) = row.first_child().and_downcast::<gtk::Label>() {
            let mut description = gtk::pango::FontDescription::new();
            description.set_family(&family);
            description.set_size(FONT_SAMPLE_SIZE * gtk::pango::SCALE);
            let attributes = gtk::pango::AttrList::new();
            attributes.insert(gtk::pango::AttrFontDesc::new(&description));
            sample.set_attributes(Some(&attributes));
            sample.set_label(&family);
        }
        if let Some(name) = row.last_child().and_downcast::<gtk::Label>() {
            name.set_label(&family);
        }
    });
    factory
}

/// Points; a bit larger than the interface text, so the letters can be told apart.
const FONT_SAMPLE_SIZE: i32 = 14;
