# Baut alle exe und stellt die Auslieferung unter release\ zusammen.
# Aufruf: .\build.ps1   (Rust liegt in %USERPROFILE%\.cargo\bin, nicht im PATH)
$ErrorActionPreference = 'Stop'
$root  = $PSScriptRoot
$cargo = Join-Path $env:USERPROFILE '.cargo\bin\cargo.exe'
if (-not (Test-Path $cargo)) { throw "cargo.exe nicht gefunden: $cargo" }

# Version aus Cargo.toml (erste version-Zeile steht im Abschnitt [package])
$cargoToml = Get-Content (Join-Path $root 'Cargo.toml') -Raw
if ($cargoToml -notmatch '(?m)^version\s*=\s*"([^"]+)"') { throw 'Version in Cargo.toml nicht gefunden' }
$version = $Matches[1]

# 1. Bauen. Cargo schreibt Fortschritt nach stderr, das darf kein Fehler sein.
Push-Location $root
try {
    $ErrorActionPreference = 'Continue'
    # Sonst stünde der Benutzerordner dessen, der baut, tausendfach in den exe. Cargo hängt das an die rustflags aus .cargo\config.toml an.
    $flag = "build.rustflags=['--remap-path-prefix=$env:USERPROFILE=~']"
    & $cargo --config $flag build --release 2>&1 | ForEach-Object { "$_" } | Out-Host
    $code = $LASTEXITCODE
    if ($code -eq 0) {
        & $cargo --config $flag build --release --example signieren 2>&1 | ForEach-Object { "$_" } | Out-Host
        $code = $LASTEXITCODE
    }
    $ErrorActionPreference = 'Stop'
    if ($code -ne 0) { throw "cargo build ist mit Code $code fehlgeschlagen" }
} finally { Pop-Location }

# 2. release\Portaject und diese Version leeren, ältere Versionen bleiben. Ordner sind schreibgeschützt, desktop.ini ist versteckt und System:
#    erst die Attribute zurücksetzen, sonst scheitert das Löschen.
$dist = Join-Path $root 'release'
$paket = Join-Path $dist 'Portaject'
foreach ($old in $paket, (Join-Path $dist $version)) {
    if (Test-Path $old) {
        Get-ChildItem $old -Recurse -Force | ForEach-Object { $_.Attributes = 'Normal' }
        Remove-Item $old -Recurse -Force
    }
}
New-Item -ItemType Directory -Path $paket | Out-Null

$privat = Get-ChildItem (Join-Path $root 'target\release') -Filter *.exe | Where-Object { [Text.Encoding]::Latin1.GetString([IO.File]::ReadAllBytes($_.FullName)).Contains($env:USERPROFILE) }
if ($privat) { throw "In diesen exe steht der Benutzerordner: $($privat.Name -join ', ')" }

# 3. Die exe: Cargo-Name, Ordner (leer = oberste Ebene), Auslieferungsname. Der Starter gibt dem Ordner sein Symbol, schon vor der Installation
$apps = @(
    @{ Bin = 'launcher_brave';       Dir = 'Brave';       Exe = 'Brave Portable.exe' },
    @{ Bin = 'launcher_chrome';      Dir = 'Chrome';      Exe = 'Chrome Portable.exe' },
    @{ Bin = 'launcher_chromium';    Dir = 'Chromium';    Exe = 'Chromium Portable.exe' },
    @{ Bin = 'launcher_ungoogled';   Dir = 'Ungoogled Chromium'; Exe = 'Ungoogled Chromium Portable.exe' },
    @{ Bin = 'launcher_iron';        Dir = 'Iron';        Exe = 'Iron Portable.exe' },
    @{ Bin = 'launcher_edge';        Dir = 'Edge';        Exe = 'Edge Portable.exe' },
    @{ Bin = 'launcher_opera';       Dir = 'Opera';       Exe = 'Opera Portable.exe' },
    @{ Bin = 'launcher_vivaldi';     Dir = 'Vivaldi';     Exe = 'Vivaldi Portable.exe' },
    @{ Bin = 'launcher_firefox';     Dir = 'Firefox';     Exe = 'Firefox Portable.exe' },
    @{ Bin = 'launcher_librewolf';   Dir = 'LibreWolf';   Exe = 'LibreWolf Portable.exe' },
    @{ Bin = 'launcher_waterfox';    Dir = 'Waterfox';    Exe = 'Waterfox Portable.exe' },
    @{ Bin = 'launcher_zen';         Dir = 'Zen';         Exe = 'Zen Portable.exe' },
    @{ Bin = 'launcher_floorp';      Dir = 'Floorp';      Exe = 'Floorp Portable.exe' },
    @{ Bin = 'launcher_thunderbird'; Dir = 'Thunderbird'; Exe = 'Thunderbird Portable.exe' }
)
$extra = @(
    @{ Bin = 'updater';             Dir = '';            Exe = 'Portaject.exe' },
    @{ Bin = 'updater_brave';       Dir = 'Brave';       Exe = 'Portable Brave Updater.exe' },
    @{ Bin = 'updater_chrome';      Dir = 'Chrome';      Exe = 'Portable Chrome Updater.exe' },
    @{ Bin = 'updater_chromium';    Dir = 'Chromium';    Exe = 'Portable Chromium Updater.exe' },
    @{ Bin = 'updater_ungoogled';   Dir = 'Ungoogled Chromium'; Exe = 'Portable Ungoogled Chromium Updater.exe' },
    @{ Bin = 'updater_iron';        Dir = 'Iron';        Exe = 'Portable Iron Updater.exe' },
    @{ Bin = 'updater_edge';        Dir = 'Edge';        Exe = 'Portable Edge Updater.exe' },
    @{ Bin = 'updater_opera';       Dir = 'Opera';       Exe = 'Portable Opera Updater.exe' },
    @{ Bin = 'updater_vivaldi';     Dir = 'Vivaldi';     Exe = 'Portable Vivaldi Updater.exe' },
    @{ Bin = 'updater_firefox';     Dir = 'Firefox';     Exe = 'Portable Firefox Updater.exe' },
    @{ Bin = 'updater_librewolf';   Dir = 'LibreWolf';   Exe = 'Portable LibreWolf Updater.exe' },
    @{ Bin = 'updater_waterfox';    Dir = 'Waterfox';    Exe = 'Portable Waterfox Updater.exe' },
    @{ Bin = 'updater_zen';         Dir = 'Zen';         Exe = 'Portable Zen Updater.exe' },
    @{ Bin = 'updater_floorp';      Dir = 'Floorp';      Exe = 'Portable Floorp Updater.exe' },
    @{ Bin = 'updater_thunderbird'; Dir = 'Thunderbird'; Exe = 'Portable Thunderbird Updater.exe' },
    # Hat keinen Starter: swriter.exe und die anderen finden ihr Profil selbst
    @{ Bin = 'updater_libreoffice'; Dir = 'LibreOffice'; Exe = 'Portable LibreOffice Updater.exe'; NurHier = $true }
)

