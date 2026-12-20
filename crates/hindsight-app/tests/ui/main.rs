//! UI tests: real widgets under a private headless compositor, run on the main thread.
//! `harness = false`: a test is a `Test` that modules list in their `pub fn tests()` and that is
//! registered in `all_tests`. An optional argument filters the tests by substring of their name.
//!
//! The library is GTK-free and only the binary declares `ui`, so this binary compiles the same
//! sources again by path. Its crate root therefore re-exports `i18n` and `session` for the
//! `crate::` paths the widgets use. The binary starts the compositor and re-runs itself as a
//! child against it, because the environment of a running process cannot be changed safely.

#[path = "../../src/ui/mod.rs"]
mod ui;

#[path = "../support/mod.rs"]
mod support;

mod adaptive;
mod canvas;
mod compositor;
mod fullscreen;
mod gate;
mod import;
mod keyboard;
mod overview;
mod preferences;
mod pseudo;
mod recording;
mod recording_problems;
mod recording_safety;
mod report;
#[path = "session.rs"]
mod session_tests;
mod smoke;
mod takes;
mod walkthrough;
mod widgets;

use std::panic::{self, AssertUnwindSafe};
use std::process::ExitCode;

use gtk::prelude::*;
use gtk4 as gtk;
use libadwaita as adw;

use hindsight_app::{i18n, session};

/// A named test body; a panic fails it.
pub struct Test {
    pub name: &'static str,
    pub run: fn(),
}

impl Test {
    /// A test that runs `run` under `name`.
    pub fn new(name: &'static str, run: fn()) -> Test {
        Test { name, run }
    }
}

/// Every test of every module.
fn all_tests() -> Vec<Test> {
    let mut tests = Vec::new();
    tests.extend(adaptive::tests());
    tests.extend(canvas::tests());
    tests.extend(fullscreen::tests());
    tests.extend(import::tests());
    tests.extend(keyboard::tests());
    tests.extend(takes::tests());
    tests.extend(smoke::tests());
    tests.extend(session_tests::tests());
    tests.extend(widgets::tests());
    tests.extend(report::tests());
    tests.extend(gate::tests());
    tests.extend(overview::tests());
    tests.extend(preferences::tests());
    tests.extend(pseudo::tests());
    tests.extend(recording::tests());
    tests.extend(recording_problems::tests());
    tests.extend(recording_safety::tests());
    tests.extend(walkthrough::tests());
    tests
}

/// The one registered application of the test process, for windows under test (registering
/// emits `startup`, which windows need). It is never run and does not claim its bus name.
pub fn test_app() -> adw::Application {
    thread_local!(static APP: adw::Application = {
        let app = adw::Application::builder()
            .application_id(ui::APP_ID)
            .flags(gtk::gio::ApplicationFlags::NON_UNIQUE)
            .build();
        app.register(gtk::gio::Cancellable::NONE)
            .expect("register the test application");
        app
    });
    APP.with(Clone::clone)
}

/// Destroys every toplevel, so a test starts without windows from the one before.
fn close_windows() {
    for window in gtk::Window::list_toplevels() {
        if let Some(window) = window.downcast_ref::<gtk::Window>() {
            window.destroy();
        }
    }
    support::settle();
}

/// Set in the child process that holds the tests; the parent only provides the compositor.
const CHILD: &str = "HINDSIGHT_UI_TESTS_CHILD";

/// Starts the compositor and re-runs the binary against it, or runs the tests in the child.
fn main() -> ExitCode {
    if std::env::var_os(CHILD).is_some() {
        return run_tests();
    }
    let compositor = match compositor::Compositor::start() {
        Ok(compositor) => compositor,
        Err(err) => {
            eprintln!("cannot start the headless compositor: {err}");
            return ExitCode::FAILURE;
        }
    };
    let exe = std::env::current_exe().expect("path of the test binary");
    let mut child = std::process::Command::new(exe);
    child.args(std::env::args().skip(1)).env(CHILD, "1");
    match compositor.run(child) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(err) => {
            eprintln!("{err}");
            ExitCode::FAILURE
        }
    }
}

/// Runs the tests that match the filter and prints a result in the format of the Rust harness.
fn run_tests() -> ExitCode {
    let filter = std::env::args().skip(1).find(|a| !a.starts_with('-'));
    let tests: Vec<Test> = all_tests()
        .into_iter()
        .filter(|t| filter.as_deref().is_none_or(|f| t.name.contains(f)))
        .collect();

    i18n::init();
    if let Err(err) = adw::init() {
        eprintln!("cannot initialise GTK: {err}");
        return ExitCode::FAILURE;
    }

    println!("running {} tests", tests.len());
    let mut failed = Vec::new();
    for test in &tests {
        let outcome = panic::catch_unwind(AssertUnwindSafe(test.run));
        close_windows();
        match outcome {
            Ok(()) => println!("test {} ... ok", test.name),
            Err(_) => {
                println!("test {} ... FAILED", test.name);
                failed.push(test.name);
            }
        }
    }
    let passed = tests.len() - failed.len();
    println!(
        "\ntest result: {}. {passed} passed; {} failed",
        if failed.is_empty() { "ok" } else { "FAILED" },
        failed.len()
    );
    for name in &failed {
        println!("    {name}");
    }
    if failed.is_empty() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}
