//! The pseudo-locale pass: with every translated string bracketed as `⟦…⟧`, no label, tooltip,
//! title or announcement the screens, dialogs and take states can show may lack the brackets.
//!
//! The environment of the running process cannot be changed, and the harness removes
//! `HINDSIGHT_PSEUDO_LOCALE` for its child so that the other tests compare plain text. These
//! tests switch the mode on for their own thread with `i18n::force_pseudo`, which the wrappers
//! honour exactly as the variable.
//!
//! What the walk checks: every widget below a root, whether or not it is mapped (so a banner not
//! yet revealed or a view not yet shown is covered too), and for each the tooltip, label, title,
//! subtitle, description and the other text its type holds. Text outside the brackets may hold
//! no letters, except the allowlist below. Accessible names that are set by property cannot be
//! read back from GTK, so `accessible_names_are_translated` reads the sources instead.

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;
use std::time::Duration;

use gtk4 as gtk;
use hindsight_app::i18n;
use hindsight_app::present::loss::LossSummary;
use hindsight_app::present::take_status::{TakeStatus, media_error_sentence, stage_words};
use hindsight_core::{DeclaredProvenance, MediaError, Reason, ReviewStatus, Stage, TakeId};
use libadwaita as adw;
use libadwaita::prelude::*;

use crate::Test;
use crate::import::{
    Fixture, check_buttons, click, descendants, wait_for_dialog, wait_for_no_dialog,
};
use crate::report::{add_take, analysed, finish, import, open};
use crate::support::{self, TestSession};
use crate::ui::dialogs::{self, OriginDialog, PartDialog, QuitDialog, ReviewDialog};
use crate::ui::preferences;
use crate::ui::score_page::views;
use crate::ui::take_page::{self, Content};

/// The tests of this module.
pub fn tests() -> Vec<Test> {
    vec![
        Test::new(
            "pseudo::main_screens_and_import_dialogs",
            main_screens_and_import_dialogs,
        ),
        Test::new("pseudo::takes_and_take_page", takes_and_take_page),
        Test::new("pseudo::take_states_and_banners", take_states_and_banners),
        Test::new("pseudo::awaiting_rating_prompt", awaiting_rating_prompt),
        Test::new("pseudo::dialogs_and_windows", dialogs_and_windows),
        Test::new("pseudo::present_words", present_words),
        Test::new("pseudo::walk_finds_bare_text", walk_finds_bare_text),
        Test::new(
            "pseudo::accessible_names_are_translated",
            accessible_names_are_translated,
        ),
    ]
}

/// Pseudo mode for the calling thread until dropped, even when the test panics.
struct Pseudo;

impl Pseudo {
    /// Switches pseudo mode on for this thread.
    fn on() -> Pseudo {
        i18n::force_pseudo(Some(true));
        Pseudo
    }
}

impl Drop for Pseudo {
    fn drop(&mut self) {
        i18n::force_pseudo(None);
    }
}

/// What libadwaita itself puts on screen with its own translations: the back button of a
/// navigation page and the tooltip of the button that dismisses a toast.
const TOOLKIT_ICONS: [&str; 1] = ["go-previous-symbolic"];
/// See [`TOOLKIT_ICONS`].
const TOOLKIT_TEXT: [&str; 1] = ["Dismiss"];

/// The marker that opens a translated string in the pseudo-locale.
const OPEN: char = '⟦';
/// The marker that closes a translated string in the pseudo-locale.
const CLOSE: char = '⟧';

/// Text outside the brackets that is data and not UI text: whatever the test names with
/// [`Audit::data`], which is only score titles, part names, file names and engine messages the
/// contract passes on unchanged, plus note names (`C4`, `B♭3`, `F♯`) and anything without a
/// letter (numbers, signs, separators, units drawn as symbols). Roman numerals name strings
/// and positions.
fn bare_text(text: &str, data: &[String]) -> Option<String> {
    let mut depth = 0usize;
    let mut outside = String::new();
    for c in text.chars() {
        match c {
            OPEN => depth += 1,
            CLOSE if depth == 0 => return Some(format!("unbalanced {CLOSE} in {text:?}")),
            CLOSE => depth -= 1,
            _ if depth == 0 => outside.push(c),
            _ => {}
        }
    }
    if depth != 0 {
        return Some(format!("unbalanced {OPEN} in {text:?}"));
    }
    let mut sorted: Vec<&String> = data.iter().filter(|d| !d.is_empty()).collect();
    sorted.sort_by_key(|d| std::cmp::Reverse(d.len()));
    for d in sorted {
        outside = outside.replace(d.as_str(), " ");
    }
    let word = |c: char| c.is_alphanumeric() || matches!(c, '♯' | '♭' | '#');
    let bare: Vec<&str> = outside
        .split(|c: char| !word(c))
        .filter(|t| t.chars().any(char::is_alphabetic) && !note_name(t) && !numeral(t))
        .collect();
    (!bare.is_empty()).then(|| format!("{bare:?} outside the markers in {text:?}"))
}

