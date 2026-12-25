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
        if ($code -eq 0 -or (Get-Content $log -Raw) -notmatch "rate limit") { break }
        Start-Sleep 45
    }
    Get-Process Spotify -ErrorAction SilentlyContinue | Where-Object { $_.Path -like "$env:APPDATA*" } | Stop-Process -Force -ErrorAction SilentlyContinue
    $script:r[$name] = $code
    # Spotify runs the bridge only if its page asks for it, and it ignores the
    # unpacked folder while an xpui.spa sits next to it.
    $apps = Join-Path $env:APPDATA "Spotify\Apps"
    $script:r["${name}_works"] = (Test-Path "$apps\xpui\extensions\lyrics-bridge.js") -and
        -not (Test-Path "$apps\xpui.spa") -and
        [bool](Select-String "$apps\xpui\index.html" -Pattern "extensions/lyrics-bridge.js" -Quiet -ErrorAction SilentlyContinue)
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
    $stock = Join-Path $env:TEMP "spotify-stock"
    New-Item -ItemType Directory -Force $stock | Out-Null
    Copy-Item "$sp\Apps\*.spa" $stock
    Run "fresh"
    Run "again"
    if (Test-Path $cfg) {
        (Get-Content $cfg) -replace '^with(\s*)=.*', 'with$1= 2.46.5' | Set-Content $cfg
        Run "spicetify_updated"
        # A Spotify update: new .spa files beside the old unpacked folder, and a
        # backup that belongs to another version (#19).
        function Update-Spotify {
            Copy-Item "$stock\*.spa" "$sp\Apps" -Force
            (Get-Content $cfg) -replace '^version(\s*)=.*', 'version$1= 1.2.0.1' | Set-Content $cfg
        }
        Update-Spotify
        Run "spotify_updated"
        # Spicetify cannot ask GitHub for its latest version (rate limit, blocked):
        # it prints "error" and goes on.
        $env:HTTPS_PROXY = "http://127.0.0.1:9"; $env:NO_PROXY = "raw.githubusercontent.com"
        Update-Spotify
        Run "no_github"
        Remove-Item Env:HTTPS_PROXY, Env:NO_PROXY
    }
} catch { $r.exception = "$_" }
$r | ConvertTo-Json | Set-Content "$Out.json"
