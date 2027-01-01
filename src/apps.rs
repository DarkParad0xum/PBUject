//! Alle Anwendungen und ihre Kanäle samt Bezugsquellen. Kennungen und Fallstricke: `docs/kanaele.md`.
//!
//! Ein Kanal liegt im Ordner seiner Anwendung, aber mit eigenem Unterordner, Profil, eigener
//! Konfiguration und eigenem Arbeitsordner. Was er nicht nennt, erbt er von der Hauptzeile.

use crate::sources::{edge_fields, edge_rollout_fields, github_fields, iron_fields, list_fields, mozilla_fields, nightly_fields, omaha_fields, opera_fields, waterfox_fields, Kind, Source};
use crate::spec::{AppSpec, InstallKind, ProfileStyle};

const BRAVE_URL: &str = "https://updates.bravesoftware.com/service/update2";
const CHROME_URL: &str = "https://tools.google.com/service/update2";
const CHROME_ID: &str = "{8A69D345-D564-463C-AFF1-A69D9E530F96}";
const FIREFOX_SUMS: &str = "https://ftp.mozilla.org/pub/firefox/releases/{version}/SHA256SUMS";
const THUNDERBIRD_SUMS: &str = "https://ftp.mozilla.org/pub/thunderbird/releases/{version}/SHA256SUMS";

/// Gruppe in der Übersicht. Die Titel sind in beiden Sprachen gleich.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Category {
    /// Alles auf der Grundlage von Chromium
    Chromium,
    /// Alles auf der Grundlage von Firefox
    Firefox,
    Mail,
    /// Bisher nur LibreOffice, siehe `ui/guest.rs`
    Office,
}

impl Category {
    pub fn title(self) -> &'static str {
        match self {
            Category::Chromium => "Browser Apps (Chromium)",
            Category::Firefox => "Browser Apps (Firefox)",
            Category::Mail => "Mail Apps",
            Category::Office => "Office Apps",
        }
    }
}

const BASE: AppSpec = AppSpec {
    key: "",
    category: Category::Chromium,
    folder_name: "",
    channel: None,
    app_title: "",
    heading: "",
    app_name: "",
    short_name: "",
    install_dirname: "App",
    temp_dirname: ".tmp",
    exe_name: "",
    state_filename: "",
    foreign_state: None,
    config_filename: "launcher.json",
    default_profile: "Profile",
    source: Source { kind: Kind::GitHub, fields: &[] },
    install_kind: InstallKind::Installer,
    signer: None,
    profile_style: ProfileStyle::Chromium,
    default_extra_args: &[],
    remove_after_install: &[],
    starters: &[],
};

/// Was sich aus dem Namen des Kanals ergibt.
macro_rules! channel {
    ($base:expr, $key:literal, $folder:literal, $channel:literal, $heading:literal, $source:expr) => {
        AppSpec {
            key: $key,
            channel: Some($channel),
            app_title: "Portaject",
            heading: concat!($heading, "  ·  ", $channel, "  ·  x64"),
            app_name: concat!($folder, " ", $channel),
            short_name: $channel,
            install_dirname: $channel,
            temp_dirname: concat!(".tmp ", $channel),
            config_filename: concat!("launcher ", $channel, ".json"),
            default_profile: concat!("Profile ", $channel),
            source: $source,
            starters: &[concat!($folder, " ", $channel, " Portable.exe")],
            ..$base
        }
    };
}

const BRAVE_BASE: AppSpec = AppSpec {
    key: "brave",
    folder_name: "Brave",
    app_title: "Brave Portable Updater",
    heading: "Brave Browser  ·  Stable  ·  x64",
    app_name: "Brave",
    short_name: "Brave",
    exe_name: "brave.exe",
    state_filename: "brave-portable.json",
    source: Source { kind: Kind::Brave, fields: &omaha_fields(BRAVE_URL, "{AFE6A462-C574-4B8A-AF43-4CC60DF4563B}", "x64-rel") },
    ..BASE
};
pub static BRAVE: AppSpec = BRAVE_BASE;
pub static BRAVE_BETA: AppSpec = channel!(BRAVE_BASE, "brave-beta", "Brave", "Beta", "Brave Browser",
    Source { kind: Kind::Brave, fields: &omaha_fields(BRAVE_URL, "{103BD053-949B-43A8-9120-2E424887DE11}", "x64-be") });
