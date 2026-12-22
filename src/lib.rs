//! Shared Edutor library. Core text operations are independent of the UI.

pub mod app;
pub mod commands;
pub mod document;
pub mod files;
pub mod interaction;
pub mod matching;
pub mod presentation;
pub mod search;
pub mod text;

/// The version declared in Cargo.toml.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
