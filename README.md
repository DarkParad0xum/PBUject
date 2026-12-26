# PBUject

[Deutsch](README.de.md)

PBUject downloads portable copies of browsers and Thunderbird, starts them and keeps them up to date, including beta, nightly
and other channels if you want them. Everything stays in one folder: nothing is installed into Windows, no admin rights are
needed, and you can move the folder or take it with you on a USB drive.

![Overview with channels unfolded](docs/screenshots/en/overview.png)

- **Separate:** Every application and every channel has its own program files and its own profile, and they all run side by side.
- **Straight from the source:** Downloads come from the makers, and for the two Chromium editions from the GitHub projects that build them.
- **Verified:** Nothing is installed without a matching SHA-256 checksum. The only exception is Iron, see below.
- **In your language:** User interface in English and German, browsers in every language their maker offers.
- **No extras:** no service, no background task, no runtime to install first.

## Getting started

You need 64-bit Windows 10 or 11.

1. Download `pbuject-<version>-windows-x64-portable.zip` from the **Releases** page and unpack it, for example to `D:\`. It
   contains the folder `Browser`. Do not use `C:\Program Files`, write access is missing there.
2. Start `PBUject.exe` and click `Install` next to the browsers you want.
3. To start a browser, use `Start` in the overview or the `... Portable.exe` in the folder of the application. It passes on all
   arguments and addresses and is a suitable target for shortcuts.

The executables are not signed, so Windows may show a warning on the first start. The checksums are listed with every release.

**Updating PBUject itself:** unpack the new package in the same place so that it overwrites the folder `Browser`. Profiles,
installations and settings are not touched.

## Using PBUject

Each row shows the installed and the available version:

| Symbol | Meaning |
| --- | --- |
| green dot | up to date |
| red ring with dot | update available |
| orange ring | not installed yet |
| red cross | check failed |

`Install` and `Update` handle a single row, `Update all` goes through everything that is installed and out of date.

The arrow in front of a row unfolds the other channels. Installed channels stay visible when folded.

| Application | Channels |
| --- | --- |
| Brave | Beta, Nightly |
| Chrome, Edge | Beta, Dev, Canary |
| Opera | GX, Developer |
| Firefox | Beta, Developer Edition, Nightly, ESR |
| Thunderbird | Beta, Daily, ESR |

The menu behind the three lines next to the icon holds themes (light and dark), font, font size, the language of PBUject itself and:

- **Browser language:** per application and channel, see below.
- **Download sources:** the addresses and IDs PBUject uses to ask for new versions. If a maker changes something, you can
  adjust it here. "Check" shows what the values return, "Default" resets them.
- **Folders:** app folder and profile folder per application and channel. Nothing is moved. The app folder is replaced
  completely with every update, so PBUject only accepts an empty one or one that already contains this application.

![Download sources window](docs/screenshots/en/download-sources.png)

### Language

PBUject itself is available in English and German. Unless you choose one, it follows Windows. If you choose a language in the
menu, the browsers use it too, as long as they are set to "Automatic". Under "Browser language" you can set one for every
application and channel:

- **Brave, Chrome, Chromium, Ungoogled Chromium, Iron, Edge, Opera:** The package contains all languages, the choice takes effect at the next start.
- **Firefox, Thunderbird:** Each language is a separate package. After changing it, the overview offers `Change language`,
  nothing is downloaded on its own. The profile is kept.
- **LibreWolf** is only available in English. You can add other languages as language packs in LibreWolf itself.

![Browser language window](docs/screenshots/en/browser-language.png)

Every application also has its own updater in its folder (`Portable <App> Updater.exe`) that shows only this application and
its channels. This way you can pass on a single folder without the rest.

![Updater for Edge with an update available](docs/screenshots/en/single-updater.png)

## What is where

```
Browser\
├── PBUject.exe                 one window for everything
├── PBUject.json                appearance, language, window positions, changed download sources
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
└── Chrome\  Chromium\  Ungoogled Chromium\  Iron\  Edge\  Opera\  Firefox\  LibreWolf\  Thunderbird\   (same layout)
```

All paths are derived from the program folder at startup, the drive letter does not matter.

**Back up** only the `Profile` folders: bookmarks, settings, extensions, and for Thunderbird the accounts including local mail.
PBUject can download the program files again at any time. Chrome, Edge and the other Chromium browsers tie saved passwords and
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
- **Self-update of the browsers:** PBUject turns it off in Firefox and Thunderbird, otherwise the two would get in each other's
  way. LibreWolf ships that way, Iron has none. Chrome, Edge and Brave need a service for it that the portable copy does not
  set up. Opera has no reliable switch for it: if it updates itself, PBUject shows the old version until its own next installation.
- **Network:** The proxy and the certificate store of Windows are used.
- **Interrupted installation:** If the replacement is cut off halfway, PBUject restores the previous state at the next start.
- **All sources** with addresses, IDs and checksums are listed in [docs/kanaele.md](docs/kanaele.md) (in German).

## Building it yourself

You need Rust (target `x86_64-pc-windows-msvc`), the Visual Studio Build Tools and PowerShell. `cargo.exe` is called from
`%USERPROFILE%\.cargo\bin` and does not have to be in the PATH.

```powershell
.\build.ps1
```

The result is in `release\Browser`, the package with `SHA256SUMS.txt` in `release\<version>`. Both folders are emptied with every build.

Tests: `cargo test`. Their working folders are under `target\tests`, the environment variable `PU_TESTDIR` overrides that.
Network tests only run with `cargo test -- --ignored`: `live_alle` queries all sources, `languages_live` compares the language
lists with Mozilla, `channels_live` really installs channels and `start_live` starts them (`PU_LIVE_DIR`, `PU_LIVE_KEYS`,
`PU_LIVE_LANG`). Comments and commit messages are in German.

| Location | Content |
| --- | --- |
| `src\` | the core as a library, sources in `src\sources\`, user interface in `src\ui\` |
| `src\bin\` | the programs: `updater` (overview), `updater_*` (single updaters), `launcher_*` (starters) |
| `res\`, `icons\`, `assets\` | icons, manifest, version details, `7zr.exe` |
| `vendor\frameject\` | windows, themes, font and dialogs, a copy that a test checks for changes |
| `werkzeuge\` | `lizenzen.py` after changes to the Rust packages, `symbole-holen.ps1` and `symbole.py` for the icons |

## License and trademarks

PBUject is released under the [MIT License](LICENSE), as is the copy of Frameject. The licenses of the built-in packages are in
[assets/LIZENZEN.txt](assets/LIZENZEN.txt) and in the program under "About PBUject". For unpacking, `7zr.exe` from
[7-Zip](https://www.7-zip.org) by Igor Pavlov is included, unmodified, under the GNU LGPL.

No browser is included in the package. The terms of the respective maker apply to each of them. Names and icons of the browsers
and of Thunderbird are trademarks of their owners and are used here only to identify the entries. There is no affiliation with
them. Firefox Beta, Firefox ESR and Thunderbird ESR carry an extra badge because their icon otherwise looks like the regular one.
