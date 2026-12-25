//! Clickwork: an auto clicker and key presser. `model` and `engine` know nothing about Windows or egui.

pub mod edit;
pub mod engine;
pub mod library;
pub mod log;
pub mod model;
pub mod place;
pub mod platform;
pub mod runner;
pub mod sender;
pub mod share;
pub mod store;
#[cfg(test)]
mod testing;
pub mod ui;
pub mod update;
pub mod updating;
pub mod words;
