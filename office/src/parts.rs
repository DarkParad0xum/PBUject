//! Woraus LibreOffice besteht und was davon jemand abwählen kann. Was hier nicht vorkommt, bleibt immer.

use frameject::i18n::t;
use std::collections::BTreeSet;

/// Sprachen der Oberfläche in LibreOffice 26.8. Kommt eine dazu, bleibt sie im Programm, steht hier aber erst mit der nächsten Fassung.
pub static LANGUAGES: &[&str] = &[
    "ab", "af", "am", "ar", "as", "ast", "be", "bg", "bn", "bn-IN", "bo", "br", "brx", "bs", "ca", "ca-valencia", "ckb", "cs", "cy", "da", "de",
    "dgo", "dsb", "dz", "el", "en-GB", "en-US", "en-ZA", "eo", "es", "et", "eu", "fa", "fi", "fr", "fur", "fy", "ga", "gd", "gl", "gu", "gug", "he",
    "hi", "hr", "hsb", "hu", "hy", "id", "is", "it", "ja", "ka", "kab", "kk", "km", "kmr-Latn", "kn", "ko", "kok", "ks", "lb", "lo", "lt", "lv",
    "mai", "mk", "ml", "mn", "mni", "mr", "my", "nb", "ne", "nl", "nn", "nr", "nso", "oc", "om", "or", "pa-IN", "pl", "pt", "pt-BR", "ro", "ru", "rw",
    "sa-IN", "sat", "sat-Olck", "sd", "si", "sid", "sk", "sl", "sq", "sr", "sr-Latn", "ss", "st", "sv", "sw-TZ", "szl", "ta", "te", "tg", "th", "tl",
    "tn", "tr", "ts", "tt", "ug", "uk", "uz", "ve", "vec", "vi", "xh", "zh-CN", "zh-TW", "zu",
];

/// Wörterbücher in LibreOffice 26.8.
pub static DICTIONARIES: &[&str] = &[
    "af", "an", "ar", "be", "bg", "bn", "bo", "br", "bs", "ca", "ckb", "cs", "da", "de", "el", "en", "eo", "es", "et", "fa", "fr", "gd", "gl", "gu",
    "he", "hi", "hr", "hu", "id", "is", "it", "ko", "lo", "lt", "lv", "mn", "ne", "nl", "no", "oc", "pl", "pt-BR", "pt-PT", "ro", "ru", "si", "sk",
    "sl", "sq", "sr", "sv", "te", "th", "tr", "uk", "vi", "zu",
];

/// Gruppen neben Sprachen und Wörterbüchern.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Part {
    Fonts,
    Icons,
    Extras,
    Python,
    PdfImport,
    Tabbed,
    Gallery,
    Macros,
    Base,
    Templates,
    Extensions,
    Filters,
    Math,
    Explorer,
    Palettes,
    Accessibility,
}

use Part::*;

