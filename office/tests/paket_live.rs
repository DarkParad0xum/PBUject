//! Mit dem echten LibreOffice-Paket: `OFFICE_MSI` auf die MSI setzen, dann `cargo test --release --test paket_live -- --ignored`.

use office::package::Package;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

fn msi() -> PathBuf {
    std::env::var_os("OFFICE_MSI").expect("OFFICE_MSI zeigt auf keine MSI").into()
}

fn testdir(name: &str) -> PathBuf {
    let base = std::env::var_os("OFFICE_TESTDIR").map_or_else(|| concat!(env!("CARGO_MANIFEST_DIR"), r"\..\target\tests\office").into(), PathBuf::from);
    let dir = base.join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// Prozessortyp aus dem Kopf einer exe oder dll.
fn machine(file: &Path) -> u16 {
    let b = std::fs::read(file).unwrap();
    let at = u32::from_le_bytes(b[0x3c..0x40].try_into().unwrap()) as usize;
    u16::from_le_bytes([b[at + 4], b[at + 5]])
}

#[test]
#[ignore]
fn echtes_paket() {
    let p = Package::open(&msi()).unwrap();
    assert!(p.entries().len() > 19_000, "{}", p.entries().len());
    assert!(p.entries().iter().any(|e| e.path.ends_with("cli-arm64.exe")), "gehört zu Python");
    assert!(p.empty_dirs().iter().any(|d| d == "share/uno_packages/cache"));
    // Umlaut, Leerzeichen und ein langer Pfad
    let dest = testdir("Größe ä").join("x".repeat(90)).join("y".repeat(60));
    let mut last = (0, 0);
    let keep = |f: &str| f.starts_with("program/") || f.starts_with("System64/") || f.starts_with("share/uno_packages/");
    p.unpack(&dest, &keep, &mut |a, b| last = (a, b)).unwrap();
    assert!(last.0 == last.1 && last.1 > 100_000_000, "{last:?}");
    assert_eq!(machine(&dest.join("program/soffice.bin")), 0x8664);
    assert_eq!(machine(&dest.join("System64/vcruntime140.dll")), 0x8664);
    assert!(!dest.join("share/extensions").exists() && !dest.join("share/autotext").exists() && dest.join("share/uno_packages/cache").is_dir());
    assert!(!dest.join("liboject.cab").exists());
    for e in p.entries().iter().filter(|e| keep(&e.path)) {
        assert_eq!(std::fs::metadata(dest.join(&e.path)).map(|m| m.len()).unwrap_or(u64::MAX), e.size, "{}", e.path);
    }
    // Ein Ziel, das sich nicht schreiben lässt, nennt den Grund
    let blocked = testdir("paket_belegt");
    std::fs::create_dir_all(blocked.join("program/soffice.bin")).unwrap();
    let e = p.unpack(&blocked, &|f| f == "program/soffice.bin", &mut |_, _| {}).unwrap_err();
    println!("{e}");
    assert!(e.0.contains("soffice.bin"));
    let _ = std::fs::remove_dir_all(testdir("Größe ä"));
}

/// Namen der fest eingebundenen DLLs aus der Importtabelle.
fn imports(file: &Path) -> Vec<String> {
    let b = std::fs::read(file).unwrap();
    let u32_at = |i: usize| u32::from_le_bytes(b[i..i + 4].try_into().unwrap()) as usize;
    let u16_at = |i: usize| u16::from_le_bytes([b[i], b[i + 1]]) as usize;
    let pe = u32_at(0x3c);
    if b.get(pe..pe + 4) != Some(b"PE\0\0") {
        return Vec::new();
    }
    let (sections, optional) = (u16_at(pe + 6), pe + 24);
    let table = optional + u16_at(pe + 20);
    let directory = optional + if u16_at(optional) == 0x20b { 112 } else { 96 } + 8;
    let offset = |rva: usize| (0..sections).map(|i| table + i * 40).find_map(|s| (u32_at(s + 12)..u32_at(s + 12) + u32_at(s + 8).max(u32_at(s + 16))).contains(&rva).then(|| rva - u32_at(s + 12) + u32_at(s + 20)));
    let mut out = Vec::new();
    let mut at = match u32_at(directory) {
        0 => return out,
        rva => offset(rva).unwrap(),
    };
    while u32_at(at + 12) != 0 {
        let name = offset(u32_at(at + 12)).unwrap();
        out.push(b[name..].iter().take_while(|c| **c != 0).map(|c| *c as char).collect::<String>().to_lowercase());
        at += 20;
    }
    out
}

/// Was bleibt, darf nichts Abgewähltes fest einbinden, egal welche Gruppen fehlen.
#[test]
#[ignore]
fn keine_dll_fehlt() {
    use office::parts::part;
    let p = Package::open(&msi()).unwrap();
    let dest = testdir("importe");
    let binary = |f: &str| f.strip_prefix("program/").is_some_and(|n| !n.contains('/') && [".dll", ".exe", ".bin", ".com", ".pyd"].iter().any(|e| n.ends_with(e)));
    p.unpack(&dest, &binary, &mut |_, _| {}).unwrap();
    let all: Vec<&str> = p.entries().iter().map(|e| e.path.as_str()).filter(|f| binary(f)).collect();
    let mut bad = Vec::new();
    for f in &all {
        for dll in imports(&dest.join(f)) {
            let Some(needed) = all.iter().find(|x| x["program/".len()..].eq_ignore_ascii_case(&dll)) else { continue };
            if part(needed).is_some() && part(needed) != part(f) {
                bad.push(format!("{f} ({:?}) braucht {needed} ({:?})", part(f), part(needed)));
            }
        }
    }
    let _ = std::fs::remove_dir_all(&dest);
    assert!(all.len() > 150, "{}", all.len());
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// Reicht den Ordner mit den Paketen über http weiter, samt `.sha256` daneben. Zählt die ganzen Downloads von `.msi`.
fn serve() -> (office::source::Release, Arc<Mutex<Vec<String>>>) {
    use std::io::{Read, Write};
    let file = msi();
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}/", listener.local_addr().unwrap());
    let name = file.file_name().unwrap().to_string_lossy().into_owned();
    let size = std::fs::metadata(&file).unwrap().len();
    let sha256 = std::fs::read_to_string(format!("{}.sha256", file.display())).unwrap()[..64].to_string();
    let loaded = Arc::new(Mutex::new(Vec::new()));
    let log = loaded.clone();
    let dir = file.parent().unwrap().to_path_buf();
    std::thread::spawn(move || {
        for s in listener.incoming() {
            let (mut s, dir, log) = (s.unwrap(), dir.clone(), log.clone());
            std::thread::spawn(move || {
                let mut b = [0u8; 4096];
                let n = s.read(&mut b).unwrap_or(0);
                let head = String::from_utf8_lossy(&b[..n]).into_owned();
                let name = head.split(' ').nth(1).unwrap_or_default().trim_start_matches('/').to_string();
                let Ok(mut f) = std::fs::File::open(dir.join(&name)) else {
                    let _ = write!(s, "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
                    return;
                };
                let _ = write!(s, "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", f.metadata().unwrap().len());
                if head.starts_with("GET") {
                    if name.ends_with(".msi") {
                        log.lock().unwrap().push(name);
                    }
                    let _ = std::io::copy(&mut f, &mut s);
                }
            });
        }
    });
    let version = name.split('_').nth(1).unwrap().to_string();
    (office::source::Release { version, preview: false, file: office::download::RemoteFile { url: base + &name, size, sha256 } }, loaded)
}

/// Beide Haken mit echten Paketen: `helppack_de` muss neben der MSI liegen.
#[test]
#[ignore]
fn behalten_und_hilfe() {
    use office::parts::{Dropped, Preset};
    let root = testdir("live_haken").join("Größe ä");
    let (release, loaded) = serve();
    let app = root.join("App");
    let mut last = None;
    let start = std::time::Instant::now();
    let mut show = |s: office::install::Step| {
        if last.replace(std::mem::discriminant(&s)) != Some(std::mem::discriminant(&s)) {
            println!("{:.0} s {s:?}", start.elapsed().as_secs_f32());
        }
    };
    let count = |what: &str| {
        let n = loaded.lock().unwrap().drain(..).collect::<Vec<_>>();
        println!("{what}: {n:?}");
        n.len()
    };
    let reduced = office::config::Wish { dropped: Dropped::preset(Preset::Reduced, "de"), keep_package: true, offline_help: true, ..Default::default() };
    office::install::install(&root, &release, &reduced, "de-DE", &mut show).unwrap();
    assert_eq!(count("neu"), 2);
    let pages = std::fs::read_dir(app.join("help/de/text")).unwrap().count();
    assert!(pages > 3 && app.join("help/index.html").is_file() && app.join("help/de/langnames.js").is_file());
    office::install::install(&root, &release, &office::config::Wish { dropped: Dropped::default(), ..reduced.clone() }, "de-DE", &mut show).unwrap();
    assert_eq!(count("vollständig"), 0);
    let all = || {
        let (mut out, mut open) = (std::collections::BTreeSet::new(), vec![app.join("help")]);
        while let Some(dir) = open.pop() {
            for e in std::fs::read_dir(dir).unwrap().flatten() {
                if e.path().is_dir() { open.push(e.path()) } else { out.insert(e.path()); }
            }
        }
        out
    };
    let with = all();
    office::help::remove(&root).unwrap();
    let icons = app.join("help/media/icon-themes/cmd/de");
    assert!(icons.is_dir(), "gehört zum großen Paket");
    println!("mit Hilfe {} Dateien, ohne {}", with.len(), all().len());
    assert!(!app.join("help/de").exists() && !app.join("help/media/files/scalc/de").exists() && app.join("help/media/files/scalc").is_dir());
    office::help::add(&root, &release, &reduced, "de-DE", &mut show).unwrap();
    assert_eq!(count("Hilfe wieder"), 0);
    assert!(app.join("help/de/langnames.js").is_file());
    assert_eq!(all(), with, "nach dem Nachladen wieder alles da");
}

/// Installiert mit dieser Auswahl und wandelt danach mit dem eigenen Profil um.
fn install(name: &str, dropped: office::parts::Dropped) -> PathBuf {
    let root = testdir(name).join("Größe ä");
    let mut wish = office::config::Wish { dropped, language: Some("de".into()), ..Default::default() };
    wish.defaults = office::defaults::Defaults { no_welcome: true, no_tips: true, no_donate: true, no_crash_report: true, no_alien_warning: true, no_splash: true, appearance: office::defaults::Appearance::Dark, zoom: Some(120), ..Default::default() };
    let start = std::time::Instant::now();
    let mut last = None;
    office::install::install(&root, &serve().0, &wish, "de-DE", &mut |s| {
        if last.map(|l| std::mem::discriminant(&l)) != Some(std::mem::discriminant(&s)) {
            println!("{name}: {:.0} s {s:?}", start.elapsed().as_secs_f32());
        }
        last = Some(s);
    })
    .unwrap();
    println!("{name}: {:.0} s fertig", start.elapsed().as_secs_f32());
    assert!(!root.join("Profile").exists(), "der Probestart nimmt ein eigenes Profil");
    std::fs::write(root.join("a.txt"), "Müller 12,50 Formel").unwrap();
    for to in ["docx", "pdf"] {
        let ok = std::process::Command::new(root.join("App/program/soffice.exe")).args(["--headless", "--convert-to", to, "--outdir"]).arg(&root).arg(root.join("a.txt")).status().unwrap();
        assert!(ok.success() && root.join(format!("a.{to}")).is_file(), "{to}");
    }
    assert!(root.join("Profile/user").is_dir(), "das Profil liegt neben App");
    root
}

#[test]
#[ignore]
fn install_vollstaendig() {
    let root = install("live_voll", Default::default());
    assert!(root.join("App/share/fonts/truetype/Carlito-Regular.ttf").is_file() && root.join("App/share/extensions/dict-fr").is_dir());
    let _ = std::fs::remove_dir_all(root);
}

#[test]
#[ignore]
fn install_reduziert() {
    install("live_reduziert", office::parts::Dropped::preset(office::parts::Preset::Reduced, "de"));
}

#[test]
#[ignore]
fn install_minimal() {
    let root = install("live_minimal", office::parts::Dropped::preset(office::parts::Preset::Minimal, "de"));
    let _ = std::fs::remove_dir_all(root);
}

#[test]
#[ignore]
fn install_alles_abgewaehlt() {
    use office::parts::*;
    let all = |l: &[&str]| l.iter().map(|s| s.to_string()).collect();
    let root = install("live_leer", Dropped { parts: Part::ALL.into(), ui: all(LANGUAGES), dicts: all(DICTIONARIES) });
    let _ = std::fs::remove_dir_all(root);
}