# Kommen erst mit der Installation in den Ordner der Anwendung, siehe AppSpec.starters
$starter = @(
    @{ Bin = 'launcher_brave_beta';         Exe = 'Brave Beta Portable.exe' },
    @{ Bin = 'launcher_brave_nightly';      Exe = 'Brave Nightly Portable.exe' },
    @{ Bin = 'launcher_chrome_beta';        Exe = 'Chrome Beta Portable.exe' },
    @{ Bin = 'launcher_chrome_dev';         Exe = 'Chrome Dev Portable.exe' },
    @{ Bin = 'launcher_chrome_canary';      Exe = 'Chrome Canary Portable.exe' },
    @{ Bin = 'launcher_edge_beta';          Exe = 'Edge Beta Portable.exe' },
    @{ Bin = 'launcher_edge_dev';           Exe = 'Edge Dev Portable.exe' },
    @{ Bin = 'launcher_edge_canary';        Exe = 'Edge Canary Portable.exe' },
    @{ Bin = 'launcher_opera_gx';           Exe = 'Opera GX Portable.exe' },
    @{ Bin = 'launcher_opera_developer';    Exe = 'Opera Developer Portable.exe' },
    @{ Bin = 'launcher_vivaldi_snapshot';   Exe = 'Vivaldi Snapshot Portable.exe' },
    @{ Bin = 'launcher_zen_twilight';       Exe = 'Zen Twilight Portable.exe' },
    @{ Bin = 'launcher_floorp_daylight';    Exe = 'Floorp Daylight Portable.exe' },
    @{ Bin = 'launcher_firefox_beta';       Exe = 'Firefox Beta Portable.exe' },
    @{ Bin = 'launcher_firefox_devedition'; Exe = 'Firefox Developer Edition Portable.exe' },
    @{ Bin = 'launcher_firefox_nightly';    Exe = 'Firefox Nightly Portable.exe' },
    @{ Bin = 'launcher_firefox_esr';        Exe = 'Firefox ESR Portable.exe' },
    @{ Bin = 'launcher_thunderbird_beta';   Exe = 'Thunderbird Beta Portable.exe' },
    @{ Bin = 'launcher_thunderbird_daily';  Exe = 'Thunderbird Daily Portable.exe' },
    @{ Bin = 'launcher_thunderbird_esr';    Exe = 'Thunderbird ESR Portable.exe' }
)

# Dateien ohne BOM, mit \r\n (wie Python und config::read_config sie schreiben)
$utf8 = New-Object System.Text.UTF8Encoding($false)
function Write-Text($path, $text) { [IO.File]::WriteAllText($path, $text, $utf8) }

$release = Join-Path $root 'target\release'
$exeOrder = @()

New-Item -ItemType Directory -Path (Join-Path $paket 'Bin') | Out-Null
Copy-Item (Join-Path $root 'res\bin\7zr.exe')      (Join-Path $paket 'Bin\7zr.exe')
Copy-Item (Join-Path $root 'res\bin\portaject.ico') (Join-Path $paket 'Bin\portaject.ico')
Write-Text (Join-Path $paket 'desktop.ini') "[.ShellClassInfo]`r`nIconResource=Bin\portaject.ico,0`r`n"

