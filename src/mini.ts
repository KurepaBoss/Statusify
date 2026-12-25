// Mini player pill (owner: windows agent). Loaded by ../mini.html inside a
// 440x68 transparent always-on-top window created by features/windows.rs.
// Ported from statusify_ui_mini.py: cover, track line, the current lyric that
// slides on each line change, a play/pause disc with prev/next sliding in on
// hover, dimming when the pointer has been away, drag to move (the backend
// snaps it to screen edges), double-click the cover to open the main window,
// right-click for a menu.
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { call, onSnapshot, player, position, snapshot, type Snapshot } from "./api";
import { luma, lyricOffset, miniLyric, mix, parseColor, pickAccent, rgb, type L } from "./win_common";
import { layerDrag } from "./win_layer";

const IDLE_DELAY_MS = 1500; // pointer away this long -> dim
const LYRIC_ANIM_MS = 280;
const SLIDE_PX = 12;
const DRAG_PX = 4;

const $ = <T extends HTMLElement>(id: string) => document.getElementById(id) as T;
const pill = $("pill");
const bg = pill.querySelector<HTMLElement>(".bg")!;
const cover = $("cover");
const coverImg = cover.querySelector("img")!;
const trackEl = $("track");
const trackTitle = trackEl.querySelector("b")!;
const trackArtist = trackEl.querySelector("span")!;
const lyricEl = $("lyric");
const toggleBtn = $("toggle");

let lyric: string | null = null; // text currently shown
let art = "";
let shown = { title: "\u0000", artist: "\u0000" };
let awayTimer = 0;
let anim = true;
let timer = 0;

// ── Pointer ──────────────────────────────────────────────────────────

function scheduleAway() {
  clearTimeout(awayTimer);
  awayTimer = window.setTimeout(() => pill.classList.add("away"), IDLE_DELAY_MS);
}

pill.addEventListener("pointerenter", () => {
  clearTimeout(awayTimer);
  pill.classList.remove("away");
  pill.classList.add("hover");
});
pill.addEventListener("pointerleave", () => {
  // Mid-drag the pointer can briefly outrun the window; only the end of the
  // gesture counts as leaving (Python ignored Leave while dragging).
  if (down?.moved || layer.active()) return;
  pill.classList.remove("hover");
  scheduleAway();
});

type Hit = "toggle" | "prev" | "next" | null;
let down: { x: number; y: number; cx: number; cy: number; hit: Hit; moved: boolean } | null = null;
/** On Wayland the pill is a layer surface: the page drags it (see win_layer.ts). */
const isLayer = () => !!snapshot()?.extras?.windows?.layer;
const layer = layerDrag(pill, "mini", () => {
  down = null;
  if (!pill.matches(":hover")) {
    pill.classList.remove("hover");
    scheduleAway();
  }
});

function hitOf(t: EventTarget | null): Hit {
  const b = (t as HTMLElement | null)?.closest?.(".ctl") as HTMLElement | null;
  return b ? (b.id as Hit) : null;
}

pill.addEventListener("pointerdown", (e) => {
  if (e.button !== 0) return;
  down = { x: e.screenX, y: e.screenY, cx: e.clientX, cy: e.clientY, hit: hitOf(e.target), moved: false };
  // A press on the pill stops a snap glide in progress (a click elsewhere does not).
  void call("windows", "mini_press");
});
pill.addEventListener("pointermove", (e) => {
  const d = down;
  if (!d || d.moved || !(e.buttons & 1)) return;
  const dx = e.screenX - d.x;
  const dy = e.screenY - d.y;
  if (dx * dx + dy * dy < DRAG_PX * DRAG_PX) return; // a click with a shaky hand, not a drag
  d.moved = true;
  if (isLayer()) return layer.begin({ clientX: d.cx, clientY: d.cy });
  // Native drag: smooth, and the backend sees the Moved events and settles it.
  getCurrentWindow().startDragging().catch(() => {});
});
pill.addEventListener("pointerup", (e) => {
  const d = down;
  down = null;
  if (!d || d.moved || e.button !== 0) return;
  if (d.hit && d.hit === hitOf(e.target)) {
    void player(d.hit).then((ok) => {
      if (!ok) void call("windows", "player_failed"); // logs: needs the Spicetify bridge
    });
  }
});
const endGesture = () => {
  if (layer.active()) return; // its own listeners end it
  const wasDrag = down?.moved;
  down = null;
  if (wasDrag && !pill.matches(":hover")) {
    pill.classList.remove("hover");
    scheduleAway();
  }
};
pill.addEventListener("pointercancel", endGesture);
window.addEventListener("blur", endGesture);
// startDragging eats the pointerup (and the window never has focus, so no blur):
// the backend reports the end of the drag, and whether the pointer is still
// on the pill, which decides between staying expanded and collapsing + dimming.
pill.addEventListener("pointerenter", () => {
  if (!layer.active()) down = null;
});
void listen<{ inside: boolean }>("mini-drag-end", (e) => {
  down = null;
  if (e.payload?.inside === false) {
    pill.classList.remove("hover");
    scheduleAway();
  }
});