/// Whether the token is a note name such as `C4`, `B♭3` or `F♯`.
fn note_name(token: &str) -> bool {
    let mut chars = token.chars();
    chars.next().is_some_and(|c| ('A'..='G').contains(&c))
        && chars.all(|c| c.is_ascii_digit() || matches!(c, '♯' | '♭' | '#'))
}

/// Whether the token is a Roman numeral naming a string or position.
fn numeral(token: &str) -> bool {
    token.chars().all(|c| matches!(c, 'I' | 'V' | 'X'))
}

/// Every string the walk found, judged at the end against all the data the test named.
#[derive(Default)]
struct Audit {
    data: Vec<String>,
    seen: BTreeSet<(String, String, String)>,
    unnamed: BTreeSet<String>,
}

impl Audit {
    /// Names `text` as data that may appear outside the markers.
    fn data(&mut self, text: impl Into<String>) {
        self.data.push(text.into());
    }

    /// The score titles, part names, section ids and labels, and take labels the session holds.
    fn data_of(&mut self, ts: &TestSession) {
        let session = &ts.session;
        for score in session.scores().unwrap().iter() {
            self.data(score.title.clone());
            self.data(score.part.name.clone());
            if let Ok(full) = session.score(&score.id) {
                for section in full.sections.iter().flatten() {
                    self.data(section.id.clone());
                    self.data(section.label.clone());
                }
            }
            for take in session.engine().unwrap().takes(&score.id).unwrap() {
                self.data(take.label.unwrap_or_default());
                for analysis in session.engine().unwrap().analyses(&take.id).unwrap() {
                    self.engine_reason(analysis.outcome_reason);
                    self.engine_reason(analysis.error);
                }
            }
        }
    }

    /// A reason code the app has no sentence for is shown as the engine worded it (contract).
    fn engine_reason(&mut self, reason: Option<Reason>) {
        if let Some(reason) = reason {
            self.data(reason.message);
        }
    }

    /// The findings of a report: worded by the engine from its own templates, and shown as it
    /// gives them.
    fn engine_findings(&mut self, report: &hindsight_core::AggregateReport) {
        for finding in &report.common.findings {
            self.data(finding.text.clone());
            for qualifier in &finding.qualifiers {
                self.data(qualifier.clone());
            }
        }
    }

    /// Records `text` for the final judgement when it holds a letter and is not toolkit text.
    fn check(&mut self, scope: &str, kind: &str, text: &str) {
        if text.chars().any(char::is_alphabetic) && !TOOLKIT_TEXT.contains(&text) {
            self.seen
                .insert((scope.to_string(), kind.to_string(), text.to_string()));
        }
    }

    /// [`Audit::check`] for text that may be absent.
    fn opt_check(&mut self, scope: &str, kind: &str, text: Option<impl AsRef<str>>) {
        if let Some(text) = text {
            self.check(scope, kind, text.as_ref());
        }
    }

    /// Checks the label of every item of the menu model, including sections and submenus.
    fn menu(&mut self, scope: &str, model: &gtk::gio::MenuModel) {
        for i in 0..model.n_items() {
            let label = model.item_attribute_value(i, "label", None);
            self.opt_check(
                scope,
                "menu item",
                label.as_ref().and_then(|v| v.str()).map(str::to_string),
            );
            for link in ["section", "submenu"] {
                if let Some(inner) = model.item_link(i, link) {
                    self.menu(scope, &inner);
                }
            }
        }
    }

    /// Every widget below `root` and `root` itself, except what the toolkits draw with their own
    /// words: pop-overs and drop-down lists (the menu model and the list model are read
    /// instead), search fields, window buttons, and the keys of the shortcuts window (its
    /// shortcut titles are read instead).
    fn scan(&mut self, scope: &str, root: &impl IsA<gtk::Widget>) {
        self.walk(scope, root.upcast_ref());
    }

    /// Checks the widget and then its children, unless the toolkit owns what is below it.
    fn walk(&mut self, scope: &str, w: &gtk::Widget) {
        self.widget(scope, w);
        if w.is::<gtk::ShortcutsWindow>() {
            for inner in descendants(w) {
                self.shortcut(scope, &inner);
            }
            return;
        }
        let toolkit_owned = w.is::<gtk::Popover>()
            || w.is::<gtk::DropDown>()
            || w.is::<gtk::SearchEntry>()
            || w.is::<gtk::SearchBar>()
            || w.is::<gtk::WindowControls>();
        if toolkit_owned {
            return;
        }
        let mut child = w.first_child();
        while let Some(c) = child {
            self.walk(scope, &c);
            child = c.next_sibling();
        }
    }