pub static BRAVE_NIGHTLY: AppSpec = channel!(BRAVE_BASE, "brave-nightly", "Brave", "Nightly", "Brave Browser",
    Source { kind: Kind::Brave, fields: &omaha_fields(BRAVE_URL, "{C6CB981E-DB30-4876-8639-109F8933582C}", "x64-ni") });

const CHROME_BASE: AppSpec = AppSpec {
    key: "chrome",
    folder_name: "Chrome",
    app_title: "Chrome Portable Updater",
    heading: "Google Chrome  ·  Stable  ·  x64",
    app_name: "Chrome",
    short_name: "Chrome",
    exe_name: "chrome.exe",
    state_filename: "chrome-portable.json",
    source: Source { kind: Kind::Chrome, fields: &omaha_fields(CHROME_URL, CHROME_ID, "x64-stable-statsdef_1") },
    ..BASE
};
pub static CHROME: AppSpec = CHROME_BASE;
pub static CHROME_BETA: AppSpec = channel!(CHROME_BASE, "chrome-beta", "Chrome", "Beta", "Google Chrome",
    Source { kind: Kind::Chrome, fields: &omaha_fields(CHROME_URL, CHROME_ID, "x64-beta-statsdef_1") });
pub static CHROME_DEV: AppSpec = channel!(CHROME_BASE, "chrome-dev", "Chrome", "Dev", "Google Chrome",
    Source { kind: Kind::Chrome, fields: &omaha_fields(CHROME_URL, CHROME_ID, "x64-dev-statsdef_1") });
pub static CHROME_CANARY: AppSpec = channel!(CHROME_BASE, "chrome-canary", "Chrome", "Canary", "Google Chrome",
    Source { kind: Kind::Chrome, fields: &omaha_fields(CHROME_URL, "{4EA16AC7-FD5A-47C3-875B-DBF4A2008C20}", "x64-canary-statsdef_1") });

/// Das normale Chromium, gebaut von Hibbiki. Google selbst bietet nur Tagesstände ohne SHA-256.
pub static CHROMIUM: AppSpec = AppSpec {
    key: "chromium-stable",
    folder_name: "Chromium",
    app_title: "Chromium Portable Updater",
    heading: "Chromium  ·  Stable  ·  x64  ·  Hibbiki",
    app_name: "Chromium",
    short_name: "Chromium",
    exe_name: "chrome.exe",
    state_filename: "chromium-stable-portable.json",
    // Bis 2.3.1 lag in diesem Ordner Ungoogled
    foreign_state: Some("chromium-portable.json"),
    source: Source { kind: Kind::GitHub, fields: &github_fields("https://api.github.com/repos/Hibbiki/chromium-win64/releases?per_page=10", "mini_installer.exe") },
    ..BASE
};

/// Schlüssel und Zustandsdatei stammen aus der Zeit, als der Ordner noch `Chromium` hieß.
pub static UNGOOGLED: AppSpec = AppSpec {
    key: "chromium",
    folder_name: "Ungoogled Chromium",
    app_title: "Ungoogled Chromium Portable Updater",
    heading: "Ungoogled Chromium  ·  x64",
    app_name: "Ungoogled Chromium",
    short_name: "Ungoogled Chromium",
    exe_name: "chrome.exe",
    state_filename: "chromium-portable.json",
    source: Source { kind: Kind::GitHub, fields: &github_fields("https://api.github.com/repos/ungoogled-software/ungoogled-chromium-windows/releases?per_page=10", "_windows_x64.zip") },
    install_kind: InstallKind::Zip,
    ..BASE
};

/// Das portable Paket von SRWare, ohne dessen Starter und Profil.
pub static IRON: AppSpec = AppSpec {
    key: "iron",
    folder_name: "Iron",
    app_title: "Iron Portable Updater",
    heading: "SRWare Iron  ·  x64",
    app_name: "Iron",
    short_name: "Iron",
    exe_name: "chrome.exe",
    state_filename: "iron-portable.json",
    source: Source { kind: Kind::Iron, fields: &iron_fields("https://www.srware.net/downloads/IronPortable64.exe") },
    install_kind: InstallKind::Rar,
    signer: Some("Stefan Ries"),
    // Sicherungswerkzeug für das Standardprofil, seine 7za.dll ist nicht signiert
    remove_after_install: &["Iron_Backup_Config.exe", "7za.dll"],
    ..BASE
};

