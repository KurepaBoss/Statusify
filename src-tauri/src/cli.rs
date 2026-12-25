//! Command-line actions: `statusify --toggle-status` and friends.
//!
//! A second launch never starts a second app; the single-instance plugin
//! hands its arguments to the running one. With an action among them the
//! running app does that instead of raising its window. This is how global
//! hotkeys are done on Wayland, where no application can grab a key: bind the
//! command in the compositor (Hyprland: `bind = CTRL ALT, S, exec, statusify
//! --toggle-status`). It works the same everywhere else.

use crate::features::Ctx;
use serde_json::json;
use std::sync::Arc;

/// (flag, what it does). The order is the order `--help` lists them in.
pub const ACTIONS: &[(&str, &str)] = &[
    ("--show", "Bring the Statusify window to the front (the default)"),
    ("--toggle-status", "Pause or resume the Discord status"),
    ("--play-pause", "Play or pause"),
    ("--next", "Skip to the next track"),
    ("--previous", "Go back to the previous track"),
    ("--skip-instrumental", "Jump to the next lyric line"),
    ("--toggle-overlay", "Turn the desktop lyrics overlay on or off"),
    ("--toggle-overlay-lock", "Lock or unlock the overlay (unlocked, it can be moved)"),
    ("--toggle-mini", "Open or close the mini player"),
    ("--toggle-mini-lock", "Lock or unlock the mini player (locked, clicks go through it)"),
    ("--quit", "Quit Statusify"),
];

pub fn usage() -> String {
    let mut out = format!("Statusify {}\n\nUsage: statusify [ACTION] [OPTIONS]\n\nActions (sent to the running Statusify):\n", env!("CARGO_PKG_VERSION"));
    for (flag, what) in ACTIONS {
        out.push_str(&format!("  {flag:<24}{what}\n"));
    }
    out.push_str(
        "\nOptions:\n  --disable-rpc           Start without connecting to Discord\n  --version               Print the version\n  --help                  Print this\n\n\
         Bind an action to a key in your desktop's or compositor's shortcut settings.\n",
    );
    out
}

/// The actions among a launch's arguments, in order (unknown ones are not ours to judge).
pub fn actions<S: AsRef<str>>(args: &[S]) -> Vec<&'static str> {
    args.iter().filter_map(|a| ACTIONS.iter().find(|(f, _)| *f == a.as_ref()).map(|(f, _)| *f)).collect()
}

/// `--help` and `--version` answer and exit before anything is started.
pub fn answer_and_exit_if_asked() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "--help" || a == "-h") {
        print!("{}", usage());
        std::process::exit(0);
    }
    if args.iter().any(|a| a == "--version" || a == "-V") {
        println!("Statusify {}", env!("CARGO_PKG_VERSION"));
        std::process::exit(0);
    }
}

/// Do one action in the running app. Off the UI thread: some of these block.
pub fn run(ctx: &Arc<Ctx>, flag: &str) {
    let player = |action: &str| {
        if !ctx.outbox.send(json!({"type": "player", "action": action})) {
            crate::log(&format!("Command {flag}: no player is connected"));
        }
    };
    let r = match flag {
        "--show" => {
            crate::shell_window::show_main(&ctx.app);
            Ok(json!(null))
        }
        "--toggle-status" => return crate::shell_hotkeys::dispatch(ctx, "toggle"),
        "--skip-instrumental" => return crate::shell_hotkeys::dispatch(ctx, "skip_instr"),
        "--toggle-overlay" => return crate::shell_hotkeys::dispatch(ctx, "overlay"),
        "--next" => return crate::shell_hotkeys::dispatch(ctx, "skip"),
        "--play-pause" => {
            player("toggle");
            Ok(json!(null))
        }
        "--previous" => {
            player("prev");
            Ok(json!(null))
        }
        "--toggle-overlay-lock" => ctx.call("windows", "toggle_overlay_lock", json!({})),
        "--toggle-mini" => ctx.call("windows", "toggle_mini", json!({})),
        "--toggle-mini-lock" => ctx.call("windows", "toggle_mini_lock", json!({})),
        "--quit" => {
            crate::shell_window::quit(ctx);
            Ok(json!(null))
        }
        _ => Ok(json!(null)),
    };
    if let Err(e) = r {
        crate::log(&format!("Command {flag} failed: {e}"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn actions_are_picked_out_of_the_arguments() {
        assert_eq!(actions(&["/usr/bin/statusify", "--toggle-status"]), vec!["--toggle-status"]);
        assert_eq!(actions(&["statusify", "--disable-rpc", "--next", "--bogus", "--toggle-mini"]), vec!["--next", "--toggle-mini"]);
        assert!(actions(&["statusify"]).is_empty());
        assert!(actions::<&str>(&[]).is_empty());
    }

    #[test]
    fn help_lists_every_action() {
        let u = usage();
        for (flag, _) in ACTIONS {
            assert!(u.contains(flag), "{flag}");
        }
        assert!(u.contains("--disable-rpc"));
    }
}
