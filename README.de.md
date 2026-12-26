# PBUject

[English](README.md)

PBUject holt Browser und Thunderbird als portable Fassungen, startet sie und hält sie aktuell, auf Wunsch auch Beta, Nightly
und weitere Kanäle. Alles liegt in einem Ordner: nichts wird in Windows installiert, Adminrechte braucht es nicht, und
der Ordner lässt sich verschieben oder auf einem USB-Laufwerk mitnehmen.

![Übersicht mit aufgeklappten Kanälen](docs/screenshots/uebersicht.png)

- **Getrennt:** Jede Anwendung und jeder Kanal hat eigene Programmdateien und ein eigenes Profil, alle laufen nebeneinander.
- **Direkt von der Quelle:** Geladen wird bei den Herstellern, bei den beiden Chromium-Fassungen aus den GitHub-Projekten, die sie bauen.
- **Geprüft:** Ohne passende SHA-256-Prüfsumme wird nichts installiert. Einzige Ausnahme ist Iron, siehe unten.
- **In deiner Sprache:** Oberfläche auf Deutsch und Englisch, die Browser in jeder Sprache, die der Hersteller anbietet.
- **Ohne Beiwerk:** kein Dienst, keine Aufgabe im Hintergrund, keine Laufzeit, die man vorher installieren muss.

## Loslegen

Voraussetzung ist Windows 10 oder 11 mit 64 Bit.

