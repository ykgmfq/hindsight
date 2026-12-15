//! Translation: every user-visible string goes through `tr`, `ntr` or `ptr`.
//!
//! With `HINDSIGHT_PSEUDO_LOCALE=1` the wrappers bracket the text as `⟦…⟧`, so a string that
//! bypasses them is visible in the UI (FR-032).

use std::cell::Cell;
use std::env;
use std::path::PathBuf;

const DOMAIN: &str = "hindsight-app";

/// Binds the text domain. `setlocale` is unsafe in Rust and GTK's own init does it. The locale directory is `HINDSIGHT_LOCALEDIR`, else the system default.
pub fn init() {
    if let Some(dir) = env::var_os("HINDSIGHT_LOCALEDIR") {
        let _ = gettextrs::bindtextdomain(DOMAIN, PathBuf::from(dir));
    }
    let _ = gettextrs::bind_textdomain_codeset(DOMAIN, "UTF-8");
    let _ = gettextrs::textdomain(DOMAIN);
}

thread_local! {
    static FORCED: Cell<Option<bool>> = const { Cell::new(None) };
}

/// Overrides the environment for the calling thread: tests cannot set the variable in a running
/// process, and the UI runs on one thread. `None` goes back to the environment.
pub fn force_pseudo(on: Option<bool>) {
    FORCED.with(|f| f.set(on));
}

fn pseudo() -> bool {
    FORCED
        .with(Cell::get)
        .unwrap_or_else(|| env::var("HINDSIGHT_PSEUDO_LOCALE").is_ok_and(|v| v == "1"))
}

fn mark(text: String) -> String {
    if pseudo() {
        format!("⟦{text}⟧")
    } else {
        text
    }
}

/// Translates `msgid`.
pub fn tr(msgid: &str) -> String {
    mark(gettextrs::gettext(msgid))
}

/// Translates `singular` or `plural` by the count `n`.
pub fn ntr(singular: &str, plural: &str, n: u32) -> String {
    mark(gettextrs::ngettext(singular, plural, n))
}

/// Translates `msgid` in the disambiguating `context`.
pub fn ptr(context: &str, msgid: &str) -> String {
    mark(gettextrs::pgettext(context, msgid))
}
