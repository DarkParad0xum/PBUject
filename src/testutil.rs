//! Gemeinsame Testhilfen. Nur für Tests übersetzt.

use std::path::PathBuf;

/// Frischer, leerer Testordner unter `target\tests`. `PU_TESTDIR` überschreibt die Basis.
pub(crate) fn testdir(name: &str) -> PathBuf {
    let base = match std::env::var("PU_TESTDIR") {
        Ok(p) if !p.is_empty() => PathBuf::from(p),
        _ => PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), r"\target\tests")),
    };
    let dir = base.join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}
