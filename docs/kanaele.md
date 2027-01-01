# Kanäle und Kennungen aller Anwendungen

Umgesetzt sind alle lebenden Kanäle für x64. Diese Datei hält ihre Kennungen, Adressen und Fallstricke fest.

**Stand: live geprüft am 26.12.2026, x64.** Die Versionsnummern sind Belegwerte dieser Prüfung und veralten. Was zählt,
sind die Kennungen und Adressen. Die x86-Kennungen stammen aus einer Aufstellung vom 25.07.2026 und sind ungeprüft.

Übersicht:

| Anwendung | lebt (zusätzlich zu Stable) | tot |
| --- | --- | --- |
| Brave | Beta, Nightly | Dev |
| Chrome | Beta, Dev, Canary | |
| Chromium | (nur ein Kanal) | |
| Ungoogled Chromium | (nur ein Kanal) | |
| Iron | (nur ein Kanal) | |
| Edge | Beta, Dev, Canary | |
| Opera | Developer, GX | Beta |
| Vivaldi | Snapshot | |
| Firefox | Beta, Developer Edition, ESR, Nightly | |
| LibreWolf | (nur ein Kanal) | |
| Waterfox | (nur ein Kanal) | |
| Zen | Twilight | |
| Floorp | Daylight | |
| Thunderbird | Beta, ESR, Daily | |

Alle lebenden Kanäle außer Iron und Vivaldi liefern eine Prüfsumme, SHA-256 oder bei Waterfox SHA-512. Bei Iron und Vivaldi
tritt die digitale Signatur an ihre Stelle.

"Tot" heißt: Der Server antwortet, liefert aber eine Version, die seit Monaten
stillsteht und viele Hauptversionen hinter Stable liegt. Ein Einbau ergäbe keinen
Fehler, sondern still eine uralte Version.

---

## Brave

Omaha, `POST https://updates.bravesoftware.com/service/update2`,
User-Agent `Google Update/1.3.101.0;winhttp`. Anfrage wie in `src/sources/brave.rs`,
die Windows-Version darf leer bleiben. Die App-ID steht in der Anfrage in
geschweiften Klammern.

| Kanal | App-ID | ap x86 | ap x64 | Stand x64 | Status |
| --- | --- | --- | --- | --- | --- |
| **Stable** | `AFE6A462-C574-4B8A-AF43-4CC60DF4563B` | `x86-rel` | **`x64-rel`** | 159.1.101.68 | lebt |
| Beta | `103BD053-949B-43A8-9120-2E424887DE11` | `x86-be` | `x64-be` | 160.1.103.53 | lebt |
| Nightly | `C6CB981E-DB30-4876-8639-109F8933582C` | `x86-ni` | `x64-ni` | 160.1.104.26 | lebt |
| Dev | `CB2150F2-595F-4633-891A-E39720CE0531` | `x86-dev` | `x64-dev` | 119.1.61.87 | **tot** |

Die Version wird gekürzt angezeigt: Brave stellt die Chromium-Hauptversion voran,
`158.1.100.58` entspricht der veröffentlichten `1.100.58`.

GitHub ist keine geeignete Quelle für Braves Versionen: dort wird beim Bauen
getaggt, ausgeliefert wird später (Installer zu neueren Tags antworten mit HTTP 403),
und die meisten Veröffentlichungen sind Nightly-Ausgaben ohne Kanal-Kennzeichen.

---

## Google Chrome

Omaha, `POST https://tools.google.com/service/update2`,
User-Agent `Google Update/1.3.36.152;winhttp`. Anders als bei Brave ist eine
**konkrete Windows-Version** Pflicht (sonst `error-osnotsupported`), dazu
`updater="Omaha"`, `updaterversion` und `domainjoined="0"`, siehe
`src/sources/chrome.rs`.

