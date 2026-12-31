//! Lädt LibreOffice, stellt es nach Wunsch zusammen, startet es und hält es aktuell.

pub mod config;
pub mod defaults;
pub mod download;
pub mod error;
pub mod help;
pub mod install;
pub mod integrate;
pub mod json_out;
pub mod language;
pub mod net;
pub mod overview;
pub mod package;
pub mod packages;
pub mod parts;
pub mod places;
pub mod programs;
pub mod source;
pub mod sys;
#[cfg(test)]
pub(crate) mod testutil;
pub mod ui;
pub mod version;

pub use error::{PortableError, Result};
