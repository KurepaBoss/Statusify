//! The mini player and the lyrics overlay as Wayland layer-shell surfaces.
//!
//! A Wayland client cannot place an ordinary window or keep it above others;
//! the compositor decides. A layer surface is the exception: it is pinned to
//! an output at margins of the client's choosing, on a layer above normal
//! windows (and above fullscreen ones on the overlay layer), needs no window
//! rules, and does not appear in the window list. That is exactly what the two
//! little windows need, so on a compositor with the protocol (see
//! platform::choose_display_backend) they are layer surfaces.
//!
//! Everything here is in GDK's logical pixels, which are also the page's CSS
//! pixels: the caller's geometry code runs with a scale of 1.
//!
//! GTK may only be touched on the main thread; every function here hops to it
//! and waits for the answer, so they can be called from anywhere.

use gtk::prelude::*;
use gtk_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};
use std::sync::mpsc;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tauri::{AppHandle, WebviewWindow};

/// One output: where it is in the desktop, and the part of it not taken by
/// panels (left, top, right, bottom), when the compositor tells.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Output {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub reserved: (i32, i32, i32, i32),
}

impl Output {
    /// The usable rectangle (left, top, right, bottom), in desktop coordinates.
    pub fn work(&self) -> (i32, i32, i32, i32) {
        let (l, t, r, b) = self.reserved;
        (self.x + l, self.y + t, self.x + self.w - r, self.y + self.h - b)
    }

    pub fn contains(&self, x: i32, y: i32) -> bool {
        x >= self.x && x < self.x + self.w && y >= self.y && y < self.y + self.h
    }
}

/// The output a point is on, else the nearest one.
pub fn output_at(outputs: &[Output], x: i32, y: i32) -> Option<usize> {
    if let Some(i) = outputs.iter().position(|o| o.contains(x, y)) {
        return Some(i);
    }
    let dist = |o: &Output| {
        let dx = (o.x - x).max(0).max(x - (o.x + o.w - 1)) as i64;
        let dy = (o.y - y).max(0).max(y - (o.y + o.h - 1)) as i64;
        dx * dx + dy * dy
    };
    (0..outputs.len()).min_by_key(|&i| dist(&outputs[i]))
}

/// Run `f` on the GTK thread and wait for what it returns.
pub fn on_main<T: Send + 'static>(app: &AppHandle, f: impl FnOnce() -> T + Send + 'static) -> Option<T> {
    let (tx, rx) = mpsc::channel();
    app.run_on_main_thread(move || {
        let _ = tx.send(f());
    })
    .ok()?;
    rx.recv_timeout(Duration::from_secs(3)).ok()
}

/// Panel space per output from Hyprland, keyed by the output's position. GDK
/// on Wayland only knows whole outputs; other compositors get no margins,
/// which only means a default position may sit under a panel.
fn hyprland_reserved() -> Vec<((i32, i32), (i32, i32, i32, i32))> {
    static CACHE: Mutex<Option<(Instant, Vec<((i32, i32), (i32, i32, i32, i32))>)>> = Mutex::new(None);
    if std::env::var_os("HYPRLAND_INSTANCE_SIGNATURE").is_none() {
        return vec![];
    }
    let mut cache = CACHE.lock().unwrap();
    if let Some((at, v)) = cache.as_ref() {
        if at.elapsed() < Duration::from_secs(5) {
            return v.clone();
        }
    }
    let out = std::process::Command::new("hyprctl").args(["-j", "monitors"]).output().ok().filter(|o| o.status.success());
    let parsed = out.map(|o| parse_hyprland_monitors(&String::from_utf8_lossy(&o.stdout))).unwrap_or_default();
    *cache = Some((Instant::now(), parsed.clone()));
    parsed
}

/// `hyprctl -j monitors`: [{x, y, reserved: [left, top, right, bottom]}, ...].
pub fn parse_hyprland_monitors(json: &str) -> Vec<((i32, i32), (i32, i32, i32, i32))> {
    let Ok(v) = serde_json::from_str::<serde_json::Value>(json) else { return vec![] };
    let n = |v: &serde_json::Value| v.as_i64().unwrap_or(0) as i32;
    v.as_array()
        .map(|a| {
            a.iter()
                .filter_map(|m| {
                    let r = m.get("reserved")?.as_array()?;
                    (r.len() == 4).then(|| ((n(&m["x"]), n(&m["y"])), (n(&r[0]).max(0), n(&r[1]).max(0), n(&r[2]).max(0), n(&r[3]).max(0))))
                })
                .collect()
        })
        .unwrap_or_default()
}

/// The outputs, in GDK's order (the index is what `place` takes).
pub fn outputs(app: &AppHandle) -> Vec<Output> {
    let reserved = hyprland_reserved();
    let mut list = on_main(app, || {
        let Some(display) = gtk::gdk::Display::default() else { return vec![] };
        (0..display.n_monitors())
            .filter_map(|i| display.monitor(i))
            .map(|m| {
                let g = m.geometry();
                Output { x: g.x(), y: g.y(), w: g.width(), h: g.height(), reserved: (0, 0, 0, 0) }
            })
            .collect::<Vec<_>>()
    })
    .unwrap_or_default();
    for o in &mut list {
        if let Some((_, r)) = reserved.iter().find(|(pos, _)| *pos == (o.x, o.y)) {
            // Nonsense (a panel bigger than the screen) is ignored.
            if r.0 + r.2 < o.w / 2 && r.1 + r.3 < o.h / 2 {
                o.reserved = *r;
            }
        }
    }
    list
}