| Kanal | App-ID | ap x86 | ap x64 | Stand x64 | Status |
| --- | --- | --- | --- | --- | --- |
| **Stable** | `8A69D345-D564-463C-AFF1-A69D9E530F96` | `x86-stable-statsdef_1` | **`x64-stable-statsdef_1`** | 159.0.8154.113 | lebt |
| Beta | `8A69D345-D564-463C-AFF1-A69D9E530F96` | `x86-beta-statsdef_1` | `x64-beta-statsdef_1` | 161.0.8219.4 | lebt |
| Dev | `8A69D345-D564-463C-AFF1-A69D9E530F96` | `x86-dev-statsdef_1` | `x64-dev-statsdef_1` | 162.0.8222.0 | lebt |
| Canary | `4EA16AC7-FD5A-47C3-875B-DBF4A2008C20` | `-statsdef_1` | `x64-canary-statsdef_1` | 162.0.8240.0 | lebt |

Nur Canary hat eine eigene App-ID. Der ap-Wert für Canary x86 trägt **kein**
Architekturpräfix, `-statsdef_1` ist vollständig und richtig.

Alle Kanäle liefern unkomprimierte Installer von 520 bis 750 MB, auf Anfrage gzip-gepackt
(etwa halb so groß), das erledigt `src/download.rs`.

Gegenprobe für Stable, falls einmal Zweifel bestehen:
`https://versionhistory.googleapis.com/v1/chrome/platforms/win64/channels/stable/versions?order_by=version%20desc`

---

## Chromium

Eigene Installer für Windows gibt das Projekt nicht heraus, nur fortlaufende Zwischenstände. Genommen werden die
stabilen Fassungen von Hibbiki, `GET https://api.github.com/repos/Hibbiki/chromium-win64/releases/latest`, Datei
`mini_installer.exe`, SHA-256 im Feld `digest`.

---

## Ungoogled Chromium

GitHub-Releases,
`GET https://api.github.com/repos/ungoogled-software/ungoogled-chromium-windows/releases/latest`.
Nur ein Kanal, Stand 159.0.8154.112-1.1. Die SHA-256 steht im Feld `digest` des Assets.

| Architektur | Archiv |
| --- | --- |
| x86 | `ungoogled-chromium_<version>_windows_x86.zip` |
| **x64** | **`…_windows_x64.zip`** |
| arm64 | `…_windows_arm64.zip` |

Die Version trägt eine eigene Revision: `159.0.8154.112-1.1` heißt Chromium
159.0.8154.112, ungoogled-Überarbeitung 1.1. Unangemeldete GitHub-Zugriffe sind auf
60 Anfragen je Stunde und IP begrenzt.

---

## Iron

SRWare bietet immer dieselbe Adresse an, `https://www.srware.net/downloads/IronPortable64.exe`, ohne Prüfsumme und ohne
Versionsliste. `https://www.srware.net/iron_updater.php` nennt nur die Hauptversion (`159.0.0.0`).

- **Version:** Das Paket ist ein selbstentpackendes RAR5. Darin liegt `IronPortable64/Iron/<version>.manifest`, der Name
  steht rund 590 KB nach dem Anfang im Klartext. Geladen werden dafür per `Range` nur die ersten 4 MB.
- **Entpacken:** 7zr kann kein RAR. Das Archiv wird aus der exe herausgeschnitten und mit dem `tar.exe` von Windows
  entpackt. Die exe selbst ist nicht signiert und wird nie ausgeführt.
- **Prüfung:** Jede exe und dll muss gültig von `Stefan Ries` (SRWare) oder Microsoft signiert sein, dazu muss die Größe
  des Downloads stimmen. Nicht von der Signatur erfasst sind Datendateien (`.pak`, Sprachen). `7za.dll` ist unsigniert
  und wird mit dem Sicherungswerkzeug `Iron_Backup_Config.exe` entfernt, das nur sie braucht.
- Ändert SRWare den Namen im Zertifikat, schlägt die Installation fehl: `signer` in `src/apps.rs` anpassen.

---

## Microsoft Edge

CDP-Schnittstelle, beide Schritte `POST`, User-Agent
`Microsoft Edge Update/1.3.129.35;winhttp`:

