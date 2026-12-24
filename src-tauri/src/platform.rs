//! Desktop paths and the explicit offline-presence switch.
use std::path::PathBuf;

pub const RPC_DISABLED_NOTE: &str = "Discord sharing is disabled for this launch. Spotify lyrics and playback controls still work.";

pub fn rpc_disabled() -> bool {
    std::env::args_os().any(|a| a == "--disable-rpc") || std::env::var("STATUSIFY_DISABLE_RPC")
        .map(|s| matches!(s.trim().to_ascii_lowercase().as_str(), "1" | "true" | "yes" | "on"))
        .unwrap_or(false)
}

/// Absolute XDG paths only, as required by the base-directory convention.
pub fn xdg_dir(key: &str, fallback: &str) -> Option<PathBuf> {
    std::env::var_os(key).map(PathBuf::from).filter(|p| p.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(fallback)))
}

/// The file that starts this app again: the AppImage when it runs from one
/// (the binary inside it lives in a mount that goes away), else the binary.
pub fn self_exe() -> std::io::Result<PathBuf> {
    #[cfg(target_os = "linux")]
    if let Some(p) = std::env::var_os("APPIMAGE").map(PathBuf::from).filter(|p| p.is_absolute() && p.is_file()) {
        return Ok(p);
    }
    std::env::current_exe()
}

pub fn spicetify_root() -> Option<PathBuf> {
    #[cfg(windows)]
    { std::env::var_os("APPDATA").map(PathBuf::from) }
    #[cfg(not(windows))]
    { xdg_dir("XDG_CONFIG_HOME", ".config") }
}

#[cfg(not(windows))]
pub fn font_families() -> Vec<String> {
    let mut names = vec!["sans-serif".to_string()];
    if let Ok(out) = std::process::Command::new("fc-list").args(["-f", "%{family}\\n"]).output() {
        if out.status.success() {
            let mut found: Vec<String> = String::from_utf8_lossy(&out.stdout).lines()
                .flat_map(|line| line.split(','))
                .map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect();
            found.sort();
            found.dedup();
            names.extend(found);
        }
    }
    names
}

#[cfg(unix)]
pub fn discord_socket_prefixes(prefix: &str) -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = ["XDG_RUNTIME_DIR", "TMPDIR", "TMP", "TEMP"].iter()
        .filter_map(std::env::var_os).map(PathBuf::from).filter(|p| p.is_absolute()).collect();
    dirs.push(PathBuf::from("/tmp"));
    let mut out = Vec::new();
    for dir in dirs {
        for relative in ["", "app/com.discordapp.Discord", "snap.discord", "discord", "vesktop"] {
            let path = dir.join(relative).join(prefix);
            if !out.contains(&path) { out.push(path); }
        }
    }
    out
}

// ── Display backend (Linux) ──────────────────────────────────────────

/// Set once at startup: the overlay and the mini player are layer-shell
/// surfaces (native Wayland on a compositor that has the protocol).
#[cfg(target_os = "linux")]
static LAYER_SHELL: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// True when the mini player and the overlay are layer-shell surfaces.
pub fn layer_shell() -> bool {
    #[cfg(target_os = "linux")]
    { LAYER_SHELL.load(std::sync::atomic::Ordering::Relaxed) }
    #[cfg(not(target_os = "linux"))]
    { false }
}

/// Pick the GDK backend before GTK starts, and say which one in the log.
///
/// The mini player and the lyrics overlay need to sit above other windows at
/// a position of their own choosing. A Wayland compositor only allows that
/// through the layer-shell protocol (wlroots compositors, Hyprland, KDE,
/// COSMIC); where it exists the app runs natively on Wayland and uses it.
/// Without it (GNOME) an X11 window under XWayland is the only way to place a
/// window, so the app runs there, as it does in an X11 session. An explicit
/// `GDK_BACKEND` is always respected.
///
/// This used to be the job of a launcher script, which every other way of
/// starting the binary (the autostart entry, a package's desktop file, an
/// AppImage) went around.
#[cfg(target_os = "linux")]
pub fn choose_display_backend() -> &'static str {
    use std::sync::atomic::Ordering;
    let wayland_session = std::env::var_os("WAYLAND_DISPLAY").is_some_and(|v| !v.is_empty());
    let given = std::env::var("GDK_BACKEND").ok().filter(|v| !v.trim().is_empty());
    match given.as_deref().map(|v| v.split(',').next().unwrap_or("").trim().to_ascii_lowercase()) {
        Some(first) => {
            if first == "wayland" && wayland_session && wayland_has_layer_shell() {
                LAYER_SHELL.store(true, Ordering::Relaxed);
                return "Wayland with layer-shell (GDK_BACKEND is set)";
            }
            "as GDK_BACKEND says"
        }
        None if !wayland_session => "X11",
        None if wayland_has_layer_shell() => {
            LAYER_SHELL.store(true, Ordering::Relaxed);
            // GTK would pick Wayland by itself; say so, in case a toolkit default changes.
            std::env::set_var("GDK_BACKEND", "wayland");
            "Wayland with layer-shell"
        }
        None if std::env::var_os("DISPLAY").is_some_and(|v| !v.is_empty()) => {
            std::env::set_var("GDK_BACKEND", "x11");
            "XWayland (this compositor has no layer-shell)"
        }
        None => "Wayland without layer-shell (no XWayland to fall back to)",
    }
}

