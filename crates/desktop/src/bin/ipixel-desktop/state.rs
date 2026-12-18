//! State shared by the window and its pages.

use std::cell::RefCell;
use std::rc::Rc;

use ipixel_protocol::command::Slot;
use ipixel_protocol::upload::{UploadKind, UploadTarget};

use crate::session::{ConnectedDisplay, Request, SessionHandle};

/// Something a page wants to know when the connected display changes.
pub type DisplayListener = Box<dyn Fn(&ConnectedDisplay)>;

pub struct AppState {
    session: SessionHandle,
    display: RefCell<Option<ConnectedDisplay>>,
    toasts: adw::ToastOverlay,
    display_listeners: RefCell<Vec<DisplayListener>>,
}

pub type SharedState = Rc<AppState>;

impl AppState {
    pub fn new(session: SessionHandle, toasts: adw::ToastOverlay) -> SharedState {
        Rc::new(Self {
            session,
            display: RefCell::new(None),
            toasts,
            display_listeners: RefCell::new(Vec::new()),
        })
    }

    pub fn request(&self, request: Request) {
        self.session.request(request);
    }

    pub fn upload(&self, kind: UploadKind, data: Vec<u8>, target: UploadTarget) {
        self.request(Request::Upload { kind, data, target });
    }

    pub fn display(&self) -> Option<ConnectedDisplay> {
        self.display.borrow().clone()
    }

    pub fn set_display(&self, display: Option<ConnectedDisplay>) {
        self.display.replace(display.clone());
        if let Some(display) = display {
            for listener in self.display_listeners.borrow().iter() {
                listener(&display);
            }
        }
    }

    pub fn on_display(&self, listener: impl Fn(&ConnectedDisplay) + 'static) {
        self.display_listeners.borrow_mut().push(Box::new(listener));
    }

    pub fn toast(&self, message: &str) {
        self.toasts.add_toast(adw::Toast::new(message));
    }
}

/// Where a "send" button puts the content.
pub fn upload_target(store: bool, slot_number: f64) -> Result<UploadTarget, String> {
    if !store {
        return Ok(UploadTarget::Preview);
    }
    let number = u8::try_from(slot_number.round() as i64).map_err(|error| error.to_string())?;
    Slot::new(number)
        .map(UploadTarget::Stored)
        .map_err(|error| error.to_string())
}
