//! `ipixel-desktop`: a GTK4/libadwaita app to drive an iPixel Color LED display.

mod clock_page;
mod demo_page;
mod drawing_page;
mod i18n;
mod image_page;
mod led_view;
mod music_page;
mod palette_editor;
mod saved_message;
mod session;
mod settings_page;
mod state;
mod text_page;
mod widgets;
mod window;

use adw::prelude::*;

const APPLICATION_ID: &str = "be.valuya.IPixel";

fn main() -> gtk::glib::ExitCode {
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
        .init();
    let application = adw::Application::builder()
        .application_id(APPLICATION_ID)
        .build();
    application.connect_startup(|_| load_style());
    application.connect_activate(window::present);
    application.run()
}

fn load_style() {
    let provider = gtk::CssProvider::new();
    provider.load_from_string(include_str!("style.css"));
    if let Some(display) = gtk::gdk::Display::default() {
        gtk::style_context_add_provider_for_display(
            &display,
            &provider,
            gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
    }
}