/// Does the compositor advertise `zwlr_layer_shell_v1`? Asked over the Wayland
/// socket directly (one registry round trip), because GTK cannot be asked
/// before it has been started and by then the backend is chosen.
#[cfg(target_os = "linux")]
fn wayland_has_layer_shell() -> bool {
    use std::io::{Read, Write};
    let Some(name) = std::env::var_os("WAYLAND_DISPLAY") else { return false };
    let mut path = PathBuf::from(name);
    if !path.is_absolute() {
        let Some(rt) = std::env::var_os("XDG_RUNTIME_DIR") else { return false };
        path = PathBuf::from(rt).join(path);
    }
    let Ok(mut sock) = std::os::unix::net::UnixStream::connect(&path) else { return false };
    let _ = sock.set_read_timeout(Some(std::time::Duration::from_millis(1500)));
    // wl_display(1).get_registry(new id 2), then wl_display(1).sync(new id 3).
    let words: [u32; 6] = [1, (12 << 16) | 1, 2, 1, 12 << 16, 3];
    let bytes: Vec<u8> = words.iter().flat_map(|w| w.to_ne_bytes()).collect();
    if sock.write_all(&bytes).is_err() {
        return false;
    }
    let mut buf: Vec<u8> = Vec::new();
    let mut chunk = [0u8; 4096];
    loop {
        match wayland_scan(&buf) {
            Some(found) => return found,
            None => match sock.read(&mut chunk) {
                Ok(n) if n > 0 => buf.extend_from_slice(&chunk[..n]),
                _ => return false,
            },
        }
    }
}

/// Read the registry's answer: Some(true) once layer-shell is listed,
/// Some(false) when the list ended (or the compositor objected) without it,
/// None while more bytes are needed.
#[cfg(any(target_os = "linux", test))]
fn wayland_scan(buf: &[u8]) -> Option<bool> {
    let word = |at: usize| buf.get(at..at + 4).map(|b| u32::from_ne_bytes([b[0], b[1], b[2], b[3]]));
    let mut at = 0;
    loop {
        let (id, head) = (word(at)?, word(at + 4)?);
        let (size, opcode) = ((head >> 16) as usize, head & 0xffff);
        if size < 8 || size % 4 != 0 {
            return Some(false);
        }
        let body = buf.get(at + 8..at + size)?;
        match (id, opcode) {
            // wl_registry.global(name, interface, version)
            (2, 0) => {
                let len = body.get(4..8).map(|b| u32::from_ne_bytes([b[0], b[1], b[2], b[3]]) as usize).unwrap_or(0);
                let iface = body.get(8..8 + len.saturating_sub(1)).unwrap_or(&[]);
                if iface == b"zwlr_layer_shell_v1" {
                    return Some(true);
                }
            }
            // wl_callback.done: every global has been listed. wl_display.error: give up.
            (3, 0) | (1, 0) => return Some(false),
            _ => {}
        }
        at += size;
    }
}

// ── Desktop entry (Linux) ────────────────────────────────────────────

/// What the application entry may be called: the install script's, a
/// package's (Tauri names it after the product), and the first beta's.
#[cfg(not(windows))]
pub const DESKTOP_ENTRY_NAMES: &[&str] = &["statusify.desktop", "Statusify.desktop", "com.statusify.app.desktop"];

/// A desktop entry that starts `exe`. Exec has its own quoting rules: the
/// path goes in double quotes with `"`, `` ` ``, `$` and `\` escaped, and a
/// literal `%` doubled.
#[cfg(not(windows))]
pub fn desktop_entry(exe: &str) -> String {
    let mut quoted = String::new();
    for c in exe.chars() {
        match c {
            '"' | '`' | '$' | '\\' => {
                quoted.push('\\');
                quoted.push(c);
            }
            '%' => quoted.push_str("%%"),
            _ => quoted.push(c),
        }
    }
    format!(
        "[Desktop Entry]\nType=Application\nName=Statusify\nComment=Synced Spotify lyrics on your Discord status\n\
         Exec=\"{quoted}\"\nIcon=statusify\nTerminal=false\nCategories=AudioVideo;Audio;\nStartupWMClass=statusify\n"
    )
}

