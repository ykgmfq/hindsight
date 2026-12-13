//! Shared support for the integration tests. Each test file declares `mod support;`.
#![allow(dead_code)]

pub mod fixtures;
pub mod performance;
pub mod synth;

pub use fixtures::*;
