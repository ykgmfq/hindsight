//! Hindsight desktop app entry point.

mod ui;

use std::rc::Rc;

#[cfg(feature = "shared")]
use hindsight as _;

use hindsight_app::{i18n, session};
use libadwaita as adw;
use libadwaita::prelude::*;

use session::Session;

/// Starts the engine session and runs the application until its last window closes.
fn main() -> glib::ExitCode {
    i18n::init();

    let session = match Session::new() {
        Ok(session) => Rc::new(session),
        Err(err) => {
            eprintln!("hindsight-app: {err}");
            return glib::ExitCode::FAILURE;
        }
    };

    let app = adw::Application::builder()
        .application_id(ui::APP_ID)
        .build();
    let for_window = Rc::clone(&session);
    app.connect_activate(move |app| match app.active_window() {
        Some(window) => window.present(),
        None => ui::window::Window::new(app, Rc::clone(&for_window)).present(),
    });
    app.connect_shutdown(move |_| session.shutdown());

    app.run()
}