foreach ($a in $apps) {
    $d = Join-Path $paket $a.Dir
    New-Item -ItemType Directory -Path $d | Out-Null
    Copy-Item (Join-Path $release "$($a.Bin).exe") (Join-Path $d $a.Exe)
    # Keine launcher.json: sie entsteht beim ersten Start, beim Entpacken über den Bestand setzte sie eigene Ordner zurück
    Write-Text (Join-Path $d 'desktop.ini') "[.ShellClassInfo]`r`nIconResource=$($a.Exe),0`r`n"
}
foreach ($e in $extra) {
    $d = if ($e.Dir) { Join-Path $paket $e.Dir } else { $paket }
    if ($e.NurHier) {
        New-Item -ItemType Directory -Path $d | Out-Null
        Write-Text (Join-Path $d 'desktop.ini') "[.ShellClassInfo]`r`nIconResource=$($e.Exe),0`r`n"
    }
    Copy-Item (Join-Path $release "$($e.Bin).exe") (Join-Path $d $e.Exe)
}
New-Item -ItemType Directory -Path (Join-Path $paket 'Bin\Starter') | Out-Null
foreach ($s in $starter) { Copy-Item (Join-Path $release "$($s.Bin).exe") (Join-Path $paket "Bin\Starter\$($s.Exe)") }

# 4. Attribute: desktop.ini versteckt + System, alle Ordner schreibgeschützt (damit der Explorer das Symbol zeigt)
Get-ChildItem $paket -Recurse -Force -Filter 'desktop.ini' | ForEach-Object {
    $_.Attributes = [IO.FileAttributes]::Hidden -bor [IO.FileAttributes]::System
}
Get-ChildItem $paket -Recurse -Force -Directory | ForEach-Object {
    $_.Attributes = $_.Attributes -bor [IO.FileAttributes]::ReadOnly
}
(Get-Item $paket -Force).Attributes = (Get-Item $paket -Force).Attributes -bor [IO.FileAttributes]::ReadOnly

# 5. Zip und Prüfsummen. ZipFile statt Compress-Archive: Einträge mit Schrägstrich, versteckte Dateien sicher dabei.
$outDir = Join-Path $dist $version
$zip = Join-Path $outDir "portaject-$version-windows-x64-portable.zip"
New-Item -ItemType Directory -Path $outDir | Out-Null
Add-Type -AssemblyName System.IO.Compression.FileSystem
[IO.Compression.ZipFile]::CreateFromDirectory($paket, $zip, [IO.Compression.CompressionLevel]::Optimal, $true)

# Alle ausgelieferten exe, ordinal sortiert wie bisher in SHA256SUMS.txt
$names = [string[]](@($apps | ForEach-Object { $_.Exe }) + @($extra | ForEach-Object { $_.Exe }) + @($starter | ForEach-Object { $_.Exe }))
[Array]::Sort($names, [StringComparer]::Ordinal)
$lines = foreach ($n in $names) {
    $f = Get-ChildItem $paket -Recurse -File -Force -Filter $n | Select-Object -First 1
    "$((Get-FileHash $f.FullName -Algorithm SHA256).Hash.ToLower()) *$n"
}
Write-Text (Join-Path $outDir 'SHA256SUMS.txt') (($lines -join "`n") + "`n")

# 6. update.json für das Update aus dem Programm heraus, signiert. Der Schlüssel liegt nur beim Herausgeber. Fehlt er, aus der
#    Sicherung holen und nie einen neuen anlegen: verteilte Fassungen nähmen sonst kein Update mehr an.
$key = if ($env:PORTAJECT_SIGN_KEY) { $env:PORTAJECT_SIGN_KEY } else { Join-Path $root 'keys\update-signing.key' }
if (Test-Path $key) {
    & (Join-Path $release 'examples\signieren.exe') $zip $version $key (Join-Path $outDir 'update.json') | Out-Host
    if ($LASTEXITCODE -ne 0) { throw 'update.json ließ sich nicht signieren' }
} else { Write-Warning "Kein Schlüssel ($key): ohne update.json findet niemand diese Version aus dem Programm heraus." }

# 7. Größentabelle
$total = 0
$table = foreach ($n in $names) {
    $f = Get-ChildItem $paket -Recurse -File -Force -Filter $n | Select-Object -First 1
    $total += $f.Length
    [pscustomobject]@{ Datei = $n; 'Größe (KB)' = [math]::Round($f.Length / 1KB, 1) }
}
$table | Format-Table -AutoSize | Out-Host
"Summe der {0} exe: {1:N2} MB" -f $names.Count, ($total / 1MB)
"{0}: {1:N2} MB" -f (Split-Path $zip -Leaf), ((Get-Item $zip).Length / 1MB)
"Fertig: $dist (Version $version)"