1. Version: `https://msedge.api.cdp.microsoft.com/api/v1.1/contents/Browser/namespaces/Default/names/<name>/versions/latest?action=select`,
   Rumpf `{"targetingAttributes":{"Updater":"MicrosoftEdgeUpdate"}}`, Version in `ContentId.Version`.
2. Dateien: `…/api/v1.1/internal/contents/Browser/namespaces/Default/names/<name>/versions/<version>/files?action=GenerateDownloadInfo&foregroundPriority=true`,
   Rumpf `{}`.

| Kanal | Name x86 | Name x64 | Stand x64 | Status |
| --- | --- | --- | --- | --- |
| **Stable** | `msedge-stable-win-x86` | **`msedge-stable-win-x64`** | 159.0.4402.78 | lebt |
| Beta | `msedge-beta-win-x86` | `msedge-beta-win-x64` | 160.0.4443.35 | lebt |
| Dev | `msedge-dev-win-x86` | `msedge-dev-win-x64` | 161.0.4465.0 | lebt |
| Canary | `msedge-canary-win-x86` | `msedge-canary-win-x64` | 162.0.4482.0 | lebt |

**Die Stable-Version kommt nicht aus der CDP-Schnittstelle**, sondern aus der
Unternehmensliste `https://edgeupdates.microsoft.com/api/products?view=enterprise`
(Produkt `Stable`, Plattform `Windows`, Architektur `x64`, **höchste Versionsnummer,
nicht neuestes Datum**). `latest?action=select` berücksichtigt die gestaffelte
Verteilung und hinkt bei einem Hauptversionswechsel wochenlang hinterher.

Beta und Dev stehen seit Dezember 2026 ebenfalls in der Liste, Canary fehlt. Für Canary bleibt nur
`latest?action=select`.

Weitere Fallstricke (siehe `src/sources/edge.rs`): Die Dateiliste enthält
überwiegend Delta-Pakete, das Vollpaket hat keine zweite Versionsnummer im Namen
(`MicrosoftEdge_X64_<version>.exe`). Die Prüfsumme kommt als Base64. Die gelieferte
Adresse ist `http://`, `https://` funktioniert und wird zuerst versucht.

---

## Opera

Verlässlicher Weg ist das Ausgabeverzeichnis. Je Version ein Ordner, darin unter
`win/` die Autoupdate-Fassung (Programmdateien flach, ohne inneres Archiv) und daneben
`<datei>.sha256sum`. Genommen wird die höchste Versionsnummer.

| Kanal | Verzeichnis | Dateiname x64 | Stand | Status |
| --- | --- | --- | --- | --- |
| **Stable** | `https://get.geo.opera.com/pub/opera/desktop/` | `Opera_<v>_Autoupdate_x64.exe` | 142.0.6098.63 | lebt |
| Developer | `https://get.geo.opera.com/pub/opera-developer/` | `Opera_Developer_<v>_Autoupdate_x64.exe` | 144.0.6123.0 | lebt |
| GX | `https://get.geo.opera.com/pub/opera_gx/` | `Opera_GX_<v>_Autoupdate_x64.exe` | 142.0.6098.68 | lebt |
| Beta | `https://get.geo.opera.com/pub/opera-beta/` | `Opera_beta_<v>_Autoupdate_x64.exe` | 126.0.5750.30 | **tot** |

Ausweichweg ist die autoupdate-Schnittstelle,
`POST https://autoupdate.geo.opera.com/<api>/netinstaller/<pfad>/windows/x64`. Der
Rumpf ist Base64 von `<64 Zeichen Kennung>:<JSON>`, eine Folge von Einsen genügt als
Kennung, Aufbau siehe `src/sources/opera.rs`. Die Antwort nennt
`installer_filename`, `installer_size`, `installer` und `installer_checksum`
(SHA-256 hex).

| Kanal | API | Pfad | Produktname im JSON |
| --- | --- | --- | --- |
| **Stable** | `v2` | `Stable` | `opera` |
| Developer | `v2` | `Developer` | `opera` |
| GX | `v4` | `gx/Stable` | `opera_gx` |
| Beta | `v2` | `Beta` | `opera` |