    /// Checks the title of a shortcut, group or section of the shortcuts window.
    fn shortcut(&mut self, scope: &str, w: &gtk::Widget) {
        if let Some(shortcut) = w.downcast_ref::<gtk::ShortcutsShortcut>() {
            self.opt_check(scope, "shortcut", shortcut.title());
        }
        if let Some(group) = w.downcast_ref::<gtk::ShortcutsGroup>() {
            self.opt_check(scope, "shortcut group", group.title());
        }
        if let Some(section) = w.downcast_ref::<gtk::ShortcutsSection>() {
            self.opt_check(scope, "shortcut section", section.title());
        }
    }

    /// Checks every text the widget's own type holds.
    fn widget(&mut self, scope: &str, w: &gtk::Widget) {
        self.opt_check(scope, "tooltip", w.tooltip_text());
        if let Some(window) = w.downcast_ref::<gtk::Window>() {
            self.opt_check(scope, "window title", window.title());
        }
        if let Some(label) = w.downcast_ref::<gtk::Label>() {
            self.check(scope, "label", &label.text());
        }
        if let Some(button) = w.downcast_ref::<gtk::Button>() {
            self.opt_check(scope, "button", button.label());
            if let Some(icon) = button.icon_name()
                && !TOOLKIT_ICONS.contains(&icon.as_str())
                && button.label().is_none()
                && w.tooltip_text().is_none()
            {
                self.unnamed.insert(format!("{scope}: {icon}"));
            }
        }
        if let Some(check) = w.downcast_ref::<gtk::CheckButton>() {
            self.opt_check(scope, "check button", check.label());
        }
        if let Some(button) = w.downcast_ref::<gtk::MenuButton>() {
            self.opt_check(scope, "menu button", button.label());
            if let Some(model) = button.menu_model() {
                self.menu(scope, &model);
            }
        }
        if let Some(banner) = w.downcast_ref::<adw::Banner>() {
            self.check(scope, "banner", &banner.title());
            self.opt_check(scope, "banner button", banner.button_label());
        }
        if let Some(status) = w.downcast_ref::<adw::StatusPage>() {
            self.check(scope, "status title", &status.title());
            self.opt_check(scope, "status description", status.description());
        }
        if let Some(group) = w.downcast_ref::<adw::PreferencesGroup>() {
            self.check(scope, "group title", &group.title());
            self.opt_check(scope, "group description", group.description());
        }
        if let Some(page) = w.downcast_ref::<adw::PreferencesPage>() {
            self.check(scope, "preferences page", &page.title());
        }
        if let Some(row) = w.downcast_ref::<adw::PreferencesRow>() {
            self.check(scope, "row title", &row.title());
        }
        if let Some(row) = w.downcast_ref::<adw::ActionRow>() {
            self.opt_check(scope, "row subtitle", row.subtitle());
        }
        if let Some(page) = w.downcast_ref::<adw::NavigationPage>() {
            self.check(scope, "page title", &page.title());
        }
        if let Some(title) = w.downcast_ref::<adw::WindowTitle>() {
            self.check(scope, "window title", &title.title());
            self.check(scope, "window subtitle", &title.subtitle());
        }
        if let Some(stack) = w.downcast_ref::<adw::ViewStack>() {
            for page in stack.pages().iter::<adw::ViewStackPage>().flatten() {
                self.opt_check(scope, "view title", page.title());
            }
        }
        if let Some(dialog) = w.downcast_ref::<adw::Dialog>() {
            self.check(scope, "dialog title", &dialog.title());
        }
        if let Some(dialog) = w.downcast_ref::<adw::AlertDialog>() {
            self.check(scope, "heading", &dialog.heading().unwrap_or_default());
            self.check(scope, "body", &dialog.body());
        }
        if let Some(bar) = w.downcast_ref::<gtk::ProgressBar>() {
            self.opt_check(scope, "progress", bar.text());
        }
        if let Some(entry) = w.downcast_ref::<gtk::Entry>() {
            self.opt_check(scope, "placeholder", entry.placeholder_text());
        }
        if let Some(drop_down) = w.downcast_ref::<gtk::DropDown>()
            && let Some(model) = drop_down.model().and_downcast::<gtk::StringList>()
        {
            for i in 0..model.n_items() {
                self.opt_check(scope, "drop-down item", model.string(i));
            }
        }
    }

    /// The open top-level windows, which holds dialogs such as Keyboard Shortcuts.
    fn scan_toplevels(&mut self, scope: &str) {
        for window in gtk::Window::list_toplevels() {
            self.scan(scope, &window);
        }
    }

