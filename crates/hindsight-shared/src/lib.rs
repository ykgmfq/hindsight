//! The engine and the audio IO as one shared library, so the bundle holds them once.
//! An executable built with its `shared` feature names this crate and links them from here.

pub use hindsight_core;
pub use hindsight_io;