Die autoupdate-Schnittstelle berücksichtigt die gestaffelte Verteilung und hinkt bei
einem Hauptversionswechsel hinterher, deshalb nur als Ausweichweg. Operas CDN liefert
gzip **ohne** `Content-Length`, der Fortschritt wird dann am entpackten Umfang
gemessen.

Die Programmdatei heißt `opera.exe` (nicht `launcher.exe` wie in sehr alten
Fassungen). Nach der Installation wird `opera_gx_splash.exe` entfernt.

---

## Vivaldi

Live geprüft am 31.12.2026. `GET https://update.vivaldi.com/update/1.0/public/appcast.x64.xml`, Snapshot unter
`https://update.vivaldi.com/update/1.0/win/appcast.x64.xml`. Trotz des Namens liefert `win` den Snapshot. Das volle Paket ist das `enclosure`
ohne `sparkle:deltaFrom`.

- **Prüfung:** Der Appcast nennt keine Prüfsumme. Die Archivseite nennt SHA-256, führte aber nur ältere Versionen (oben stand 8.3.4191.64, aktuell war
  8.3.4191.69). Geprüft wird deshalb der Installer selbst: gültig signiert von `Vivaldi Technologies AS`, vor dem Entpacken, danach jede exe und dll.
- **Entpacken:** Im Installer liegt `vivaldi.7z`, darin `Vivaldi-bin`. `update_notifier.exe` ist das Selbst-Update und kommt weg.
- Vivaldi legt `HKCU\Software\Vivaldi` und eine leere `.vivaldi_reporting_data` im Benutzerordner an, auch im eigenen Standalone-Modus (`stp.viv`).

---

## Mozilla Firefox

`GET https://download.mozilla.org/?product=<produkt>&os=win64&lang=<code>` leitet
um, die Version steht im Zielpfad unter `/releases/<version>/`. Prüfsumme aus
`…/releases/<version>/SHA256SUMS`, die passende Zeile endet auf
`win64/<sprache>/<dateiname>`.

| Kanal | Produkt | Stand x64 | Status |
| --- | --- | --- | --- |
| **Release** | **`firefox-latest`** | 162.0.2 | lebt |
| Beta | `firefox-beta-latest` | 163.0b7 | lebt |
| Developer Edition | `firefox-devedition-latest` | 163.0b7 | lebt, liegt unter `pub/devedition/` |
| ESR | `firefox-esr-latest-ssl` | 153.9.0esr | lebt |
| ESR next | `firefox-esr-next-latest-ssl` | 153.8.0esr | nur während eines ESR-Wechsels verschieden |
| Nightly | `firefox-nightly-latest` | 164.0a1 | lebt, Sonderfall unten |

Beta und Developer Edition tragen dieselbe Versionsnummer, sind aber verschiedene
Pakete.

**Nightly** liegt nicht unter `/releases/`, sondern unter
`/pub/firefox/nightly/latest-mozilla-central-l10n/`. Die Version steht nur im
Dateinamen (`firefox-162.0a1.de.win64.installer.exe`). Ein `SHA256SUMS` gibt es dort
nicht, stattdessen je Build `firefox-<v>.<sprache>.win64.checksums` mit Zeilen
`<hash> <algorithmus> <größe> <datei>`. Die Zeile mit `sha256` und
`….installer.exe` liefert die Prüfsumme.

Sprachcodes: Mozillas übliche Kürzel (`de`, `en-US`, `fr` …), vollständige Liste
unter `https://product-details.mozilla.org/1.0/languages.json`. In den Adressen steht dafür `{lang}`, eingesetzt wird die
gewünschte. Steht dort ein fester Code, gilt er. Die angebotenen Sprachen führt `src/language.rs`, der Netztest `languages_live`
vergleicht sie mit Mozilla. Fehlt eine Sprache, antwortet der Server mit 404. Bei Nightly werden die Pakete eines Baus bis zu
42 Minuten versetzt hochgeladen, deshalb gelten Zeitstempel innerhalb von drei Stunden bei gleicher Version als derselbe Bau.