    /// The strings seen without markers, and the icon buttons that have no name.
    fn failures(&self) -> Vec<String> {
        let mut failures: Vec<String> = self
            .seen
            .iter()
            .filter_map(|(scope, kind, text)| {
                bare_text(text, &self.data).map(|problem| format!("{scope} [{kind}]: {problem}"))
            })
            .collect();
        failures.extend(
            self.unnamed
                .iter()
                .map(|u| format!("{u} [icon button]: no tooltip to name it")),
        );
        failures
    }

    /// The walk reached each of `words`, so a clean result is not an empty one.
    fn assert_saw(&self, words: &[&str]) {
        for word in words {
            let wanted = i18n::tr(word);
            assert!(
                self.seen.iter().any(|(_, _, text)| text.contains(&wanted)),
                "the walk never met {wanted:?}"
            );
        }
    }

    /// Asserts that the walk saw some text and that none of it lacks the markers.
    fn assert_clean(&self) {
        let failures = self.failures();
        assert!(
            failures.is_empty(),
            "strings without the pseudo-locale markers ({} strings checked):\n{}",
            self.seen.len(),
            failures.join("\n")
        );
        assert!(!self.seen.is_empty(), "the walk found no text at all");
    }
}

/// Analyses run on a worker thread, so waits for them are long.
const ANALYSIS: Duration = Duration::from_secs(180);

/// Scans the whole window and its latest toast under `scope`, naming the session's data first.
fn scan_window(audit: &mut Audit, scope: &str, fx: &Fixture) {
    audit.data_of(&fx.session);
    audit.scan(scope, fx.window.window());
    audit.opt_check(scope, "toast", fx.window.last_toast());
}

/// Shows the view of the score page and lets it settle.
fn show_view(fx: &Fixture, view: &str) {
    fx.window.score_page().show_view(view);
    support::settle();
}

/// The empty state, the import dialogs, and the score page of every kind of score are bracketed.
fn main_screens_and_import_dialogs() {
    let _pseudo = Pseudo::on();
    let mut audit = Audit::default();
    let fx = Fixture::new();
    scan_window(&mut audit, "empty state", &fx);
    assert!(fx.window.shows_empty_state());

    // Score Origin, as the player first meets it, then the error for a file that is no score.
    let dir = support::TempDir::new("pseudo");
    let broken = dir.path().join("broken.musicxml");
    fs::write(&broken, "this is not xml").unwrap();
    audit.data("broken.musicxml");
    fx.window.open_score_path(broken);
    let dialog = wait_for_dialog(&fx.window);
    audit.scan("score origin", &dialog);
    click(&dialog, &i18n::tr("Import"));
    let error = wait_for_dialog(&fx.window);
    audit.scan("error dialog", &error);
    click(&error, &i18n::tr("Close"));
    fx.finish();

    // Choose Part.
    fx.window
        .open_score_path(support::score("ambiguous_parts.musicxml"));
    click(&wait_for_dialog(&fx.window), &i18n::tr("Import"));
    let dialog = wait_for_dialog(&fx.window);
    for button in check_buttons(&dialog.extra_child().unwrap()) {
        audit.data(button.label().unwrap_or_default());
    }
    audit.scan("choose part", &dialog);
    click(&dialog, &i18n::tr("Import"));
    fx.finish();
    scan_window(&mut audit, "part chosen", &fx);

    // An inconsistent score: banner, issue rows and the refusal tooltip.
    fx.open_with_defaults(&support::score("bad_measure.musicxml"));
    scan_window(&mut audit, "inconsistent score", &fx);

    // Already loaded (toast) and a changed file with the same title.
    fx.open_with_defaults(&support::score("scale_g_major.musicxml"));
    fx.window
        .open_score_path(support::score("scale_g_major.musicxml"));
    click(&wait_for_dialog(&fx.window), &i18n::tr("Import"));
    fx.finish();
    scan_window(&mut audit, "already loaded toast", &fx);
    fx.open_with_defaults(&support::score("scale_g_major_edited.musicxml"));
    for view in [views::SCORE, views::TAKES, views::OVERVIEW] {
        show_view(&fx, view);
        scan_window(&mut audit, &format!("changed score, {view}"), &fx);
    }

    // The repeats score has a longer playing order.
    fx.open_with_defaults(&support::score("repeats_endings.musicxml"));
    show_view(&fx, views::SCORE);
    scan_window(&mut audit, "repeats score", &fx);

    // Change Review Status.
    ActionRowExt::activate(fx.window.score_page().review_row());
    let dialog = wait_for_dialog(&fx.window);
    audit.scan("review status", &dialog);
    click(&dialog, &i18n::tr("Cancel"));
    wait_for_no_dialog(&fx.window);

    audit.assert_saw(&[
        "Open a MusicXML score to begin",
        "Main Menu",
        "Where does this score come from?",
        "Which part should be used?",
        "Change Review Status",
        "Written by hand",
    ]);
    audit.assert_clean();
}