const EDGE_BASE: AppSpec = AppSpec {
    key: "edge",
    folder_name: "Edge",
    app_title: "Edge Portable Updater",
    heading: "Microsoft Edge  ·  Stable  ·  x64",
    app_name: "Edge",
    short_name: "Edge",
    exe_name: "msedge.exe",
    state_filename: "edge-portable.json",
    source: Source { kind: Kind::Edge, fields: &edge_fields("msedge-stable-win-x64", "Stable") },
    ..BASE
};
pub static EDGE: AppSpec = EDGE_BASE;
pub static EDGE_BETA: AppSpec = channel!(EDGE_BASE, "edge-beta", "Edge", "Beta", "Microsoft Edge",
    Source { kind: Kind::Edge, fields: &edge_fields("msedge-beta-win-x64", "Beta") });
pub static EDGE_DEV: AppSpec = channel!(EDGE_BASE, "edge-dev", "Edge", "Dev", "Microsoft Edge",
    Source { kind: Kind::Edge, fields: &edge_fields("msedge-dev-win-x64", "Dev") });
// Canary fehlt in der Unternehmensliste, deshalb nur Schnittstelle und Name
pub static EDGE_CANARY: AppSpec = channel!(EDGE_BASE, "edge-canary", "Edge", "Canary", "Microsoft Edge",
    Source { kind: Kind::Edge, fields: &edge_rollout_fields("msedge-canary-win-x64") });

const OPERA_BASE: AppSpec = AppSpec {
    key: "opera",
    folder_name: "Opera",
    app_title: "Opera Portable Updater",
    heading: "Opera  ·  Stable  ·  x64",
    app_name: "Opera",
    short_name: "Opera",
    exe_name: "opera.exe",
    state_filename: "opera-portable.json",
    source: Source {
        kind: Kind::Opera,
        fields: &opera_fields(
            "https://get.geo.opera.com/pub/opera/desktop/",
            "Opera_{version}_Autoupdate_x64.exe",
            "https://autoupdate.geo.opera.com/v2/netinstaller/Stable/windows/x64",
            "opera",
        ),
    },
    // Der Startbildschirm ist unerwünscht. Die Datei liefert Opera bei jeder
    // Installation mit, deshalb wird sie danach jedes Mal wieder entfernt.
    remove_after_install: &["opera_gx_splash.exe"],
    ..BASE
};
pub static OPERA: AppSpec = OPERA_BASE;
pub static OPERA_GX: AppSpec = channel!(OPERA_BASE, "opera-gx", "Opera", "GX", "Opera",
    Source {
        kind: Kind::Opera,
        fields: &opera_fields(
            "https://get.geo.opera.com/pub/opera_gx/",
            "Opera_GX_{version}_Autoupdate_x64.exe",
            "https://autoupdate.geo.opera.com/v4/netinstaller/gx/Stable/windows/x64",
            "opera_gx",
        ),
    });
pub static OPERA_DEVELOPER: AppSpec = channel!(OPERA_BASE, "opera-developer", "Opera", "Developer", "Opera",
    Source {
        kind: Kind::Opera,
        fields: &opera_fields(
            "https://get.geo.opera.com/pub/opera-developer/",
            "Opera_Developer_{version}_Autoupdate_x64.exe",
            "https://autoupdate.geo.opera.com/v2/netinstaller/Developer/windows/x64",
            "opera",
        ),
    });

const VIVALDI_BASE: AppSpec = AppSpec {
    key: "vivaldi",
    folder_name: "Vivaldi",
    app_title: "Vivaldi Portable Updater",
    heading: "Vivaldi  ·  Stable  ·  x64",
    app_name: "Vivaldi",
    short_name: "Vivaldi",
    exe_name: "vivaldi.exe",
    state_filename: "vivaldi-portable.json",
    source: Source { kind: Kind::Vivaldi, fields: &list_fields("https://update.vivaldi.com/update/1.0/public/appcast.x64.xml") },
    signer: Some("Vivaldi Technologies AS"),
    // Das Selbst-Update, es ginge am gemerkten Stand vorbei
    remove_after_install: &["update_notifier.exe"],
    ..BASE
};
pub static VIVALDI: AppSpec = VIVALDI_BASE;
// Die Adresse mit "win" liefert wirklich den Snapshot
pub static VIVALDI_SNAPSHOT: AppSpec = channel!(VIVALDI_BASE, "vivaldi-snapshot", "Vivaldi", "Snapshot", "Vivaldi",
    Source { kind: Kind::Vivaldi, fields: &list_fields("https://update.vivaldi.com/update/1.0/win/appcast.x64.xml") });