---

## LibreWolf

Ausgaben auf einem Forgejo-Server, Antwort wie bei GitHub:
`GET https://librewolf.dev/api/v1/repos/librewolf/bsys6/releases?limit=10`. Datei `librewolf-<v>-windows-x86_64-package.zip`,
daneben dieselbe Adresse mit `.sha256sum` (nur der Hash). Größe und `digest` fehlen in der Antwort. Das `portable.zip`
enthält zusätzlich einen eigenen Starter und wird nicht gebraucht.

LibreWolf liefert `distribution/policies.json` mit (uBlock, Telemetrie aus, Selbst-Update aus). Diese Datei darf nicht
überschrieben werden. Beim Start legt es unter `%APPDATA%` und `%LOCALAPPDATA%` je einen leeren Ordner `librewolf` an.

---

## Waterfox

Live geprüft am 31.12.2026. Versionen aus `GET https://api.github.com/repos/BrowserWorks/waterfox/releases?per_page=10`, dort hängen keine Dateien. Das
Paket liegt unter `https://cdn.waterfox.com/waterfox/releases/<v>/WINNT_x86_64/Waterfox%20Setup%20<v>.exe`, daneben `.sha512`. Fehlt es noch (403 oder
404), gilt die Version davor, höchstens drei werden versucht. Vorabversionen gab es zuletzt als `G6.0b5`, sie zählen nicht.

---

## Zen

Live geprüft am 31.12.2026. GitHub-Releases von `zen-browser/desktop`, Datei `zen.installer.exe`, SHA-256 im Feld `digest`. **Twilight** ist das feste
Release `twilight-1`, dessen Dateien ausgetauscht werden. Die Version steht nur im Titel (`Twilight build - 1.29t (…)`), zur Kennung gehört deshalb
`updated_at` der Datei. Zen fragt beim ersten Start über Windows, ob es an die Taskleiste soll.

---

## Floorp

Live geprüft am 01.01.2027. GitHub-Releases von `Floorp-Projects/Floorp`, SHA-256 im Feld `digest`. Stabil und **Daylight** (Tag
`v12.21.6-daylight.1`, als Vorabversion markiert, auf Firefox Beta) stehen in einer Liste, auseinander hält sie nur der Dateiname:
`floorp-windows-x86_64.installer.exe` und `floorp-daylight-windows-x86_64.installer.exe`. Daylight gibt es seit dem 19.12.2026.
Die exe heißen `floorp.exe` und `floorp-daylight.exe`.

`application.ini` nennt bei stabil `12.21.6@162.0.1`, also Floorp und Firefox, bei Daylight nur `163.0`. Angezeigt und verglichen wird
die Version des Releases.

Das Paket enthält nur `en-US`. Beim Start lädt Floorp selbst das Sprachpaket von Mozilla (`I18n-Utils.sys.mjs`): das zur Sprache aus
`RequestedLocales`, ohne diese Vorgabe das zur Sprache von Windows.
Ohne die Microsoft Visual C++ Redistributable startet Floorp nicht, `MSVCP140.dll` und die anderen liegen dem Paket nicht bei.
Floorp prüft selbst auf neue Versionen (`NoranekoUpdateChecker.sys.mjs`) und stößt damit den Updater von Firefox an.

---

## Mozilla Thunderbird

Gleicher Weg wie Firefox. **Großschreibung beachten:** `Thunderbird-latest` und
`Thunderbird-beta-latest` mit großem T, `thunderbird-esr-latest` klein.

| Kanal | Produkt | Stand x64 | Status |
| --- | --- | --- | --- |
| **Release** | **`Thunderbird-latest`** | 162.0 | lebt |
| Beta | `Thunderbird-beta-latest` | 163.0b4 | lebt |
| ESR | `thunderbird-esr-latest` | 153.9.0esr | lebt |
| Daily | `thunderbird-nightly-latest` | 164.0a1 | lebt, Sonderfall unten |