/// Muster je Gruppe, `*` steht für beliebig viele Zeichen. Die erste passende Zeile gilt.
///
/// `presets`, `program/uno.ini` und `program/ifbclient.dll` fehlen hier mit Absicht: ohne sie startet LibreOffice nicht.
const PATTERNS: &[(Part, &[&str])] = &[
    (Fonts, &["Fonts/*"]),
    (Icons, &["share/config/images_breeze*", "share/config/images_colibre_*svg.zip", "share/config/images_elementary*", "share/config/images_karasa*", "share/config/images_sifr*", "share/config/images_sukapura*"]),
    (
        Extras,
        &[
            "help/*",
            "share/config/images_helpimg.zip",
            "readmes/*",
            "System/*",
            "CREDITS.fodt",
            "LICENSE.html",
            "update-settings.ini",
            "program/gengal.exe",
            "program/mar.exe",
            "program/odbcconfig.exe",
            "program/regview.exe",
            "program/sweb.exe",
            "program/uno.exe",
            "program/unoinfo.exe",
            "program/unopkg.*",
            "program/update_service.exe",
            "program/updater.exe",
            // Schlüssel statt Texten, für Übersetzer
            "share/registry/Langpack-qtz.xcd",
            "share/registry/res/*_qtz.xcd",
        ],
    ),
    (Python, &["program/python*", "program/pyuno*", "program/services/*py*.rdb", "program/access2base.py", "program/mailmerge.py", "program/msgbox.py", "program/officehelper.py", "share/Scripts/python/*", "share/registry/librelogo.xcd"]),
    (PdfImport, &["share/xpdfimport/*", "program/xpdfimport.exe", "program/pdfimportlo.dll", "share/registry/pdfimport.xcd"]),
    (Tabbed, &["share/config/soffice.cfg/*notebookbar*"]),
    (Gallery, &["share/gallery/*"]),
    (
        Base,
        &[
            "program/sbase.exe",
            "program/dbplo.dll",
            "program/abplo.dll",
            "program/hsqldb.dll",
            "program/postgresql-sdbc*",
            "program/services/postgresql-sdbc.rdb",
            "share/firebird/*",
            "share/registry/base.xcd",
            "share/registry/postgresql.xcd",
            "share/registry/reportbuilder.xcd",
            "share/config/soffice.cfg/dbaccess/*",
            "share/config/soffice.cfg/modules/db*",
            "program/classes/*hsqldb*",
            "program/classes/reportbuilder*",
            "program/classes/flow-engine*",
            "program/classes/flute*",
            "program/classes/sac.jar",
            "program/classes/libbase-*",
            "program/classes/libfonts-*",
            "program/classes/libformula-*",
            "program/classes/liblayout*",
            "program/classes/libloader-*",
            "program/classes/librepository-*",
            "program/classes/libserializer-*",
            "program/classes/libxml-*",
        ],
    ),
    (Macros, &["program/classes/*", "program/services/scriptprovider*", "program/java*", "program/JREProperties.class", "program/wizards/*", "share/Scripts/*", "share/basic/*", "share/wizards/*"]),
    (Templates, &["share/template/common/*", "share/template/wizard/*", "share/labels/*"]),
    (Extensions, &["share/extensions/wiki-publisher/*", "share/extensions/nlpsolver/*"]),
    (Filters, &["share/xslt/*", "share/registry/xsltfilter.xcd"]),
    (Math, &["program/smath.exe", "program/smlo.dll", "program/smdlo.dll", "share/registry/math.xcd", "share/config/soffice.cfg/modules/smath/*"]),
    (Explorer, &["program/shlxthdl/*", "program/spsupp*"]),
    (Palettes, &["share/palette/*"]),
    (Accessibility, &["program/UAccCOM.dll", "program/winaccessibility.dll"]),
];

/// Wo der Sprachcode im Pfad steht: davor, dahinter.
const BY_LANGUAGE: &[(&str, &str)] = &[
    ("program/resource/", "/"),
    ("share/autotext/", "/"),
    ("share/registry/Langpack-", ".xcd"),
    ("share/registry/res/fcfg_langpack_", ".xcd"),
    ("share/registry/res/registry_", ".xcd"),
    ("share/registry/ctlseqcheck_", ".xcd"),
    ("share/registry/ctl_", ".xcd"),
    ("share/registry/cjk_", ".xcd"),
    ("readmes/readme_", ".txt"),
    ("share/autocorr/acor_", ".dat"),
    ("share/wizards/resources_", ".properties"),
    ("share/Scripts/python/LibreLogo/LibreLogo_", ".properties"),
    ("share/template/common/l10n/", "_ott"),
    ("share/wordbook/", ".dic"),
    ("share/fingerprint/", ".lm"),
    ("share/numbertext/", ".sor"),
];

/// Hier liegt auch einiges für Sprachen, die keine Oberfläche haben. Das zählt zum Beiwerk.
const MORE_LANGUAGES: &[&str] = &["share/fingerprint/", "share/numbertext/", "share/autocorr/", "share/autotext/"];
/// In diesem Ordner sucht LibreOffice in jeder Sprache. `Roman.sor` und `Suzhou.sor` gehören nicht dazu: 26.8.4 rechnet ohne sie genauso.
const SHARED: &[&str] = &["common"];

/// Englisch steckt im Programm und lässt sich nicht abwählen.
pub const ENGLISH: &str = crate::language::ENGLISH;