const FIREFOX_BASE: AppSpec = AppSpec {
    key: "firefox",
    category: Category::Firefox,
    folder_name: "Firefox",
    app_title: "Firefox Portable Updater",
    heading: "Mozilla Firefox  ·  Release  ·  x64",
    app_name: "Firefox",
    short_name: "Firefox",
    exe_name: "firefox.exe",
    state_filename: "firefox-portable.json",
    source: Source { kind: Kind::Mozilla, fields: &mozilla_fields("https://download.mozilla.org/?product=firefox-latest&os=win64&lang={lang}", FIREFOX_SUMS) },
    profile_style: ProfileStyle::Mozilla,
    ..BASE
};
pub static FIREFOX: AppSpec = FIREFOX_BASE;
pub static FIREFOX_BETA: AppSpec = channel!(FIREFOX_BASE, "firefox-beta", "Firefox", "Beta", "Mozilla Firefox",
    Source { kind: Kind::Mozilla, fields: &mozilla_fields("https://download.mozilla.org/?product=firefox-beta-latest&os=win64&lang={lang}", FIREFOX_SUMS) });
pub static FIREFOX_DEVEDITION: AppSpec = channel!(FIREFOX_BASE, "firefox-devedition", "Firefox", "Developer Edition", "Mozilla Firefox",
    Source {
        kind: Kind::Mozilla,
        fields: &mozilla_fields(
            "https://download.mozilla.org/?product=firefox-devedition-latest&os=win64&lang={lang}",
            "https://ftp.mozilla.org/pub/devedition/releases/{version}/SHA256SUMS",
        ),
    });
pub static FIREFOX_NIGHTLY: AppSpec = channel!(FIREFOX_BASE, "firefox-nightly", "Firefox", "Nightly", "Mozilla Firefox",
    Source { kind: Kind::MozillaNightly, fields: &nightly_fields("https://download-installer.cdn.mozilla.net/pub/firefox/nightly/latest-mozilla-central-l10n/") });
pub static FIREFOX_ESR: AppSpec = channel!(FIREFOX_BASE, "firefox-esr", "Firefox", "ESR", "Mozilla Firefox",
    Source { kind: Kind::Mozilla, fields: &mozilla_fields("https://download.mozilla.org/?product=firefox-esr-latest-ssl&os=win64&lang={lang}", FIREFOX_SUMS) });

pub static LIBREWOLF: AppSpec = AppSpec {
    key: "librewolf",
    category: Category::Firefox,
    folder_name: "LibreWolf",
    app_title: "LibreWolf Portable Updater",
    heading: "LibreWolf  ·  x64",
    app_name: "LibreWolf",
    short_name: "LibreWolf",
    exe_name: "librewolf.exe",
    state_filename: "librewolf-portable.json",
    source: Source { kind: Kind::LibreWolf, fields: &github_fields("https://librewolf.dev/api/v1/repos/librewolf/bsys6/releases?limit=10", "-windows-x86_64-package.zip") },
    install_kind: InstallKind::Zip,
    profile_style: ProfileStyle::Mozilla,
    ..BASE
};

pub static WATERFOX: AppSpec = AppSpec {
    key: "waterfox",
    category: Category::Firefox,
    folder_name: "Waterfox",
    app_title: "Waterfox Portable Updater",
    heading: "Waterfox  ·  x64",
    app_name: "Waterfox",
    short_name: "Waterfox",
    exe_name: "waterfox.exe",
    state_filename: "waterfox-portable.json",
    source: Source {
        kind: Kind::Waterfox,
        fields: &waterfox_fields(
            "https://api.github.com/repos/BrowserWorks/waterfox/releases?per_page=10",
            "https://cdn.waterfox.com/waterfox/releases/{version}/WINNT_x86_64/Waterfox%20Setup%20{version}.exe",
        ),
    },
    profile_style: ProfileStyle::Mozilla,
    ..BASE
};