/// A score with takes in every early state, then analysed, and the pushed take page.
fn takes_and_take_page() {
    let _pseudo = Pseudo::on();
    let mut audit = Audit::default();
    let fx = Fixture::new();
    let score = fx.open_with_defaults(&support::score("scale_g_major.musicxml"));
    show_view(&fx, views::TAKES);
    scan_window(&mut audit, "takes, none yet", &fx);

    let dir = support::TempDir::new("pseudo-takes");
    let short = dir.path().join("short.wav");
    silent_wav(&short, 0.5);
    audit.data("short.wav");
    fx.window.add_takes_paths(&[
        support::media("scale_g_major.m4a"),
        support::media("corrupt.m4a"),
        support::media("video_only.mp4"),
        short,
    ]);

    // Every poll is a chance to catch a copying, queued or running state.
    let done = support::run_until(ANALYSIS, || {
        scan_window(&mut audit, "takes while they run", &fx);
        let rows = fx.window.score_page().take_rows();
        rows.len() == 4
            && rows.iter().all(|r| {
                let text = r.text();
                [
                    i18n::tr("Analysed"),
                    i18n::tr("Not analysable"),
                    i18n::tr("Low confidence"),
                    i18n::tr("Recording not usable"),
                ]
                .iter()
                .any(|w| text.contains(w))
            })
    });
    assert!(done, "the takes did not settle");
    if let Ok(aggregate) = fx
        .session
        .session
        .engine()
        .unwrap()
        .aggregate_report(&score.id)
    {
        audit.engine_findings(&aggregate);
    }
    scan_window(&mut audit, "takes settled", &fx);
    for view in [views::SCORE, views::OVERVIEW] {
        show_view(&fx, view);
        scan_window(&mut audit, view, &fx);
    }

    // The analysed take's page, pushed on the window, with its panel open and hidden.
    show_view(&fx, views::TAKES);
    let row = fx.window.score_page().take_rows()[0].clone();
    ActionRowExt::activate(row.widget());
    assert!(support::wait_for(|| {
        fx.window
            .take_page()
            .is_some_and(|p| p.content() == Content::Report)
    }));
    let page = fx.window.take_page().unwrap();
    for open in [true, false] {
        page.split_view().set_show_sidebar(open);
        support::settle();
        let state = if open { "open" } else { "hidden" };
        scan_window(&mut audit, &format!("take page, panel {state}"), &fx);
    }
    audit.assert_saw(&[
        "Recording not usable",
        "This score is unreviewed: its notes have not been checked against the printed score, so some of the deviations below may come from mistakes in the score and not from the performance.",
        "Analysed",
        "Your concert pitch. The marks are measured against it.",
        "About this analysis",
        "Select a note to see how it was played",
        "Takes included",
        "By pitch",
    ]);
    audit.assert_clean();
}