impl Part {
    /// Reihenfolge wie im Fenster, nach Größe.
    pub const ALL: [Part; 16] = [Icons, Fonts, Python, Extras, PdfImport, Tabbed, Gallery, Macros, Base, Templates, Extensions, Filters, Math, Explorer, Palettes, Accessibility];

    /// Name in `LibreOffice.json`, nie ändern.
    pub fn key(self) -> &'static str {
        match self {
            Fonts => "schriften",
            Icons => "symbole",
            Extras => "zubehoer",
            Python => "python",
            PdfImport => "pdf",
            Tabbed => "registerkarten",
            Gallery => "galerie",
            Macros => "makros",
            Base => "base",
            Templates => "vorlagen",
            Extensions => "erweiterungen",
            Filters => "filter",
            Math => "math",
            Explorer => "explorer",
            Palettes => "farben",
            Accessibility => "bedienungshilfen",
        }
    }

    pub fn from_key(key: &str) -> Option<Part> {
        Part::ALL.into_iter().find(|p| p.key() == key)
    }

    pub fn title(self) -> &'static str {
        match self {
            Fonts => t("Mitgelieferte Schriften", "Bundled fonts"),
            Icons => t("Weitere Symbolsätze", "More icon sets"),
            Extras => t("Hilfsprogramme und Beiwerk", "Tools and extras"),
            Python => t("Python", "Python"),
            PdfImport => t("PDF-Import", "PDF import"),
            Tabbed => t("Ansicht mit Registerkarten", "Tabbed user interface"),
            Gallery => t("Galerie", "Gallery"),
            Macros => t("Makros und Java", "Macros and Java"),
            Base => t("Base (Datenbanken)", "Base (databases)"),
            Templates => t("Vorlagen und Etiketten", "Templates and labels"),
            Extensions => t("MediaWiki Publisher und Solver", "MediaWiki Publisher and Solver"),
            Filters => t("Seltene Dateiformate", "Rare file formats"),
            Math => t("Math (Formeln)", "Math (formulas)"),
            Explorer => t("Einbindung in den Explorer", "Explorer integration"),
            Palettes => t("Farbpaletten", "Color palettes"),
            Accessibility => t("Bedienungshilfen", "Accessibility"),
        }
    }

    /// Was ohne diese Gruppe fehlt.
    pub fn missing(self) -> &'static str {
        match self {
            Fonts => t("Ersatz für Calibri, Cambria, Arial, Times und andere. Ohne ihn sehen Dokumente anders aus, wenn Windows die Schrift nicht hat.", "Replacements for Calibri, Cambria, Arial, Times and others. Without them documents look different if Windows lacks the font."),
            Icons => t("Alle Symbole außer Colibre hell und dunkel, das ist der Standard.", "All icons except Colibre light and dark, which is the standard."),
            Extras => t("Werkzeuge für die Konsole, Liesmich-Dateien, Bilder der Hilfe, der eigene Updater, Spracherkennung für Sprachen ohne eigene Oberfläche. Die Hilfe öffnet sich weiterhin im Browser.", "Console tools, readme files, help images, the built-in updater, language detection for languages without a user interface. The help still opens in the browser."),
            Python => t("Erweiterungen und Makros in Python, Serienbriefe per E-Mail.", "Extensions and macros in Python, mail merge by e-mail."),
            PdfImport => t("PDF-Dateien in Draw öffnen. Als PDF speichern geht weiterhin.", "Opening PDF files in Draw. Saving as PDF still works."),
            Tabbed => t("Die Oberfläche mit Registerkarten. Menü und Symbolleisten bleiben.", "The user interface with tabs. The menu and toolbars remain."),
            Gallery => t("Mitgelieferte Bilder zum Einfügen.", "Bundled pictures to insert."),
            Macros => t("Mitgelieferte Makros, Assistenten und Erweiterungen in Java.", "Bundled macros, wizards and extensions in Java."),
            Base => t("Das Programm für Datenbanken.", "The database program."),
            Templates => t("Mitgelieferte Vorlagen und Etikettenmaße.", "Bundled templates and label sizes."),
            Extensions => t("Die beiden mitgelieferten Erweiterungen.", "The two bundled extensions."),
            Filters => t("DocBook, XHTML und andere Formate über XSLT.", "DocBook, XHTML and other formats based on XSLT."),
            Math => t("Achtung: Dokumente mit Formeln verlieren diese beim Speichern.", "Caution: documents with formulas lose them when saved."),
            Explorer => t("Vorschau und Eigenschaften von Dokumenten im Explorer.", "Previews and properties of documents in Explorer."),
            Palettes => t("Zusätzliche Farben zur Auswahl.", "Additional colors to choose from."),
            Accessibility => t("Vorlesen durch Screenreader.", "Reading aloud by screen readers."),
        }
    }
}