const ZEN_BASE: AppSpec = AppSpec {
    key: "zen",
    category: Category::Firefox,
    folder_name: "Zen",
    app_title: "Zen Portable Updater",
    heading: "Zen Browser  ·  Release  ·  x64",
    app_name: "Zen",
    short_name: "Zen",
    exe_name: "zen.exe",
    state_filename: "zen-portable.json",
    source: Source { kind: Kind::GitHub, fields: &github_fields("https://api.github.com/repos/zen-browser/desktop/releases?per_page=10", "zen.installer.exe") },
    profile_style: ProfileStyle::Mozilla,
    ..BASE
};
pub static ZEN: AppSpec = ZEN_BASE;
pub static ZEN_TWILIGHT: AppSpec = channel!(ZEN_BASE, "zen-twilight", "Zen", "Twilight", "Zen Browser",
    Source { kind: Kind::GitHubRolling, fields: &github_fields("https://api.github.com/repos/zen-browser/desktop/releases/tags/twilight-1", "zen.installer.exe") });

const FLOORP_URL: &str = "https://api.github.com/repos/Floorp-Projects/Floorp/releases?per_page=30";
const FLOORP_BASE: AppSpec = AppSpec {
    key: "floorp",
    category: Category::Firefox,
    folder_name: "Floorp",
    app_title: "Floorp Portable Updater",
    heading: "Floorp  ·  Release  ·  x64",
    app_name: "Floorp",
    short_name: "Floorp",
    exe_name: "floorp.exe",
    state_filename: "floorp-portable.json",
    source: Source { kind: Kind::GitHub, fields: &github_fields(FLOORP_URL, "floorp-windows-x86_64.installer.exe") },
    profile_style: ProfileStyle::Mozilla,
    ..BASE
};
pub static FLOORP: AppSpec = FLOORP_BASE;
// Die exe heißt hier anders
pub static FLOORP_DAYLIGHT: AppSpec = AppSpec {
    exe_name: "floorp-daylight.exe",
    ..channel!(FLOORP_BASE, "floorp-daylight", "Floorp", "Daylight", "Floorp",
        Source { kind: Kind::GitHubPreview, fields: &github_fields(FLOORP_URL, "floorp-daylight-windows-x86_64.installer.exe") })
};

const THUNDERBIRD_BASE: AppSpec = AppSpec {
    key: "thunderbird",
    category: Category::Mail,
    folder_name: "Thunderbird",
    app_title: "Thunderbird Portable Updater",
    heading: "Mozilla Thunderbird  ·  Release  ·  x64",
    app_name: "Thunderbird",
    short_name: "Thunderbird",
    exe_name: "thunderbird.exe",
    state_filename: "thunderbird-portable.json",
    // Mozilla schreibt den Produktnamen hier groß, bei ESR klein
    source: Source { kind: Kind::Mozilla, fields: &mozilla_fields("https://download.mozilla.org/?product=Thunderbird-latest&os=win64&lang={lang}", THUNDERBIRD_SUMS) },
    profile_style: ProfileStyle::Mozilla,
    // Verhindert, dass ein bereits laufendes Thunderbird die Anfrage übernimmt.
    default_extra_args: &["-no-remote"],
    ..BASE
};
pub static THUNDERBIRD: AppSpec = THUNDERBIRD_BASE;
pub static THUNDERBIRD_BETA: AppSpec = channel!(THUNDERBIRD_BASE, "thunderbird-beta", "Thunderbird", "Beta", "Mozilla Thunderbird",
    Source { kind: Kind::Mozilla, fields: &mozilla_fields("https://download.mozilla.org/?product=Thunderbird-beta-latest&os=win64&lang={lang}", THUNDERBIRD_SUMS) });
pub static THUNDERBIRD_DAILY: AppSpec = channel!(THUNDERBIRD_BASE, "thunderbird-daily", "Thunderbird", "Daily", "Mozilla Thunderbird",
    Source { kind: Kind::MozillaNightly, fields: &nightly_fields("https://download-installer.cdn.mozilla.net/pub/thunderbird/nightly/latest-comm-central-l10n/") });
