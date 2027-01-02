//! Was die Übersicht von Portaject wissen und tun muss, ohne das eigene Fenster von LibreOffice.

use crate::config::{self, installed, load_wish, Installed, Wish};
use crate::error::Result;
use crate::install::{self, app_dir, is_step_back, Step};
use crate::integrate::beside;
use crate::programs::Program;
use crate::source::{self, Found, Release};
use crate::version::{compare_versions, Verdict};
use crate::{help, language};
use std::path::Path;

/// Was der Knopf neben der Version tut.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Action {
    None,
    Install,
    Update,
    /// Gleiche Version, andere Auswahl
    Rearrange,
    /// Es fehlt nur die Hilfe
    Help,
    StepBack,
}

pub fn action(installed: Option<&Installed>, offered: Option<&str>, wish: &Wish, windows: &str) -> Action {
    let Some(offered) = offered else { return Action::None };
    let Some(i) = installed else { return Action::Install };
    if is_step_back(&i.version, offered) {
        return Action::StepBack;
    }
    if compare_versions(&i.version, offered) == Verdict::Older {
        return Action::Update;
    }
    if !i.dropped.same_files(&i.language, &wish.dropped, &wish.target_language(windows)) {
        return Action::Rearrange;
    }
    // Eine überzählige Hilfe entfernt `set_wish` sofort, dafür braucht es keinen Knopf
    match wish.help_language(windows) {
        Some(l) if i.help.as_ref() != Some(&l) => if help::can_add(i) { Action::Help } else { Action::Rearrange },
        _ => Action::None,
    }
}

/// Was in `root` liegt.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Stand {
    /// `None` ohne LibreOffice, leer bei einer Installation von unbekannter Herkunft
    pub version: Option<String>,
    pub programs: Vec<Program>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Offer {
    pub release: Release,
    pub action: Action,
    /// Der gewählte Zweig ist weg. Ob es dann die neueste sein soll, entscheidet der Benutzer im Fenster.
    pub gone: bool,
    /// Auswahl, nach der gefragt wurde
    pub wish: Wish,
}

/// Einmal beim Start: Umzug von Liboject, Unterbrochenes zurückholen, Reste im Hintergrund wegräumen.
pub fn begin(root: &Path) {
    config::take_over(root);
    install::restore(root);
    let root = root.to_path_buf();
    std::thread::spawn(move || {
        beside::follow(&root);
        install::clean(&root)
    });
}

pub fn stand(root: &Path) -> Stand {
    Stand { version: installed(&app_dir(root)).map(|i| i.version), programs: Program::ALL.into_iter().filter(|p| p.exe(root).is_file()).collect() }
}

/// Die gespeicherte Auswahl, auch wenn die Dateien von Liboject erst jetzt gekommen sind.
fn choice(root: &Path) -> Result<Wish> {
    config::take_over(root);
    let file = root.join(config::FILE);
    config::readable(&file)?;
    Ok(load_wish(&file))
}

/// Fragt nach der gespeicherten Auswahl ab.
pub fn fetch(root: &Path) -> Result<Offer> {
    let wish = choice(root)?;
    fetch_from(root, wish.url.as_deref().unwrap_or(source::DEFAULT_URL), &wish)
}

fn fetch_from(root: &Path, base: &str, wish: &Wish) -> Result<Offer> {
    let (release, gone) = match source::fetch(base, &wish.track)?.0 {
        Found::Release(r) => (r, false),
        Found::BranchGone { newest, .. } => (newest, true),
    };
    let action = action(installed(&app_dir(root)).as_ref(), Some(&release.version), wish, &language::windows());
    Ok(Offer { release, action, gone, wish: wish.clone() })
}

