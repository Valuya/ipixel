//! The main window: a connection screen, then one page per feature.

use std::rc::Rc;

use adw::prelude::*;
use ipixel_bluetooth::DisplayAddress;
use ipixel_protocol::upload::{UploadKind, UploadTarget};

use crate::i18n::{tr, tr_with};
use crate::session::{self, DisplaySummary, Event, Request};
use crate::state::{AppState, SharedState};
use crate::{
    clock_page, demo_page, drawing_page, image_page, music_page, settings_page, text_page,
};

const WINDOW_WIDTH: i32 = 980;
const WINDOW_HEIGHT: i32 = 760;
const CONNECTION_PAGE: &str = "connection";
const CONTROL_PAGE: &str = "control";

struct Shell {
    window: adw::ApplicationWindow,
    screens: gtk::Stack,
    view_switcher: adw::ViewSwitcher,
    switcher_bar: adw::ViewSwitcherBar,
    title: adw::WindowTitle,
    display_label: gtk::Label,
    disconnect_button: gtk::Button,
    progress: gtk::ProgressBar,
    preview_badge: gtk::Label,
    connection: ConnectionScreen,
}

struct ConnectionScreen {
    status: adw::StatusPage,
    scan_button: gtk::Button,
    spinner: adw::Spinner,
    list: gtk::ListBox,
}

pub fn present(application: &adw::Application) {
    let (session_handle, events) = session::start();
    let toasts = adw::ToastOverlay::new();
    let state = AppState::new(session_handle, toasts.clone());
    let shell = Rc::new(build_shell(application, &state, &toasts));
    listen(&shell, &state, events);
    shell.window.present();
    state.request(Request::Scan);
}

fn build_shell(
    application: &adw::Application,
    state: &SharedState,
    toasts: &adw::ToastOverlay,
) -> Shell {
    let views = adw::ViewStack::new();
    add_view(
        &views,
        text_page::build(state),
        "text",
        tr("Text"),
        "insert-text-symbolic",
    );
    add_view(
        &views,
        image_page::build(state),
        "image",
        tr("Image"),
        "image-x-generic-symbolic",
    );
    add_view(
        &views,
        demo_page::build(state),
        "demos",
        tr("Demos"),
        "applications-games-symbolic",
    );
    add_view(
        &views,
        clock_page::build(state),
        "clock",
        tr("Clock"),
        "preferences-system-time-symbolic",
    );
    add_view(
        &views,
        drawing_page::build(state),
        "drawing",
        tr("Drawing"),
        "applications-graphics-symbolic",
    );
    add_view(
        &views,
        music_page::build(state),
        "music",
        tr("Music"),
        "audio-x-generic-symbolic",
    );
    add_view(
        &views,
        settings_page::build(state),
        "settings",
        tr("Settings"),
        "emblem-system-symbolic",
    );

    let view_switcher = adw::ViewSwitcher::builder()
        .stack(&views)
        .policy(adw::ViewSwitcherPolicy::Wide)
        .visible(false)
        .build();
    let switcher_bar = adw::ViewSwitcherBar::builder().stack(&views).build();
    let title = adw::WindowTitle::new("iPixel", tr("Bluetooth LED display"));
    let title_box = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    title_box.append(&title);
    title_box.append(&view_switcher);

    let display_label = gtk::Label::builder()
        .css_classes(["dim-label", "display-badge"])
        .build();
    let disconnect_button = gtk::Button::builder()
        .icon_name("system-shutdown-symbolic")
        .tooltip_text(tr("Disconnect from the display"))
        .visible(false)
        .build();
    {
        let state = Rc::clone(state);
        disconnect_button.connect_clicked(move |_| state.request(Request::Disconnect));
    }
    let header = adw::HeaderBar::builder().title_widget(&title_box).build();
    header.pack_start(&display_label);
    header.pack_end(&disconnect_button);

    let progress = gtk::ProgressBar::builder()
        .css_classes(["osd"])
        .visible(false)
        .build();
    // Shown while the display holds a still preview and the full animation is on its way.
    let preview_badge = gtk::Label::builder()
        .label(tr("Preview: the full animation is being sent"))
        .css_classes(["caption", "accent"])
        .margin_top(4)
        .margin_bottom(4)
        .visible(false)
        .build();

    let connection = build_connection_screen(state);
    let screens = gtk::Stack::builder()
        .transition_type(gtk::StackTransitionType::Crossfade)
        .build();
    screens.add_named(&connection.status, Some(CONNECTION_PAGE));
    screens.add_named(&views, Some(CONTROL_PAGE));
    screens.set_visible_child_name(CONNECTION_PAGE);

    let content = gtk::Box::new(gtk::Orientation::Vertical, 0);
    content.append(&progress);
    content.append(&preview_badge);
    content.append(&screens);
    toasts.set_child(Some(&content));

    let toolbar = adw::ToolbarView::new();
    toolbar.add_top_bar(&header);
    toolbar.set_content(Some(toasts));
    toolbar.add_bottom_bar(&switcher_bar);

    let window = adw::ApplicationWindow::builder()
        .application(application)
        .title("iPixel")
        .default_width(WINDOW_WIDTH)
        .default_height(WINDOW_HEIGHT)
        .content(&toolbar)
        .build();
    let breakpoint = adw::Breakpoint::new(adw::BreakpointCondition::new_length(
        adw::BreakpointConditionLengthType::MaxWidth,
        600.0,
        adw::LengthUnit::Sp,
    ));
    breakpoint.add_setter(&switcher_bar, "reveal", Some(&true.to_value()));
    breakpoint.add_setter(&view_switcher, "visible", Some(&false.to_value()));
    window.add_breakpoint(breakpoint);

    Shell {
        window,
        screens,
        view_switcher,
        switcher_bar,
        title,
        display_label,
        disconnect_button,
        progress,
        preview_badge,
        connection,
    }
}

