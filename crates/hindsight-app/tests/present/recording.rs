//! `present::recording`: the words of the recording bar and page.

use hindsight_app::present::recording::{
    RecordingPhase, announcement_started, announcement_stopped, bar_word, discard_label,
    elapsed_text, limit_text, state_sentence, stop_label,
};

#[test]
fn elapsed_time_reads_minutes_and_two_digit_seconds() {
    assert_eq!(elapsed_text(0), "0:00");
    assert_eq!(elapsed_text(9), "0:09");
    assert_eq!(elapsed_text(59), "0:59");
    assert_eq!(elapsed_text(60), "1:00");
    assert_eq!(elapsed_text(754), "12:34");
    assert_eq!(elapsed_text(1800), "30:00");
}

#[test]
fn elapsed_time_keeps_counting_minutes_past_an_hour() {
    assert_eq!(elapsed_text(3600), "60:00");
    assert_eq!(elapsed_text(3725), "62:05");
}

#[test]
fn the_limit_is_stated_once_in_plain_units() {
    assert_eq!(limit_text(1800), "up to 30 minutes");
    assert_eq!(limit_text(60), "up to 1 minute");
    assert_eq!(limit_text(90), "up to 1 min 30 s");
    assert_eq!(limit_text(45), "up to 45 s");
}

#[test]
fn the_bar_holds_one_word_and_two_controls() {
    assert_eq!(bar_word(RecordingPhase::Recording), "Recording");
    assert_eq!(bar_word(RecordingPhase::Saving), "Saving");
    assert_eq!(stop_label(), "Stop");
    assert_eq!(discard_label(), "Discard");
}

#[test]
fn the_state_sentences_say_what_is_happening() {
    assert_eq!(
        state_sentence(RecordingPhase::Recording, 1800),
        "Recording, up to 30 minutes."
    );
    assert_eq!(
        state_sentence(RecordingPhase::Saving, 1800),
        "Saving the recording."
    );
    assert_eq!(
        state_sentence(RecordingPhase::Stopped, 1800),
        "The recording has stopped and is waiting to be saved."
    );
    assert_eq!(
        state_sentence(RecordingPhase::LimitReached, 1800),
        "The recording reached its limit of 30 minutes and stopped."
    );
}

#[test]
fn only_a_running_recording_states_the_limit_ahead() {
    for phase in [RecordingPhase::Saving, RecordingPhase::Stopped] {
        assert!(!state_sentence(phase, 1800).contains("up to"));
    }
}

#[test]
fn screen_readers_hear_words_only() {
    assert_eq!(announcement_started(), "Recording started");
    assert_eq!(announcement_stopped(), "Recording stopped");
}

#[test]
fn no_sentence_leaves_a_placeholder() {
    for phase in [
        RecordingPhase::Recording,
        RecordingPhase::Saving,
        RecordingPhase::Stopped,
        RecordingPhase::LimitReached,
    ] {
        assert!(!state_sentence(phase, 1800).contains('{'));
        assert!(!bar_word(phase).contains('{'));
    }
}

#[test]
fn the_suggested_name_is_the_title_and_the_time() {
    use hindsight_app::present::recording::suggested_file_name;
    assert_eq!(
        suggested_file_name("Suite No. 1", "2026-12-19 14-05"),
        "Suite No. 1 2026-12-19 14-05.opus"
    );
    assert_eq!(
        suggested_file_name("Allegro / Finale", "2026-12-19 14-05"),
        "Allegro - Finale 2026-12-19 14-05.opus"
    );
    assert_eq!(
        suggested_file_name("", "2026-12-19 14-05"),
        "Recording 2026-12-19 14-05.opus"
    );
}
