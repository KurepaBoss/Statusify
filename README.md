<div align="center">
  <img src="docs/logo.png" width="128" alt="The Statusify logo" />
  <h1>Statusify v3.5.7</h1>
  <p><strong>Synced Spotify and YouTube Music lyrics on your Discord status. Free and open source, for Windows and Linux.</strong></p>

  ![Statusify v3.5.7](https://img.shields.io/badge/Statusify-v3.5.7-brightgreen?style=for-the-badge)
  ![Platform: Windows 10/11](https://img.shields.io/badge/Platform-Windows%2010%2F11-0078d6?style=for-the-badge)
  ![Platform: Linux](https://img.shields.io/badge/Platform-Linux-fcc624?style=for-the-badge&logo=linux&logoColor=black)
  ![License: MIT](https://img.shields.io/badge/License-MIT-yellow?style=for-the-badge)
  [![Tests](https://github.com/KurepaBoss/Statusify/actions/workflows/tests.yml/badge.svg)](https://github.com/KurepaBoss/Statusify/actions/workflows/tests.yml)

  <img src="docs/preview.png" alt="Statusify's Lyrics page: the lyric being sung in bright type over the cover's blurred colours, with playback controls and the page tabs underneath" width="760" />
  <br><sub>The cover, song and lyrics in the screenshots are fictional.</sub>
  <br><br>
  <a href="https://github.com/KurepaBoss/Statusify/releases/latest"><img src="docs/statusify-promo.gif" alt="A short demo: the lyric line on a Discord Listening to status changing in time with the song, then installing Statusify in three steps" width="760" /></a>
  <br><sub>Synced lyrics on your Discord status, and the install in three steps. All demo content is fictional.</sub>
  <br><sub>Low frame rate? <a href="docs/statusify-promo.mp4">Watch the demo as a 30 fps video with sound</a>.</sub>
</div>

---

## 🌟 Overview

> 🐧 **Statusify runs on Linux.** There are an AppImage, a `.deb` and an `.rpm` with every release, the mini player and the lyrics overlay are proper Wayland layer surfaces where the compositor has them, and it works without Spicetify too (reading the player over MPRIS). See [Linux](#-linux) below and the [Linux guide](docs/linux.md).

**Statusify** shows what you're listening to on Spotify or [YouTube Music](#youtube-music) as your Discord status, with the lyric being sung right now, and gives you a lyrics window, a listening history and a few stats on the desktop.

Spotify itself supplies the song and its exact playback position: a small extension (the *bridge*) runs inside Spotify through [Spicetify](https://spicetify.app) and talks to Statusify over a local WebSocket. Statusify maps the position to the right lyric line and hands it to the Discord desktop app over Discord's local Rich Presence pipe. Nothing goes through a Statusify server, because there isn't one, and you don't need an API key.

Got a question? The ones people ask most are answered under [Common questions](#-common-questions).

Version 3 is a rewrite in Rust and [Tauri](https://tauri.app). It replaces the Python app that versions 1 and 2 were built on.

---

## 🆕 What's New in v3.5.7

**Lock the mini player.** It stays where it is and clicks go through it, like the lyrics overlay. Turn it on under **Settings → Window and startup**, or right-click the mini player. To unlock it, use Settings or the tray menu.

**Windows: show the mini player in OBS.** With the new switch in the same place, OBS can find it in Window Capture. If the picture stays black there, set the capture method to *Windows 10 (1903 and up)*.

**Windows: fewer false alarms in the set-up.** It could say it failed, or tell you to install Spotify again, only because GitHub was busy.

**Hide only slurs.** **Settings → Discord → Hide swear words** now has three choices: off, only the words that insult a group of people, or all swear words. If you had it on, it stays on all.

**Coming from 3.5.1 or older on Windows? Install this one by hand.** There, **Install update** closes Statusify and nothing happens. Quit Statusify (also from the icon next to the clock), then download and run [Statusify-Setup.exe](https://github.com/KurepaBoss/Statusify/releases/latest/download/Statusify-Setup.exe). Your settings and history stay. After that, the button works.

Notes for earlier versions are on the [Releases page](https://github.com/KurepaBoss/Statusify/releases).

---

## ✨ Features

**Presence and lyrics**
- 🎤 **Synced lyrics on your Discord status.** The current line is the status text of a *Listening* activity. Discord accepts only five updates every 20 seconds, so Statusify plans the updates a few seconds ahead from the lyric sheet and packs lines together before a fast passage instead of running out in the middle of one.
- 🔗 **Title linked to Spotify**, an optional *Listen on Spotify* button (Discord hides it from you), the album cover as the activity image and the album as its hover text.
- 🎵 **Spotify or YouTube Music.** YouTube Music works through the free Pear Desktop or YouTube Music Desktop App; see [YouTube Music](#youtube-music).
- 🖼️ **Your own picture** instead of the album cover, from a link (**Settings → Discord → Your own picture**).
- 🎸 **Instrumental breaks** show text of your own choosing instead of a blank line, and an optional *Paused* status stays up while you pause.
- 📚 **Two lyric sources**, tried in order: Spotify's own lyrics, then [LRCLIB](https://lrclib.net). LRCLIB starts two and a half seconds into a song that still has no lyrics, so a slow source never leaves you without. Lyrics you've heard before load instantly from a local cache, and lyrics you pick by hand are pinned to the song.
- ⏱️ **Timing offsets.** A global delay and a per-song offset (up to 5 seconds either way) for songs whose lyrics run early or late: **+** shows them later, **−** earlier.
- 🚫 **Blacklist.** Songs whose artist or title contains one of your terms never reach Discord.
- 🤐 **Hide swear words.** Stars out English swear words, or only slurs, in everything your status shows. Off unless you want it.
- ✏️ **Status templates.** Choose what the two lines of your status say, from ready-made layouts or your own with `{title}`, `{artist}`, `{album}` and `{lyric}`.
- 🎭 **App profiles.** Save several Discord Application IDs and switch between them without a restart.

**The app**
- 🌊 **The Lyrics page.** A lyric sheet that glides, blurs lines by their distance from the current one; breathing dots in instrumental breaks; the cover's colours moving behind it all.
- ⏯️ **Playback controls.** Previous, play/pause, next, shuffle, repeat, like, volume, a seek bar, the Up next queue (click a song to play it), and click-a-lyric-line to jump there.
- 🔎 **Wrong lyrics? Search…** finds another version on LRCLIB and pins it to the song; *Use Spotify's lyrics again* undoes it.
- 🌍 **Romanised or translated lines** under each lyric. Hangul, Cyrillic and Greek are romanised offline; other scripts and all translations use Google Translate (see [Privacy](#-privacy)).
- 🖼️ **Share a line as an image.** Save it as a PNG, or copy it to the clipboard.
- 📂 **History.** Every play saved after 20 seconds of listening, grouped by day (each day headed by its number of listening sessions and the day's total time), badges for synced and plain lyrics, and search across titles, artists and the lyrics themselves. A song's lyrics open as a sheet you can copy or export as a timestamped `.lrc` or plain `.txt`.
- 📊 **Stats.** Songs and listening time this session, top artists over seven days and all time, a plays-per-day heatmap (4 to 53 weeks, as many as fit the window's width), top songs, recently played, and a monthly **Wrapped** card you can copy or save as an image.
- 💊 **Mini player.** A compact pill with cover, current lyric and controls that snaps to screen edges. It fades while the mouse is away, unless you switch that off.
- 🪟 **Desktop overlay.** The current lyric, and optionally the next one, floating over other windows and borderless games. Clicks pass through it while it's locked; unlock it to drag it where you want.
- 🔔 **System tray.** Left-click opens Statusify, middle-click plays or pauses, the menu has the usual controls, and the tooltip shows the song and the current lyric.
- ⌨️ **Global hotkeys** (rebindable) and in-window shortcuts; see [Keyboard](#keyboard).
- 😴 **Sleep timer.** Pause Spotify after 15, 30 or 60 minutes, any number from 1 to 600, or at the end of the song.
- 🎨 **Themes.** Dark or light, an accent colour, the playing song's cover tinting the window, a choice of lyric fonts and sizes, and a *Motion* switch plus a *Performance* setting (Auto, Smooth, Fast) for slower PCs.
- ⚙️ **Start at login**, start minimised, close to the tray, always on top. A second launch just brings the running window to the front, or carries a command to the running app (`statusify --help`).

<details open>
<summary><b>A closer look</b></summary>
<br>
<table>
  <tr>
    <td align="center" width="33%"><img src="docs/lyrics.png" alt="The Lyrics page in a narrow window" /><br><sub>Lyrics</sub></td>
    <td align="center" width="33%"><img src="docs/history.png" alt="History, grouped by day, with a search box" /><br><sub>History</sub></td>
    <td align="center" width="33%"><img src="docs/stats.png" alt="Stats: overview tiles and top artists" /><br><sub>Stats</sub></td>
  </tr>
  <tr>
    <td align="center"><img src="docs/wrapped.png" alt="The activity heatmap and the monthly Wrapped card" /><br><sub>Activity and Wrapped</sub></td>
    <td align="center"><img src="docs/settings.png" alt="Settings: lyric offset, LRCLIB fallback and the desktop overlay options" /><br><sub>Settings</sub></td>
    <td align="center"><img src="docs/first-run.png" alt="The Welcome dialog: three steps for creating a Discord application and a field for its Application ID, with the No App ID pill at the top right" /><br><sub>First run</sub></td>
  </tr>
</table>
<p align="center">
  <img src="docs/mini.png" alt="The mini player pill" width="440" /><br><sub>Mini player</sub><br><br>
  <img src="docs/overlay.png" alt="The desktop lyrics overlay" width="540" /><br><sub>Desktop overlay (the real one is transparent, so it takes on whatever is behind it)</sub>
</p>
</details>

### Keyboard

| Where | Keys |
| --- | --- |
| **Global hotkeys** (work while other apps have focus; rebind them in Settings; on Wayland bind the matching `statusify --…` command in your compositor instead) | `Ctrl+Alt+S` pause or resume the Discord status, `Ctrl+Alt+N` skip track, `Ctrl+Alt+I` skip an instrumental break, `Ctrl+Alt+O` desktop overlay on/off |
| **In the Statusify window** | `Ctrl+1` to `Ctrl+4` switch page, `Space` play/pause, `Ctrl+Left` / `Ctrl+Right` previous / next, `Left` / `Right` seek 5 s (Lyrics page), `Ctrl+Up` / `Ctrl+Down` volume, `Ctrl+S` shuffle, `Ctrl+R` repeat, `Ctrl+L` like, `Ctrl+C` copy the current line, `Ctrl+F` search History, `Ctrl+M` mini player, `Ctrl+T` always on top, `F11` full screen |

---

## ⬇️ Install

<div align="center">

### **[Download Statusify-Setup.exe](https://github.com/KurepaBoss/Statusify/releases/latest/download/Statusify-Setup.exe)**

</div>

You need 64-bit Windows 10 or 11, the **desktop Discord app** (not Discord in a browser), and the **regular desktop Spotify** from [spotify.com](https://www.spotify.com/download/windows/). The Microsoft Store version of Spotify can't be modified by Spicetify, so lyrics won't work with it. Open Spotify once and log in before you start. (Only using YouTube Music? Then you need [one of its two apps](#youtube-music) instead of Spotify.) The window itself uses the Microsoft Edge WebView2 Runtime, which Windows 11 and up-to-date Windows 10 already have.

The installer is for you alone and asks for no administrator rights.

> **Windows may warn you the first time.** The installer isn't code-signed, so SmartScreen can say "Windows protected your PC": **More info → Run anyway**. Each release also carries a `SHA256SUMS.txt`; to check your download, run `Get-FileHash .\Statusify-Setup.exe -Algorithm SHA256` in PowerShell and compare the result with the line for `Statusify-Setup.exe`.

### 🐧 Linux

| You have | Get |
| --- | --- |
| Any distribution | **[Statusify.AppImage](https://github.com/KurepaBoss/Statusify/releases/latest/download/Statusify.AppImage)**: `chmod +x Statusify.AppImage`, then run it. It updates itself from Settings. |
| Debian, Ubuntu, Mint | the `.deb` from the [latest release](https://github.com/KurepaBoss/Statusify/releases/latest): `sudo apt install ./Statusify_*_amd64.deb` |
| Fedora, openSUSE | the `.rpm` from the [latest release](https://github.com/KurepaBoss/Statusify/releases/latest): `sudo dnf install ./Statusify-*.x86_64.rpm` |
| Arch | the PKGBUILD in [`packaging/aur/statusify-bin`](packaging/aur/statusify-bin) (`makepkg -si`), or build from source with `scripts/install-linux.sh` |

You need the **desktop Discord app** and a desktop Spotify client. (Statusify looks for Discord's socket where the official app, its Flatpak and Snap, and Vesktop put it; the official app is the one it was tested with.) For Spotify's own lyrics, the queue and likes, install [Spicetify](https://spicetify.app) and press **Settings → Spotify lyrics → Set up…**; without it Statusify still shows the song, with lyrics from LRCLIB. The [Linux guide](docs/linux.md) covers Wayland and X11, key bindings, the tray on GNOME, and building from source.

To check a download: `sha256sum -c SHA256SUMS.txt --ignore-missing` in the folder with the file and the release's `SHA256SUMS.txt`.

### First run

**1. Create your Discord application.** Statusify shows your music through an application of your own, and there's no shared one to borrow.
1. Go to the [Discord Developer Portal](https://discord.com/developers/applications) and click **New Application**.
2. Give it the name you want your status to carry, for example **Music**. Avoid "Spotify": it's a trademark, and Discord has rules against apps that pretend to be another one.
3. Open **General Information**, copy the **Application ID** and paste it into Statusify's *Welcome* dialog (**Save and continue**). It connects at once; no restart is needed. If you press *Later*, you can add it any time under **Settings → Discord → Application ID** (press **Add…**); while none is saved, the pill beside the song title (top right) says *No App ID*.

<div align="center">
  <img src="docs/first-run.png" alt="The Welcome to Statusify dialog: the three Developer Portal steps, a field for the Application ID, and the Later and Save and continue buttons" width="300" />
</div>

*Why that name?* Discord labels a Rich Presence activity with the name of the application that sent it, so a *Listening* activity reads **Listening to &lt;your application's name&gt;**. With **Song in the member list** on (the default) Statusify also asks Discord to show the song under your name in the member list instead of the application's name.

**2. Connect Spotify.** Right after you save the Application ID, Statusify asks where you listen to music. Pick **Spotify** (for YouTube Music, see [below](#youtube-music)) and it shows the steps, ticking them off as they're done. Press **Set up (restarts Spotify)**. (If you skip it, the same button is under **Settings → Spotify lyrics → Set up…**, next to a line saying whether the lyrics connection is up.) Statusify installs [Spicetify](https://spicetify.app) if you don't have it and registers its lyrics bridge in Spotify by running a bundled PowerShell script, `setup-spicetify.ps1`, in a window that shows its progress. Two things to know:
- It finishes with `spicetify apply`, which patches Spotify's interface and **restarts Spotify**. Music stops for a few seconds, so do it between songs, not mid-chorus.
- It runs as you, not as administrator. Spicetify refuses to run elevated, and it patches the per-user Spotify install.

**3. Play something.** Start a song in Spotify. The *Spotify* and *Discord* dots at the bottom of the Lyrics page light up, and your status shows the song and its lyrics.

**Is Spotify linked to your Discord?** Turn off **Display Spotify as your status** in Discord's settings, under **Connections** (some versions say *Connected Apps*). Otherwise Discord's own Spotify status can cover your lyrics.

### YouTube Music

YouTube Music has no official desktop app, so Statusify works with two free, open-source and unofficial ones: **[Pear Desktop](https://github.com/pear-devs/pear-desktop)** (the easier one to set up) and **[YouTube Music Desktop App](https://github.com/ytmdesktop/ytmdesktop)** (`ytmdesktop`). You need one of them installed; YouTube Music in a browser doesn't work.

Do step 1 of [First run](#first-run) (the Discord application); you can skip Spotify's step 2 if you only use YouTube Music. Then pick **YouTube Music** on the first start, or press **Settings → YouTube Music → Set up…** any time. Statusify shows these steps and ticks them off:

**With Pear Desktop**
1. Install it from its [download page](https://github.com/pear-devs/pear-desktop/releases/latest) and open it.
2. In its menu, turn on **Plugins → API Server**.
3. It asks whether Statusify may connect. Press **Allow**, then play a song.

**With YouTube Music Desktop App**
1. Install it from its [download page](https://github.com/ytmdesktop/ytmdesktop/releases/latest) and open it.
2. In its **Settings → Integrations**, turn on **Companion server**, then **Enable companion authorization** right under it.
3. Within a few seconds it asks about Statusify and shows a code, the same one as in Statusify's guide. Press **Allow** (you have 30 seconds), then play a song.

Good to know:
- With Spotify and YouTube Music both open, your status follows the one that started playing last.
- Lyrics come from LRCLIB only. A music video that is longer or shorter than the song often has none; the song version usually does.
- During an ad nothing is shown; the status comes back with the song.
- YouTube Music Desktop App's Companion server can be reached by other devices on your network too, but only a program you allowed gets anything from it.
- By default Pear Desktop's API Server can be reached by other devices on your network, though each has to be allowed first. To keep it on your PC, set **Plugins → API Server → Hostname** to `127.0.0.1`. Leave the port at `26538`.

### After a Spotify update

Spotify updates throw away Spicetify's changes, and the lyrics stop. Restarting Spotify won't bring them back, because Spotify runs the copy `spicetify apply` injected into its own files, not the extension file. Press **Settings → Spotify lyrics → Set up…** again: it's safe to repeat, and it re-applies the bridge (restarting Spotify).

Statusify copies its bridge into Spicetify's `Extensions` folder every time it starts, so all that's missing is the apply. If you'd rather do just that yourself, in a normal PowerShell window (not an administrator one):

```powershell
spicetify backup apply
```

(`spicetify apply` is enough if you've applied before.)

### Updating

**Settings → Updates → Check now** says whether a newer version exists and shows what's new in it. Statusify also checks in the background, every few hours at most; when it finds a newer version it opens the same dialog by itself, once for each version (*Later* closes it, and that version then shows only in Settings). To update, download the newer `Statusify-Setup.exe` from the [Releases page](https://github.com/KurepaBoss/Statusify/releases) and run it; a copy installed with `Statusify-Setup.exe` can also fetch the installer itself, check it against the published SHA-256 and run it. Your data lives outside the install folder, so it stays. On Linux an AppImage updates itself the same way (download, check, replace, restart); a `.deb`, `.rpm` or AUR package is updated by your package manager, and the dialog opens the release page.

---

## ❓ Common questions

**It works in the app, but my Discord doesn't show the lyrics. Why?**
Most likely Discord is showing its own Spotify status on top. In Discord's settings, open **Connections** (some versions say *Connected Apps*), find Spotify and turn off **Display Spotify as your status**. Still nothing? See [Troubleshooting](#-troubleshooting).

**Is it safe?**
All the code is here for anyone to read, and GitHub builds the installer from that same code. Windows may warn you the first time, because the installer isn't signed. You can also check the file on [VirusTotal](https://www.virustotal.com) before you open it. [Privacy](#-privacy) lists everything Statusify sends and where.

**Can I get banned for using it?**
For Discord, Statusify uses the same Rich Presence feature that games use to show what you're playing. It never asks for your Discord password or token. For Spotify, it uses [Spicetify](https://spicetify.app), an unofficial mod that Spotify doesn't support, so nobody can promise anything there. If that worries you, use YouTube Music, which doesn't need Spicetify.

**Does it work on my phone or on a Mac?**
No, only on Windows and Linux PCs. While it runs on your PC, friends can still see your status from their phones.

**Does it work with Apple Music or SoundCloud?**
Not right now. It works with Spotify and YouTube Music.

**Does YouTube Music work in the browser?**
No. You need one of two free apps, Pear Desktop or YouTube Music Desktop App. [Here's how to set it up](#youtube-music).

**Why do I have to make my own Discord application?**
Discord shows your status under the name of an application, and Statusify doesn't come with a shared one. Making one is free and takes about a minute. [Here are the steps](#first-run).

**It's stuck on connecting to Spotify. What do I do?**
Check that your Spotify is from [spotify.com](https://www.spotify.com/download/) and not from the Microsoft Store, because that one doesn't work. Then close Spotify fully, open it again and press **Settings → Spotify lyrics → Set up…**.

**I press "Install update", Statusify closes, and it's still the old version. What now?**
That's a bug on Windows in version 3.5.1 and older. Quit Statusify, then download and run [Statusify-Setup.exe](https://github.com/KurepaBoss/Statusify/releases/latest/download/Statusify-Setup.exe) once. It installs over the old version and keeps your settings. After that, the button works.

**The lyrics are spelled backwards. How do I fix it?**
Update to the newest version (**Settings → Updates → Check now**), then restart Spotify.

**The lyrics stopped after Spotify updated. How do I fix it?**
Press **Settings → Spotify lyrics → Set up…** again. Spotify updates remove the part that sends the lyrics, and this puts it back.

**The lyrics are too early or too late. Can I change that?**
Yes, with **Delay** at the bottom of the Lyrics page. Press **−** if they come too late and **+** if they come too early. Hold Shift while you click to change it for every song.

**Why does it skip lines, or show two at once?**
Discord only allows 5 status updates every 20 seconds. In fast songs, Statusify groups lines together to stay under that, and sometimes it has to skip one.

**Can I hide swear words?**
Yes, under **Settings → Discord → Hide swear words**. **All** hides every swear word it knows; **Only slurs** hides just the words that insult a group of people. It works for English words.

**Does it update itself?**
It tells you when there's a new version, and you press the button to install it. On Linux that works with the AppImage; the other packages are updated the way you installed them.

**How do I uninstall it?**
On Windows, remove it in Windows Settings like any other app. Your settings and history stay in `%APPDATA%\Statusify`, so delete that folder too if you don't want them. To put Spotify back to normal, open PowerShell and run `spicetify restore`. Skip that if you use Spicetify for other things, because it turns those off too.

---

## 🧩 How it works

```
Spotify + Spicetify ──[ lyrics-bridge.js ]──► ws://127.0.0.1:8765 ──► Statusify ──► Discord desktop app
  song, position (~2×/s), lyrics, queue        local WebSocket         plans each        local pipe
                                               (this PC only)          presence update   discord-ipc-N
```

- The bridge gets the song, its position, the queue and the lyrics from Spotify. It also carries your playback commands back: play, pause, seek, volume, like and so on.
- Statusify's side of the WebSocket listens on `127.0.0.1` only, so nothing outside your PC can reach it. The bridge expects port **8765**.
- Lyrics are chosen in this order: the one you pinned, one fetched ahead for an upcoming song, the local cache, what the bridge just fetched, then LRCLIB.
- Plays and cached lyrics go into a SQLite file, `history.db`, in Statusify's data folder.

---

## ⚙️ Your data

Statusify keeps its files in `%APPDATA%\Statusify`. If Statusify finds its data next to the exe instead, it uses that (a portable setup), and the `STATUSIFY_DATA_DIR` environment variable overrides both. **Settings → Diagnostics → Data folder** shows the folder in use and opens it.

| File | What it is |
| --- | --- |
| `statusify.cfg` | Your settings, window positions, per-song offsets and saved Discord profiles (a plain INI file). |
| `.env` | Your Discord Application ID. |
| `history.db` | Listening history, the lyrics cache and lyrics you picked by hand (SQLite). |
| `translations.db` | Cached romanisations and translations of lyric lines. |
| `np_timing.db` | Word timing saved by versions before 3.5.1. |
| `statusify-rs.log` | The diagnostic log, also readable under **Settings → Diagnostics → Log**. |
| `.artcache\` | Cover art, so a song's cover isn't downloaded twice. |
| `exports\` | Lyrics you export as `.lrc` or `.txt`. |

The Microsoft WebView2 engine keeps its own browser cache separately, under `%LOCALAPPDATA%\com.statusify.app`.

---

## 🩺 Troubleshooting

**Nothing shows on Discord.** The pill beside the song title on the Lyrics page is green (*On Discord*) only while Statusify is connected to Discord; otherwise it says *No App ID* or *Discord not connected*, and hovering it gives the reason. Check, in order:
1. The Discord *desktop* app is running. Statusify talks to it over a local pipe, which Discord in a browser doesn't have.
2. **Settings → Discord → Connection → Test** sends a test status. If it fails, press **Reconnect**.
3. The line under the lyrics says no Discord Application ID has been added yet: add yours (see [First run](#first-run)).
4. Discord's own privacy settings allow your activity to be shown (**Activity Privacy** in Discord's settings). A status can't appear if Discord is told not to share it.
5. Discord isn't showing its own Spotify status instead; see the next one.

**Discord shows the song, but not the lyrics.** That's Discord's own Spotify status, which can cover Statusify's. You can tell by the small Spotify logo next to *Listening to Spotify*. In Discord's settings, open **Connections** (some versions say *Connected Apps*), find Spotify and turn off **Display Spotify as your status**. Spotify can stay linked.

**The Spotify dot is dark, or there are no lyrics at all.** The bridge isn't connected. It's usually one of these:
- Spotify was updated. See [After a Spotify update](#after-a-spotify-update). **Settings → Spotify lyrics** shows whether the connection is up.
- You have the Microsoft Store version of Spotify, which Spicetify can't patch. Replace it with the one from spotify.com.
- To see whether the bridge is alive, open Spotify's DevTools (`Ctrl+Shift+I`; run `spicetify enable-devtools` and apply if it doesn't open) and look for `[LyricsBridge] Connected.` in the Console tab.

**YouTube Music isn't found.** **Settings → YouTube Music → Connection** says what's missing. *Not found*: open your app and turn on **Plugins → API Server** (Pear Desktop) or **Settings → Integrations → Companion server** (YouTube Music Desktop App); there, also turn on **Enable companion authorization**. *Waiting for you*: press **Allow** in the app. *Not allowed*: turn **Use YouTube Music** off and on, and you're asked again.

**"Port 8765 is in use".** Another program has the bridge's port, most likely the old Python Statusify or a second copy of this one. Quit it from its tray icon. Statusify never takes the port by force.

**No lyrics on one song.** Spotify has none, and LRCLIB found no match either. Try **⋯ → Wrong lyrics? Search…** on the Lyrics page. Even then your status still shows the title, artist and cover.

**Lyrics are early or late.** Use the **Delay** stepper on the Lyrics page: lyrics too early, press **+** (they come later); too late, press **−** (they come earlier). It shifts the song that's playing by 0.1 s a click; hold Shift to change the delay for every song, and double-click the value to reset it. **Settings → Lyrics → Offset for this track** does the same in 250 ms steps.

**Some lines never reach Discord.** Discord allows five status updates every 20 seconds, and a very fast verse can outrun that even with planning. The bottom of the Lyrics page counts *lines dropped* and shows a *Rate limited* countdown while a line is waiting. The same limit is why, after a stop of only a few seconds in a fast verse, the lyric can take a few seconds to come back when you press play.

**The status stopped updating.** **Settings → Discord → Reconnect**. Statusify also reconnects by itself when Discord restarts.

**The window is gone.** With *Close to the tray* on, closing the window keeps Statusify running. Click the tray icon, or launch Statusify again; the running copy comes forward.

**Something else.** **Settings → Diagnostics → Log** shows what Statusify has been doing, including the bridge's connection events and lyric lookups (prefixed `[Bridge]`). Please attach it when you open an [issue](https://github.com/KurepaBoss/Statusify/issues).

---

## 🔁 Migrating from the Python version

Version 3 reads the files the Python app (2.x) wrote. They are the *same files with the same layout*: `history.db` has the same three tables with the same columns (`plays`, `lyrics`, `lyric_pins`), `statusify.cfg` is the same INI file with the same keys, `.env` is the same file, and `translations.db` has the same table. Nothing is converted or imported. The one thing that isn't reused is the cover art the Python app cached in `.artcache`: version 3 names its files differently and simply refills the cache as you listen.

**What to do**
1. **Quit the Python Statusify** (tray icon → Quit). Both apps want port 8765 and the same Discord pipe, so don't run them together.
2. **Copy your data first.** The Python app lives in `%LOCALAPPDATA%\Programs\Statusify` if you used its installer, or in the folder you ran it from. Copy `statusify.cfg`, `.env`, `history.db` and `translations.db` (with any `history.db-wal` and `history.db-shm` beside them) into `%APPDATA%\Statusify`. **Do this before step 3**: the old uninstaller deletes `statusify.cfg` and `.env`.
3. **Uninstall the Python version, then install version 3**, and only after step 2: the old uninstaller deletes your settings. The order matters for the bridge, too. The old uninstaller also removes the lyrics bridge from Spicetify, and version 3's bridge has the same file name (`lyrics-bridge.js`), so uninstalling afterwards switches the new one off. If you've done it in the wrong order, run the bridge setup again, or `spicetify config extensions lyrics-bridge.js` followed by `spicetify apply`. On the installer's last page, *Create desktop shortcut* is ticked by default and replaces any shortcut named *Statusify* that is already on your Desktop (the old app's, if you kept it); untick it to keep that one.
4. Start Statusify. Your history, stats, offsets, blacklist and Discord profiles are all there.

**To leave the data where it is** instead of copying it, set `STATUSIFY_DATA_DIR` to the old folder (`setx STATUSIFY_DATA_DIR "C:\path\to\old\folder"`, then start Statusify again). Statusify also uses data it finds next to its own exe, so a copy of the exe placed in that folder works too. Remember that uninstalling the old version removes its settings files.

*Launch when Windows starts* is a separate switch in each app: version 3 keeps its own entry and never touches the Python app's Startup shortcut (and the Python app never touches version 3's). If both are on, both start when you sign in and race for port 8765. Settings then shows *The old Statusify also starts with Windows* with a **Turn off the old one** button, which deletes that Startup shortcut, and only when you press it.

Keep a copy of your old files until you're happy with version 3. It writes the same formats, so the Python app should still be able to read them, but nobody has tested that direction.

---

## 🔒 Privacy

Everything Statusify records stays on your PC: your history, your lyrics cache, your settings and your Application ID. It has no account, no analytics and no telemetry. These are *all* the network connections it, its bridge and its setup make:

| What | Where | What is sent | When |
| --- | --- | --- | --- |
| Lyrics fallback | `lrclib.net` (LRCLIB) | The artist and the title, as a search; or the text you type into **Wrong lyrics? Search…** | A song has no lyrics from the other sources (switchable under **Settings → Lyrics**), and when you search by hand |
| Cover art | An image address on Spotify's CDN (`i.scdn.co`), as the bridge reports it, on Google's for YouTube Music, as its app reports it, or the link you gave under **Your own picture** | A plain download of the image | For each new song, for the window's colours; the queue, History and Stats lists and the Wrapped image load covers the same way. Saved in `.artcache` |
| Update check | `api.github.com`, this repository's public releases list | A plain request that names Statusify and its version (no account, no ID) | In the background, at most every few hours while Statusify runs, and when you press **Check now** under **Settings → Updates** |
| Translation | `translate.googleapis.com` (Google Translate's web endpoint) | The lyric lines of the current song | Only if **Under each line** is on: every line for Translated or Both, and for Romanised only the lines it can't romanise offline (anything but Hangul, Cyrillic and Greek). Results are cached in `translations.db` |
| Installing an update | This repository's release on `github.com` | A plain download of the installer and `SHA256SUMS.txt`; the installer is only run if its checksum matches | Only when you choose to install an update |
| Your Discord status | The Discord desktop app on your PC, through its local pipe | The title, artist, album, cover URL, the current lyric line and the song's progress, plus a link to the track on Spotify or YouTube Music and a *Listen on* button unless you've switched them off | While a song plays and sharing is on. Discord then shows it to others. Statusify itself never contacts Discord's servers |
| Links you click | Your browser or Spotify | Nothing from Statusify | The Developer Portal link in the Welcome dialog, and **Open in Spotify** in History |

**The bridge** runs inside Spotify, not in Statusify, and installs with it:

| What | Where | What is sent |
| --- | --- | --- |
| Spotify's own lyrics | `spclient.wg.spotify.com`, through Spotify's own client | What Spotify's own lyrics view sends |

**Setting up Spicetify**, only if it isn't installed yet: the setup script reads `api.github.com/repos/spicetify/cli/releases/latest` and downloads the Spicetify release it names from GitHub. That is always the latest release: Statusify pins no version and checks no checksum for it (Spicetify's own installer works the same way). The script also adds Spicetify's folder, `%LOCALAPPDATA%\spicetify`, to your user `PATH`. The installer may fetch the Microsoft Edge WebView2 Runtime from Microsoft on a PC that lacks it.

The WebView2 engine that draws the window is Microsoft's own component, with its own network behaviour (it keeps itself updated, for one). Statusify doesn't control that.

**Security notes**
- The bridge's WebSocket listens on `127.0.0.1:8765` only, so nothing outside your PC can reach it. It does not check who connects, though: any program on your PC (in principle, also a web page open in your browser) can connect, pose as the bridge, feed Statusify made-up songs and lyrics that then show on your Discord status, and have it download a cover image from an address of its choosing. Tightening this (an origin check, and limits on where cover art may come from) is planned for a later release.

---

## 🛠️ Build from source

You need [Rust](https://rustup.rs) (stable, with the MSVC toolchain and the Visual Studio 2022 Build Tools' C++ workload), [Node.js](https://nodejs.org) 24, and the WebView2 Runtime.

```powershell
npm ci
npm run build                 # type-check and bundle the frontend into dist\
npx tauri build --no-bundle   # the app only: src-tauri\target\release\statusify-rs.exe
npx tauri build               # the NSIS installer: src-tauri\target\release\bundle\nsis\
```

On Linux, install the libraries first (Arch: `sudo pacman -S --needed base-devel rust nodejs npm webkit2gtk-4.1 libayatana-appindicator gtk-layer-shell librsvg patchelf`; the [Linux guide](docs/linux.md) lists the Debian and Fedora names). `npx tauri build` then makes the `.deb`, `.rpm` and AppImage under `src-tauri/target/release/bundle/`, and `bash scripts/install-linux.sh` builds and installs it for your user without packaging anything.

A plain `cargo build` makes a development-mode exe that does **not** embed the frontend. Use `tauri build`. For a live-reloading window, run `npx tauri dev`.

**A throwaway copy beside your real install.** These settings keep a test copy away from your data, your port and your Discord profile:

- `STATUSIFY_DATA_DIR` points it at an empty folder, and `STATUSIFY_PORT` gives it a port other than 8765. (The bridge always uses 8765, so a copy on another port needs a fake bridge.)
- Leave `DISCORD_APP_ID` unset and no `.env` in that folder, so it never touches a Discord profile.
- Statusify allows one running copy per app identifier. To run a second build while an installed one is open, build it with another identifier, for example `$env:TAURI_CONFIG='{"identifier":"com.statusify.test"}'` before `tauri build`.

### Releasing

1. Bump the version everywhere: `package.json`, `package-lock.json`, `src-tauri/Cargo.toml`, `src-tauri/Cargo.lock` and `src-tauri/tauri.conf.json`. Update the README's header, its badge and its *What's New* section (it holds only the latest release's notes).
2. `node scripts/check-version-sync.mjs --strict` confirms they all agree.
To build the installer by hand, `powershell -ExecutionPolicy Bypass -File scripts\package.ps1 -Strict` does the version check, `npm ci`, the frontend and `tauri build --bundles nsis`, and writes `release-assets\` with `Statusify-Setup.exe`, the versioned copy and `SHA256SUMS.txt` (see `docs/RELEASING.md`).
3. Push a tag, `git tag v3.1.0 && git push origin v3.1.0`. The *Release* workflow builds the Windows installer (`Statusify-Setup.exe` and the versioned `Statusify_3.1.0_x64-setup.exe`) and the Linux packages (`Statusify.AppImage`, the versioned AppImage, the `.deb` and the `.rpm`), publishes them with one `SHA256SUMS.txt`, and uses the README's *What's New* section as the release notes. It stops with an error if that section is missing, empty, unfinished or contains relative links, or if the tag and the version disagree.

---

## 🧪 Tests

```powershell
npm ci
npm run build                  # the Rust crate embeds dist\, so build the frontend first
node --test                    # the frontend logic and the release scripts
cd src-tauri
cargo test --release           # the backend
```

The Rust tests run against fakes, a local stand-in for LRCLIB and a fake Discord pipe, and never touch the network or a real Discord profile. The *Tests* workflow runs all of this, plus the version check, on Windows and on Linux, on every push and pull request.

---

## 🙏 Credits

- [Spicetify](https://spicetify.app) puts the bridge inside Spotify.
- [LRCLIB](https://lrclib.net) is a free, open lyrics database and the fallback source.
- [Tauri](https://tauri.app), [Tokio](https://tokio.rs), [rusqlite](https://github.com/rusqlite/rusqlite) and [reqwest](https://github.com/seanmonstar/reqwest) do most of the work underneath.
- Statusify doesn't host lyrics. They belong to their rights holders, and Statusify only fetches and caches them for you.

## 🤝 Contributing
Found a bug or have a suggestion? Open an [Issue](https://github.com/KurepaBoss/Statusify/issues) or submit a Pull Request.

## 📄 License
Released under the [MIT License](LICENSE).

**Made with ❤️ by [KurepaBoss](https://github.com/KurepaBoss)**
