# Runs setup-spicetify.ps1 against the real Spotify and Spicetify, as an ordinary user.
# Started by .github/workflows/setup-e2e.yml in a scheduled task, one new user per script.
param([string]$Script, [string]$Bridge, [string]$Out, [string]$SpotifySetup)
$ErrorActionPreference = "Continue"
$r = [ordered]@{ user = $env:USERNAME }
function Run([string]$name) {
    foreach ($try in 1..4) {
        $log = "$Out.$name.txt"
        & powershell.exe -NoProfile -ExecutionPolicy Bypass -File $Script -Bridge $Bridge -NoPause *> $log
        $code = $LASTEXITCODE
        # Shared runners often hit GitHub's anonymous API limit; that is not what is tested here.
        if ((Get-Content $log -Raw) -notmatch "rate limit") { break }
        Start-Sleep 45
    }
    Get-Process Spotify -ErrorAction SilentlyContinue | Where-Object { $_.Path -like "$env:APPDATA*" } | Stop-Process -Force -ErrorAction SilentlyContinue
    $script:r[$name] = $code
}
try {
    $sp = Join-Path $env:APPDATA "Spotify"
    Start-Process $SpotifySetup "/silent /skip-app-launch" -Wait
    $r.spotify_installer = Test-Path "$sp\Spotify.exe"
    if (-not $r.spotify_installer) { Start-Process $SpotifySetup "/extract `"$sp`"" -Wait }
    $r.spotify = (Get-Item "$sp\Spotify.exe").VersionInfo.ProductVersion
    # Stands in for "open Spotify once and log in".
    if (-not (Test-Path "$sp\prefs")) { "app.last-launched-version=`"$($r.spotify)`"" | Set-Content "$sp\prefs" -Encoding ascii }
    $cfg = Join-Path $env:APPDATA "spicetify\config-xpui.ini"
    Run "fresh"
    Run "again"
    if (Test-Path $cfg) {
        (Get-Content $cfg) -replace '^with(\s*)=.*', 'with$1= 2.46.5' | Set-Content $cfg
        Run "spicetify_updated"
    }
    $x = Join-Path $sp "Apps\xpui"
    $r.bridge_in_spotify = Test-Path "$x\extensions\lyrics-bridge.js"
    $r.bridge_loaded_by_page = [bool](Select-String "$x\index.html" -Pattern "extensions/lyrics-bridge.js" -Quiet -ErrorAction SilentlyContinue)
} catch { $r.exception = "$_" }
$r | ConvertTo-Json | Set-Content "$Out.json"