Prüfsummen unter `https://ftp.mozilla.org/pub/thunderbird/releases/<version>/SHA256SUMS`.

**Daily** liefert über die Weiterleitung nur die englische Fassung aus
`/pub/thunderbird/nightly/latest-comm-central/`. Alle Sprachen, auch `en-US`, liegen in
`/pub/thunderbird/nightly/latest-comm-central-l10n/`
(`thunderbird-<v>.de.win64.installer.exe`). Prüfsumme wie bei Firefox Nightly aus
`….win64.checksums`.

---

## Sprache der Chromium-Familie

Brave, Chrome, Chromium, Ungoogled Chromium, Iron, Edge, Opera und Vivaldi (gemessen am 31.12.2026) bringen alle Sprachen in einem Paket mit und nehmen
`--lang=<code>` beim Start an, in allen Kanälen gemessen am 26.12.2026. Der Parameter wirkt nur für diesen Start, ohne ihn gilt
die Sprache von Windows. Vorhandene Sprachen sind die `.pak` in `locales` oder `Locales`, bei Opera in `localization`.

**Eigene Verknüpfungen:** Firefox, Waterfox, Zen und Floorp legen beim ersten Start "... Privater Modus" ins Startmenü und lassen Windows
fragen, ob sie an die Taskleiste sollen (Zen legt dafür auch `Zen.lnk` an). Beides zeigt auf die exe und startet ohne das portable Profil.
`src/policy.rs` schaltet es über die Einstellungen `browser.privacySegmentation.createdShortcut` und `browser.bypassAutoTriggerActions` ab.

**Waterfox und Zen** bringen ebenfalls alle Sprachen mit (Waterfox die von Firefox und weitere, Zen 41), starten aber ohne Vorgabe englisch. Sie
bekommen die Sprache als `RequestedLocales` in `distribution/policies.json`, geschrieben vor jedem Start.

---

## Einen Kanal ergänzen

1. In `src/apps.rs` mit `channel!` ein `AppSpec` anlegen: Hauptzeile, `key`, Ordner, Kanalname und Quelle mit ihren
   Feldern. Pfade, Texte und Startername ergeben sich daraus.
2. In `FAMILIES` unter seiner Hauptzeile eintragen, damit erscheint er in Übersicht, Einzel-Updater und beiden Fenstern.
3. Starter in `src/bin/` und gleichnamige `.rc` in `res/` anlegen, in `build.ps1` unter `$starter` eintragen. Ein Test
   prüft das.

Für einen Kanal mit Prüfsumme in einem anderen Format braucht die Quelle einen eigenen Leseweg, wie
`src/sources/nightly.rs`. Die Prüfsummen-Pflicht gilt unverändert, Ausnahme nur mit Signatur wie bei Iron.

---

## Kennungen in der Taskleiste

Gemessen am 31.12.2026 in der Sandbox an den laufenden Fenstern, gerechnet wird in `src/taskbar.rs`. Steht dieselbe Kennung (AppUserModelID)
in der Verknüpfung des Starters, sind angeheftetes Symbol und Fenster eins.

| Anwendung | Kennung |
| --- | --- |
| Brave, Chrome, Edge, Vivaldi samt Kanälen | `<Name>.<Base32 der MD5 der SID>.<Profilordner>.Default`, jeder Teil auf 31 Zeichen gekürzt. Edge heißt `MSEdgeInternal` |
| Firefox, LibreWolf, Waterfox, Zen, Floorp, Thunderbird | CityHash64 (Version 1) des Programmordners in UTF-16 |
| Opera | keine, Windows nimmt den Pfad der exe. Damit lässt sich nichts anheften, sie bekommt eine eigene und zeigt angeheftet zwei Symbole |
| Chromium, Ungoogled Chromium, Iron | alle drei `Chromium...`, sie bekommen eine eigene und zeigen angeheftet zwei Symbole |

Chrome Beta und Canary erschienen in der Messung nicht, für sie gilt die Regel von Chrome Dev.