// ── Terminals (Linux) ────────────────────────────────────────────────

/// Terminal emulators and how each is told to run a command, most specific
/// first. `xdg-terminal-exec` is the desktop's own answer where it exists.
#[cfg(not(windows))]
const TERMINALS: &[(&str, &[&str])] = &[
    ("xdg-terminal-exec", &[]),
    ("kitty", &["-e"]),
    ("foot", &["-e"]),
    ("ghostty", &["-e"]),
    ("alacritty", &["-e"]),
    ("wezterm", &["start", "--"]),
    ("konsole", &["-e"]),
    ("ptyxis", &["--"]),
    ("kgx", &["-e"]),
    ("gnome-terminal", &["--"]),
    ("xfce4-terminal", &["-x"]),
    ("tilix", &["-e"]),
    ("terminator", &["-x"]),
    ("lxterminal", &["-e"]),
    ("mate-terminal", &["-x"]),
    ("st", &["-e"]),
    ("urxvt", &["-e"]),
    ("xterm", &["-e"]),
];

#[cfg(not(windows))]
fn on_path(name: &str) -> bool {
    if name.contains('/') {
        return std::path::Path::new(name).is_file();
    }
    std::env::var_os("PATH").is_some_and(|p| std::env::split_paths(&p).any(|d| d.join(name).is_file()))
}

/// The terminal to open for something the user should watch, and the
/// arguments that make it run a command: `$TERMINAL` when it is set and
/// installed, else the first known terminal found on PATH.
#[cfg(not(windows))]
pub fn terminal() -> Option<(String, Vec<String>)> {
    terminal_from(std::env::var("TERMINAL").ok().as_deref(), on_path)
}

#[cfg(not(windows))]
pub fn terminal_from(preferred: Option<&str>, exists: impl Fn(&str) -> bool) -> Option<(String, Vec<String>)> {
    let flags = |name: &str| -> Vec<String> {
        let base = name.rsplit('/').next().unwrap_or(name);
        TERMINALS.iter().find(|t| t.0 == base).map_or(vec!["-e".to_string()], |t| t.1.iter().map(|s| s.to_string()).collect())
    };
    if let Some(t) = preferred.map(str::trim).filter(|t| !t.is_empty() && exists(t)) {
        return Some((t.to_string(), flags(t)));
    }
    TERMINALS.iter().find(|t| exists(t.0)).map(|t| (t.0.to_string(), flags(t.0)))
}

/// An AppImage points the loader, GTK, Python and more at the libraries it
/// carries. A program of the system's started with that uses the wrong ones
/// and can crash at once (`gio`: "undefined symbol"), so links did nothing.
/// Takes everything inside the AppImage out of `c`'s environment.
#[cfg(not(windows))]
pub fn outside_appimage(c: &mut std::process::Command) {
    let Some(dir) = std::env::var("APPDIR").ok().filter(|d| d.starts_with('/')) else { return };
    for (k, v) in without_dir(&dir, std::env::vars_os().filter_map(|(k, v)| Some((k.into_string().ok()?, v.into_string().ok()?)))) {
        match v {
            Some(v) => c.env(k, v),
            None => c.env_remove(k),
        };
    }
    // Set by the AppImage's start script, for its own copy of GTK.
    c.env_remove("GTK_THEME");
}

/// The variables that mention `dir`, with what is left of them (None: nothing).
#[cfg(not(windows))]
fn without_dir(dir: &str, vars: impl Iterator<Item = (String, String)>) -> Vec<(String, Option<String>)> {
    vars.filter(|(_, v)| v.contains(dir))
        .map(|(k, v)| {
            let left: Vec<&str> = v.split(':').filter(|p| !p.is_empty() && !p.starts_with(dir)).collect();
            (k, (!left.is_empty()).then(|| left.join(":")))
        })
        .collect()
}

