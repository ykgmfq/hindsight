//! The widgets. Declared by the binary only, so the library stays free of GTK. The UI tests
//! include this module by path, and accessors that only they call are not dead code.
#![allow(dead_code)]

pub mod dialogs;
pub mod fullscreen_score;
pub mod glance_panel;
pub mod overview;
pub mod preferences;
pub mod recording_bar;
pub mod scale_gauge;
pub mod score_canvas;
pub mod score_page;
pub mod score_words;
pub mod symbol_icon;
pub mod take_page;
pub mod window;

pub const APP_ID: &str = "io.github.ykgmfq.Hindsight";