/// The take page in each state and with each banner is bracketed.
fn take_states_and_banners() {
    let _pseudo = Pseudo::on();
    let mut audit = Audit::default();

    // Analysed from an unreviewed score: the notice, the facts, details, announcements, then a
    // second analysis for the earlier-report banner and the comparison.
    let s = analysed("scale_g_major.musicxml", "scale_g_major.m4a");
    audit.data_of(&s.ts);
    audit.scan("analysed take", s.page.page());
    let note = s.report().notes[0].note_id.clone();
    s.page.select_note(&note);
    support::settle();
    audit.scan("note details", s.page.page());
    for line in s.page.announcements() {
        audit.check("announcement", "announcement", &line);
    }
    s.page
        .page()
        .activate_action("take.analyse-again", None)
        .unwrap();
    assert!(support::wait_for(|| s.page.content() == Content::State));
    audit.scan("analysing again", s.page.page());
    assert!(support::run_until(ANALYSIS, || {
        scan_page(&mut audit, &s);
        s.ts.session.report_records(&s.take).len() == 2 && s.page.content() == Content::Report
    }));
    let records = s.ts.session.report_records(&s.take);
    s.page.show_earlier_report(&records[0].report_id);
    support::settle();
    audit.scan("earlier report", s.page.page());
    let about = crate::ui::glance_panel::about_dialog(&s.page.about_data(), |_| {});
    audit.scan(
        "about this analysis",
        &about.child().expect("the dialog content"),
    );
    s.page.show_latest_report();

    // The recording changed: the failure banner over the kept report.
    let stored = find_stored(s.ts.work_dir(), &s.take);
    let mut bytes = fs::read(&stored).unwrap();
    bytes.truncate(bytes.len() / 2);
    // The stored copy is read-only, so replace it rather than write in place.
    fs::remove_file(&stored).unwrap();
    fs::write(&stored, bytes).unwrap();
    s.page
        .page()
        .activate_action("take.analyse-again", None)
        .unwrap();
    finish(&s.ts.session, &s.take);
    assert!(support::wait_for(|| s.page.failure_banner().is_revealed()));
    audit.scan("failure banner", s.page.page());

    // A score the recording does not match: low confidence, with its banner.
    let low = analysed("other_piece.musicxml", "scale_g_major.m4a");
    audit.data_of(&low.ts);
    for analysis in low
        .ts
        .session
        .engine()
        .unwrap()
        .analyses(&low.take)
        .unwrap()
    {
        for reason in [analysis.outcome_reason, analysis.error]
            .into_iter()
            .flatten()
        {
            audit.data(reason.message);
        }
    }
    if let Some(reason) = low.report().outcome_reason {
        audit.data(reason.message);
    }
    audit.scan("low confidence", low.page.page());

    // A recording too short to analyse.
    let dir = support::TempDir::new("pseudo-short");
    let wav = dir.path().join("short.wav");
    silent_wav(&wav, 0.5);
    let ts = TestSession::new();
    let score = import(&ts.session, "scale_g_major.musicxml");
    let take = add_take(&ts.session, &score, wav);
    finish(&ts.session, &take);
    audit.data_of(&ts);
    audit.data("short.wav");
    if let Ok(Some(report)) = ts.session.take_report(&take)
        && let Some(reason) = report.outcome_reason
    {
        audit.data(reason.message);
    }
    let (page, _window) = open(&ts, &score, &take);
    support::wait_for(|| page.content() == Content::Report);
    audit.scan("not analysable", page.page());

    // A take whose recording was refused has only its state.
    let ts = TestSession::new();
    let score = import(&ts.session, "scale_g_major.musicxml");
    let take = ts
        .session
        .add_takes(&score, &[support::media("corrupt.m4a")])
        .expect("take added")
        .remove(0)
        .id;
    support::run_until(Duration::from_secs(30), || {
        ts.session.media_failure(&take).is_some()
    });
    audit.data_of(&ts);
    audit.data("corrupt.m4a");
    let (page, _window) = open(&ts, &score, &take);
    page.refresh();
    support::settle();
    audit.scan("recording not usable", page.page());

    audit.assert_saw(&[
        "This is an earlier report of this take.",
        "This score is unreviewed: its notes have not been checked against the printed score, so some of the deviations below may come from mistakes in the score and not from the performance.",
        "Show Latest Report",
        "Low confidence",
        "Not analysable",
        "Recording not usable",
        "This score is unreviewed: its notes have not been checked against the printed score, so some of the deviations below may come from mistakes in the score and not from the performance.",
        "Previous reports",
    ]);
    audit.assert_clean();
}

/// Scans the take page of the setup while its analysis runs.
fn scan_page(audit: &mut Audit, s: &crate::report::Setup) {
    audit.scan("take page while it runs", s.page.page());
}

/// The rating prompt, and the page once the take is rated, are bracketed.
fn awaiting_rating_prompt() {
    let _pseudo = Pseudo::on();
    let mut audit = Audit::default();
    let ts = TestSession::new();
    ts.session.set_ear_training(true).unwrap();
    let score = import(&ts.session, "scale_g_major.musicxml");
    let take = add_take(&ts.session, &score, support::media("scale_g_major.m4a"));
    finish(&ts.session, &take);
    audit.data_of(&ts);
    let (page, _window) = open(&ts, &score, &take);
    support::settle();
    page.refresh();
    assert_eq!(page.content(), Content::Prompt);
    audit.scan("rating prompt", page.page());

    // Rated, the report comes with the rating beside it.
    let button = take_page::names::RATE_AVERAGE;
    crate::report::find_named(page.page().upcast_ref(), button)
        .and_downcast::<gtk::Button>()
        .expect("the rate button")
        .emit_clicked();
    assert!(support::wait_for(|| page.content() == Content::Report));
    audit.scan("rated take", page.page());
    audit.assert_saw(&[
        "Analysis finished — rate this take to see the report",
        "Poor",
        "Average",
    ]);
    audit.assert_clean();
}