/// Open a link or folder with the user's own program for it. An opener that
/// fails does so within moments; one still running then has done its job
/// (some stay until the browser is closed).
#[cfg(not(windows))]
pub fn open(target: &std::ffi::OsStr) -> Result<(), String> {
    let mut why = String::new();
    for (program, args) in [("xdg-open", &[][..]), ("gio", &["open"][..])] {
        let mut c = std::process::Command::new(program);
        outside_appimage(&mut c);
        let mut child = match c.args(args).arg(target).stdin(std::process::Stdio::null()).spawn() {
            Ok(child) => child,
            Err(e) => {
                why = format!("{program}: {e}");
                continue;
            }
        };
        let end = std::time::Instant::now() + std::time::Duration::from_secs(3);
        loop {
            match child.try_wait() {
                Ok(Some(s)) if s.success() => return Ok(()),
                Ok(Some(s)) => {
                    why = format!("{program}: {s}");
                    break;
                }
                _ if std::time::Instant::now() >= end => {
                    std::thread::spawn(move || child.wait());
                    return Ok(());
                }
                _ => std::thread::sleep(std::time::Duration::from_millis(50)),
            }
        }
    }
    Err(why)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(not(windows))]
    #[test]
    fn programs_started_from_an_appimage_get_the_systems_libraries() {
        let v = |k: &str, v: &str| (k.to_string(), v.to_string());
        let vars = [v("LD_LIBRARY_PATH", "/tmp/.mount_S/usr/lib/:/tmp/.mount_S/lib/:"), v("PATH", "/tmp/.mount_S/usr/bin/:/usr/bin:/bin"), v("HOME", "/home/u")];
        assert_eq!(without_dir("/tmp/.mount_S", vars.into_iter()), vec![("LD_LIBRARY_PATH".into(), None), ("PATH".into(), Some("/usr/bin:/bin".into()))]);
    }

    fn msg(id: u32, opcode: u32, body: &[u8]) -> Vec<u8> {
        let mut v = id.to_ne_bytes().to_vec();
        v.extend((((8 + body.len()) as u32) << 16 | opcode).to_ne_bytes());
        v.extend(body);
        v
    }

    fn global(name: u32, iface: &str) -> Vec<u8> {
        let mut body = name.to_ne_bytes().to_vec();
        body.extend(((iface.len() + 1) as u32).to_ne_bytes());
        body.extend(iface.as_bytes());
        body.push(0);
        while body.len() % 4 != 0 {
            body.push(0);
        }
        body.extend(1u32.to_ne_bytes());
        msg(2, 0, &body)
    }

    #[test]
    fn the_registry_answer_is_read_for_layer_shell() {
        let done = msg(3, 0, &0u32.to_ne_bytes());
        let mut with = global(1, "wl_compositor");
        with.extend(global(2, "zwlr_layer_shell_v1"));
        with.extend(&done);
        assert_eq!(wayland_scan(&with), Some(true));

        let mut without = global(1, "wl_compositor");
        without.extend(global(2, "xdg_wm_base"));
        assert_eq!(wayland_scan(&without), None, "the list has not ended yet");
        assert_eq!(wayland_scan(&without[..without.len() - 3]), None, "half a message");
        without.extend(&done);
        assert_eq!(wayland_scan(&without), Some(false));
        assert_eq!(wayland_scan(&[0u8; 8]), Some(false), "nonsense is not a yes");
    }

    #[cfg(not(windows))]
    #[test]
    fn a_desktop_entry_quotes_its_command() {
        let e = desktop_entry("/home/me/Apps/Statusify.AppImage");
        assert!(e.contains("\nExec=\"/home/me/Apps/Statusify.AppImage\"\n"), "{e}");
        assert!(e.starts_with("[Desktop Entry]\n") && e.contains("\nIcon=statusify\n") && e.ends_with('\n'));
        let odd = desktop_entry(r#"/tmp/a "b" $c 100%/x\y"#);
        assert!(odd.contains(r#"Exec="/tmp/a \"b\" \$c 100%%/x\\y""#), "{odd}");
    }

    #[cfg(not(windows))]
    #[test]
    fn the_terminal_is_the_users_or_the_first_one_installed() {
        let has = |names: &'static [&'static str]| move |n: &str| names.contains(&n);
        assert_eq!(terminal_from(Some("foot"), has(&["foot", "kitty"])), Some(("foot".into(), vec!["-e".into()])));
        // $TERMINAL names something that is not installed: fall back.
        // KDE Plasma: no $TERMINAL, only Konsole.
        assert_eq!(terminal_from(None, has(&["konsole"])), Some(("konsole".into(), vec!["-e".into()])));
        assert_eq!(terminal_from(Some("kitty"), has(&["gnome-terminal"])), Some(("gnome-terminal".into(), vec!["--".into()])));
        assert_eq!(terminal_from(None, has(&["wezterm", "xterm"])), Some(("wezterm".into(), vec!["start".into(), "--".into()])));
        assert_eq!(terminal_from(Some("/opt/term/myterm"), has(&["/opt/term/myterm"])).unwrap().1, vec!["-e".to_string()]);
        assert_eq!(terminal_from(None, has(&[])), None);
    }
}