/// Einfacher Vergleich mit `*`, Groß- und Kleinschreibung zählt.
fn matches(pattern: &str, path: &str) -> bool {
    let mut parts = pattern.split('*');
    let Some(mut rest) = path.strip_prefix(parts.next().unwrap_or_default()) else { return false };
    let mut parts = parts.peekable();
    if parts.peek().is_none() {
        return rest.is_empty();
    }
    while let Some(p) = parts.next() {
        if parts.peek().is_none() {
            return rest.ends_with(p);
        }
        let Some(at) = rest.find(p) else { return false };
        rest = &rest[at + p.len()..];
    }
    true
}

pub fn part(path: &str) -> Option<Part> {
    let listed = PATTERNS.iter().find(|(_, all)| all.iter().any(|p| matches(p, path))).map(|(part, _)| *part);
    listed.or_else(|| {
        let code = MORE_LANGUAGES.iter().any(|f| path.starts_with(f)).then(|| language_code(path))??;
        (!SHARED.contains(&code.as_str()) && owners(&code).is_empty()).then_some(Extras)
    })
}

/// `pt_BR`, `sr@latin` und `ca@valencia` heißen anderswo im Paket `pt-BR`, `sr-Latn` und `ca-valencia`.
fn code(raw: &str) -> String {
    raw.replace("@latin", "-Latn").replace(['_', '@'], "-")
}

/// Sprachcode im Pfad, wenn die Datei zu einer Sprache gehört.
fn language_code(path: &str) -> Option<String> {
    BY_LANGUAGE.iter().find_map(|(before, after)| {
        let rest = path.strip_prefix(before)?;
        rest.split_once(after).map(|(c, _)| code(c))
    })
}

/// Sprachen der Oberfläche, zu denen ein Code gehört: `de-DE` zu `de`, `sr-Latn-RS` zu `sr-Latn`, `en-AU` zu allen
/// englischen. Leer bei allem, was hier nicht bekannt ist.
fn owners(code: &str) -> Vec<&'static str> {
    match code {
        "no" => return vec!["nb", "nn"],
        "sh" => return vec!["bs", "sr-Latn"],
        _ => {}
    }
    let find = |c: &str| LANGUAGES.iter().copied().find(|l| *l == c);
    let mut short = code;
    loop {
        if let Some(l) = find(short) {
            return vec![l];
        }
        match short.rsplit_once('-') {
            Some((front, _)) => short = front,
            None => break,
        }
    }
    LANGUAGES.iter().copied().filter(|l| l.split('-').next() == Some(short) && l.len() > short.len()).collect()
}

fn dictionary(path: &str) -> Option<&str> {
    path.strip_prefix("share/extensions/dict-")?.split_once('/').map(|(c, _)| c)
}

/// Das Wörterbuch zu einer Sprache der Oberfläche.
pub fn dictionary_for(language: &str) -> Option<&'static str> {
    let main = language.split('-').next().unwrap_or_default();
    let usual = match main {
        "nb" | "nn" => "no",
        "pt" => "pt-PT",
        _ => main,
    };
    let find = |c: &str| DICTIONARIES.iter().copied().find(|d| *d == c);
    find(language).or_else(|| find(usual))
}