/// The output (GDK index) a mapped window is on.
pub fn output_of(app: &AppHandle, window: &WebviewWindow) -> Option<usize> {
    let w = window.clone();
    on_main(app, move || {
        let display = gtk::gdk::Display::default()?;
        let gdk_window = w.gtk_window().ok()?.window()?;
        if !gdk_window.is_visible() {
            return None;
        }
        let on = display.monitor_at_window(&gdk_window)?;
        (0..display.n_monitors()).find(|i| display.monitor(*i).as_ref() == Some(&on)).map(|i| i as usize)
    })
    .flatten()
}

/// Make `window` a layer surface. Must run before it is first shown.
/// Returns whether it worked; on false the window stays an ordinary one.
pub fn init(app: &AppHandle, window: &WebviewWindow, namespace: &'static str) -> bool {
    let w = window.clone();
    on_main(app, move || {
        if !gtk_layer_shell::is_supported() {
            return false;
        }
        let Ok(gw) = w.gtk_window() else { return false };
        // A window that was already realized is an xdg toplevel; it has to be
        // taken back before it can become anything else.
        if gw.is_realized() {
            gw.unrealize();
        }
        gw.init_layer_shell();
        gw.set_namespace(namespace);
        gw.set_layer(Layer::Overlay);
        gw.set_keyboard_mode(KeyboardMode::None);
        // Margins are measured from the output's edge, panels or not.
        gw.set_exclusive_zone(-1);
        gw.set_anchor(Edge::Left, true);
        gw.set_anchor(Edge::Top, true);
        gw.set_anchor(Edge::Right, false);
        gw.set_anchor(Edge::Bottom, false);
        gw.is_layer_window()
    })
    .unwrap_or(false)
}

/// Pin the surface at (x, y) from the top-left of output `output` (GDK
/// index), `size` logical px big when given.
pub fn place(app: &AppHandle, window: &WebviewWindow, output: usize, pos: (i32, i32), size: Option<(i32, i32)>) {
    let w = window.clone();
    on_main(app, move || {
        let Ok(gw) = w.gtk_window() else { return };
        if let Some(m) = gtk::gdk::Display::default().and_then(|d| d.monitor(output as i32)) {
            if LayerShell::monitor(&gw).as_ref() != Some(&m) {
                gw.set_monitor(&m);
            }
        }
        gw.set_anchor(Edge::Right, false);
        gw.set_anchor(Edge::Bottom, false);
        gw.set_layer_shell_margin(Edge::Left, pos.0);
        gw.set_layer_shell_margin(Edge::Top, pos.1);
        if let Some((sw, sh)) = size {
            let (sw, sh) = (sw.max(1), sh.max(1));
            gw.set_size_request(sw, sh);
            gw.resize(sw, sh);
        }
    });
}

/// Let clicks fall through `window` to whatever is under it, or take them
/// again. Does nothing (and says so) for a window that is not on screen yet:
/// GDK can only shape the input of a realized window, so ask again once shown.
/// (Tauri's own set_ignore_cursor_events panics on such a window, and leaves
/// one pixel that still takes clicks.)
pub fn set_click_through(app: &AppHandle, window: &WebviewWindow, through: bool) -> bool {
    let w = window.clone();
    on_main(app, move || {
        let Some(gdk_window) = w.gtk_window().ok().and_then(|gw| gw.window()) else { return false };
        if through {
            gdk_window.input_shape_combine_region(&gtk::cairo::Region::create(), 0, 0);
        } else {
            let all = gtk::cairo::Region::create_rectangle(&gtk::cairo::RectangleInt::new(0, 0, i32::MAX / 2, i32::MAX / 2));
            gdk_window.input_shape_combine_region(&all, 0, 0);
        }
        true
    })
    .unwrap_or(false)
}

/// Stretch the surface over its whole output: while it is being dragged the
/// page moves its content inside it, which needs no round trip per frame.
pub fn fill_output(app: &AppHandle, window: &WebviewWindow) {
    let w = window.clone();
    on_main(app, move || {
        let Ok(gw) = w.gtk_window() else { return };
        gw.set_layer_shell_margin(Edge::Left, 0);
        gw.set_layer_shell_margin(Edge::Top, 0);
        gw.set_anchor(Edge::Right, true);
        gw.set_anchor(Edge::Bottom, true);
        // The compositor now decides the size; a leftover request would be a minimum.
        gw.set_size_request(1, 1);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hyprland_monitor_list_is_read() {
        let json = r#"[{"name":"HDMI-A-1","x":0,"y":0,"reserved":[60,10,10,10]},{"name":"DP-3","x":1080,"y":0,"reserved":[0,0,0,0]},{"name":"odd","x":5,"y":5}]"#;
        assert_eq!(parse_hyprland_monitors(json), vec![((0, 0), (60, 10, 10, 10)), ((1080, 0), (0, 0, 0, 0))]);
        assert!(parse_hyprland_monitors("not json").is_empty());
    }

    #[test]
    fn a_point_finds_its_output_or_the_nearest() {
        let a = Output { x: 0, y: 0, w: 1920, h: 1080, reserved: (60, 10, 10, 10) };
        let b = Output { x: 1920, y: 0, w: 1920, h: 1080, reserved: (0, 0, 0, 0) };
        assert_eq!(a.work(), (60, 10, 1910, 1070));
        let both = [a, b];
        assert_eq!(output_at(&both, 100, 100), Some(0));
        assert_eq!(output_at(&both, 1920, 500), Some(1));
        assert_eq!(output_at(&both, 9000, 500), Some(1), "off the right end: the last output");
        assert_eq!(output_at(&both, -50, 2000), Some(0));
        assert_eq!(output_at(&[], 0, 0), None);
    }
}
