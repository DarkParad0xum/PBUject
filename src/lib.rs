//! Gemeinsame Bibliothek der portablen Browser-Starter und von Portaject.

pub mod apps;
pub mod config;
pub mod download;
pub mod extract;
pub mod folders;
pub mod install;
pub mod language;
pub mod launch;
pub mod moving;
pub mod net;
pub mod policy;
pub mod selfupdate;
pub mod signature;
pub mod sources;
pub mod spec;
pub mod state;
pub mod taskbar;
#[cfg(test)]
pub(crate) mod testutil;
pub mod ui;
pub mod version;

// Dieselben wie für LibreOffice, damit ein Fehler überall derselbe Typ ist
pub use office::{error, json_out, sys};

pub use error::{PortableError, Result};
pub use spec::{AppSpec, InstallKind, ProfileStyle, Release};
pub use version::{compare_versions, version_key, Verdict};