pill.addEventListener("dblclick", (e) => {
  if ((e.target as HTMLElement).closest("#cover")) void call("windows", "show_main");
});
pill.addEventListener("contextmenu", (e) => {
  e.preventDefault();
  void call("windows", "mini_menu");
});

// ── Content ──────────────────────────────────────────────────────────

/** Show a new lyric; slides the old one out and the new one in. */
function setLyric(text: string) {
  const prev = lyric;
  lyric = text;
  const el = document.createElement("div");
  el.className = "ly";
  el.textContent = text;
  const old = Array.from(lyricEl.children) as HTMLElement[];
  lyricEl.append(el);
  el.classList.toggle("two", el.scrollWidth > el.clientWidth);
  if (prev === null || !anim) {
    old.forEach((o) => o.remove());
    return;
  }
  const opts: KeyframeAnimationOptions = { duration: LYRIC_ANIM_MS, fill: "both", easing: "cubic-bezier(0.215, 0.61, 0.355, 1)" };
  for (const o of old) {
    o.animate([{ transform: "translateY(0)", opacity: 1 }, { transform: `translateY(${-SLIDE_PX}px)`, opacity: 0 }], opts).finished.then(
      () => o.remove(),
      () => o.remove(),
    );
  }
  el.animate([{ transform: `translateY(${SLIDE_PX}px)`, opacity: 0 }, { transform: "translateY(0)", opacity: 1 }], opts);
}

function paint(s: Snapshot) {
  const w = s.extras?.windows ?? {};
  anim = w.animations !== false;
  pill.classList.toggle("stay", w.mini_fade === false); // Settings: don't dim when the pointer is away
  // Locked, clicks go through, and the page is never told that the pointer left.
  if (w.mini_locked && pill.classList.contains("hover")) {
    pill.classList.remove("hover");
    scheduleAway();
  }
  const dark = w.dark !== false;
  document.documentElement.classList.toggle("light", !dark);

  // Colours: the user accent a little toward the foreground; album tint from
  // the palette (when the now-playing area provides one) behind the cover blur.
  // Accent: the cover's (album tint on, the default) else the Settings pick.
  const pal = s.extras?.palette;
  const accent = pickAccent(w.accent, pal, w.tint !== false, dark, s.track?.uri);
  const fg: [number, number, number] = dark ? [255, 255, 255] : [18, 20, 26];
  const acc = mix(accent, fg, 0.2);
  pill.style.setProperty("--accent", rgb(acc));
  pill.style.setProperty("--glyph", luma(acc) > 150 ? "rgb(18, 20, 26)" : "#fff");
  const base = parseColor(dark ? pal?.base : (pal?.light?.base ?? pal?.base));
  const cols = (pal?.colors ?? pal?.blobs) as unknown;
  const first = base ?? (Array.isArray(cols) ? parseColor(cols[1] ?? cols[0]) : null);
  if (first && w.tint !== false && (!pal?.uri || pal.uri === s.track?.uri)) {
    // The palette's own base is already normalised for the theme.
    pill.style.setProperty(
      "--base",
      rgb(base ? base : dark ? mix(first, [0, 0, 0], 0.55) : mix(first, [255, 255, 255], 0.75)),
    );
  } else {
    pill.style.removeProperty("--base");
  }

  const t = s.track;
  const title = t?.title ?? "";
  const artist = t?.artist ?? "";
  if (title !== shown.title || artist !== shown.artist) {
    shown = { title, artist };
    trackTitle.textContent = title || "Statusify";
    trackArtist.textContent = title && artist ? `  ·  ${artist}` : "";
    trackEl.style.opacity = title ? "" : "0.9";
  }
  const a = t?.album_art ?? "";
  if (a !== art) {
    art = a;
    cover.classList.toggle("has", !!a);
    if (a) coverImg.src = a;
    else coverImg.removeAttribute("src");
    bg.style.backgroundImage = a ? `url("${a}")` : "";
    bg.classList.toggle("on", !!a);
  }
  toggleBtn.classList.toggle("playing", s.is_playing);

  const synced = (s.lyrics.synced ?? []) as L[];
  const text = miniLyric(title, s.lyrics.mode, synced, s.lyrics.plain ?? [], position(s) - lyricOffset(s.extras, t?.uri), s.duration_ms, {
    paused: !s.is_playing,
    blacklisted: !!t?.blacklisted,
    instrumental: !!s.extras?.core?.in_instrumental,
    instrumentalText: typeof w.instrumental_text === "string" ? w.instrumental_text : undefined,
  });
  if (text !== lyric) setLyric(text);
}

coverImg.addEventListener("error", () => cover.classList.remove("has"));

/** Follows the playhead for the lyric (snapshots arrive on bridge updates, but
 * the line changes between them). Slower when nothing is moving. */
function tick() {
  const s = snapshot();
  if (s) paint(s);
  timer = window.setTimeout(tick, s?.is_playing ? 120 : 400);
}

onSnapshot(paint);
coverImg.addEventListener("load", () => cover.classList.add("has"));
scheduleAway(); // unless the pointer arrives, dim after the idle delay
tick();
window.addEventListener("beforeunload", () => clearTimeout(timer));
