//! Gemeinsame Bibliothek der portablen Browser-Starter und von PBUject.

pub mod apps;
pub mod config;
pub mod download;
pub mod error;
pub mod extract;
pub mod folders;
pub mod install;
pub mod json_out;
pub mod language;
pub mod launch;
pub mod net;
pub mod signature;
pub mod sources;
pub mod spec;
pub mod state;
pub mod sys;
#[cfg(test)]
pub(crate) mod testutil;
pub mod ui;
pub mod version;

pub use error::{PortableError, Result};
pub use spec::{AppSpec, InstallKind, ProfileStyle, Release};
pub use version::{compare_versions, version_key, Verdict};