/// Bringt eine vorhandene Installation auf das Angebot. Alles andere braucht eine Entscheidung im Fenster, auch wenn dort seit der
/// Abfrage etwas anderes gewählt wurde.
pub fn update(root: &Path, offer: &Offer, on_step: &mut dyn FnMut(Step)) -> Result<()> {
    let (wish, windows) = (choice(root)?, language::windows());
    let now = action(installed(&app_dir(root)).as_ref(), Some(&offer.release.version), &wish, &windows);
    if offer.gone || wish != offer.wish || now != Action::Update {
        return Err(install::changed());
    }
    install::install(root, &offer.release, &wish, &windows, on_step)?;
    crate::integrate::drop_missing(root);
    // Das Update ist gelungen, eine fehlende Verknüpfung ist kein Grund, es als gescheitert zu melden
    let _ = beside::after_install(root, false);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{save_wish, write_installed};
    use crate::download::RemoteFile;
    use crate::parts::{Dropped, Preset};
    use crate::source::Track;
    use crate::testutil::{site, testdir};
    use std::path::PathBuf;

    const SUM: &str = "ee44cbdb322e78eb730ccc4f6a3363443f71918b8ac7970dd3297a44da4588db  LibreOffice_26.8.4_Win_x86-64.msi";

    fn source() -> String {
        site(&[("/", r#"<a href="26.8.4/">"#), ("/26.8.4/win/x86_64/LibreOffice_26.8.4_Win_x86-64.msi", "12345"), ("/26.8.4/win/x86_64/LibreOffice_26.8.4_Win_x86-64.msi.sha256", SUM)])
    }

    /// `None`: leerer Ordner
    fn root(name: &str, version: Option<&str>) -> PathBuf {
        let root = testdir(name);
        if let Some(v) = version {
            std::fs::create_dir_all(app_dir(&root).join("program")).unwrap();
            for f in ["soffice.bin", "swriter.exe", "scalc.exe"] {
                std::fs::write(app_dir(&root).join("program").join(f), "x").unwrap();
            }
            write_installed(&app_dir(&root), &Installed { version: v.into(), dropped: Dropped::default(), language: "de".into(), help: None }).unwrap();
        }
        root
    }

    #[test]
    fn offers_by_the_saved_choice() {
        let base = source();
        let get = |have: Option<&str>, wish: &Wish| {
            let o = fetch_from(&root("ueb_angebot", have), &base, wish).unwrap();
            assert_eq!(o.release.version, "26.8.4");
            (o.action, o.gone)
        };
        let plain = Wish::default();
        assert_eq!(get(None, &plain), (Action::Install, false));
        assert_eq!(get(Some("26.8.3"), &plain), (Action::Update, false));
        assert_eq!(get(Some("26.8.4"), &plain), (Action::None, false));
        assert_eq!(get(Some("27.2.0"), &plain), (Action::StepBack, false));
        assert_eq!(get(Some("26.8.4"), &Wish { dropped: Dropped::preset(Preset::Reduced, "de"), ..Default::default() }), (Action::Rearrange, false));
        // Der Zweig ist weg: angeboten wird die neueste, aber nicht ohne Rückfrage
        assert!(get(Some("26.2.7"), &Wish { track: Track::Branch("26.2".into()), ..Default::default() }).1);
        assert!(fetch_from(&root("ueb_angebot", None), "http://127.0.0.1:9/", &plain).is_err());
    }

    #[test]
    fn only_updates_without_a_question() {
        let release = Release { version: "26.8.4".into(), preview: false, file: RemoteFile { url: "http://127.0.0.1:9/x.msi".into(), size: 1, sha256: "x".into() } };
        let offer = |wish: &Wish| Offer { release: release.clone(), action: Action::Update, gone: false, wish: wish.clone() };
        for (name, have) in [("ueb_leer", None), ("ueb_aktuell", Some("26.8.4")), ("ueb_neuer", Some("27.2.0"))] {
            let mut steps = 0;
            assert!(update(&root(name, have), &offer(&Wish::default()), &mut |_| steps += 1).is_err());
            assert_eq!(steps, 0, "{name}: fängt gar nicht erst an");
        }
        // Ein echtes Update kommt bis zum Download
        let root = root("ueb_update", Some("26.8.3"));
        let wish = Wish { dropped: Dropped::preset(Preset::Reduced, "de"), ..Default::default() };
        let file = root.join(config::FILE);
        // Seit der Abfrage hat jemand im Fenster einen Zweig gewählt, oder der angebotene ist weg
        save_wish(&file, &Wish { track: Track::Branch("26.2".into()), ..wish.clone() }).unwrap();
        for o in [offer(&wish), Offer { gone: true, ..offer(&load_wish(&file)) }] {
            assert!(update(&root, &o, &mut |_| panic!("fängt an")).unwrap_err().0.contains("inzwischen geändert"));
        }
        std::fs::write(&file, "{kaputt").unwrap();
        assert!(update(&root, &offer(&Wish::default()), &mut |_| panic!("fängt an")).unwrap_err().0.contains("LibreOffice.json"));
        std::fs::remove_file(&file).unwrap();
        save_wish(&file, &wish).unwrap();
        let mut steps = 0;
        assert!(update(&root, &offer(&wish), &mut |_| steps += 1).unwrap_err().0.contains("Download"));
        assert!(steps > 0 && stand(&root).version.as_deref() == Some("26.8.3"));
    }

    #[test]
    fn stand_from_disk() {
        assert_eq!(stand(&testdir("ueb_nichts").join("LibreOffice")), Stand::default());
        assert_eq!(stand(&root("ueb_stand", Some("26.8.3"))), Stand { version: Some("26.8.3".into()), programs: vec![Program::Writer, Program::Calc] });
    }
}