1. `pbuject-<Version>-windows-x64-portable.zip` von der Seite **Releases** laden und entpacken, etwa nach `D:\`. Es
   enthält den Ordner `Browser`. Nicht nach `C:\Programme`, dort fehlen die Schreibrechte.
2. `PBUject.exe` starten und bei den gewünschten Browsern auf `Installieren` klicken.
3. Zum Starten dient `Start` in der Übersicht oder das `... Portable.exe` im Ordner der Anwendung. Das reicht alle
   Argumente und Adressen weiter und eignet sich als Ziel für Verknüpfungen.

Die exe sind nicht signiert, Windows warnt deshalb womöglich beim ersten Start. Die Prüfsummen stehen bei jedem Release.

**Aktualisieren von PBUject selbst:** das neue Paket an derselben Stelle entpacken, sodass es den Ordner `Browser`
überschreibt. Profile, Installationen und Einstellungen bleiben unberührt.

## Bedienung

Das Fenster zeigt pro Zeile die installierte und die verfügbare Version:

| Zeichen | Bedeutung |
| --- | --- |
| grüner Punkt | aktuell |
| roter Ring mit Punkt | Update verfügbar |
| orangefarbener Ring | noch nicht installiert |
| rotes Kreuz | Prüfung fehlgeschlagen |

`Installieren` und `Aktualisieren` arbeiten eine Zeile ab, `Alle aktualisieren` der Reihe nach alles, was installiert und
veraltet ist.

Der Pfeil vor einer Zeile klappt die weiteren Kanäle auf. Installierte Kanäle bleiben auch zugeklappt sichtbar.

| Anwendung | Kanäle |
| --- | --- |
| Brave | Beta, Nightly |
| Chrome, Edge | Beta, Dev, Canary |
| Opera | GX, Developer |
| Firefox | Beta, Developer Edition, Nightly, ESR |
| Thunderbird | Beta, Daily, ESR |

Hinter den drei Strichen neben dem Symbol stehen Themes (helle und dunkle), Schriftart, Schriftgröße, die Sprache von PBUject selbst und:

- **Browsersprache:** je Anwendung und Kanal, siehe unten.
- **Downloadquellen:** die Adressen und Kennungen, mit denen PBUject nach neuen Versionen fragt. Ändert ein Hersteller
  etwas, lässt sich das hier nachziehen. "Prüfen" zeigt, was die Angaben liefern, "Standard" stellt sie zurück.
- **Ordner:** App-Ordner und Profilordner je Anwendung und Kanal. Verschoben wird dabei nichts. Der App-Ordner wird bei
  jeder Aktualisierung komplett ersetzt, deshalb nimmt PBUject nur einen leeren oder einen, der diese Anwendung schon enthält.

![Fenster Downloadquellen](docs/screenshots/downloadquellen.png)

### Sprache

PBUject selbst gibt es auf Deutsch und Englisch. Ohne Auswahl richtet es sich nach Windows. Wer im Menü eine Sprache wählt,
bekommt sie auch in den Browsern, solange dort "Automatisch" steht. Unter "Browsersprache" lässt sich für jede Anwendung und
jeden Kanal eine eigene festlegen:

- **Brave, Chrome, Chromium, Ungoogled Chromium, Iron, Edge, Opera:** Das Paket enthält alle Sprachen, die Wahl gilt ab dem nächsten Start.
- **Firefox, Thunderbird:** Jede Sprache ist ein eigenes Paket. Nach dem Umstellen bietet die Übersicht `Sprache wechseln` an,
  von allein lädt nichts. Das Profil bleibt erhalten.
- **LibreWolf** gibt es nur auf Englisch, weitere Sprachen lassen sich in LibreWolf selbst als Sprachpaket hinzufügen.

![Fenster Browsersprache](docs/screenshots/browsersprache.png)

Jede Anwendung hat außerdem einen eigenen Updater in ihrem Ordner (`Portable <App> Updater.exe`), der nur sie und ihre
Kanäle zeigt. So lässt sich ein einzelner Ordner auch ohne den Rest weitergeben.

![Einzel-Updater für Edge mit verfügbarem Update](docs/screenshots/einzel-updater.png)

## Was wo liegt

```
Browser\
├── PBUject.exe                 eine Oberfläche für alles
├── PBUject.json                Aussehen, Sprache, Fensterplätze, geänderte Downloadquellen
├── Bin\
│   ├── 7zr.exe                 Entpacker, wird von allen genutzt
│   └── Starter\                Starter der Kanäle, kommen mit der Installation in den Ordner
├── Brave\
│   ├── Brave Portable.exe      Starter, Ziel für Verknüpfungen
│   ├── Portable Brave Updater.exe   eigener Updater nur für Brave und seine Kanäle
│   ├── launcher.json           Profil, Startparameter, Sprache und eigener App-Ordner
│   ├── desktop.ini             gibt dem Ordner das Browsersymbol
│   ├── App\                    die Programmdateien
│   │   ├── brave.exe
│   │   └── brave-portable.json installierte Version
│   ├── Profile\                das portable Profil
│   │
│   ├── Brave Beta Portable.exe erst nach der Installation der Beta
│   ├── launcher Beta.json
│   ├── Beta\                   Programmdateien der Beta
│   └── Profile Beta\           Profil der Beta
└── Chrome\  Chromium\  Ungoogled Chromium\  Iron\  Edge\  Opera\  Firefox\  LibreWolf\  Thunderbird\   (gleicher Aufbau)
```

Alle Pfade werden beim Start aus dem Programmordner berechnet, der Laufwerksbuchstabe spielt keine Rolle.

**Sichern** muss man nur die `Profile`-Ordner: Lesezeichen, Einstellungen, Erweiterungen und bei Thunderbird die
Konten samt lokaler Mails. Die Programmdateien holt PBUject jederzeit neu. Chrome, Edge und die übrigen Chromium-Browser
binden gespeicherte Passwörter und Cookies an das Windows-Konto, auf einem anderen Rechner lassen sie sich nicht lesen.

### Startparameter (`launcher.json`)

Wird beim ersten Start angelegt, für einen Kanal als `launcher <Kanal>.json`:

```json
{
  "user_data_dir": "Profile",
  "extra_args": []
}
```

- `user_data_dir`: relativ zum Ordner der Anwendung, damit alles portabel bleibt.
  Absolute Pfade sind erlaubt, `null` überlässt der Anwendung ihr Standardprofil.
- `app_dir`: eigener App-Ordner, fehlt beim üblichen. Beide Ordner stehen auch im Menü unter "Ordner".
- `language`: eigene Sprache, etwa `fr`, fehlt bei "Automatisch". Steht auch im Menü unter "Browsersprache".
- `extra_args`: zusätzliche Startparameter. Bei Thunderbird steht hier ab Werk
  `-no-remote`, damit kein bereits laufendes Thunderbird die Anfrage übernimmt.

## Gut zu wissen

- **Iron:** SRWare veröffentlicht keine Prüfsumme. Stattdessen müssen alle Programmdateien gültig vom Hersteller signiert sein.
- **Selbst-Update der Browser:** Bei Firefox und Thunderbird schaltet PBUject es ab, sonst kämen sich beide in die Quere,
  LibreWolf bringt das schon so mit. Iron hat keines. Chrome, Edge und Brave brauchen dafür einen Dienst, den die portable
  Fassung nicht einrichtet. Opera hat dafür keinen verlässlichen Schalter: Aktualisiert es sich selbst, zeigt PBUject bis
  zur nächsten eigenen Installation die alte Version an.
- **Netz:** Es gelten der Proxy und der Zertifikatsspeicher von Windows.
- **Abgebrochene Installation:** Wird der Austausch mittendrin beendet, holt PBUject beim nächsten Start den alten Stand zurück.
- **Alle Quellen** mit Adressen, Kennungen und Prüfsummen stehen in [docs/kanaele.md](docs/kanaele.md).

## Selbst bauen

Nötig sind Rust (Target `x86_64-pc-windows-msvc`), die Visual Studio Build Tools und PowerShell. `cargo.exe` wird aus
`%USERPROFILE%\.cargo\bin` aufgerufen und muss nicht im PATH liegen.

```powershell
.\build.ps1
```

Das Ergebnis liegt in `release\Browser`, das Paket mit `SHA256SUMS.txt` in `release\<Version>`. Beide Ordner werden bei
jedem Bau geleert.

Tests: `cargo test`. Ihre Arbeitsordner liegen unter `target\tests`, die Umgebungsvariable `PU_TESTDIR` überschreibt das.
Netztests laufen nur mit `cargo test -- --ignored`: `live_alle` fragt alle Quellen ab, `languages_live` vergleicht
die Sprachlisten mit Mozilla, `channels_live` installiert und `start_live` startet Kanäle wirklich (`PU_LIVE_DIR`,
`PU_LIVE_KEYS`, `PU_LIVE_LANG`).

| Ort | Inhalt |
| --- | --- |
| `src\` | der Kern als Library, Quellen unter `src\sources\`, Oberfläche unter `src\ui\` |
| `src\bin\` | die Programme: `updater` (Übersicht), `updater_*` (Einzel-Updater), `launcher_*` (Starter) |
| `res\`, `icons\`, `assets\` | Symbole, Manifest, Versionsangaben, `7zr.exe` |
| `vendor\frameject\` | Fenster, Themes, Schrift und Dialoge, eine Kopie, die ein Test auf Änderungen prüft |
| `werkzeuge\` | `lizenzen.py` nach Änderungen an den Rust-Paketen, `symbole-holen.ps1` und `symbole.py` für die Symbole |

## Lizenz und Marken

PBUject steht unter der [MIT-Lizenz](LICENSE), ebenso die Kopie von Frameject. Die Lizenzen der eingebauten Pakete stehen in
[assets/LIZENZEN.txt](assets/LIZENZEN.txt) und im Programm unter "Über PBUject". Zum Entpacken liegt `7zr.exe` aus
[7-Zip](https://www.7-zip.org) von Igor Pavlov bei, unverändert, unter der GNU LGPL.

Im Paket ist kein Browser enthalten. Für jeden gelten die Bedingungen seines Herstellers. Namen und Symbole der Browser und
von Thunderbird sind Marken ihrer Inhaber und stehen hier nur, damit man die Einträge erkennt. Eine Verbindung zu ihnen
besteht nicht. Firefox Beta, Firefox ESR und Thunderbird ESR tragen ein zusätzliches Schild, weil ihr Symbol sonst dem der
normalen Fassung gleicht.
