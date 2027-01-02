# Portaject

[Deutsch](README.de.md)

Portaject downloads portable copies of browsers, Thunderbird and LibreOffice, starts them and keeps them up to date, including beta, nightly
and other channels if you want them. By default everything stays in one folder: nothing is installed into Windows, no admin rights are
needed, and you can move the folder or take it with you on a USB drive.

![Overview with channels unfolded](docs/screenshots/en/overview.png)

- **Separate:** Every application and every channel has its own program files and its own profile, and they all run side by side.
- **LibreOffice your way:** Choose components, languages and dictionaries one by one, see [LibreOffice](#libreoffice).
- **Straight from the source:** Downloads come from the makers, and for the two Chromium editions from the GitHub projects that build them.
- **Verified:** Nothing is installed without a matching checksum. For Iron and Vivaldi the maker's digital signature takes its place, see below.
- **In your language:** User interface in English and German, browsers in every language their maker offers.
- **No extras:** no service, no background task, no runtime to install first.

## Getting started

You need 64-bit Windows 10 or 11.

1. Download `portaject-<version>-windows-x64-portable.zip` from the **Releases** page and unpack it, for example to `D:\`. It
   contains the folder `Portaject`. Do not use `C:\Program Files`, write access is missing there.
2. Start `Portaject.exe` and click `Install` next to the applications you want.
3. To start a browser, use `Start` in the overview or the `... Portable.exe` in the folder of the application. It passes on all
   arguments and addresses. Shortcuts are created under [Integrate into Windows](#integrate-into-windows).

The executables are not signed, so Windows may show a warning on the first start. The checksums are listed with every release.

**Updating Portaject itself:** When there is a new version, it is shown above the list as soon as the overview starts. `Update` downloads
the package from GitHub, checks with a signature of its own that it is genuine, replaces the overview, the starters and the single
updaters and restarts Portaject. Browsers, profiles and settings are not touched, and running browsers do not get in the way. If
something goes wrong, everything stays as it was. The menu lets you check at any time and turn off the check at startup.

![Notice of a new Portaject above the list](docs/screenshots/en/new-version.png)

**By hand** still works, and up to version 2.6.1 it is the only way: copy everything from the folder `Portaject` in the new package into your existing program folder,
whatever yours is called, and let it replace the files. If you use main folders of your own, start `Portaject.exe` once afterwards, it
takes the new starters and updaters there. Profiles, installations and settings are not touched.

**Coming from PBUject** (the name up to 2.4.2): the same way by hand, your folder may stay `Browser`. Then start `Portaject.exe`, it takes over
the settings. You can delete the old `PBUject.exe`, a shortcut to it has to be created again.

**Coming from Liboject:** see [LibreOffice](#libreoffice).

## Using Portaject

Each row shows the installed and the available version:

| Symbol | Meaning |
| --- | --- |
| green dot | up to date |
| red ring with dot | update available |
| orange ring | not installed yet |
| orange ring with dot | selection changed, LibreOffice only |
| red cross | check failed |

`Install` and `Update` handle a single row, `Update all` goes through everything that is installed and out of date.

Applications are grouped into `Browser Apps (Chromium)`, `Browser Apps (Firefox)`, `Mail Apps` and `Office Apps`. The two browser
groups tell what a browser is based on. The arrow in front of a row unfolds the other channels. Installed channels stay visible when folded.

| Application | Channels |
| --- | --- |
| Brave | Beta, Nightly |
| Chrome, Edge | Beta, Dev, Canary |
| Opera | GX, Developer |
| Vivaldi | Snapshot |
| Firefox | Beta, Developer Edition, Nightly, ESR |
| Zen | Twilight |
| Floorp | Daylight |
| Thunderbird | Beta, Daily, ESR |

The `Menu` at the top left holds themes (light and dark), font, font size, the language of Portaject itself and:

- **Browser language:** per application and channel, see below.
- **Download sources:** the addresses and IDs Portaject uses to ask for new versions. If a maker changes something, you can
  adjust it here. "Check" shows what the values return, "Default" resets them. For LibreOffice it is the same
  value as under "Download source" in its own window.
- **Folders:** the main folder per application, for example `D:\Internet\Brave_portable`. Starters, updater, app and profile are kept
  there. App folder and profile folder can also be set for each channel. LibreOffice only has a main folder. Portaject takes starters,
  updater and settings along, but does not move the installation or the profile. If the old folder is empty afterwards, it is removed: if its
  starter was your default browser, choose the new one in Windows again. The app folder is replaced completely with every update, so
  Portaject only installs into an empty one or one that already contains this application.
- **Integrate into Windows:** start menu, desktop and taskbar, see below.

![Download sources window](docs/screenshots/en/download-sources.png)

![Folders window](docs/screenshots/en/folders.png)

### Language

Portaject itself is available in English and German. Unless you choose one, it follows Windows. If you choose a language in the
menu, the browsers use it too, as long as they are set to "Automatic". Under "Browser language" you can set one for every
application and channel:

- **Brave, Chrome, Chromium, Ungoogled Chromium, Iron, Edge, Opera, Vivaldi, Waterfox, Zen:** The package contains all languages, the choice takes effect at the next start.
- **Firefox, Thunderbird:** Each language is a separate package. After changing it, the overview offers `Change language`,
  nothing is downloaded on its own. The profile is kept.
- **Floorp:** The package is in English. Floorp downloads the language pack for the chosen language from Mozilla at the next start.
- **LibreWolf** is only available in English. You can add other languages as language packs in LibreWolf itself.

![Browser language window](docs/screenshots/en/browser-language.png)

Every application also has its own updater in its folder (`Portable <App> Updater.exe`) that shows only this application and
its channels. This way you can pass on a single folder without the rest.

![Updater for Edge with an update available](docs/screenshots/en/single-updater.png)

### Integrate into Windows

Optional, only for your user account and without admin rights. For every installed application and channel, and for Portaject itself, you
choose:

- **Start menu and desktop:** a tick creates the shortcut right away, unticking removes it. In the start menu everything is in the
  folder `Portaject`. The names carry an addition, for example `Firefox (Portaject)`, so that you can tell them from an installed copy.
- **Taskbar:** `Pin` lets Windows ask, once for each application. `Pin all` goes through them one after the other, closing the
  small window ends it. Unpin by right-clicking the icon. Not every version of Windows offers this.
  Opera, Chromium, Ungoogled Chromium and Iron show a second icon while they are running.

![Integrate into Windows window](docs/screenshots/en/integrate.png)

All shortcuts lead to the starter, so the portable profile is always used. If you move the folder, Portaject offers to update
them at the next start, only the icons in the taskbar have to be pinned again. Untick everything before you delete the folder.

## LibreOffice

`Start` opens the Start Center, the arrow unfolds Writer, Calc and the others. `Update` and `Update all` work right in the
overview and keep your selection. `Install` and `Set up` open a window of its own with everything else. It is
`Portable LibreOffice Updater.exe` in the folder `LibreOffice` and also runs without the rest of Portaject.

![LibreOffice row with its programs](docs/screenshots/en/office.png)

The complete selection needs about 2.7 GB of free space, the download is about 380 MB. Every new version is started once as a test
before it replaces the old one. The profile is not touched.

### Scope

| Preset | On disk | What is missing |
| --- | --- | --- |
| Complete | about 1590 MB | nothing |
| Reduced | about 660 MB | all languages and dictionaries except yours and English, more icon sets, utilities and extras |
| Minimal | about 530 MB | also Python, PDF import, tabbed interface, gallery, macros and Java, Base, templates, extensions, rare file formats, Explorer integration, color palettes |

The sizes are for English. Another language of your own adds its texts and dictionaries, German for example about 90 MB.

![Scope window](docs/screenshots/en/scope.png)

You can go on from any preset and change single items, the window explains for each of them what you lose. Portaject remembers what
you left out: anything a new LibreOffice version adds is therefore included. **Math** is never left out by a preset. Without it,
documents with formulas lose them when saved, including Word files.

- **Keep installation file:** As long as the version stays the same, a different selection then needs no download. The package of
  a new version replaces the old one.
- **Offline help:** puts the help in your language on disk. Otherwise F1 opens it online.
- **Default settings:** tip of the day, welcome window, donation notes, colors and more. Whatever you set in LibreOffice itself
  takes precedence.

### Versions

Always the latest, release candidates too, or stay with a branch such as 26.2. Going back to an older version is possible:
Portaject asks first and copies the profile to `Profile <old version>`.

### File types

After the first installation, LibreOffice, Writer, Calc and the others are also in the folder `LibreOffice` as shortcuts. They move
along with it and can be unticked in the window of LibreOffice under "Integrate into Windows".

The window of LibreOffice also has "Integrate into Windows", with the same shortcuts and one more tick: LibreOffice as a choice for office
documents. It works like the others and can be removed at any time.

### Coming from Liboject

Liboject is now part of Portaject. No new download is needed:

1. Close LibreOffice and Liboject and move `App`, `Profile` and `Liboject.json` from the folder `Liboject` into the folder
   `LibreOffice` of Portaject.
2. Start `Portaject.exe`, your selection has been taken over. If LibreOffice offers `Update`, you can do that right there. Then
   click `Set up`: if you had shortcuts or file types, the window offers to update them.
3. Delete the old folder `Liboject`. Unpin taskbar icons by hand and pin them again.

## What is where

```
Portaject\
├── Portaject.exe               one window for everything
├── Portaject.json              appearance, language, window positions, changed download sources and main folders
├── Bin\
│   ├── 7zr.exe                 unpacker, used by all
│   └── Starter\                starters of the channels, copied to the folder during installation
├── Brave\
│   ├── Brave Portable.exe      starter, target for shortcuts
│   ├── Portable Brave Updater.exe   updater just for Brave and its channels
│   ├── launcher.json           profile, start parameters, language and custom app folder
│   ├── desktop.ini             gives the folder the browser icon
│   ├── App\                    the program files
│   │   ├── brave.exe
│   │   └── brave-portable.json installed version
│   ├── Profile\                the portable profile
│   │
│   ├── Brave Beta Portable.exe only after installing the beta
│   ├── launcher Beta.json
│   ├── Beta\                   program files of the beta
│   └── Profile Beta\           profile of the beta
├── LibreOffice\
│   ├── Portable LibreOffice Updater.exe   selection, versions, integration
│   ├── LibreOffice.lnk, LibreOffice Writer.lnk and the other shortcuts
│   ├── LibreOffice.json        your selection
│   ├── App\                    LibreOffice, replaced completely with every update
│   ├── Paket\                  only with "Keep installation file"
│   └── Profile\                your LibreOffice profile
└── Chrome\  Chromium\  Ungoogled Chromium\  Iron\  Edge\  Opera\  Vivaldi\  Firefox\  LibreWolf\  Waterfox\  Zen\  Floorp\  Thunderbird\   (same layout)
```

All paths are derived from the program folder at startup, the drive letter does not matter. This also applies to main
folders of your own on the same drive. They also contain `portaject-ordner.json`, the way back to Portaject.

**Back up** only the `Profile` folders: bookmarks, settings, extensions, and for Thunderbird the accounts including local mail, for LibreOffice
templates and your own dictionaries.
Portaject can download the program files again at any time. Chrome, Edge and the other Chromium browsers tie saved passwords and
cookies to the Windows account, they cannot be read on another computer.

### Start parameters (`launcher.json`)

Created on the first start, for a channel as `launcher <channel>.json`:

```json
{
  "user_data_dir": "Profile",
  "extra_args": []
}
```

- `user_data_dir`: relative to the folder of the application, so that everything stays portable. Absolute paths are allowed,
  `null` leaves the application with its default profile.
- `app_dir`: custom app folder, absent for the usual one. Both folders are also in the menu under "Folders".
- `language`: a language of its own, for example `fr`, absent for "Automatic". Also in the menu under "Browser language".
- `extra_args`: additional start parameters. For Thunderbird this contains `-no-remote` by default, so that a Thunderbird that
  is already running does not take over the request.

## Good to know

- **Iron:** SRWare publishes no checksum. Instead, all program files must carry a valid signature of the maker.
- **Vivaldi:** There is no checksum for the current version. Portaject checks the signature of the installer before unpacking it,
  which covers everything in it.
- **Self-update of the browsers:** Portaject turns it off in Firefox, Waterfox, Zen, Floorp, Thunderbird and Vivaldi, otherwise the two would get in each other's
  way. LibreWolf ships that way, Iron has none. Chrome, Edge and Brave need a service for it that the portable copy does not
  set up. Opera has no reliable switch for it: if it updates itself, Portaject shows the old version until its own next installation.
- **Network:** The proxy and the certificate store of Windows are used.
- **Interrupted installation:** If the replacement is cut off halfway, Portaject restores the previous state at the next start.
- **Outside the folder** Portaject only writes to the folders you chose under "Folders", what you choose under "Integrate into Windows" (pinning also creates the entry in the start menu), and after a crash a report to
  `%LOCALAPPDATA%\Portaject`. The browsers themselves leave a few entries of their own in the registry and in your user folder.
- **Shortcuts of the browsers:** Firefox, Waterfox, Zen and Floorp put shortcuts into the start menu on their own that open them without the portable
  profile. Portaject turns that off and removes the ones that point to its folder.
- **LibreWolf and Floorp** need the Microsoft Visual C++ Redistributable. If it is missing, Windows reports a missing `MSVCP140.dll`.
- **All sources** with addresses, IDs and checksums are listed in [docs/kanaele.md](docs/kanaele.md), those for LibreOffice in
  [docs/libreoffice.md](docs/libreoffice.md) (both in German).

## Building it yourself

You need Rust (target `x86_64-pc-windows-msvc`), the Visual Studio Build Tools and PowerShell. `cargo.exe` is called from
`%USERPROFILE%\.cargo\bin` and does not have to be in the PATH.

```powershell
.\build.ps1
```

The result is in `release\Portaject`, the package with `SHA256SUMS.txt` in `release\<version>`. Both folders are emptied with every build.

Tests: `cargo test --workspace`. Their working folders are under `target\tests`, the environment variable `PU_TESTDIR` overrides that.
Network tests only run with `cargo test -- --ignored`: `live_alle` queries all sources, `languages_live` compares the language
lists with Mozilla, `channels_live` really installs channels and `start_live` starts them (`PU_LIVE_DIR`, `PU_LIVE_KEYS`,
`PU_LIVE_LANG`). Comments and commit messages are in German.

| Location | Content |
| --- | --- |
| `src\` | the core as a library, sources in `src\sources\`, user interface in `src\ui\` |
| `src\bin\` | the programs: `updater` (overview), `updater_*` (single updaters), `launcher_*` (starters) |
| `office\` | everything about LibreOffice, a package of its own with its own tests. Those with a real MSI need `OFFICE_MSI` |
| `res\`, `icons\`, `assets\` | icons, manifest, version details, `7zr.exe` |
| `vendor\frameject\` | windows, themes, font and dialogs, a copy that a test checks for changes |
| `werkzeuge\` | `lizenzen.py` after changes to the Rust packages, `symbole-holen.ps1` and `symbole.py` for the icons |

## License and trademarks

Portaject is released under the [MIT License](LICENSE), as is the copy of Frameject. The licenses of the built-in packages are in
[assets/LIZENZEN.txt](assets/LIZENZEN.txt) and in the program under "About Portaject". For unpacking, `7zr.exe` from
[7-Zip](https://www.7-zip.org) by Igor Pavlov is included, unmodified, under the GNU LGPL.

None of the applications is included in the package. The terms of the respective maker apply to each of them. Names and icons of the browsers
and of Thunderbird are trademarks of their owners and are used here only to identify the entries. LibreOffice is a
trademark of The Document Foundation, the icon in the overview is our own. There is no affiliation with any of them. Firefox Beta, Firefox ESR and Thunderbird ESR carry an extra badge because their icon otherwise looks like the regular one.