/// Gemerkt wird, was fehlt, nicht was bleibt: was eine neue Version von LibreOffice mitbringt, bleibt damit von selbst.
#[derive(Clone, Default, PartialEq, Eq, Debug)]
pub struct Dropped {
    pub parts: BTreeSet<Part>,
    pub ui: BTreeSet<String>,
    pub dicts: BTreeSet<String>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Preset {
    Full,
    Reduced,
    Minimal,
}

impl Preset {
    pub const ALL: [Preset; 3] = [Preset::Full, Preset::Reduced, Preset::Minimal];

    pub fn title(self) -> &'static str {
        match self {
            Preset::Full => t("Vollständig", "Complete"),
            Preset::Reduced => t("Reduziert", "Reduced"),
            Preset::Minimal => t("Minimal", "Minimal"),
        }
    }
}

impl Dropped {
    /// `language` ist die Sprache, in der LibreOffice laufen soll.
    pub fn preset(preset: Preset, language: &str) -> Dropped {
        let parts: &[Part] = match preset {
            Preset::Full => return Dropped::default(),
            Preset::Reduced => &[Icons, Extras],
            Preset::Minimal => &[Icons, Extras, Python, PdfImport, Tabbed, Gallery, Macros, Base, Templates, Extensions, Filters, Explorer, Palettes],
        };
        let dict = dictionary_for(language);
        Dropped {
            parts: parts.iter().copied().collect(),
            ui: LANGUAGES.iter().filter(|l| **l != language && **l != ENGLISH).map(|l| l.to_string()).collect(),
            dicts: DICTIONARIES.iter().filter(|d| Some(**d) != dict && **d != "en").map(|d| d.to_string()).collect(),
        }
    }

    /// `None`: eigene Auswahl
    pub fn as_preset(&self, language: &str) -> Option<Preset> {
        Preset::ALL.into_iter().find(|p| Dropped::preset(*p, language) == *self)
    }

    fn keeps_language(&self, l: &str, language: &str) -> bool {
        l == language || l == ENGLISH || !self.ui.contains(l)
    }

    /// Kommt die Datei auf die Platte? Die laufende Sprache bleibt immer, auch wenn sie abgewählt ist.
    pub fn keeps(&self, path: &str, language: &str) -> bool {
        if part(path).is_some_and(|p| self.parts.contains(&p)) {
            return false;
        }
        if let Some(d) = dictionary(path) {
            return !self.dicts.contains(d);
        }
        let Some(code) = language_code(path) else { return true };
        let owners = owners(&code);
        owners.is_empty() || owners.iter().any(|l| self.keeps_language(l, language))
    }

    /// Liegen mit beiden Angaben dieselben Dateien auf der Platte? Dann genügt es, die Voreinstellungen neu zu schreiben.
    pub fn same_files(&self, language: &str, other: &Dropped, other_language: &str) -> bool {
        self.parts == other.parts && self.dicts == other.dicts && LANGUAGES.iter().all(|l| self.keeps_language(l, language) == other.keeps_language(l, other_language))
    }
}

/// Größen aus LibreOffice 26.8.4 in Bytes, `python 40000000`. Schreibt der Test `groessen_stimmen` mit
/// `OFFICE_GROESSEN=1` neu.
fn sizes() -> impl Iterator<Item = (&'static str, u64)> {
    include_str!("../assets/groessen.txt").lines().filter_map(|l| l.split_once(' ')).filter_map(|(k, n)| Some((k, n.trim().parse().ok()?)))
}

fn size(kind: &str, key: &str) -> u64 {
    sizes().find(|(k, _)| k.split_once(':') == Some((kind, key))).map_or(0, |s| s.1)
}

pub fn part_size(part: Part) -> u64 {
    size("teil", part.key())
}

pub fn language_size(code: &str) -> u64 {
    size("sprache", code)
}

pub fn dictionary_size(code: &str) -> u64 {
    size("buch", code)
}

