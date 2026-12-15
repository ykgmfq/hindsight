//! One scripted session for `tools/check-silence-and-network.sh` (quickstart scenarios 1, 9, 14):
//! open a score through the window, add a take from a file, wait for the analysis, open its
//! report. It asserts only that the session works; the script judges the system calls.

use std::time::Duration;

use crate::Test;
use crate::import::Fixture;
use crate::report;
use crate::support;
use crate::ui::take_page::Content;

pub fn tests() -> Vec<Test> {
    vec![Test::new(
        "silence::open_score_add_take_read_report",
        scripted_session,
    )]
}

fn scripted_session() {
    let fx = Fixture::new();
    let score = fx.open_with_defaults(&support::score("scale_g_major.musicxml"));
    fx.window.score_list().select(&score.id);

    fx.window
        .add_takes_paths(&[support::media("scale_g_major.m4a")]);
    let found = support::run_until(Duration::from_secs(180), || {
        fx.session
            .session
            .engine
            .takes(&score.id)
            .unwrap()
            .first()
            .is_some_and(|t| {
                fx.session
                    .session
                    .engine
                    .analyses(&t.id)
                    .unwrap()
                    .last()
                    .is_some_and(|a| a.state == hindsight_core::AnalysisState::Succeeded)
            })
    });
    assert!(found, "the analysis did not succeed");
    let take = fx
        .session
        .session
        .engine
        .takes(&score.id)
        .unwrap()
        .remove(0);
    report::finish(&fx.session.session, &take.id);

    let (page, _window) = report::open(&fx.session, &score.id, &take.id);
    assert!(
        support::wait_for(|| page.content() == Content::Report),
        "the page did not show the report"
    );
}