pub static THUNDERBIRD_ESR: AppSpec = channel!(THUNDERBIRD_BASE, "thunderbird-esr", "Thunderbird", "ESR", "Mozilla Thunderbird",
    Source { kind: Kind::Mozilla, fields: &mozilla_fields("https://download.mozilla.org/?product=thunderbird-esr-latest&os=win64&lang={lang}", THUNDERBIRD_SUMS) });

/// Eine Hauptzeile und die Kanäle unter ihrem Pfeil.
pub struct Family {
    pub main: &'static AppSpec,
    pub channels: &'static [&'static AppSpec],
}

/// Alles in der Reihenfolge der Übersicht, je Gruppe beisammen.
pub static FAMILIES: [Family; 14] = [
    Family { main: &BRAVE, channels: &[&BRAVE_BETA, &BRAVE_NIGHTLY] },
    Family { main: &CHROME, channels: &[&CHROME_BETA, &CHROME_DEV, &CHROME_CANARY] },
    Family { main: &CHROMIUM, channels: &[] },
    Family { main: &UNGOOGLED, channels: &[] },
    Family { main: &IRON, channels: &[] },
    Family { main: &EDGE, channels: &[&EDGE_BETA, &EDGE_DEV, &EDGE_CANARY] },
    Family { main: &OPERA, channels: &[&OPERA_GX, &OPERA_DEVELOPER] },
    Family { main: &VIVALDI, channels: &[&VIVALDI_SNAPSHOT] },
    Family { main: &FIREFOX, channels: &[&FIREFOX_BETA, &FIREFOX_DEVEDITION, &FIREFOX_NIGHTLY, &FIREFOX_ESR] },
    Family { main: &LIBREWOLF, channels: &[] },
    Family { main: &WATERFOX, channels: &[] },
    Family { main: &ZEN, channels: &[&ZEN_TWILIGHT] },
    Family { main: &FLOORP, channels: &[&FLOORP_DAYLIGHT] },
    Family { main: &THUNDERBIRD, channels: &[&THUNDERBIRD_BETA, &THUNDERBIRD_DAILY, &THUNDERBIRD_ESR] },
];

/// Hauptzeilen und Kanäle, jede Hauptzeile vor ihren Kanälen.
pub fn all() -> impl Iterator<Item = &'static AppSpec> {
    FAMILIES.iter().flat_map(|f| std::iter::once(f.main).chain(f.channels.iter().copied()))
}