/// Every dialog and secondary window is bracketed.
fn dialogs_and_windows() {
    let _pseudo = Pseudo::on();
    let mut audit = Audit::default();
    let tr = i18n::tr;

    // Each dialog, built as the flows build it, with and without the optional controls, and shown
    // so that its response buttons exist.
    let fx = Fixture::new();
    let show = |audit: &mut Audit, scope: &str, dialog: &adw::AlertDialog| {
        dialog.present(Some(fx.window.window()));
        support::settle();
        audit.scan(scope, dialog);
        dialog.force_close();
        support::settle();
    };
    let file = Path::new("etude.musicxml");
    audit.data("etude.musicxml");
    for sidecar in [false, true] {
        let origin = OriginDialog::new(
            file,
            DeclaredProvenance::HandAuthored,
            ReviewStatus::Unreviewed,
            sidecar,
        );
        show(&mut audit, "origin dialog", &origin.dialog);
    }
    let parts = [("P1", "Violoncello"), ("P2", "Viola")].map(|(id, name)| {
        audit.data(name);
        crate::session::PartChoice {
            id: id.into(),
            name: name.into(),
        }
    });
    show(&mut audit, "part dialog", &PartDialog::new(&parts).dialog);
    for status in [
        ReviewStatus::Unreviewed,
        ReviewStatus::Checked,
        ReviewStatus::Corrected,
    ] {
        show(
            &mut audit,
            "review dialog",
            &ReviewDialog::new(status).dialog,
        );
    }
    for (takes, ratings, reports, running) in
        [(1, 0, 0, 0), (2, 1, 0, 0), (3, 2, 1, 1), (4, 0, 2, 3)]
    {
        let loss = LossSummary {
            takes,
            ratings,
            reports,
            running_or_queued: running,
            recording: false,
        };
        show(&mut audit, "quit dialog", &QuitDialog::new(&loss).dialog);
    }

    // The windows the main window opens.
    dialogs::show_error(
        fx.window.window(),
        &tr("The score could not be opened"),
        &tr("Open a score first."),
    );
    let error = wait_for_dialog(&fx.window);
    audit.scan("error dialog", &error);
    click(&error, &tr("Close"));
    wait_for_no_dialog(&fx.window);

    let window = fx.window.window();
    gtk::prelude::WidgetExt::activate_action(window, "win.shortcuts", None).unwrap();
    support::settle();
    audit.scan_toplevels("keyboard shortcuts");
    close_shortcuts();

    gtk::prelude::WidgetExt::activate_action(window, "win.about", None).unwrap();
    support::settle();
    let about = window
        .visible_dialog()
        .and_downcast::<adw::AboutDialog>()
        .expect("about");
    audit.check("about", "application name", &about.application_name());
    audit.opt_check("about", "comments", Some(about.comments()));
    audit.check("about", "developer", &about.developer_name());
    about.close();
    support::settle();

    let prefs = preferences::present(window, &fx.session.session);
    support::settle();
    audit.check("preferences", "dialog title", &prefs.title());
    audit.scan("preferences", &prefs.visible_page().expect("the page"));
    prefs.close();
    support::settle();

    // A quit with takes at stake, through the window.
    let score = fx.open_with_defaults(&support::score("scale_g_major.musicxml"));
    fx.session
        .session
        .add_takes(&score.id, &[support::media("scale_g_major.m4a")])
        .unwrap();
    window.close();
    let quit = wait_for_dialog(&fx.window);
    audit.data_of(&fx.session);
    audit.scan("quit dialog in the window", &quit);
    click(&quit, &tr("Cancel"));
    wait_for_no_dialog(&fx.window);
    audit.scan("window under the quit dialog", window);

    audit.assert_saw(&[
        "Quit?",
        "Previous note",
        "Preferences",
        "Hindsight",
        "Which part should be used?",
        "Change Review Status",
        "Add OMR sidecar…",
        "The score could not be opened",
    ]);
    audit.assert_clean();
}

/// Destroys every open Keyboard Shortcuts window.
fn close_shortcuts() {
    for window in gtk::Window::list_toplevels() {
        if let Some(window) = window.downcast_ref::<gtk::ShortcutsWindow>() {
            window.destroy();
        }
    }
    support::settle();
}

/// The pure words: every take state, stage, media sentence and loss sentence.
fn present_words() {
    let _pseudo = Pseudo::on();
    let mut audit = Audit::default();
    let reason = || Reason {
        code: String::new(),
        message: String::new(),
    };
    let mut statuses = vec![
        TakeStatus::CopyingMedia,
        TakeStatus::WaitingForMedia,
        TakeStatus::MediaRejected {
            error: MediaError::Interrupted,
            sentence: media_error_sentence(MediaError::Interrupted),
        },
        TakeStatus::ReadyToAnalyse,
        TakeStatus::Queued,
        TakeStatus::AnalysisFailed {
            reason: reason(),
            earlier_report: None,
        },
        TakeStatus::AwaitingRating,
        TakeStatus::Analysed,
        TakeStatus::LowConfidence { reason: reason() },
        TakeStatus::NotAnalysable { reason: reason() },
    ];
    for stage in [
        Stage::Queued,
        Stage::Decoding,
        Stage::Pitch,
        Stage::Onsets,
        Stage::Aligning,
        Stage::Reporting,
        Stage::Done,
    ] {
        audit.check("stage", "stage", &stage_words(stage));
        statuses.push(TakeStatus::Analysing {
            stage,
            fraction: 0.5,
        });
    }
    for status in &statuses {
        audit.check("take status", "words", &status.words());
    }
    for error in [
        MediaError::Interrupted,
        MediaError::SourceChanged,
        MediaError::UndecodableMedia,
        MediaError::NoAudioTrack,
        MediaError::TooLarge,
        MediaError::TooLong,
    ] {
        audit.check("media error", "sentence", &media_error_sentence(error));
    }
    audit.assert_clean();
}