impl Dropped {
    /// Ungefähre Größe auf der Platte.
    pub fn estimate(&self, language: &str) -> u64 {
        let gone: u64 = sizes()
            .filter(|(k, _)| match k.split_once(':') {
                Some(("teil", p)) => Part::from_key(p).is_some_and(|p| self.parts.contains(&p)),
                Some(("sprache", l)) => !self.keeps_language(l, language),
                Some(("buch", d)) => self.dicts.contains(d),
                _ => false,
            })
            .map(|s| s.1)
            .sum();
        size("alles", "zusammen").saturating_sub(gone)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    fn files() -> impl Iterator<Item = (u64, &'static str)> {
        include_str!("../tests/fixtures/dateien-26.8.4.txt").lines().map(|l| l.split_once(' ').unwrap()).map(|(n, p)| (n.parse().unwrap(), p))
    }

    fn everything() -> Dropped {
        let all = |l: &[&str]| l.iter().map(|s| s.to_string()).collect();
        Dropped { parts: Part::ALL.into(), ui: all(LANGUAGES), dicts: all(DICTIONARIES) }
    }

    #[test]
    fn nichts_abgewaehlt_heisst_alles_bleibt() {
        assert!(files().all(|(_, f)| Dropped::default().keeps(f, "de")));
        assert_eq!(files().count(), 19423);
    }

    #[test]
    fn ohne_diese_dateien_startet_es_nicht() {
        let d = everything();
        for f in ["program/uno.ini", "program/ifbclient.dll", "program/soffice.bin", "program/mergedlo.dll", "share/registry/main.xcd", "program/bootstrap.ini", "System64/vcruntime140.dll", "license.txt", "NOTICE"] {
            assert!(files().any(|(_, p)| p == f) && d.keeps(f, "de"), "{f}");
        }
        assert!(files().filter(|(_, f)| f.starts_with("presets/") || f.starts_with("program/resource/common/")).all(|(_, f)| d.keeps(f, "de")));
        // E-Mail aus LibreOffice und digitale Unterschriften sind keine Hilfsprogramme
        assert!(d.keeps("program/senddoc.exe", "de") && d.keeps("program/gpgme-w32spawn.exe", "de"));
        // Die Sprache, in der LibreOffice läuft, lässt sich nie abwählen, Englisch auch nicht
        assert!(d.keeps("program/resource/de/LC_MESSAGES/sw.mo", "de") && !d.keeps("program/resource/fr/LC_MESSAGES/sw.mo", "de"));
        assert!(d.keeps("share/registry/Langpack-en-US.xcd", "de") && !d.keeps("share/registry/Langpack-en-GB.xcd", "de"));
    }

    #[test]
    fn unbekanntes_bleibt() {
        let d = everything();
        for f in ["program/resource/tlh/LC_MESSAGES/sw.mo", "share/extensions/dict-tlh/tlh.dic", "program/neu.dll", "neu/x.txt", "share/registry/Langpack-tlh.xcd", "share/wordbook/technical.dic", "share/fingerprint/fpdb.conf"] {
            assert!(d.keeps(f, "de"), "{f}");
        }
    }

    #[test]
    fn reduziert_auf_franzoesisch() {
        let d = Dropped::preset(Preset::Reduced, "fr");
        for f in ["program/resource/fr/LC_MESSAGES/sw.mo", "share/extensions/dict-fr/fr.dic", "share/extensions/dict-en/en_US.dic", "share/registry/Langpack-fr.xcd", "share/autocorr/acor_fr.dat", "program/smlo.dll", "Fonts/Carlito-Regular.ttf", "share/config/images_colibre.zip", "share/config/images_colibre_dark.zip"] {
            assert!(d.keeps(f, "fr"), "{f}");
        }
        for f in ["program/resource/de/LC_MESSAGES/sw.mo", "share/extensions/dict-de/de_DE_frami.dic", "share/config/images_sifr.zip", "share/config/images_colibre_svg.zip", "share/registry/ctl_ar.xcd", "share/registry/cjk_ja.xcd", "help/index.html"] {
            assert!(!d.keeps(f, "fr"), "{f}");
        }
    }

    /// Spracherkennung, Zahlwörter und AutoKorrektur gehören zu ihrer Sprache. Hat die keine Oberfläche, zählen sie zum Beiwerk.
    #[test]
    fn minimal_hat_keine_sprachreste() {
        let d = Dropped::preset(Preset::Minimal, "de");
        let left = |folder: &str| files().filter_map(|(_, f)| f.strip_prefix(folder).filter(|_| d.keeps(f, "de"))).collect::<Vec<_>>();
        assert_eq!(left("share/fingerprint/"), ["de.lm", "en.lm", "fpdb.conf"]);
        assert_eq!(left("share/numbertext/"), ["de.sor", "en.sor"]);
        assert_eq!(left("share/autocorr/"), ["acor_de.dat", "acor_en-AU.dat", "acor_en-US.dat"]);
        assert!(!files().any(|(_, f)| f.starts_with("share/registry/") && f.contains("qtz") && d.keeps(f, "de")), "Testsprache für Übersetzer");
        // Diese Ordner bringt das Paket leer mit. In "common" sucht LibreOffice in jeder Sprache.
        for l in ["ab", "ckb", "fur", "hy", "qtz", "sat-Olck", "tl"] {
            assert!(!d.keeps(&format!("share/autotext/{l}/"), "de"), "{l}");
        }
        assert!(d.keeps("share/autotext/common/", "de") && d.keeps("share/uno_packages/cache/", "de"));
        // Wer nur Französisch abwählt, behält den Rest
        let french = Dropped { ui: ["fr".to_string()].into(), ..Default::default() };
        let gone: Vec<_> = files().map(|(_, f)| f).filter(|f| (f.starts_with("share/fingerprint/") || f.starts_with("share/numbertext/")) && !french.keeps(f, "de")).collect();
        assert_eq!(gone, ["share/fingerprint/fr.lm", "share/numbertext/fr.sor"]);
    }

    #[test]
    fn norwegisch_und_serbisch_behalten_ihre_zahlwoerter() {
        for (l, f) in [("nb", "no"), ("nn", "no"), ("sr-Latn", "sh"), ("bs", "sh"), ("zh-CN", "zh"), ("sr", "sr"), ("hu", "hu_Hung")] {
            let f = format!("share/numbertext/{f}.sor");
            assert!(Dropped::preset(Preset::Minimal, l).keeps(&f, l), "{l}: {f}");
            assert!(!Dropped::preset(Preset::Minimal, "de").keeps(&f, "de"), "de: {f}");
        }
    }

    #[test]
    fn schreibweisen_der_sprachen() {
        let only = |l: &str| Dropped::preset(Preset::Reduced, l);
        for (l, files) in [
            ("pt-BR", ["program/resource/pt_BR/x.mo", "share/autotext/pt-BR/x", "share/autocorr/acor_pt-BR.dat", "share/extensions/dict-pt-BR/x"]),
            ("pt", ["program/resource/pt/x.mo", "share/autotext/pt/x", "share/autocorr/acor_pt-PT.dat", "share/extensions/dict-pt-PT/x"]),
            ("sr-Latn", ["program/resource/sr@latin/x.mo", "share/autotext/sr-Latn/x", "share/autocorr/acor_sr-Latn-RS.dat", "share/extensions/dict-sr/x"]),
            ("ca-valencia", ["program/resource/ca@valencia/x.mo", "share/autotext/ca-valencia/x", "share/wizards/resources_ca_valencia.properties", "share/extensions/dict-ca/x"]),
            ("nb", ["program/resource/nb/x.mo", "share/autotext/nb/x", "readmes/../nb", "share/extensions/dict-no/x"]),
            ("zh-TW", ["program/resource/zh_TW/x.mo", "share/template/common/l10n/zh_CN_ott_normal.ott/../x", "share/registry/cjk_zh-TW.xcd", "share/autocorr/acor_zh-TW.dat"]),
        ] {
            for f in files.iter().filter(|f| !f.contains("..")) {
                assert!(only(l).keeps(f, l), "{l}: {f}");
                assert!(!only("fr").keeps(f, "fr"), "fr: {f}");
            }
        }
        assert!(!only("pt").keeps("program/resource/pt_BR/x.mo", "pt") && !only("pt-BR").keeps("share/autotext/pt/x", "pt-BR"));
        assert!(!only("sr").keeps("program/resource/sr@latin/x.mo", "sr") && !only("de").keeps("program/resource/dsb/x.mo", "de"));
    }

    /// Jede Sprache der Liste hat Dateien im Paket, und keine Sprache im Paket fehlt in der Liste.
    #[test]
    fn listen_passen_zum_paket() {
        let mut ui: BTreeSet<&str> = BTreeSet::new();
        let mut unknown = BTreeSet::new();
        for (_, f) in files() {
            if let Some(c) = language_code(f) {
                let o = owners(&c);
                if o.is_empty() {
                    unknown.insert(c);
                }
                ui.extend(o);
            }
        }
        assert_eq!(ui.into_iter().collect::<Vec<_>>(), LANGUAGES);
        // Ohne Oberfläche, also Beiwerk
        unknown.retain(|c| !files().any(|(_, f)| language_code(f).as_deref() == Some(c) && part(f) == Some(Extras)));
        assert_eq!(unknown.into_iter().collect::<Vec<_>>(), ["common", "technical"]);
        assert_eq!(files().filter_map(|(_, f)| dictionary(f)).collect::<BTreeSet<_>>().into_iter().collect::<Vec<_>>(), DICTIONARIES);
        for p in Part::ALL {
            assert!(files().any(|(_, f)| part(f) == Some(p)), "{p:?}");
            assert_eq!(Part::from_key(p.key()), Some(p));
        }
    }

    /// Kein Muster läuft ins Leere.
    #[test]
    fn jedes_muster_trifft() {
        for p in PATTERNS.iter().flat_map(|(_, all)| all.iter()) {
            assert!(files().any(|(_, f)| matches(p, f)), "{p}");
        }
    }

    #[test]
    fn groessen_stimmen() {
        let mut all = BTreeMap::from([("alles:zusammen".to_string(), 0u64)]);
        for (n, f) in files() {
            *all.get_mut("alles:zusammen").unwrap() += n;
            let key = if let Some(d) = dictionary(f) {
                format!("buch:{d}")
            } else if let Some([l]) = language_code(f).as_deref().map(owners).as_deref() {
                format!("sprache:{l}")
            } else if let Some(p) = part(f) {
                format!("teil:{}", p.key())
            } else {
                continue;
            };
            *all.entry(key).or_default() += n;
        }
        let text: String = all.iter().map(|(k, n)| format!("{k} {n}\n")).collect();
        let file = concat!(env!("CARGO_MANIFEST_DIR"), "/assets/groessen.txt");
        if std::env::var_os("OFFICE_GROESSEN").is_some() {
            std::fs::write(file, &text).unwrap();
        }
        assert_eq!(std::fs::read_to_string(file).unwrap().replace("\r\n", "\n"), text, "mit OFFICE_GROESSEN=1 neu schreiben");
    }

    #[test]
    fn schaetzung_trifft_die_vorgaben() {
        for (p, low, high) in [(Preset::Full, 1_550, 1_650), (Preset::Reduced, 700, 800), (Preset::Minimal, 580, 680)] {
            let d = Dropped::preset(p, "de");
            let real: u64 = files().filter(|(_, f)| d.keeps(f, "de")).map(|f| f.0).sum();
            println!("{p:?} {} MB, geschätzt {}", real / 1_000_000, d.estimate("de") / 1_000_000);
            assert!((low..high).contains(&(real / 1_000_000)), "{p:?}: {real}");
            assert!(real.abs_diff(d.estimate("de")) < real / 50, "{p:?}");
        }
    }

    #[test]
    fn vorgaben_erkennt_man_wieder() {
        for p in Preset::ALL {
            assert_eq!(Dropped::preset(p, "de").as_preset("de"), Some(p));
        }
        let mut d = Dropped::preset(Preset::Reduced, "de");
        d.parts.insert(Math);
        assert_eq!(d.as_preset("de"), None);
    }

    #[test]
    fn gleiche_dateien() {
        let (full, reduced) = (Dropped::default(), Dropped::preset(Preset::Reduced, "de"));
        assert!(full.same_files("de", &full, "fr"), "Sprachwechsel in der vollständigen Fassung");
        assert!(reduced.same_files("de", &reduced, "de"));
        assert!(!full.same_files("de", &reduced, "de") && !reduced.same_files("de", &full, "de"));
        assert!(!reduced.same_files("de", &reduced, "fr") && !reduced.same_files("de", &Dropped::preset(Preset::Reduced, "fr"), "fr"));
    }
}