/// Die Hauptzeile von `spec` und ihre Kanäle.
pub fn family(spec: &AppSpec) -> impl Iterator<Item = &'static AppSpec> {
    let folder = spec.folder_name;
    all().filter(move |s| s.folder_name == folder)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn umfang_und_reihenfolge() {
        let mains: Vec<&str> = FAMILIES.iter().map(|f| f.main.key).collect();
        assert_eq!(mains, ["brave", "chrome", "chromium-stable", "chromium", "iron", "edge", "opera", "vivaldi", "firefox", "librewolf", "waterfox", "zen", "floorp", "thunderbird"]);
        assert_eq!(all().count(), 14 + 20);
        let mut groups: Vec<&str> = all().map(|s| s.category.title()).collect();
        groups.dedup();
        assert_eq!(groups, ["Browser Apps (Chromium)", "Browser Apps (Firefox)", "Mail Apps"], "jede Überschrift einmal, Kanäle bei ihrer Hauptzeile");
        assert!(FAMILIES.iter().all(|f| f.main.channel.is_none() && f.channels.iter().all(|c| c.channel.is_some() && c.folder_name == f.main.folder_name)));
    }

    /// Kein Kanal darf Programm, Profil, Konfiguration oder Arbeitsordner eines anderen erwischen.
    #[test]
    fn keine_pfade_doppelt() {
        let mut seen = HashSet::new();
        let mut keys = HashSet::new();
        for s in all() {
            assert!(keys.insert(s.key), "{}", s.key);
            for part in [s.install_dirname, s.default_profile, s.config_filename, s.temp_dirname].iter().chain(s.starters) {
                assert!(seen.insert(format!("{}\\{part}", s.folder_name).to_lowercase()), "{}: {part}", s.key);
            }
        }
    }

    #[test]
    fn kanalnamen() {
        let b = &BRAVE_BETA;
        assert_eq!((b.folder_name, b.install_dirname, b.default_profile, b.config_filename), ("Brave", "Beta", "Profile Beta", "launcher Beta.json"));
        assert_eq!((b.temp_dirname, b.state_filename, b.exe_name, b.app_name), (".tmp Beta", "brave-portable.json", "brave.exe", "Brave Beta"));
        assert_eq!(b.starters, ["Brave Beta Portable.exe"]);
        assert_eq!(FIREFOX_DEVEDITION.install_dirname, "Developer Edition");
        assert_eq!(OPERA_GX.starters, ["Opera GX Portable.exe"]);
        assert_eq!(OPERA_GX.remove_after_install, ["opera_gx_splash.exe"]);
        assert_eq!(THUNDERBIRD_DAILY.default_extra_args, ["-no-remote"]);
        assert_eq!((FLOORP.exe_name, FLOORP_DAYLIGHT.exe_name, FLOORP_DAYLIGHT.install_dirname), ("floorp.exe", "floorp-daylight.exe", "Daylight"));
    }

    #[test]
    fn familie() {
        let keys = |s: &AppSpec| family(s).map(|s| s.key).collect::<Vec<_>>();
        assert_eq!(keys(&OPERA), ["opera", "opera-gx", "opera-developer"]);
        assert_eq!((keys(&CHROMIUM), keys(&UNGOOGLED)), (vec!["chromium-stable"], vec!["chromium"]));
    }

    /// Bestehende Installationen und Verknüpfungen hängen an diesen Namen.
    #[test]
    fn stable_bleibt() {
        for (s, folder, exe, state) in [
            (&BRAVE, "Brave", "brave.exe", "brave-portable.json"),
            (&CHROME, "Chrome", "chrome.exe", "chrome-portable.json"),
            (&EDGE, "Edge", "msedge.exe", "edge-portable.json"),
            (&OPERA, "Opera", "opera.exe", "opera-portable.json"),
            (&FIREFOX, "Firefox", "firefox.exe", "firefox-portable.json"),
            (&THUNDERBIRD, "Thunderbird", "thunderbird.exe", "thunderbird-portable.json"),
        ] {
            assert_eq!((s.folder_name, s.exe_name, s.state_filename), (folder, exe, state));
            assert_eq!((s.install_dirname, s.default_profile, s.config_filename, s.temp_dirname), ("App", "Profile", "launcher.json", ".tmp"));
            assert!(s.starters.is_empty(), "liegt im Paket schon am Platz");
        }
    }

    #[test]
    fn ungoogled_zieht_um() {
        assert_eq!((UNGOOGLED.folder_name, UNGOOGLED.state_filename), ("Ungoogled Chromium", "chromium-portable.json"));
        assert_eq!((CHROMIUM.folder_name, CHROMIUM.state_filename), ("Chromium", "chromium-stable-portable.json"));
        assert_eq!(CHROMIUM.foreign_state, Some(UNGOOGLED.state_filename));
        assert!(all().filter(|s| s.foreign_state.is_some()).count() == 1);
    }

    /// Ohne Prüfsumme nur mit Signatur.
    #[test]
    fn jede_quelle_ist_pruefbar() {
        for s in all() {
            assert_eq!(s.signer.is_some(), s.source.kind.signed(), "{}", s.key);
        }
    }

    #[test]
    fn groups_by_engine() {
        for s in all() {
            let group = match s.profile_style {
                ProfileStyle::Chromium => Category::Chromium,
                ProfileStyle::Mozilla if s.folder_name == "Thunderbird" => Category::Mail,
                ProfileStyle::Mozilla => Category::Firefox,
            };
            assert_eq!(s.category, group, "{}", s.key);
        }
    }

    #[test]
    fn standardwerte_sind_gueltig() {
        for s in all() {
            assert_eq!(s.source.problem(&Default::default()), None, "{}", s.key);
        }
        assert_eq!(EDGE_CANARY.source.fields.len(), 2);
    }

    /// Was mit der Installation kopiert wird, muss das Paket enthalten.
    #[test]
    fn starter_vollstaendig() {
        let script = include_str!("../build.ps1");
        let packed = script.split("$starter = @(").nth(1).and_then(|s| s.split("\n)").next()).unwrap();
        let names: Vec<&str> = all().flat_map(|s| s.starters).copied().collect();
        for name in &names {
            assert!(packed.contains(&format!("Exe = '{name}'")), "{name}");
        }
        assert_eq!(packed.matches("Bin = ").count(), names.len());
    }
}