fn add_view(
    views: &adw::ViewStack,
    page: impl IsA<gtk::Widget>,
    name: &str,
    title: &str,
    icon: &str,
) {
    views.add_titled_with_icon(&page, Some(name), title, icon);
}

fn build_connection_screen(state: &SharedState) -> ConnectionScreen {
    let list = gtk::ListBox::builder()
        .css_classes(["boxed-list"])
        .selection_mode(gtk::SelectionMode::None)
        .visible(false)
        .build();
    let scan_button = gtk::Button::builder()
        .label(tr("Search"))
        .css_classes(["suggested-action", "pill"])
        .halign(gtk::Align::Center)
        .build();
    {
        let state = Rc::clone(state);
        scan_button.connect_clicked(move |_| state.request(Request::Scan));
    }
    let spinner = adw::Spinner::builder()
        .height_request(32)
        .visible(false)
        .build();
    let column = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(18)
        .build();
    column.append(&spinner);
    column.append(&list);
    column.append(&scan_button);
    let clamp = adw::Clamp::builder()
        .maximum_size(480)
        .child(&column)
        .build();
    let status = adw::StatusPage::builder()
        .icon_name("bluetooth-active-symbolic")
        .title(tr("No display connected"))
        .description(
            "Allume le display et ferme l'app iPixel du téléphone : \
             tant qu'elle est connectée, le display reste invisible.",
        )
        .child(&clamp)
        .vexpand(true)
        .build();
    ConnectionScreen {
        status,
        scan_button,
        spinner,
        list,
    }
}

fn show_found_displays(shell: &Shell, state: &SharedState, displays: &[DisplaySummary]) {
    let connection = &shell.connection;
    connection.list.remove_all();
    connection.list.set_visible(!displays.is_empty());
    connection.status.set_title(if displays.is_empty() {
        tr("No display found")
    } else {
        tr("Displays in range")
    });
    for display in displays {
        let row = adw::ActionRow::builder()
            .title(display.name.trim_start_matches("LED_BLE_"))
            .subtitle(display.address.as_str())
            .activatable(true)
            .build();
        row.add_prefix(&gtk::Image::from_icon_name("video-display-symbolic"));
        let connect_button = gtk::Button::builder()
            .label(tr("Connect"))
            .valign(gtk::Align::Center)
            .css_classes(["flat"])
            .build();
        row.add_suffix(&connect_button);
        let connect = {
            let state = Rc::clone(state);
            let address: DisplayAddress = display.address.clone();
            move || state.request(Request::Connect(address.clone()))
        };
        let connect_from_button = connect.clone();
        connect_button.connect_clicked(move |_| connect_from_button());
        row.connect_activated(move |_| connect());
        connection.list.append(&row);
    }
}

