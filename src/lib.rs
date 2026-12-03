//! Core library for H.264 → AVI.
//!
//! Modules live in a library so integration tests can exercise them and the
//! conversion core can be reused in headless mode. The binary (`main.rs`) only
//! starts eframe.

pub mod converter;
pub mod error;
pub mod i18n;
pub mod logging;
pub mod ui;
