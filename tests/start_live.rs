//! Startet installierte Kanäle wirklich und schreibt je Zeile, was gestartet wurde:
//! `PU_LIVE_DIR=<Ordner von channels_live> PU_LIVE_KEYS=a,b cargo test --test start_live -- --ignored --nocapture`.

use std::path::PathBuf;

#[test]
#[ignore]
fn start_channels() {
    let base = PathBuf::from(std::env::var("PU_LIVE_DIR").expect("PU_LIVE_DIR fehlt"));
    let keys = std::env::var("PU_LIVE_KEYS").expect("PU_LIVE_KEYS fehlt");
    for spec in portaject::apps::all().filter(|s| keys.split(',').any(|k| k == s.key)) {
        let root = spec.app_dir(&base);
        portaject::launch::launch(spec, &root, &["about:blank".into()]).unwrap();
        println!("{}|{}|{}", spec.key, spec.exe_path(&root).display(), root.join(spec.default_profile).display());
    }
}