/// The walk itself: bare text, text with data, markers that do not pair, an icon-only button.
fn walk_finds_bare_text() {
    let _pseudo = Pseudo::on();
    let data = vec!["Etude No. 3".to_string()];
    assert!(bare_text(&i18n::tr("Quit"), &data).is_none());
    assert!(bare_text("Quit", &data).is_some());
    assert!(bare_text("⟦Quit⟧ now", &data).is_some());
    assert!(bare_text("⟦Quit", &data).is_some());
    assert!(bare_text("Quit⟧", &data).is_some());
    assert!(bare_text("Etude No. 3", &data).is_none());
    assert!(bare_text("Etude No. 4", &data).is_some());
    assert!(bare_text("⟦n = ⟦5⟧⟧ · +12.3 · B♭3", &data).is_none());

    let mut audit = Audit::default();
    let button = gtk::Button::builder().icon_name("go-next-symbolic").build();
    audit.widget("probe", button.upcast_ref());
    let label = gtk::Label::new(Some("bare"));
    audit.widget("probe", label.upcast_ref());
    let named = gtk::Button::builder()
        .icon_name("go-next-symbolic")
        .tooltip_text(i18n::tr("Next"))
        .build();
    audit.widget("probe", named.upcast_ref());
    assert_eq!(audit.failures().len(), 2, "{:?}", audit.failures());
}

/// Accessible labels and descriptions are set with `update_property`, which GTK does not let
/// anyone read back. So every such call in the widgets must take a translated string, or one of
/// the two sentences made of strings the walk above has already checked.
fn accessible_names_are_translated() {
    // The cell's words and the details line are made by `present::symbols`, and the recording
    // bar's word and sentence by `present::recording`, from translated strings.
    const DERIVED: [&str; 7] = [
        "&summary_words(",
        "&lines.join(",
        "cell.spoken()",
        "&cell.words",
        "&line)",
        "&bar_word(",
        "&state_sentence(",
    ];
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/ui");
    let mut found = 0;
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        let source = fs::read_to_string(&path).unwrap();
        for (at, _) in source.match_indices("accessible::Property::") {
            let rest = &source[at + "accessible::Property::".len()..];
            let Some(open) = rest.find('(') else { continue };
            let argument = rest[open + 1..].trim_start();
            found += 1;
            let translated = ["&tr(", "&ntr(", "&ptr("]
                .iter()
                .chain(DERIVED.iter())
                .any(|p| argument.starts_with(p));
            assert!(
                translated,
                "{}: accessible property not set from a translated string: {}",
                path.display(),
                &rest[..open + 40.min(rest.len() - open)]
            );
        }
    }
    assert!(
        found >= 6,
        "the scan found only {found} accessible properties"
    );
}

/// The engine's stored copy of the take's recording, found below `dir`.
fn find_stored(dir: &Path, take: &TakeId) -> std::path::PathBuf {
    fn walk(dir: &Path, take: &TakeId) -> Option<std::path::PathBuf> {
        for entry in fs::read_dir(dir).ok()? {
            let path = entry.ok()?.path();
            if path.is_dir() {
                if let Some(found) = walk(&path, take) {
                    return Some(found);
                }
            } else if path
                .file_name()
                .is_some_and(|n| n.to_string_lossy().contains(take.as_str()))
            {
                return Some(path);
            }
        }
        None
    }
    walk(dir, take).expect("the engine's stored copy")
}

/// Writes a mono 16-bit WAV file of silence that lasts `seconds`.
fn silent_wav(path: &Path, seconds: f64) {
    let rate = 44_100u32;
    let samples = (f64::from(rate) * seconds) as u32;
    let data_len = samples * 2;
    let mut bytes = Vec::new();
    bytes.extend(b"RIFF");
    bytes.extend((36 + data_len).to_le_bytes());
    bytes.extend(b"WAVEfmt ");
    bytes.extend(16u32.to_le_bytes());
    bytes.extend(1u16.to_le_bytes());
    bytes.extend(1u16.to_le_bytes());
    bytes.extend(rate.to_le_bytes());
    bytes.extend((rate * 2).to_le_bytes());
    bytes.extend(2u16.to_le_bytes());
    bytes.extend(16u16.to_le_bytes());
    bytes.extend(b"data");
    bytes.extend(data_len.to_le_bytes());
    bytes.extend(std::iter::repeat_n(0u8, data_len as usize));
    fs::write(path, bytes).unwrap();
}
