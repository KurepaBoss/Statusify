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
