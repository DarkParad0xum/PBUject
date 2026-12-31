# Bezugsquelle

Stand 30.12.2026, alles direkt von The Document Foundation:

| Was | Adresse |
| --- | --- |
| Verzeichnis | `https://download.documentfoundation.org/libreoffice/stable/`, je Version ein Ordner `26.8.4/` |
| Paket | `<Version>/win/x86_64/LibreOffice_<Version>_Win_x86-64.msi`, leitet auf einen Spiegel weiter |
| Prüfsumme | dieselbe Adresse mit `.sha256`, Inhalt `<64 Hexzeichen>  <Dateiname>` |

- Im Verzeichnis stehen nur die neuesten Versionen der gepflegten Zweige (gerade 25.8, 26.2 und 26.8). Ältere liegen unter
  `https://downloadarchive.documentfoundation.org/libreoffice/old/`, die nutzt Portaject nicht.
- Ein neuer Ordner kann vor seinen Dateien erscheinen. Fehlt Paket oder Prüfsumme (404), nimmt Portaject die nächste
  Version darunter.
- Vorabversionen liegen im Nachbarordner `testing/` statt `stable/`, gleicher Aufbau, aber der Ordner heißt `27.2.0/` und das
  Paket darin `LibreOffice_27.2.0.1_Win_x86-64.msi`. Vier Stellen heißt Vorabversion, die fertige 27.2.0 ist neuer als jede
  davon. Alphas und Betas heißen `LibreOfficeDev_...`, bringen eigene Namen und Kennungen mit und werden übergangen.
- Eine eigene Downloadquelle braucht denselben Aufbau und https. Die Prüfsumme kommt von dort.

Im MSI liegen alle Sprachen. Tabellen `File`, `Component`, `Directory` und `CreateFolder` nennen die Zielpfade, die Dateien
stehen unter ihrem Schlüssel im Cabinet `libreoffice1.cab` (Tabelle `_Streams`). Die Laufzeit in `System64` gibt es zweimal am
selben Ort, für x64 (`_amd64`) und ARM64 (`_arm64`).

27.2 (geprüft an 27.2.0.1) bringt zwei neue Sprachen mit, Aragonesisch (`an`) und Saraiki (`skr`). Sie stehen noch nicht in
`LANGUAGES` und bleiben deshalb immer installiert. Zur fertigen 27.2: Listen, `dateien-*.txt` und Größen neu erzeugen.

## Offline-Hilfe

`LibreOffice_<Version>_Win_x86-64_helppack_<Sprache>.msi` samt `.sha256` neben dem großen Paket, 69 Sprachen, auch in `testing/`. Darin
liegt nur `help/<Sprache>/` und je ein Unterordner `<Sprache>` bei den Bildern und Beispielen unter `help/media/`, dazu leere Ordner, die nicht
gebraucht werden. Keine Registry. `help/index.html` und der übrige gemeinsame Teil kommen aus dem großen Paket.

## Spracherkennung

`share/fingerprint/fpdb.conf` zählt alle `.lm` auf. Fehlt nur eine davon, erkennt LibreOffice gar keine Sprache mehr, ohne
Meldung (gemessen an 26.8.4). Portaject kürzt die Liste deshalb mit. `share/numbertext` verträgt Lücken, eine fehlende Sprache
schreibt Ziffern. `Roman.sor` und `Suzhou.sor` zählen zum Beiwerk: römische Zahlen in Listen, Seitenzahlen und `ROMAN()` rechnet
LibreOffice selbst, das Ergebnis ist ohne die Dateien dasselbe (31.12.2026). Leere Ordner bringt das Paket über die Tabelle `CreateFolder` mit, auch für Sprachen in `share/autotext`.