fn listen(shell: &Rc<Shell>, state: &SharedState, events: async_channel::Receiver<Event>) {
    let shell = Rc::clone(shell);
    let state = Rc::clone(state);
    gtk::glib::spawn_future_local(async move {
        while let Ok(event) = events.recv().await {
            handle(&shell, &state, event);
        }
    });
}

fn handle(shell: &Shell, state: &SharedState, event: Event) {
    let connection = &shell.connection;
    match event {
        Event::Scanning => {
            connection.spinner.set_visible(true);
            connection.scan_button.set_sensitive(false);
            connection.status.set_title(tr("Searching…"));
        }
        Event::Scanned(displays) => {
            connection.spinner.set_visible(false);
            connection.scan_button.set_sensitive(true);
            show_found_displays(shell, state, &displays);
            // One display in range: no reason to make the user click.
            if let [only_display] = displays.as_slice() {
                state.request(Request::Connect(only_display.address.clone()));
            }
        }
        Event::Connecting(display) => {
            connection.spinner.set_visible(true);
            connection.scan_button.set_sensitive(false);
            connection
                .status
                .set_title(&tr_with("Connecting to {0}…", &[&display.name]));
        }
        Event::Connected(display) => {
            connection.spinner.set_visible(false);
            connection.scan_button.set_sensitive(true);
            let size = display.panel.size;
            shell.display_label.set_label(&format!(
                "{} · {}×{}",
                display.summary.name.trim_start_matches("LED_BLE_"),
                size.width,
                size.height
            ));
            shell.title.set_visible(false);
            shell.view_switcher.set_visible(true);
            shell.disconnect_button.set_visible(true);
            shell.screens.set_visible_child_name(CONTROL_PAGE);
            state.set_display(Some(display));
        }
        Event::Disconnected => {
            connection.spinner.set_visible(false);
            connection.scan_button.set_sensitive(true);
            connection.status.set_title(tr("No display connected"));
            shell.display_label.set_label("");
            shell.title.set_visible(true);
            shell.view_switcher.set_visible(false);
            shell.switcher_bar.set_reveal(false);
            shell.disconnect_button.set_visible(false);
            shell.screens.set_visible_child_name(CONNECTION_PAGE);
            state.set_display(None);
        }
        Event::UploadProgress(progress) => {
            let fraction = progress.sent_chunks as f64 / progress.total_chunks.max(1) as f64;
            shell.progress.set_fraction(fraction);
            shell.progress.set_visible(fraction < 1.0);
        }
        Event::StillPreviewShown => shell.preview_badge.set_visible(true),
        Event::AnimationShown => {
            shell.progress.set_visible(false);
            shell.preview_badge.set_visible(false);
        }
        Event::UploadStopped => {
            // A newer change follows at once: its own progress replaces this one.
            shell.preview_badge.set_visible(false);
        }
        Event::Uploaded { kind, target } => {
            shell.progress.set_visible(false);
            shell.preview_badge.set_visible(false);
            // Live previews happen all the time: only stored programs deserve a toast.
            if let UploadTarget::Stored(slot) = target {
                let what = match kind {
                    UploadKind::Image => tr("Image"),
                    UploadKind::Animation => tr("Animation"),
                    UploadKind::Text => tr("Text"),
                };
                state.toast(&tr_with(
                    "{0} saved in slot {1}",
                    &[what, &slot.number().to_string()],
                ));
            }
        }
        Event::Failed(message) => {
            shell.progress.set_visible(false);
            shell.preview_badge.set_visible(false);
            connection.spinner.set_visible(false);
            connection.scan_button.set_sensitive(true);
            state.toast(&message);
        }
    }
}
