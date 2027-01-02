# Portaject

[English](README.md)

Portaject holt Browser, Thunderbird und LibreOffice als portable Fassungen, startet sie und hält sie aktuell, auf Wunsch auch
Beta, Nightly und weitere Kanäle. Ab Werk liegt alles in einem Ordner: nichts wird in Windows installiert, Adminrechte braucht es nicht, und
der Ordner lässt sich verschieben oder auf einem USB-Laufwerk mitnehmen.

![Übersicht mit aufgeklappten Kanälen](docs/screenshots/uebersicht.png)

- **Getrennt:** Jede Anwendung und jeder Kanal hat eigene Programmdateien und ein eigenes Profil, alle laufen nebeneinander.
- **LibreOffice nach Wunsch:** Bestandteile, Sprachen und Wörterbücher einzeln wählbar, siehe [LibreOffice](#libreoffice).
- **Direkt von der Quelle:** Geladen wird bei den Herstellern, bei den beiden Chromium-Fassungen aus den GitHub-Projekten, die sie bauen.
- **Geprüft:** Ohne passende Prüfsumme wird nichts installiert. Bei Iron und Vivaldi tritt die digitale Signatur des Herstellers an ihre Stelle, siehe unten.
- **In deiner Sprache:** Oberfläche auf Deutsch und Englisch, die Browser in jeder Sprache, die der Hersteller anbietet.
- **Ohne Beiwerk:** kein Dienst, keine Aufgabe im Hintergrund, keine Laufzeit, die man vorher installieren muss.

## Loslegen

Voraussetzung ist Windows 10 oder 11 mit 64 Bit.

1. `portaject-<Version>-windows-x64-portable.zip` von der Seite **Releases** laden und entpacken, etwa nach `D:\`. Es
   enthält den Ordner `Portaject`. Nicht nach `C:\Programme`, dort fehlen die Schreibrechte.
2. `Portaject.exe` starten und bei den gewünschten Anwendungen auf `Installieren` klicken.
3. Zum Starten dient `Start` in der Übersicht oder das `... Portable.exe` im Ordner der Anwendung. Das reicht alle
   Argumente und Adressen weiter. Verknüpfungen legst du unter [In Windows einbinden](#in-windows-einbinden) an.

Die exe sind nicht signiert, Windows warnt deshalb womöglich beim ersten Start. Die Prüfsummen stehen bei jedem Release.

**Aktualisieren von Portaject selbst:** Gibt es eine neue Version, steht sie beim Start der Übersicht über der Liste. `Aktualisieren`
lädt das Paket von GitHub, prüft dessen Echtheit mit einer eigenen Signatur, ersetzt Übersicht, Starter und Einzel-Updater und startet Portaject neu. Browser,
Profile und Einstellungen bleiben unberührt, laufende Browser stören nicht. Klappt etwas nicht, bleibt der alte Stand. Im Menü lässt
sich jederzeit suchen und die Suche beim Start abschalten.

![Hinweis auf ein neues Portaject über der Liste](docs/screenshots/neue-version.png)

**Von Hand** geht es weiterhin, bis Version 2.6.1 nur so: alles aus dem Ordner `Portaject` des neuen Pakets in den vorhandenen Programmordner
kopieren und ersetzen lassen, egal wie der bei dir heißt. Mit eigenen Hauptordnern danach einmal `Portaject.exe` starten, das bringt
die neuen Starter und Updater dorthin. Profile, Installationen und Einstellungen bleiben unberührt.

**Umstieg von PBUject** (bis 2.4.2 hieß das Programm so): genauso von Hand, dein Ordner darf weiter `Browser` heißen. Danach `Portaject.exe`
starten, sie übernimmt die Einstellungen. Die alte `PBUject.exe` kannst du löschen, eine Verknüpfung darauf legst du neu an.

**Umstieg von Liboject:** siehe [LibreOffice](#libreoffice).

## Bedienung

Das Fenster zeigt pro Zeile die installierte und die verfügbare Version:

| Zeichen | Bedeutung |
| --- | --- |
| grüner Punkt | aktuell |
| roter Ring mit Punkt | Update verfügbar |
| orangefarbener Ring | noch nicht installiert |
| orangefarbener Ring mit Punkt | Auswahl geändert, nur bei LibreOffice |
| rotes Kreuz | Prüfung fehlgeschlagen |

`Installieren` und `Aktualisieren` arbeiten eine Zeile ab, `Alle aktualisieren` der Reihe nach alles, was installiert und
veraltet ist.

Die Anwendungen stehen nach Gruppen: `Browser Apps (Chromium)`, `Browser Apps (Firefox)`, `Mail Apps` und `Office Apps`. Die beiden
Browser-Gruppen sagen, worauf ein Browser aufbaut. Der Pfeil vor einer Zeile klappt die weiteren Kanäle auf. Installierte Kanäle bleiben auch zugeklappt sichtbar.

| Anwendung | Kanäle |
| --- | --- |
| Brave | Beta, Nightly |
| Chrome, Edge | Beta, Dev, Canary |
| Opera | GX, Developer |
| Vivaldi | Snapshot |
| Firefox | Beta, Developer Edition, Nightly, ESR |
| Zen | Twilight |
| Floorp | Daylight |
| Thunderbird | Beta, Daily, ESR |

Im `Menü` oben links stehen Themes (helle und dunkle), Schriftart, Schriftgröße, die Sprache von Portaject selbst und:

- **Browsersprache:** je Anwendung und Kanal, siehe unten.
- **Downloadquellen:** die Adressen und Kennungen, mit denen Portaject nach neuen Versionen fragt. Ändert ein Hersteller
  etwas, lässt sich das hier nachziehen. "Prüfen" zeigt, was die Angaben liefern, "Standard" stellt sie zurück. Für LibreOffice ist
  es dieselbe Angabe wie unter "Downloadquelle" in dessen Fenster.
- **Ordner:** der Hauptordner je Anwendung, etwa `D:\Internet\Brave_portable`. Dort liegen Starter, Updater, App und Profil. App- und
  Profilordner lassen sich auch je Kanal einstellen, LibreOffice hat nur den Hauptordner. Portaject nimmt Starter, Updater und
  Einstellungen mit, Installation und Profil verschiebt es nicht. Ist der alte Ordner danach leer, entfernt es ihn: War sein Starter
  dein Standardbrowser, wählst du den neuen in Windows noch einmal aus. Der App-Ordner wird bei jeder Aktualisierung komplett ersetzt,
  deshalb installiert Portaject nur in einen leeren oder einen, der diese Anwendung schon enthält.
- **In Windows einbinden:** Startmenü, Desktop und Taskleiste, siehe unten.

![Fenster Downloadquellen](docs/screenshots/downloadquellen.png)

![Fenster Ordner](docs/screenshots/ordner.png)

### Sprache

Portaject selbst gibt es auf Deutsch und Englisch. Ohne Auswahl richtet es sich nach Windows. Wer im Menü eine Sprache wählt,
bekommt sie auch in den Browsern, solange dort "Automatisch" steht. Unter "Browsersprache" lässt sich für jede Anwendung und
jeden Kanal eine eigene festlegen:

- **Brave, Chrome, Chromium, Ungoogled Chromium, Iron, Edge, Opera, Vivaldi, Waterfox, Zen:** Das Paket enthält alle Sprachen, die Wahl gilt ab dem nächsten Start.
- **Firefox, Thunderbird:** Jede Sprache ist ein eigenes Paket. Nach dem Umstellen bietet die Übersicht `Sprache wechseln` an,
  von allein lädt nichts. Das Profil bleibt erhalten.
- **Floorp:** Das Paket ist englisch. Floorp lädt das Sprachpaket zur gewählten Sprache beim nächsten Start selbst von Mozilla nach.
- **LibreWolf** gibt es nur auf Englisch, weitere Sprachen lassen sich in LibreWolf selbst als Sprachpaket hinzufügen.

![Fenster Browsersprache](docs/screenshots/browsersprache.png)

Jede Anwendung hat außerdem einen eigenen Updater in ihrem Ordner (`Portable <App> Updater.exe`), der nur sie und ihre
Kanäle zeigt. So lässt sich ein einzelner Ordner auch ohne den Rest weitergeben.

![Einzel-Updater für Edge mit verfügbarem Update](docs/screenshots/einzel-updater.png)

### In Windows einbinden

Freiwillig, nur für dein Benutzerkonto und ohne Adminrechte. Für jede installierte Anwendung, jeden Kanal und Portaject selbst wählst du:

- **Startmenü und Desktop:** Ein Haken legt die Verknüpfung sofort an, Haken weg entfernt sie. Im Startmenü liegt alles im Ordner
  `Portaject`. Die Namen tragen einen Zusatz, etwa `Firefox (Portaject)`, damit nichts mit einer installierten Fassung zu verwechseln ist.
- **Taskleiste:** Bei `Anheften` fragt Windows nach, einmal je Anwendung. `Alle anheften` geht sie der Reihe nach durch, das kleine
  Fenster zu schließen beendet das. Lösen geht mit einem Rechtsklick auf das Symbol. Nicht jedes Windows bietet das an.
  Opera, Chromium, Ungoogled Chromium und Iron zeigen ein zweites Symbol, solange sie laufen.

![Fenster In Windows einbinden](docs/screenshots/einbinden.png)

Alle Verknüpfungen führen zum Starter, damit gilt immer das portable Profil. Nach dem Verschieben des Ordners bietet Portaject beim
nächsten Start an, sie nachzuziehen, nur die Symbole in der Taskleiste heftest du neu an. Vor dem Löschen des Ordners alle Haken wegnehmen.

## LibreOffice

`Start` öffnet das Startcenter, der Pfeil klappt Writer, Calc und die anderen auf. `Aktualisieren` und `Alle aktualisieren`
arbeiten in der Übersicht, mit deiner Auswahl. `Installieren` und `Einrichten` öffnen ein eigenes Fenster, dort steht alles
Weitere. Es liegt als `Portable LibreOffice Updater.exe` im Ordner `LibreOffice` und läuft auch ohne den Rest von Portaject.

![Zeile LibreOffice mit ihren Programmen](docs/screenshots/office.png)

Nötig sind für die vollständige Auswahl etwa 2,7 GB freier Platz, der Download hat rund 380 MB. Jede neue Fassung startet einmal
zur Probe, bevor sie die alte ersetzt. Das Profil bleibt dabei unberührt.

### Umfang

| Vorgabe | Auf der Platte | Was fehlt |
| --- | --- | --- |
| Vollständig | etwa 1590 MB | nichts |
| Reduziert | etwa 750 MB | alle Sprachen und Wörterbücher außer deiner und Englisch, weitere Symbolsätze, Hilfsprogramme und Beiwerk |
| Minimal | etwa 620 MB | dazu Python, PDF-Import, Registerkarten, Galerie, Makros und Java, Base, Vorlagen, Erweiterungen, seltene Dateiformate, Einbindung in den Explorer, Farbpaletten |

![Fenster Umfang](docs/screenshots/umfang.png)

Von jeder Vorgabe aus lässt sich Einzelnes ändern, das Fenster erklärt zu jedem Punkt, was dann fehlt. Gemerkt wird, was fehlen
soll: Was eine neue Version von LibreOffice mitbringt, ist also dabei. **Math** lässt keine Vorgabe weg, ohne es verlieren
Dokumente mit Formeln diese beim Speichern, auch Word-Dateien.

- **Installationsdatei behalten:** Solange die Version gleich bleibt, braucht eine andere Auswahl dann keinen Download. Kommt
  eine neue Version, ersetzt deren Paket das alte.
- **Offline-Hilfe:** legt die Hilfe in deiner Sprache auf die Platte. Sonst öffnet F1 sie im Netz.
- **Voreinstellungen:** Tipp des Tages, Willkommensfenster, Spendenhinweise, Farben und anderes. Was du in LibreOffice selbst
  einstellst, geht vor.

### Versionen

Immer die neueste, auch Release Candidates oder bei einem Zweig wie 26.2 bleiben. Zurück auf eine ältere Version geht auch:
Portaject fragt vorher und kopiert das Profil nach `Profile <alte Version>`.

### Dateitypen

Nach der ersten Installation liegen LibreOffice, Writer, Calc und die anderen auch als Verknüpfungen im Ordner `LibreOffice`. Sie
wandern mit ihm und lassen sich im Fenster von LibreOffice unter "In Windows einbinden" abwählen.

Das Fenster von LibreOffice hat ebenfalls "In Windows einbinden", mit denselben Verknüpfungen und einem Haken mehr: LibreOffice als
Möglichkeit für Office-Dokumente. Er wirkt wie die anderen und lässt sich jederzeit zurücknehmen.

### Umstieg von Liboject

Liboject ist in Portaject aufgegangen. Es braucht keinen neuen Download:

1. LibreOffice und Liboject schließen und `App`, `Profile` und `Liboject.json` aus dem Ordner `Liboject` in den Ordner
   `LibreOffice` von Portaject verschieben.
2. `Portaject.exe` starten, deine Auswahl ist übernommen. Bietet LibreOffice `Aktualisieren` an, geht das gleich dort. Danach auf
   `Einrichten` klicken: Hattest du Verknüpfungen oder Dateitypen, zieht das Fenster sie auf Nachfrage nach.
3. Den alten Ordner `Liboject` löschen. Symbole in der Taskleiste löst du von Hand und heftest sie neu an.

## Was wo liegt

```
Portaject\
├── Portaject.exe               eine Oberfläche für alles
├── Portaject.json              Aussehen, Sprache, Fensterplätze, geänderte Downloadquellen und Hauptordner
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
├── LibreOffice\
│   ├── Portable LibreOffice Updater.exe   Auswahl, Versionen, Einbinden
│   ├── LibreOffice.lnk, LibreOffice Writer.lnk und die anderen Verknüpfungen
│   ├── LibreOffice.json        deine Auswahl
│   ├── App\                    LibreOffice, wird bei jedem Update als Ganzes ersetzt
│   ├── Paket\                  nur mit "Installationsdatei behalten"
│   └── Profile\                dein LibreOffice-Profil
└── Chrome\  Chromium\  Ungoogled Chromium\  Iron\  Edge\  Opera\  Vivaldi\  Firefox\  LibreWolf\  Waterfox\  Zen\  Floorp\  Thunderbird\   (gleicher Aufbau)
```

Alle Pfade werden beim Start aus dem Programmordner berechnet, der Laufwerksbuchstabe spielt keine Rolle. Das gilt auch für eigene
Hauptordner auf demselben Laufwerk. In ihnen liegt zusätzlich `portaject-ordner.json`, der Weg zurück zu Portaject.

**Sichern** muss man nur die `Profile`-Ordner: Lesezeichen, Einstellungen, Erweiterungen und bei Thunderbird die
Konten samt lokaler Mails, bei LibreOffice Vorlagen und eigene Wörterbücher. Die Programmdateien holt Portaject jederzeit neu. Chrome, Edge und die übrigen Chromium-Browser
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
- **Vivaldi:** Für die aktuelle Version gibt es keine Prüfsumme. Portaject prüft vor dem Entpacken die Signatur des Installers, sie
  deckt alles darin ab.
- **Selbst-Update der Browser:** Bei Firefox, Waterfox, Zen, Floorp, Thunderbird und Vivaldi schaltet Portaject es ab, sonst kämen sich beide in die Quere,
  LibreWolf bringt das schon so mit. Iron hat keines. Chrome, Edge und Brave brauchen dafür einen Dienst, den die portable
  Fassung nicht einrichtet. Opera hat dafür keinen verlässlichen Schalter: Aktualisiert es sich selbst, zeigt Portaject bis
  zur nächsten eigenen Installation die alte Version an.
- **Netz:** Es gelten der Proxy und der Zertifikatsspeicher von Windows.
- **Abgebrochene Installation:** Wird der Austausch mittendrin beendet, holt Portaject beim nächsten Start den alten Stand zurück.
- **Außerhalb des Ordners** schreibt Portaject nur in die Ordner, die du unter "Ordner" gewählt hast, was du unter "In Windows einbinden" wählst (Anheften legt auch den Eintrag im Startmenü an), und nach einem Absturz einen
  Bericht nach `%LOCALAPPDATA%\Portaject`. Die Browser selbst hinterlassen ein paar eigene Einträge in der Registry und im Benutzerordner.
- **Verknüpfungen der Browser:** Firefox, Waterfox, Zen und Floorp legen sich von selbst Verknüpfungen ins Startmenü, die sie ohne das portable
  Profil öffnen. Portaject schaltet das ab und entfernt die, die auf seinen Ordner zeigen.
- **LibreWolf und Floorp** brauchen die Microsoft Visual C++ Redistributable. Fehlt sie, meldet Windows eine fehlende `MSVCP140.dll`.
- **Alle Quellen** mit Adressen, Kennungen und Prüfsummen stehen in [docs/kanaele.md](docs/kanaele.md), für LibreOffice in [docs/libreoffice.md](docs/libreoffice.md).

## Selbst bauen

Nötig sind Rust (Target `x86_64-pc-windows-msvc`), die Visual Studio Build Tools und PowerShell. `cargo.exe` wird aus
`%USERPROFILE%\.cargo\bin` aufgerufen und muss nicht im PATH liegen.

```powershell
.\build.ps1
```

Das Ergebnis liegt in `release\Portaject`, das Paket mit `SHA256SUMS.txt` in `release\<Version>`. Beide Ordner werden bei
jedem Bau geleert.

Tests: `cargo test --workspace`. Ihre Arbeitsordner liegen unter `target\tests`, die Umgebungsvariable `PU_TESTDIR` überschreibt das.
Netztests laufen nur mit `cargo test -- --ignored`: `live_alle` fragt alle Quellen ab, `languages_live` vergleicht
die Sprachlisten mit Mozilla, `channels_live` installiert und `start_live` startet Kanäle wirklich (`PU_LIVE_DIR`,
`PU_LIVE_KEYS`, `PU_LIVE_LANG`).

| Ort | Inhalt |
| --- | --- |
| `src\` | der Kern als Library, Quellen unter `src\sources\`, Oberfläche unter `src\ui\` |
| `src\bin\` | die Programme: `updater` (Übersicht), `updater_*` (Einzel-Updater), `launcher_*` (Starter) |
| `office\` | alles zu LibreOffice, ein eigenes Paket mit eigenen Tests. Die mit echter MSI brauchen `OFFICE_MSI` |
| `res\`, `icons\`, `assets\` | Symbole, Manifest, Versionsangaben, `7zr.exe` |
| `vendor\frameject\` | Fenster, Themes, Schrift und Dialoge, eine Kopie, die ein Test auf Änderungen prüft |
| `werkzeuge\` | `lizenzen.py` nach Änderungen an den Rust-Paketen, `symbole-holen.ps1` und `symbole.py` für die Symbole |

## Lizenz und Marken

Portaject steht unter der [MIT-Lizenz](LICENSE), ebenso die Kopie von Frameject. Die Lizenzen der eingebauten Pakete stehen in
[assets/LIZENZEN.txt](assets/LIZENZEN.txt) und im Programm unter "Über Portaject". Zum Entpacken liegt `7zr.exe` aus
[7-Zip](https://www.7-zip.org) von Igor Pavlov bei, unverändert, unter der GNU LGPL.

Im Paket ist keine der Anwendungen enthalten. Für jeden gelten die Bedingungen seines Herstellers. Namen und Symbole der Browser und
von Thunderbird sind Marken ihrer Inhaber und stehen hier nur, damit man die Einträge erkennt. LibreOffice ist eine Marke von
The Document Foundation, das Symbol in der Übersicht ist ein eigenes. Eine Verbindung zu ihnen besteht nicht. Firefox Beta, Firefox ESR und Thunderbird ESR tragen ein zusätzliches Schild, weil ihr Symbol sonst dem der
normalen Fassung gleicht.
