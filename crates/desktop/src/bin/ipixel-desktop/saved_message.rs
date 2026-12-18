//! The last text typed, kept between runs of the app.

use std::path::PathBuf;

use gtk::glib;

const FILE_NAME: &str = "last-message.txt";

fn path() -> PathBuf {
    glib::user_config_dir().join("ipixel").join(FILE_NAME)
}

/// The text saved last time, if any.
pub fn load() -> Option<String> {
    std::fs::read_to_string(path()).ok()
}

/// Saves the text for the next run; a failure only costs that.
pub fn save(text: &str) {
    let path = path();
    let written = path
        .parent()
        .map_or(Ok(()), std::fs::create_dir_all)
        .and_then(|()| std::fs::write(&path, text));
    if let Err(error) = written {
        tracing::warn!(%error, path = %path.display(), "could not save the message");
    }
}
