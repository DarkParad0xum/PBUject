# Liest die Symbole der Kanäle, von Iron und LibreWolf aus den Programmdateien der Hersteller, jede Größe einzeln, damit nichts verkleinert werden muss.
# Aufruf: .\symbole-holen.ps1 -Browser <Ordner mit installierten Kanälen> -Ziel <leerer Ordner> [-Nur vivaldi,zen], danach symbole.py
param([Parameter(Mandatory)][string]$Browser, [Parameter(Mandatory)][string]$Ziel, [string[]]$Nur)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing
Add-Type @'
using System; using System.Runtime.InteropServices;
public static class Symbol {
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern uint PrivateExtractIcons(string f, int i, int cx, int cy, IntPtr[] h, uint[] id, uint n, uint fl);
    [DllImport("user32.dll")] public static extern bool DestroyIcon(IntPtr h);
}
'@
# Name, Programmdatei, wievieltes Symbol darin
$list = @(
    @('brave-beta', 'Brave\Beta\brave.exe', 0), @('brave-nightly', 'Brave\Nightly\brave.exe', 0),
    @('chrome-beta', 'Chrome\Beta\chrome.exe', 9), @('chrome-dev', 'Chrome\Dev\chrome.exe', 8), @('chrome-canary', 'Chrome\Canary\chrome.exe', 4),
    @('edge-beta', 'Edge\Beta\msedge.exe', 9), @('edge-dev', 'Edge\Dev\msedge.exe', 8), @('edge-canary', 'Edge\Canary\msedge.exe', 4),
    @('opera-gx', 'Opera\GX\opera.exe', 0), @('opera-developer', 'Opera\Developer\opera.exe', 0),
    @('firefox-beta', 'Firefox\Beta\firefox.exe', 0), @('firefox-devedition', 'Firefox\Developer Edition\firefox.exe', 0),
    @('firefox-nightly', 'Firefox\Nightly\firefox.exe', 0), @('firefox-esr', 'Firefox\ESR\firefox.exe', 0),
    @('thunderbird-beta', 'Thunderbird\Beta\thunderbird.exe', 0), @('thunderbird-daily', 'Thunderbird\Daily\thunderbird.exe', 0),
    @('thunderbird-esr', 'Thunderbird\ESR\thunderbird.exe', 0),
    @('iron', 'Iron\App\chrome.exe', 0), @('librewolf', 'LibreWolf\App\librewolf.exe', 0),
    @('vivaldi', 'Vivaldi\App\vivaldi.exe', 0), @('vivaldi-snapshot', 'Vivaldi\Snapshot\vivaldi.exe', 0), @('waterfox', 'Waterfox\App\waterfox.exe', 0),
    @('zen', 'Zen\App\zen.exe', 0), @('zen-twilight', 'Zen\Twilight\zen.exe', 0),
    @('floorp', 'Floorp\App\floorp.exe', 0), @('floorp-daylight', 'Floorp\Daylight\floorp-daylight.exe', 0)
)
New-Item -ItemType Directory -Force $Ziel | Out-Null
if ($Nur) { $list = @($list | Where-Object { $_[0] -in $Nur }) }
foreach ($e in $list) {
    foreach ($size in 16, 24, 32, 48, 64, 128, 256) {
        $handle = [IntPtr[]]::new(1); $id = [uint32[]]::new(1)
        $n = [Symbol]::PrivateExtractIcons((Join-Path $Browser $e[1]), $e[2], $size, $size, $handle, $id, 1, 0)
        if ($n -ne 1 -or $handle[0] -eq [IntPtr]::Zero) { throw "Kein Symbol: $($e[1])" }
        $icon = [Drawing.Icon]::FromHandle($handle[0])
        $icon.ToBitmap().Save((Join-Path $Ziel "$($e[0])-$size.png"))
        [void][Symbol]::DestroyIcon($handle[0])
    }
}
"$($list.Count) Symbole nach $Ziel"
