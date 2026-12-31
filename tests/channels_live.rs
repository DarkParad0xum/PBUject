//! Installiert Kanäle wirklich, mit Netz: `PU_LIVE_DIR=<leerer Ordner> cargo test --test channels_live -- --ignored --nocapture`.
//! `PU_LIVE_KEYS=brave-beta,opera-gx` installiert genau diese, auch über den Bestand. Ohne Angabe alle Kanäle
//! und das normale Chromium, was schon da ist, wird dann übersprungen.
//! `PU_LIVE_LANG=fr` wählt die Sprache für Firefox und Thunderbird.

use portaject::sources::Changes;
use portaject::state::installed_release;
use std::path::PathBuf;
use std::sync::Mutex;

/// Gleichzeitige Downloads
const JOBS: usize = 4;

#[test]
#[ignore]
fn install_channels() {
    let base = PathBuf::from(std::env::var("PU_LIVE_DIR").expect("PU_LIVE_DIR fehlt"));
    let keys = std::env::var("PU_LIVE_KEYS").unwrap_or_default();
    let lang = std::env::var("PU_LIVE_LANG").unwrap_or("de".into());
    std::fs::create_dir_all(base.join("Bin")).unwrap();
    std::fs::copy(concat!(env!("CARGO_MANIFEST_DIR"), r"\res\bin\7zr.exe"), base.join("Bin").join("7zr.exe")).unwrap();
    let wanted = |s: &&portaject::AppSpec| if keys.is_empty() { s.channel.is_some() || s.key == "chromium-stable" } else { keys.split(',').any(|k| k == s.key) };
    let queue = Mutex::new(portaject::apps::all().filter(wanted).collect::<Vec<_>>());
    let failed = Mutex::new(Vec::new());
    std::thread::scope(|scope| {
        for _ in 0..JOBS {
            scope.spawn(|| loop {
                let Some(spec) = queue.lock().unwrap().pop() else { break };
                let root = spec.app_dir(&base);
                std::fs::create_dir_all(&root).unwrap();
                if keys.is_empty() && installed_release(spec, &root).0.is_some() {
                    println!("{}: schon da", spec.key);
                    continue;
                }
                let start = std::time::Instant::now();
                let done = spec.source.fetch(&Changes::new(), &lang).and_then(|r| portaject::install::install_release(spec, &root, &r, &mut |_| {}, &mut |_, _| {}).map(|_| r));
                match done {
                    Ok(r) => println!("{}: {} nach {} s", spec.key, r.display, start.elapsed().as_secs()),
                    Err(e) => {
                        println!("{}: FEHLER {e}", spec.key);
                        failed.lock().unwrap().push(format!("{}: {e}", spec.key));
                    }
                }
            });
        }
    });
    let failed = failed.into_inner().unwrap();
    assert!(failed.is_empty(), "{failed:#?}");
}
