//! The widgets. Declared by the binary only, so the library stays free of GTK. The UI tests
//! include this module by path, and accessors that only they call are not dead code.
#![allow(dead_code)]

pub mod window;

pub const APP_ID: &str = "io.github.ykgmfq.Hindsight";
