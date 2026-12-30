// Settings page (owner: shell agent). Port of the Python app's Settings page:
// grouped cards, one control per row, everything saves as you change it.
import { type Layout, DEFAULT_LAYOUT, DEFAULT_DETAILS, DEFAULT_STATE, DECORATIONS, SEPARATORS, layoutOf, layoutTemplates, previewCard, previewHeading } from "./settings_status";
import { BADGES, LOOKS, type Look, type Values, isLook, lookFile, lookOf, pictureLink, pictureSites, readLook } from "./settings_look";
import { FONTS, applyFont } from "./status_font";
import { call, onSnapshot, player, position, seek, type Snapshot } from "../api";
import { getPrefs, initTheme, onPrefs, refreshPrefs, setPrefs, type Prefs } from "./settings_theme";
import { availableText, changelogText, checkFailedMessage, checkMessage, installLabel, shouldAutoShow, updateDescription, type CheckResult, type UpdateInfo } from "./settings_update";
import { PLAYER_NAMES, guideStatus, guideSteps, type GuideState, type Player } from "./settings_guide";
import { type SettingsPage, arrow, settingsLayout } from "./settings_layout";
import { SLIDE_MS } from "./now_logic";
import "./settings.css";

initTheme();

// ── tiny DOM helpers ─────────────────────────────────────────────
type Child = Node | string | null | undefined | false;
function h<K extends keyof HTMLElementTagNameMap>(tag: K, cls = "", ...kids: Child[]): HTMLElementTagNameMap[K] {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  for (const k of kids) if (k) e.append(k);
  return e;
}

let snap: Snapshot | null = null;
let shell: Record<string, any> = {};
let languages: { code: string; name: string }[] = [];
let fonts: string[] = ["Segoe UI"];
const syncs: (() => void)[] = [];
const P = (): Prefs => getPrefs();

/** Run `fn` now and again on every state change. */
function reg<T extends HTMLElement>(el: T, fn: (el: T) => void): T {
  const run = () => fn(el);
  syncs.push(run);
  run();
  return el;
}
const syncAll = () => [...syncs].forEach((f) => f());

// ── toasts and dialogs ───────────────────────────────────────────
let toastEl: HTMLElement;
let toastTimer = 0;
function toast(msg: string, err = false) {
  toastEl.textContent = msg;
  toastEl.classList.toggle("err", err);
  toastEl.classList.add("on");
  clearTimeout(toastTimer);
  toastTimer = window.setTimeout(() => toastEl.classList.remove("on"), err ? 6000 : 3500);
}
const fail = (e: unknown) => toast(String((e as any)?.message ?? e), true);
/** Open a page in the browser; a failure says which address to type instead. */
const openLink = (url: string) => call("shell", "open_link", { url }).catch(fail);

type DialogBtn = { text: string; kind?: "primary" | "ghost"; run?: () => boolean | void | Promise<boolean | void> };
function dialog(title: string, body: Node[], buttons: DialogBtn[]): HTMLElement {
  const back = h("div", "set-modal");
  const box = h("div", "set-dialog");
  box.setAttribute("role", "dialog");
  box.setAttribute("aria-label", title);
  box.append(h("h3", "", title), ...body);
  const bar = h("div", "set-dialog-btns");
  const close = () => back.remove();
  for (const b of buttons) {
    const x = h("button", `set-btn ${b.kind ?? "secondary"}`, b.text);
    x.addEventListener("click", async () => {
      const keep = await b.run?.();
      if (keep !== false) close();
    });
    bar.append(x);
  }
  box.append(bar);
  back.append(box);
  back.addEventListener("keydown", (e) => {
    if (e.key === "Escape") close();
    if (e.key === "Enter" && (e.target as HTMLElement).tagName === "INPUT") {
      e.preventDefault();
      bar.querySelector<HTMLElement>(".primary")?.click();
    }
  });
  document.body.append(back);
  (box.querySelector("input") ?? bar.querySelector<HTMLElement>(".primary"))?.focus();
  return back;
}

// ── controls ─────────────────────────────────────────────────────
function btn(text: string, on: () => void, kind: "secondary" | "ghost" | "primary" = "secondary") {
  const b = h("button", `set-btn ${kind}`, text);
  b.addEventListener("click", on);
  return b;
}

/** Toggle switch. The knob moves first; the setting follows and may refuse. */
function sw(get: () => boolean, set: (v: boolean) => unknown): HTMLElement {
  const b = h("button", "set-switch", h("span", "knob"));
  b.setAttribute("role", "switch");
  b.addEventListener("click", async () => {
    const want = !get();
    b.setAttribute("aria-checked", String(want));
    b.classList.toggle("on", want);
    try {
      await set(want);
    } catch (e) {
      fail(e);
    }
    syncAll();
  });
  return reg(b, (el) => {
    const on = get();
    el.setAttribute("aria-checked", String(on));
    el.classList.toggle("on", on);
  });
}

/** A track with the chosen segment raised; the raised part slides on change. */
function seg(options: [string, string][], get: () => string, choose: (k: string) => unknown, full = false): HTMLElement {
  const wrap = h("div", `set-seg${full ? " full" : ""}`);
  wrap.style.setProperty("--n", String(options.length));
  wrap.append(h("span", "thumb"));
  const buttons = options.map(([label, key]) => {
    const b = h("button", "", label);
    b.addEventListener("click", async () => {
      wrap.style.setProperty("--i", String(options.findIndex((o) => o[1] === key)));
      try {
        await choose(key);
      } catch (e) {
        fail(e);
      }
      syncAll();
    });
    wrap.append(b);
    return b;
  });
  return reg(wrap, (el) => {
    const cur = get();
    // "" is none of them.
    const i = cur === "" ? -1 : Math.max(0, options.findIndex((o) => o[1] === cur));
    el.classList.toggle("none", i < 0);
    if (i >= 0) el.style.setProperty("--i", String(i));
    buttons.forEach((b, k) => b.classList.toggle("on", k === i));
  });
}

function value(get: () => string, min = 0, accent?: () => boolean): HTMLElement {
  const v = h("span", "set-value");
  if (min) v.style.minWidth = `${min}px`;
  return reg(v, (el) => {
    el.textContent = get();
    el.classList.toggle("accent", !!accent?.());
  });
}

const group = (...kids: Node[]) => h("div", "set-group", ...kids);

/** Text field that saves on Enter and when it loses focus. */
function field(get: () => string, save: (v: string) => unknown, cls = "", placeholder = ""): HTMLInputElement {
  const i = h("input", `set-input ${cls}`);
  i.type = "text";
  i.spellcheck = false;
  i.placeholder = placeholder;
  let shown = "";
  i.addEventListener("keydown", (e) => {
    if (e.key === "Enter") {
      e.preventDefault();
      i.blur();
    }
  });
  i.addEventListener("blur", async () => {
    if (i.value === shown) return;
    try {
      await save(i.value);
    } catch (e) {
      fail(e);
    }
    shown = "\u0000"; // force the next sync to redraw from the stored value
    syncAll();
  });
  return reg(i, (el) => {
    if (document.activeElement === el) return;
    shown = get();
    el.value = shown;
  });
}

type Row = {
  title?: string; desc?: string | (() => string); ctl?: Node; full?: Node; note?: () => string;
  /** Full-width controls that belong to this row. */
  under?: Node[];
  /** Hides the row while false. */
  show?: () => boolean;
  /** Words people may search for that are not in the text. */
  find?: string;
};
/** Rows by name, so a page can pick them in any order. */
const named = <K extends string>(rows: Record<K, Row>) => rows;
function card(rows: Row[]): HTMLElement {
  const c = h("div", "set-card");
  for (const r of rows) {
    if (r.full) {
      c.append(h("div", "set-full", r.full));
      continue;
    }
    const left = h("div", "set-left", h("div", "set-title", r.title));
    if (r.desc) {
      const d = h("div", "set-desc");
      const desc = r.desc;
      if (typeof desc === "string") d.textContent = desc;
      else reg(d, (el) => (el.textContent = desc()));
      left.append(d);
    }
    if (r.note) {
      const note = r.note;
      left.append(
        reg(h("div", "set-note"), (el) => {
          const t = note();
          el.textContent = t;
          el.hidden = !t;
        }),
      );
    }
    const row = h("div", "set-row", left, r.ctl ? h("div", "set-ctl", r.ctl) : null);
    if (r.find) row.dataset.find = r.find;
    const parts = [row, ...(r.under ?? []).map((u) => h("div", "set-full", u))];
    c.append(...parts);
    const visible = r.show;
    if (visible) for (const part of parts) reg(part, (el) => (el.hidden = !visible()));
  }
  return c;
}

const heading = (title: string, sub = "") => h("div", "set-head", h("h2", "", title), sub && h("p", "", sub));
/** A group that stays closed until it is needed; `state` shows on its right. */
function fold(title: string, sub: string, body: Node, state?: () => string): HTMLElement {
  const right = h("em");
  if (state) reg(right, (el) => {
    el.textContent = state();
    el.classList.toggle("ok", state() === "Connected");
  });
  return h("details", "set-fold", h("summary", "", h("span", "", h("b", "", title), h("small", "", sub)), right, arrow()), body);
}

/** Choose one from a list. */
function pick(label: string, options: () => [value: string, name: string][], get: () => string, choose: (v: string) => unknown): HTMLElement {
  const s = h("select", "set-select");
  s.setAttribute("aria-label", label);
  let drawn = "";
  s.addEventListener("change", async () => {
    try {
      await choose(s.value);
    } catch (e) {
      fail(e);
    }
    syncAll();
  });
  return reg(s, (el) => {
    const now = get();
    // A saved value that isn't on the list (a font since removed) still shows.
    const list = options();
    if (!list.some(([v]) => v === now)) list.unshift([now, now]);
    const key = JSON.stringify(list);
    if (key !== drawn) {
      drawn = key;
      el.replaceChildren(...list.map(([v, name]) => {
        const o = h("option", "", name);
        o.value = v;
        return o;
      }));
    }
    el.value = now;
  });
}

// ── helpers over backend state ───────────────────────────────────
const core = () => (snap?.extras?.core ?? {}) as Record<string, any>;
/** The player being read over MPRIS (Linux, no Spicetify bridge), or "". */
const mprisPlayer = () => String((snap?.extras?.mpris as Record<string, any> | null | undefined)?.player ?? "");
const isLinux = () => shell.platform === "linux";
/** Spotify itself is connected (bridge_connected is true for YouTube Music too). */
const spotifyLive = () => !!(snap?.extras?.spotify_bridge ?? snap?.bridge_connected);
const windowsState = () => (snap?.extras?.windows ?? {}) as Record<string, any>;

/** Write a setting. The page and the theme answer at once; a refusal rolls back. */
async function setPref(key: string, v: unknown) {
  setPrefs({ [key]: v }, true);
  try {
    setPrefs({ [key]: await call("settings", "set", { key, value: v }) }, true);
  } catch (e) {
    await refreshPrefs();
    throw e;
  }
}
/** Several at once: all of them or, if one is refused, none. */
async function setMany(values: Values) {
  try {
    await call("settings", "set_many", { values });
  } finally {
    await refreshPrefs();
  }
}
const prefSwitch = (key: string) => sw(() => !!P()[key], (v) => setPref(key, v));

function sysLang(): string {
  const l = (navigator.language || "en").toLowerCase();
  if (l.startsWith("zh")) return "zh-CN";
  const base = l.split("-")[0];
  return languages.some((x) => x.code === base) ? base : "en";
}
const langName = (code: string) => languages.find((l) => l.code === code)?.name ?? code;

/** "45", "45m", "45 min", "45 minutes" -> 45; anything else (or out of 1..600) -> null. */
export function parseMinutes(text: string): number | null {
  let s = (text || "").trim().toLowerCase();
  for (const suffix of ["minutes", "min", "m"]) {
    if (s.endsWith(suffix)) {
      s = s.slice(0, -suffix.length).trim();
      break;
    }
  }
  if (!/^\d+$/.test(s)) return null;
  const m = parseInt(s, 10);
  return m >= 1 && m <= 600 ? m : null;
}

// Sleep timer: the page remembers what it set so "15m" stays lit; any other
// running timer reads as Custom.
let sleepChoice: string | null = null;
let sleepCustomOpen = false;
let lastSleepLabel = "";
/** Which segment is lit. core publishes sleep_value ("off" | "eos" | minutes), so a
 *  timer started from the tray or the Lyrics page lights the right one too. */
export function sleepSegment(value: unknown, label: string, custom: boolean, choice: string | null): string {
  if (custom) return "custom";
  if (typeof value === "string") {
    if (value === "off" || value === "") return "off";
    if (value === "eos") return "eos";
    return ["15", "30", "60"].includes(value) ? value : "custom";
  }
  // Older core without sleep_value: infer from the label.
  if (!label) return "off";
  if (!/^\d+:\d{2}$/.test(label.trim())) return "eos"; // "End of song" and friends, not a countdown
  return choice && ["15", "30", "60"].includes(choice) ? choice : "custom";
}
const sleepKey = () => sleepSegment(core().sleep_value, String(core().sleep_label || ""), sleepCustomOpen, sleepChoice);

// ── updates ──────────────────────────────────────────────────────
const update = (): UpdateInfo | null => (core().update_available as UpdateInfo | null) || null;
/** "You have v3.0.0." (nothing until the shell state, which carries the version, has arrived). */
const youHave = () => (shell.version ? `You have v${shell.version}.` : "");
let updateNote = "";
let checking = false;
let autoShownTag: string | null = null;
const DISMISSED = "statusify.update.dismissed";
const dismissedTag = (): string | null => {
  try {
    return localStorage.getItem(DISMISSED);
  } catch {
    return null;
  }
};
const dismiss = (tag: string) => {
  try {
    localStorage.setItem(DISMISSED, tag);
  } catch {
    /* no storage here: it is simply offered again next time */
  }
};

/** The "Check now" button: ask core (it answers from what it knows when asked twice within a minute). */
async function checkNow() {
  if (checking) return;
  checking = true;
  updateNote = "Checking…";
  syncAll();
  try {
    updateNote = checkMessage(await call<CheckResult>("core", "check_update"));
  } catch {
    updateNote = checkFailedMessage();
  }
  checking = false;
  syncAll();
}

async function installUpdate(u: UpdateInfo) {
  toast(u.can_install ? "Downloading the update…" : "Opening the download page…");
  try {
    const r = await call<{ installed: boolean; open_url?: string; error?: string }>("core", "install_update");
    if (r.installed) return; // the installer takes over and Statusify restarts
    if (r.error) toast(r.error, true);
    if (r.open_url) await openLink(r.open_url);
  } catch (e) {
    fail(e);
  }
}

/** "Statusify v3.1.0 is available": what changed, then Later / the release page / Install. */
function updateDialog(u: UpdateInfo) {
  if (document.querySelector(".set-update")) return;
  const back = dialog(`Statusify v${u.tag} is available`, [
    h("p", "set-dialog-text", `${youHave()} Here is what changed:`.trim()),
    h("pre", "set-changelog", changelogText(u)),
  ], [
    { text: "Later", kind: "ghost", run: () => dismiss(u.tag) },
    { text: "Release page", run: () => { void openLink(u.url); return false; } },
    { text: installLabel(u), kind: "primary", run: () => void installUpdate(u) },
  ]);
  back.classList.add("set-update");
}

async function restartNow() {
  try {
    await call("shell", "restart_app");
  } catch (e) {
    fail(e);
  }
}

// ── the page ─────────────────────────────────────────────────────
let visible = false;
let showTimer = 0;
let logTimer = 0;
let logBox: HTMLElement;
const logShown = () => !(P().collapsed ?? ["log"]).includes("log");

async function pollLog(force = false) {
  if (!logBox || !visible || !logShown()) return;
  let rows: { ts: string; msg: string; tag: string }[];
  try {
    rows = await call("settings", "read_log", { lines: 300 });
  } catch {
    return;
  }
  const last = rows[rows.length - 1];
  const key = `${rows.length}|${last?.ts ?? ""}|${last?.msg ?? ""}`;
  if (!force && key === logBox.dataset.key) return;
  logBox.dataset.key = key;
  const pinned = logBox.scrollHeight - logBox.scrollTop - logBox.clientHeight < 40;
  const frag = document.createDocumentFragment();
  for (const r of rows) frag.append(h("div", `ln ${r.tag}`, h("span", "ts", r.ts), " ", h("span", "msg", r.msg)));
  logBox.replaceChildren(frag);
  if (pinned || force) logBox.scrollTop = logBox.scrollHeight;
}

function build(): HTMLElement {
  const page = h("div", "set");
  toastEl = h("div", "set-toast");
  toastEl.setAttribute("role", "status");

  // Banner: no Discord App ID, or a changed one waiting for a restart.
  const bannerText = h("span");
  const bannerBtn = btn("", () => (shell.app_id_set === false ? appIdDialog(false) : void restartNow()), "primary");
  const appIdBanner = reg(h("div", "set-banner", bannerText, bannerBtn), (el) => {
    const missing = shell.app_id_set === false;
    const disabled = shell.rpc_disabled === true;
    el.hidden = !(disabled || missing || shell.needs_restart === true);
    bannerText.textContent = disabled
      ? "Discord sharing is off for this launch. Open Spotify and play a song to see lyrics."
      : missing
      ? "No Discord Application ID yet, so your status is off."
      : "The saved Discord Application ID is not the one in use yet. Press Reconnect under Discord, or restart Statusify.";
    bannerBtn.hidden = disabled;
    bannerBtn.textContent = missing ? "Add it…" : "Restart now";
  });

  // Banner: a newer release exists.
  const updText = h("span");
  const updBtn = btn("What's new", () => {
    const u = update();
    if (u) updateDialog(u);
  }, "primary");
  const updateBanner = reg(h("div", "set-banner", updText, updBtn), (el) => {
    const u = update();
    el.hidden = !u;
    if (u) updText.textContent = `${availableText(u)} ${youHave()}`.trim();
  });

  // ── Lyrics ──
  const track = () => !!snap?.track;
  // Python's _refresh_track_offset: "global (+N ms)" muted when the track has no
  // offset of its own, else "+N ms" in the accent. core says which one it is.
  const signed = (ms: number) => `${ms >= 0 ? "+" : ""}${ms}`;
  const ownOffset = () => (typeof core().track_offset_is_song === "boolean" ? core().track_offset_is_song === true : Number(core().track_offset_ms ?? 0) !== 0);
  const offsetText = () => {
    if (!track()) return "No track";
    const ms = Number(core().track_offset_ms ?? 0);
    if (ownOffset()) return `${signed(ms)} ms`;
    return `global (${signed(Number(core().global_delay_ms ?? ms))} ms)`;
  };
  const needTrack = (fn: () => Promise<unknown>) => async () => {
    if (!track()) return toast("No track playing, so there is no per-track offset to change");
    try {
      await fn();
    } catch (e) {
      fail(e);
    }
  };
  const overlayHotkey = () => String(shell.hotkeys?.overlay || "").trim();
  const overlayOn = () => (typeof windowsState().overlay === "boolean" ? !!windowsState().overlay : !!P().overlay_enabled);
  const nudgeOverlay = (d: number) => () => void setPref("overlay_size", Number(P().overlay_size ?? 30) + d).then(syncAll, fail);
  const lyricRows = named({
    offset: {
      title: "Offset for this track",
      desc: "For lyrics that come too early or too late. To shift every song, shift-click the delay on the Lyrics page.",
      find: "delay sync timing",
      ctl: group(
        btn("−250", needTrack(() => call("core", "nudge_track_offset", { delta_ms: -250 }))),
        value(offsetText, 96, () => track() && ownOffset()),
        btn("+250", needTrack(() => call("core", "nudge_track_offset", { delta_ms: 250 }))),
        btn("Reset", needTrack(() => call("core", "set_track_offset", { ms: null })), "ghost"),
      ),
    },
    lrclib: { title: "Search LRCLIB as a fallback", desc: "Used when Spotify has no lyrics for a song, and for all YouTube Music lyrics.", ctl: prefSwitch("lrclib_fallback") },
    overlay: {
      title: "Desktop overlay",
      desc: () => "Shows the current line over other windows and borderless games. Clicks pass through it." + (overlayHotkey() ? ` Toggle with ${overlayHotkey()}.` : ""),
      ctl: sw(overlayOn, async (want) => {
        if (want !== overlayOn()) await call("windows", "toggle_overlay");
      }),
    },
    overlayNext: { title: "Overlay: show the next line", ctl: prefSwitch("overlay_next_line") },
    overlaySize: {
      title: "Overlay text size",
      ctl: group(btn("A−", nudgeOverlay(-2)), value(() => String(P().overlay_size ?? 30), 48, () => P().overlay_size !== 30), btn("A+", nudgeOverlay(2))),
    },
    overlayPosition: {
      title: "Overlay position",
      desc: "Unlock, drag it where you want it, then Lock (or double-click it).",
      ctl: group(
        value(() => (P().overlay_locked === false ? "Movable" : "Locked"), 64, () => P().overlay_locked === false),
        reg(btn("", () => void setPref("overlay_locked", P().overlay_locked === false).then(syncAll, fail)), (b) => {
          b.textContent = P().overlay_locked === false ? "Lock" : "Unlock to move";
        }),
      ),
    },
    subline: { title: "Under each line", find: "romaji romanized translation", desc: "Romanised text for non-Latin scripts, a translation, or both. Translations come from Google Translate and are kept for replays.", under: [seg([["Off", "off"], ["Romanised", "rom"], ["Translated", "tr"], ["Both", "both"]], () => String(P().lyric_subline || "off"), (k) => setPref("lyric_subline", k), true)] },
    translateTo: {
      title: "Translate to",
      find: "language",
      ctl: pick("Translate to", () => languages.map((l) => [l.code, l.code === "auto" ? `Auto (${langName(sysLang())})` : l.name]), () => String(P().translate_to || "auto"), (v) => setPref("translate_to", v)),
    },
  });

  // ── Appearance ──
  const swatch = h("input", "set-swatch");
  swatch.type = "color";
  swatch.title = "Choose accent colour";
  swatch.addEventListener("input", () => setPrefs({ accent_color: swatch.value }, true));
  swatch.addEventListener("change", () => void setPref("accent_color", swatch.value).then(syncAll, fail));
  reg(swatch, (el) => {
    if (document.activeElement !== el) el.value = String(P().accent_color || "#1db954");
  });
  const SIZES: [string, number][] = [["Small", -2], ["Default", 0], ["Large", 4], ["Huge", 8]];
  const nearestSize = () => {
    const b = Number(P().lyric_font_boost) || 0;
    return String(SIZES.reduce((a, s) => (Math.abs(s[1] - b) < Math.abs(a[1] - b) ? s : a))[1]);
  };
  const lookRows = named({
    theme: { title: "Theme", find: "dark light mode", ctl: seg([["Dark", "dark"], ["Light", "light"]], () => (P().dark_mode === false ? "light" : "dark"), (k) => setPref("dark_mode", k === "dark")) },
    tint: { title: "Colours from the album art", find: "color cover tint", desc: "The window and the moving background take their colours from the cover.", ctl: prefSwitch("album_tint") },
    accent: { title: "Accent colour", find: "color", desc: "Used when album colours are off.", ctl: swatch },
    motion: { title: "Motion", find: "animation", desc: "Moving background, gliding lyrics and animated controls. Turn off to save CPU or reduce motion.", ctl: prefSwitch("animations") },
    performance: {
      title: "Performance", find: "cpu slow lag fps",
      desc: "Auto measures how long each frame takes and eases off on slower PCs. Fast keeps the background still.",
      ctl: seg([["Auto", "auto"], ["Smooth", "high"], ["Fast", "low"]], () => String(P().render_quality || "auto"), (k) => setPref("render_quality", k)),
    },
    font: {
      title: "Lyric font",
      desc: "Japanese, Korean, emoji and other scripts keep their own fonts.",
      find: "typeface",
      ctl: pick("Lyric font", () => fonts.map((f) => [f, f]), () => String(P().lyric_font || "Segoe UI"), (v) => setPref("lyric_font", v)),
    },
    size: { title: "Lyric size", ctl: seg(SIZES.map(([n, v]) => [n, String(v)] as [string, string]), nearestSize, (k) => setPref("lyric_font_boost", Number(k))) },
    beat: { title: "React to the beat", desc: "The background swells gently on each beat when Spotify shares beat data. Smooth quality only.", ctl: prefSwitch("beat_react") },
  });

  // ── Sleep timer (home) ──
  const customInput = h("input", "set-input narrow");
  customInput.type = "text";
  customInput.value = "45";
  customInput.inputMode = "numeric";
  customInput.setAttribute("aria-label", "Minutes");
  const customMsg = h("span", "set-hint", "1–600 minutes");
  const startCustom = async () => {
    const m = parseMinutes(customInput.value);
    if (m === null) {
      customMsg.textContent = "Use 1–600 minutes";
      customMsg.classList.add("bad");
      customInput.focus();
      customInput.select();
      return;
    }
    customInput.value = String(m);
    sleepChoice = String(m);
    sleepCustomOpen = false;
    try {
      await call("core", "sleep_set", { value: m });
    } catch (e) {
      fail(e);
    }
    syncAll();
  };
  customInput.addEventListener("keydown", (e) => {
    if (e.key === "Enter") void startCustom();
    if (e.key === "Escape") {
      sleepCustomOpen = false;
      syncAll();
    }
  });
  const customRow = reg(h("div", "set-custom", customInput, h("span", "set-hint", "min"), btn("Start", () => void startCustom(), "primary"), customMsg), (el) => {
    el.hidden = !sleepCustomOpen;
    if (!sleepCustomOpen) {
      customMsg.textContent = "1–600 minutes";
      customMsg.classList.remove("bad");
    }
  });
  const sleepSeg = seg(
    [["Off", "off"], ["15m", "15"], ["30m", "30"], ["1h", "60"], ["Song", "eos"], ["Custom", "custom"]],
    sleepKey,
    async (k) => {
      if (k === "custom") {
        sleepCustomOpen = true;
        syncAll();
        customInput.focus();
        customInput.select();
        return;
      }
      sleepCustomOpen = false;
      sleepChoice = k === "off" ? null : k;
      await call("core", "sleep_set", { value: k === "off" ? null : k === "eos" ? "eos" : parseInt(k, 10) });
    },
    true,
  );
  // ── Window and startup ──
  const windowRows = named({
    onTop: { title: "Always on top", desc: "Ctrl+T", ctl: prefSwitch("always_on_top") },
    closeToTray: { title: "Close to the tray", desc: "Closing the window keeps Statusify and your Discord status running.", ctl: prefSwitch("close_to_tray") },
    startMinimised: { title: "Start minimised to the tray", ctl: prefSwitch("start_minimized") },
    miniFade: { title: "Fade the mini player", find: "transparent opacity", desc: "It turns see-through when the mouse isn't on it. Switch this off to keep it fully visible.", ctl: prefSwitch("mini_fade") },
    miniLock: { title: "Lock the mini player", desc: "It stays where it is. Its buttons still work.", ctl: prefSwitch("mini_locked") },
    miniObs: { title: "Show the mini player in OBS", desc: "Lets OBS find it in Window Capture. It may also show up in Alt+Tab.", ctl: prefSwitch("mini_capture"), show: () => !isLinux() /* OBS lists windows this way only on Windows */ },
    autostart: {
      title: "Launch at sign-in", find: "autostart startup boot login",
      desc: "Starts Statusify when you sign in. This switch is separate from the old Python Statusify's.",
      ctl: sw(() => !!shell.autostart, async (v) => {
        const before = !!shell.autostart;
        shell.autostart = v;
        try {
          shell.autostart = await call("shell", "set_autostart", { enabled: v });
        } catch (e) {
          shell.autostart = before; // the change did not happen; show the truth
          throw e;
        }
      }),
    },
    legacy: {
      title: "The old Statusify also starts with Windows",
      show: () => !!shell.legacy_startup,
      desc: "Both would start at sign-in and compete for the connection to Spotify; only one can work at a time.",
      ctl: btn("Turn off the old one", () => void call("shell", "remove_legacy_startup").then((r: any) => {
        shell.legacy_startup = !!r?.legacy_startup;
        toast(r?.removed ? "The old Statusify will no longer start with Windows" : "It was already off");
        syncAll();
      }, fail)),
    },
    position: { title: "Window position", desc: "Move the window back to the centre of the screen.", ctl: btn("Centre", () => void call("shell", "center_window").catch(fail)) },
    shortcut: { title: "Desktop shortcut", ctl: btn("Create", () => void call("shell", "create_shortcut").then(() => toast("Shortcut created on the Desktop"), fail)) },
  });
  // ── Discord ──
  let selectedProfile = "";
  const profiles = (): { name: string; app_id: string; active: boolean }[] => shell.profiles ?? [];
  const list = reg(h("div", "set-list"), (el) => {
    el.replaceChildren();
    if (!profiles().length) {
      el.append(h("div", "item empty", "No saved profiles"));
      return;
    }
    for (const p of profiles()) {
      const it = h("div", "item", h("span", "name", p.name), p.active ? h("span", "tick", "✓") : null, h("span", "id", p.app_id));
      it.setAttribute("role", "option");
      it.classList.toggle("sel", p.name === selectedProfile);
      it.addEventListener("click", () => {
        selectedProfile = p.name;
        syncAll();
      });
      el.append(it);
    }
  });
  const selected = () => profiles().find((p) => p.name === selectedProfile);
  const merge = (r: Promise<any>) =>
    r.then((s) => {
      if (s && typeof s === "object") shell = { ...shell, ...s };
      syncAll();
    }, fail);
  const reconnect = async () => {
    try {
      await call("shell", "reconnect_rpc");
      toast("Reconnecting to Discord…");
    } catch (e) {
      fail(e);
    }
    void refreshShell();
  };
  // Status templates: presets, the two fields, and what they come out as.
  const statusDetails = () => String(P().status_details_template ?? DEFAULT_DETAILS);
  const statusState = () => String(P().status_state_template ?? DEFAULT_STATE);
  const layout = () => layoutOf(statusDetails(), statusState());
  const setLayout = async (part: keyof Layout, k: string) => {
    const t = layoutTemplates({ ...(layout() ?? DEFAULT_LAYOUT), [part]: k });
    await setMany({ status_details_template: t.details, status_state_template: t.state });
  };
  const layoutSeg = (part: keyof Layout, options: [string, string][]) => seg(options, () => layout()?.[part] ?? "", (k) => setLayout(part, k), true);
  // The profile card as friends see it, with every setting below applied.
  const songNow = () => {
    const t = snap?.track;
    const all = P().all_artists === false ? "" : String((t as { artists?: string } | null | undefined)?.artists || "");
    return {
      title: t?.title || "Song title",
      artist: t ? all || t.artist : P().all_artists === false ? "First artist" : "First artist, Second artist",
      album: t?.album || "Album",
      lyric: String(core().line || "").trim() || "The line being sung right now",
    };
  };
  const place = () => {
    const uri = snap?.track?.uri || "spotify:track:";
    if (uri.startsWith("spotify:track:")) return "Spotify";
    if (uri.startsWith("ytmusic:")) return "YouTube Music";
    return String((snap?.track as { link?: string } | null | undefined)?.link || "").startsWith("https://soundcloud.com/") ? "SoundCloud" : null;
  };
  const secondButton = () => {
    const kind = String(P().second_button || "statusify");
    if (kind === "statusify") return "Get Statusify";
    return kind === "custom" && P().button_url ? String(P().button_label || "") || null : null;
  };
  const fontOf = (key: string) => String(P()[key] || "normal");
  const badgeSrc = (badge: string, own: string) => (badge === "custom" ? own : BADGES.find((b) => b.id === badge)?.file.replace(/^/, "/badges/") ?? "");
  const playerName = () => (place() === "Spotify" || !place() ? "Music" : String(place()));
  /** The card with these settings; `pictures` = may it load the look's own? */
  const drawCard = (el: HTMLElement, p: Record<string, any>, pictures: boolean) => {
    const uri = snap?.track?.uri || "";
    const font = (key: string) => String(p[key] || "normal");
    const c = previewCard({
      details: String(p.status_details_template ?? DEFAULT_DETAILS), state: String(p.status_state_template ?? DEFAULT_STATE),
      lyricFont: font("status_font"), songFont: font("status_song_font"), wrap: !!p.wrap_lyrics, album: !!p.show_album,
      play: P().listen_button && place() ? `Play on ${place()}` : null, second: secondButton(),
    }, songNow());
    const head = previewHeading(String(p.status_name || "player"), String(p.status_name_text || ""), songNow(), playerName());
    const own = pictures ? String(p.custom_image || "") : "";
    const small = badgeSrc(String(p.status_badge || "off"), pictures ? String(p.badge_image || "") : "");
    const key = JSON.stringify([c, head, small, own, snap?.track?.album_art, uri]);
    if (el.dataset.key === key) return;
    el.dataset.key = key;
    const cover = h("div", "art");
    const art = own || String(snap?.track?.album_art || "");
    if (/^(https?|data):/.test(art)) cover.style.backgroundImage = `url(${JSON.stringify(art)})`;
    if (/^(https?:|\/badges\/)/.test(small)) {
      const badge = h("i", "badge");
      badge.style.backgroundImage = `url(${JSON.stringify(small)})`;
      cover.append(badge);
    }
    el.replaceChildren(
      h("div", "head", `Listening to ${head}`),
      h("div", "body", cover, h("div", "text", h("b", "", c.details), h("span", "", c.state), c.third ? h("span", "", c.third) : null, h("div", "bar", h("i")))),
      ...(c.buttons.length ? [h("div", "btns", ...c.buttons.map((b) => h("span", "", b)))] : []),
    );
  };
  const statusPreview = reg(h("div", "set-dc"), (el) => drawCard(el, P(), true));
  /** A grid of samples, one of them chosen. */
  const pickGrid = <T,>(label: string, items: T[], name: (t: T) => string, sample: (t: T) => Child, isOn: (t: T) => boolean, choose: (t: T) => Promise<unknown>, small = false) => {
    const grid = h("div", `set-fonts${small ? " small" : ""}`);
    grid.setAttribute("role", "radiogroup");
    grid.setAttribute("aria-label", label);
    for (const item of items) {
      const b = h("button", "set-font", h("span", "sample", sample(item)), h("span", "name", name(item)));
      b.setAttribute("role", "radio");
      b.setAttribute("aria-label", name(item));
      b.addEventListener("click", () => void choose(item).then(syncAll, fail));
      grid.append(reg(b, (el) => {
        const on = isOn(item);
        el.classList.toggle("on", on);
        el.setAttribute("aria-checked", String(on));
      }));
    }
    return grid;
  };
  const badgeImg = (file: string) => {
    const i = h("img", "set-badge");
    i.src = `/badges/${file}`;
    i.alt = "";
    return i;
  };

  // Looks: everything at once, and the way back.
  let before: Values | null = null;
  const useLook = async (look: Look) => {
    const was = lookOf(P());
    await setMany(look.settings);
    before = was;
    toast(`${look.name} is on.`);
  };
  const lookGrid = pickGrid("Ready-made looks", LOOKS, (l) => l.name, (l) => {
    const c = previewCard({ details: "{title}", state: String(l.settings.status_state_template), lyricFont: String(l.settings.status_font), songFont: "normal", wrap: false, album: false, play: null, second: null },
      { title: "Song", artist: "", album: "", lyric: "Sing" });
    const badge = BADGES.find((b) => b.id === l.settings.status_badge);
    return h("span", "set-look", badge ? badgeImg(badge.file) : null, c.state);
  }, (l) => isLook(P(), l), useLook);
  const undoLook = reg(btn("Undo", () => {
    const old = before;
    if (!old) return;
    before = null;
    void setMany(old).then(() => { toast("Your look from before is back."); syncAll(); }, fail);
  }, "ghost"), (b) => (b.hidden = !before));
  const askName = (title: string, action: string, run: (name: string) => Promise<boolean | void>) => {
    const name = h("input", "set-input wide");
    name.type = "text";
    name.maxLength = 60;
    name.placeholder = "My look";
    dialog(title, [h("p", "set-dialog-text", "Give it a name:"), name, h("p", "set-dialog-text small", "Only the look goes in: fonts, symbols, layout, your texts and picture links. Not your buttons, history or Application ID.")],
      [{ text: "Cancel", kind: "ghost" }, { text: action, kind: "primary", run: () => run(name.value) }]);
  };
  const saveLook = () => askName("Save your look", "Save…", async (name) => {
    try {
      const file = await call<string | null>("settings", "save_look", { name: name.trim() || "My look", text: lookFile(name, P()) });
      if (!file) return false;
      toast(`Saved as ${file}. Send it to a friend.`);
    } catch (e) {
      fail(e);
      return false;
    }
  });
  const copyLook = () => askName("Copy your look", "Copy", async (name) => {
    try {
      await navigator.clipboard.writeText(lookFile(name, P()));
      toast("Copied. Paste it anywhere to share it.");
    } catch {
      toast("Couldn't copy. Use Save to file instead.", true);
      return false;
    }
  });
  /** Someone else's look is shown before it is used, without loading its pictures. */
  const offerLook = (text: string) => {
    const look = readLook(text);
    const cardEl = h("div", "set-dc");
    drawCard(cardEl, { ...P(), custom_image: "", ...look.settings }, false);
    const sites = pictureSites(look.settings);
    dialog(`Use "${look.name}"?`, [
      cardEl,
      h("p", "set-dialog-text small", sites.length ? `It also uses a picture from ${sites.join(" and ")}, which shows once you use it.` : "This replaces your look. Undo brings yours back."),
    ], [{ text: "Cancel", kind: "ghost" }, {
      text: "Use it", kind: "primary",
      run: async () => {
        try {
          await useLook(look);
          syncAll();
        } catch (e) {
          fail(e);
          return false;
        }
      },
    }]);
  };
  const lookPicker = h("input");
  lookPicker.type = "file";
  lookPicker.accept = ".json,application/json";
  lookPicker.hidden = true;
  lookPicker.addEventListener("change", async () => {
    const f = lookPicker.files?.[0];
    lookPicker.value = "";
    if (!f) return;
    try {
      if (f.size > 64 * 1024) throw new Error("That file is too big to be a Statusify look.");
      offerLook(await f.text());
    } catch (e) {
      fail(e);
    }
  });
  const pasteLook = () => {
    const box = h("textarea", "set-input set-look-text");
    box.placeholder = "Paste the text of a look here";
    box.spellcheck = false;
    const err = h("div", "set-dialog-err");
    dialog("Paste a look", [box, err], [{ text: "Cancel", kind: "ghost" }, {
      text: "Look at it", kind: "primary",
      run: () => {
        try {
          offerLook(box.value);
        } catch (e) {
          err.textContent = String((e as Error).message);
          return false;
        }
      },
    }]);
    box.focus();
  };

  // Font and symbols: one pair of grids, for the text picked above them.
  let styleFor = "lyrics";
  const fontKey = () => (styleFor === "lyrics" ? "status_font" : "status_song_font");
  const styleKey = (): keyof Layout => (styleFor === "lyrics" ? "lyricStyle" : "songStyle");
  const fontNames = () => {
    const name = (key: string) => FONTS.find((f) => f.id === fontOf(key))?.name ?? "Normal";
    return `Fonts now: ${name("status_font")} for the lyrics, ${name("status_song_font")} for the song and artist.`;
  };
  const fontGrid = pickGrid("Font", FONTS, (f) => f.name, (f) => applyFont(f.id, "Sing it"), (f) => fontOf(fontKey()) === f.id, (f) => setPref(fontKey(), f.id));
  const symbolGrid = pickGrid("Symbols", DECORATIONS, (d) => d.name, (d) => `${d.before}la la${d.after}`, (d) => layout()?.[styleKey()] === d.id, (d) => setLayout(styleKey(), d.id), true);
  const badgeItems = [{ id: "off", name: "None", file: "" }, ...BADGES, { id: "custom", name: "My own", file: "" }];
  const badgeGrid = pickGrid("Badge", badgeItems, (b) => b.name, (b) => (b.file ? badgeImg(b.file) : h("span", "set-badge none", b.id === "off" ? "–" : "+")),
    (b) => String(P().status_badge || "off") === b.id, (b) => setPref("status_badge", b.id), true);
  // A picture link: loaded here too, so one that isn't a picture shows at once.
  const pictureField = (key: string) => {
    let note = "";
    let url = "";
    const picture = h("img", "set-picture");
    picture.alt = "";
    picture.hidden = true;
    picture.addEventListener("load", () => {
      note = /(cdn|media)\.discordapp\.(com|net)\/(ephemeral-)?attachments\//.test(url) ? "Links to pictures sent in Discord chats stop working after a day. Use another site." : "";
      picture.hidden = false;
      syncAll();
    });
    picture.addEventListener("error", () => {
      note = "Couldn't load a picture from that link. Right-click the picture or GIF on its website, choose \"Copy image address\" and paste that.";
      syncAll();
    });
    reg(picture, (el) => {
      const now = String(P()[key] ?? "");
      if (now === url) return;
      url = now;
      note = "";
      el.hidden = true;
      if (/^https?:/.test(url)) el.src = url;
      else el.removeAttribute("src");
    });
    return { note: () => note, ctl: group(picture, field(() => String(P()[key] ?? ""), (v) => setPref(key, pictureLink(v)), "wide", "https://…")) };
  };
  const ownPicture = pictureField("custom_image");
  const lookCard = card([
    { title: "Ready-made looks", desc: "One click sets the fonts, symbols, layout and badge. Change anything you like after that.", ctl: undoLook },
    { full: lookGrid },
    { title: "Share your look", desc: "As a small file or as text.", ctl: group(btn("Save to file…", saveLook), btn("Copy…", copyLook)) },
    { title: "Use someone's look", desc: "You see it before it changes anything.", ctl: group(btn("Open file…", () => lookPicker.click()), btn("Paste…", pasteLook), lookPicker) },
  ]);
  const styleCard = card([
    { title: "Fonts and symbols", desc: fontNames },
    { full: seg([["Lyrics", "lyrics"], ["Song and artist", "song"]], () => styleFor, (k) => { styleFor = k; }, true) },
    { full: fontGrid },
    { title: "Symbols", find: "decoration" },
    { full: symbolGrid },
    { full: h("p", "set-hint", "Fonts work for a-z letters. Discord has no real fonts, so these are special letters: a few old phones show them as boxes, and screen readers can't read them.") },
  ]);
  const layoutRows = named({
    first: { title: "Comes first", under: [layoutSeg("first", [["Song", "title"], ["Artist", "artist"]])] },
    between: { title: "Between song and artist", under: [layoutSeg("between", SEPARATORS)] },
    lyric: { title: "Lyric position", under: [layoutSeg("lyric", [["Below the song", "below"], ["Above the song", "above"]])] },
    artists: { title: "Show every artist", desc: "Name everyone on the song, not only the first artist.", ctl: prefSwitch("all_artists") },
    wrap: { title: "Long lyrics on two lines", desc: "Discord cuts long text off with \"…\". The rest of the lyric goes where the album name is.", ctl: prefSwitch("wrap_lyrics") },
    album: { title: "Show the album name", desc: "On the last line of your status, when no lyric needs it. Turn it off if you keep mistaking it for a lyric.", ctl: prefSwitch("show_album") },
    own: {
      title: "Write it yourself",
      desc: "You don't need this: the buttons above fill it in. {title}, {artist}, {album} and {lyric} are replaced.",
      note: () => (layout() ? "" : "You use your own text now. Picking a layout or symbols above replaces it."),
    },
    line1: { title: "First line", ctl: field(statusDetails, (v) => setPref("status_details_template", v), "wide", DEFAULT_DETAILS) },
    line2: { title: "Second line", ctl: field(statusState, (v) => setPref("status_state_template", v), "wide", DEFAULT_STATE) },
  });
  const topCard = card([
    { title: "\"Listening to …\"", desc: "What the top of the card says. The player's name is what Discord shows by itself." },
    { full: seg([["Player", "player"], ["Artist", "artist"], ["Song", "song"], ["My own", "custom"]], () => String(P().status_name || "player"), (k) => setPref("status_name", k), true) },
    { title: "Your text", show: () => P().status_name === "custom", desc: "Comes after \"Listening to\".", ctl: field(() => String(P().status_name_text ?? ""), (v) => setPref("status_name_text", v), "wide", "my sad playlist") },
  ]);
  const ownBadge = pictureField("badge_image");
  const pictures = card([
    { title: "Badge", find: "icon corner", desc: "A small round picture in the corner of the cover." },
    { full: badgeGrid },
    { title: "Badge link", show: () => P().status_badge === "custom", desc: "A picture or GIF from the web.", note: ownBadge.note, ctl: ownBadge.ctl },
    {
      title: "Your own picture or GIF",
      desc: "Shown instead of the album cover, for every song. Paste a link to it; leave it empty for the covers.",
      note: ownPicture.note,
      ctl: ownPicture.ctl,
    },
  ]);
  const buttonCard = card([
    { title: "Play button", desc: "Friends can open the song from your profile. Discord hides your buttons from you, but your friends see them.", ctl: prefSwitch("listen_button") },
    { title: "Second button", find: "link website", desc: "\"Get Statusify\" helps other people find the app. You can also use your own text and link." },
    { full: seg([["Get Statusify", "statusify"], ["My own", "custom"], ["Off", "off"]], () => String(P().second_button || "statusify"), (k) => setPref("second_button", k), true) },
    { title: "Button text", show: () => P().second_button === "custom", desc: "Up to 32 characters.", ctl: field(() => String(P().button_label ?? ""), (v) => setPref("button_label", v), "wide", "My playlist") },
    { title: "Button link", show: () => P().second_button === "custom", note: () => (P().button_label && P().button_url ? "" : "The button shows up once it has a text and a link."), ctl: field(() => String(P().button_url ?? ""), (v) => setPref("button_url", v), "wide", "https://…") },
  ]);
  const appIdBtn = reg(btn("Add…", () => appIdDialog(false)), (b) => (b.textContent = shell.app_id_set ? "Change…" : "Add…"));
  const discordRows = named({
    appId: {
      title: "Application ID", find: "client id developer setup",
      desc: () => (shell.active_app_id ? `In use: ${shell.active_app_id}. A change applies at once, no restart needed.` : "None yet, so your status stays off. Create one in the Discord Developer Portal."),
      ctl: appIdBtn,
    },
    connection: {
      title: "Connection",
      desc: "Reconnect if your status stopped updating.",
      ctl: group(
        btn("Test", () => void call("core", "test_presence").then(() => toast("Test sent. Check your Discord profile."), fail)),
        btn("Reconnect", () => void reconnect()),
      ),
    },
    paused: { title: "Show when paused", desc: 'Keep the status up with a "Paused" state.', ctl: prefSwitch("show_paused_rpc") },
    memberList: { title: "Song in the member list", desc: "Show the song under your name instead of the app name.", ctl: prefSwitch("status_shows_song") },
    link: { title: "Link the song to Spotify", desc: "Clicking the title opens the track.", ctl: prefSwitch("link_track") },
    swears: { title: "Hide swear words", find: "censor curse filter", desc: "Your status shows f*** instead, in lyrics, song titles and names. \"Only slurs\" hides words that insult a group of people and leaves normal swearing. English words only. The lyrics in Statusify itself stay as they are.", under: [seg([["Off", "false"], ["Only slurs", "slurs"], ["All", "true"]], () => String(P().censor_swears || "false"), (k) => setPref("censor_swears", k), true)] },
    instrumental: { title: "Instrumental text", find: "break no lyrics", desc: "Shown on Discord between sung lines.", ctl: field(() => String(P().instrumental_text ?? ""), (v) => setPref("instrumental_text", v), "wide") },
    profiles: { title: "Saved profiles", desc: "Save several Discord App IDs and switch between them.", under: [list, h("div", "set-btnrow",
        btn("Add…", addProfileDialog),
        btn("Switch to selected", () => {
          const p = selected();
          if (p) void merge(call("shell", "switch_profile", { app_id: p.app_id })).then(() => toast(`Switched to ${p.name}. Reconnecting to Discord…`));
        }),
        h("span", "grow"),
        btn("Delete", () => {
          const p = selected();
          if (!p) return;
          selectedProfile = "";
          void merge(call("shell", "delete_profile", { name: p.name }));
        }, "ghost"))] },
  });

  // ── Hotkeys ──
  const hotkeyRow = (title: string, name: string): Row => ({
    title,
    ctl: field(() => String(shell.hotkeys?.[name] ?? ""), async (v) => {
      const r = await call<{ errors: Record<string, string> }>("shell", "set_hotkeys", { [name]: v });
      shell.hotkey_errors = r.errors;
      shell.hotkeys = { ...shell.hotkeys, [name]: v.trim() };
    }, "wide", "e.g. ctrl+alt+n"),
    note: () => String(shell.hotkey_errors?.[name] || ""),
  });
  // No Wayland application can grab a key; the compositor runs a command instead.
  const waylandKeys = h("div", "set-keys-note");
  waylandKeys.append(
    h("p", "", "On Wayland these keys only reach Statusify while an X11 window has focus. Bind the matching command in your desktop's or compositor's shortcut settings instead; each one talks to the running Statusify:"),
    h("code", "", "statusify --next\nstatusify --skip-instrumental\nstatusify --toggle-status\nstatusify --toggle-overlay"),
    h("p", "", "More: --play-pause, --previous, --toggle-mini, --toggle-overlay-lock, --show. See statusify --help."),
  );
  const hotkeys = card([
    { full: waylandKeys },
    hotkeyRow("Skip track", "skip"),
    hotkeyRow("Skip instrumental", "skip_instr"),
    hotkeyRow("Pause Discord status", "toggle"),
    hotkeyRow("Lyrics overlay on/off", "overlay"),
  ]);
  // Registered once the note sits in its row: reg runs the update at once.
  reg(waylandKeys.parentElement!, (row) => (row.hidden = !shell.wayland));

  // ── History and privacy ──
  const bl = h("textarea", "set-textarea");
  bl.rows = 4;
  bl.spellcheck = false;
  let blTimer = 0;
  let blShown = "";
  const saveBl = async () => {
    clearTimeout(blTimer);
    if (bl.value === blShown) return;
    blShown = bl.value;
    try {
      await call("settings", "set", { key: "blacklist", value: bl.value });
    } catch (e) {
      fail(e);
    }
  };
  bl.addEventListener("input", () => {
    clearTimeout(blTimer);
    blTimer = window.setTimeout(saveBl, 700);
  });
  bl.addEventListener("blur", saveBl);
  reg(bl, (el) => {
    if (document.activeElement === el) return;
    blShown = String(P().blacklist ?? "");
    el.value = blShown;
  });
  const privacyRows = named({
    history: { title: "Remember history", desc: "Keep plays and lyrics between sessions.", ctl: prefSwitch("save_history") },
    blacklist: { title: "Blacklist", find: "block hide", desc: "Songs whose artist or title contains one of these terms never show on Discord. One term per line.", under: [bl] },
  });

  // ── Spotify lyrics ──
  const spotify = card([
    {
      title: "Lyrics connection",
      desc: () =>
        spotifyLive()
          ? "Statusify is reading Spotify through Spicetify."
          : mprisPlayer()
            ? `Statusify is reading ${mprisPlayer()} directly. Lyrics come from LRCLIB; set up Spicetify for Spotify's own lyrics, the queue and likes.`
            : "Statusify reads Spotify, and gets the lyrics, through Spicetify.",
      ctl: value(() => (spotifyLive() ? "Connected" : mprisPlayer() ? mprisPlayer() : "Not connected"), 100, () => spotifyLive() || !!mprisPlayer()),
    },
    {
      title: "Set up or repair",
      desc: () =>
        isLinux()
          ? "Adds Statusify's lyrics bridge to Spicetify (install Spicetify first, from spicetify.app). A terminal shows the progress and Spotify restarts once."
          : "Installs Spicetify if it is missing and adds Statusify's lyrics bridge. Spotify restarts once. Needs the Spotify desktop app, not the Microsoft Store version.",
      ctl: btn("Set up…", () => guideDialog("spotify")),
    },
    {
      title: "Spotifast",
      desc: "A light Spotify app that needs no Spicetify, but does need Spotify Premium.",
      ctl: btn("Set up…", () => guideDialog("spotifast")),
    },
    {
      title: "Without Spicetify",
      desc: "While Spicetify is not connected, read the song from the player itself and get lyrics from LRCLIB. \"Spotify only\" includes other Spotify apps, like Spotifast. Browsers are never read.",
    },
    { full: seg([["Spotify only", "spotify"], ["Any music player", "any"], ["Off", "off"]], () => String(P().mpris ?? "spotify"), (k) => setPref("mpris", k), true) },
  ]);

  // ── YouTube Music ──
  const YT_STATUS: Record<string, string> = {
    connected: "Connected", waiting: "Waiting for you", denied: "Not allowed", locked: "Waiting for you", searching: "Not found",
  };
  const ytApp = () => (snap?.extras?.ytmusic?.app === "ytmdesktop" ? "YouTube Music Desktop App" : "Pear Desktop");
  const YT_HINT: Record<string, () => string> = {
    connected: () => `Statusify is connected to ${ytApp()}. Whichever player started last is the one on your status.`,
    waiting: () => `${ytApp()} is asking whether Statusify may connect. Press Allow there.`,
    denied: () => `${ytApp()} didn't allow it. Turn this off and on again to be asked once more.`,
    locked: () => "YouTube Music Desktop App is open. Turn on Enable companion authorization there, under Settings → Integrations.",
    searching: () => "Press Set up to see the steps for your app.",
  };
  const yt = () => String(snap?.extras?.ytmusic?.status || "off");
  const ytmusic = card([
    {
      title: "Use YouTube Music",
      desc: "Works with two free apps, Pear Desktop and YouTube Music Desktop App, not with the browser. Lyrics come from LRCLIB.",
      ctl: prefSwitch("ytmusic"),
    },
    {
      title: "Setup guide",
      desc: "Shows the steps and ticks them off as you go. Opening it turns YouTube Music on.",
      ctl: btn("Set up…", ytAppDialog),
    },
    {
      title: "Connection",
      desc: () => YT_HINT[yt()]?.() ?? "Turn it on above to connect.",
      ctl: value(() => YT_STATUS[yt()] ?? "Off", 120, () => yt() === "connected"),
    },
  ]);

  // ── Riff ──
  const riffState = () => String(snap?.extras?.riff || "off");
  const riff = card([
    {
      title: "Use Riff",
      desc: "Shows what plays in Riff, with lyrics from LRCLIB. Turn off Discord RPC in Riff's own settings, or both will show. Pause and skip in Riff itself.",
      ctl: prefSwitch("riff"),
    },
    {
      title: "Setup guide",
      desc: "Shows the steps and ticks them off as you go. Opening it turns Riff on.",
      ctl: btn("Set up…", () => guideDialog("riff")),
    },
    {
      title: "Connection",
      desc: () => ({ connected: "Statusify found Riff. Its song shows as soon as it plays.", searching: "Open Riff on this PC. It needs version 0.8.2 or newer." })[riffState()] ?? "Turn it on above to connect.",
      ctl: value(() => ({ connected: "Connected", searching: "Not found" })[riffState()] ?? "Off", 120, () => riffState() === "connected"),
    },
  ]);

  // ── Updates ──
  const checkBtn = reg(btn("Check now", () => void checkNow()), (b) => {
    b.disabled = checking;
    b.textContent = checking ? "Checking…" : "Check now";
  });
  const newsBtn = reg(btn("What's new", () => {
    const u = update();
    if (u) updateDialog(u);
  }), (b) => (b.hidden = !update()));
  const updates = card([
    {
      title: "Check for updates", find: "version upgrade",
      desc: () => `${youHave()} ${updateDescription(update(), updateNote)}`.trim(),
      ctl: group(newsBtn, checkBtn),
    },
  ]);

  // ── Diagnostics ──
  logBox = h("div", "set-log");
  logBox.tabIndex = 0;
  const logBtn = btn("Show", () => {
    const hide = logShown();
    const now: string[] = (P().collapsed ?? ["log"]).filter((x: string) => x !== "log");
    setPrefs({ collapsed: hide ? [...now, "log"] : now }, true);
    void call("settings", "set_collapsed", { id: "log", collapsed: hide }).catch(fail);
    syncAll();
    if (!hide) void pollLog(true);
  });
  const logCard = reg(h("div", "set-log-card", logBox), (el) => {
    el.hidden = !logShown();
    logBtn.textContent = logShown() ? "Hide" : "Show";
  });
  const diagRows = named({
    data: {
      title: "Data folder",
      desc: () => `${shell.data_dir ?? ""}${shell.data_dir_label ? `  ·  ${shell.data_dir_label}` : ""}`,
      ctl: btn("Open", () => void call("shell", "open_data_dir").catch(fail)),
    },
    log: { title: "Log", find: "debug problem error", desc: "What Statusify has been doing. Useful when something's wrong.", ctl: logBtn },
  });

  // ── Pages: grouped by what you want to change ──
  const rpcOn = () => core().rpc_enabled !== false;
  const statusOff = () => (shell.app_id_set === false ? "Not set up" : shell.rpc_disabled ? "Off" : "");
  const miniOpen = () => !!windowsState().mini;
  const riffText = () => ({ connected: "Connected", searching: "Not found" })[riffState()] ?? "Off";
  const live = () => spotifyLive() || !!mprisPlayer() || yt() === "connected" || riffState() === "connected";
  const L = lyricRows, A = lookRows, W = windowRows, D = discordRows, T = layoutRows;
  const pages: SettingsPage[] = [
    {
      id: "look", name: "Status look", sub: "Ready-made looks, fonts, pictures, buttons",
      top: statusPreview,
      tabs: [
        ["Looks", [lookCard]],
        ["Text", [topCard, card([T.first, T.between, T.lyric, T.artists, T.wrap, T.album]),
          fold("Write it yourself", "For full control over both lines", card([{ ...T.own, title: "Your own text" }, T.line1, T.line2]))]],
        ["Fonts", [styleCard]],
        ["Pictures", [pictures]],
        ["Buttons", [buttonCard]],
      ],
    },
    {
      id: "discord", name: "Discord", sub: "What shows, what stays hidden, connection",
      status: () => ({ text: statusOff(), bad: true }),
      body: [
        heading("What shows"), card([D.paused, D.memberList, D.link, D.instrumental]),
        heading("What stays hidden"), card([D.swears, privacyRows.blacklist]),
        heading("Connection"), card([D.connection, D.appId]),
        fold("App profiles", "Switch between several Discord App IDs", card([D.profiles])),
      ],
    },
    {
      id: "lyrics", name: "Lyrics", sub: "Timing, font, size, translation", gap: true,
      body: [
        heading("This song"), card([L.offset]),
        heading("Text"), card([A.size, A.font]),
        heading("Translation"), card([L.subline, L.translateTo]),
        heading("Source"), card([L.lrclib]),
      ],
    },
    {
      id: "desktop", name: "Overlay and mini player", sub: "Lyrics and controls over other windows",
      body: [
        heading("Lyrics overlay"), card([L.overlay, L.overlayPosition, L.overlaySize, L.overlayNext]),
        heading("Mini player"), card([W.miniLock, W.miniFade, W.miniObs]),
      ],
    },
    {
      id: "players", name: "Music players", sub: "Spotify, YouTube Music, Riff",
      status: () => ({ text: live() ? "Connected" : "Not connected", bad: !live() }),
      body: [
        fold("Spotify", "The desktop app, or Spotifast", spotify, () => (spotifyLive() ? "Connected" : mprisPlayer() || "Not connected")),
        fold("YouTube Music", "Through a free desktop app", ytmusic, () => YT_STATUS[yt()] ?? "Off"),
        fold("Riff", "YouTube Music, SoundCloud and your own files", riff, riffText),
      ],
    },
    {
      id: "appearance", name: "Appearance", sub: "Theme, colours, motion", gap: true,
      body: [heading("Colours"), card([A.theme, A.tint, A.accent]), heading("Movement"), card([A.motion, A.beat, A.performance])],
    },
    {
      id: "app", name: "Window and shortcuts", sub: "Startup, tray, global hotkeys",
      body: [
        heading("Startup and tray"), card([W.autostart, W.legacy, W.startMinimised, W.closeToTray]),
        heading("Window"), card([W.onTop, W.position, W.shortcut]),
        heading("Global hotkeys", "Work while other apps have focus. Saved when you press Enter or click away."), hotkeys,
      ],
    },
    {
      id: "help", name: "Updates and data", sub: "Version, history, log",
      status: () => ({ text: update() ? "Update ready" : shell.version ? `v${shell.version}` : "", bad: !!update() }),
      body: [
        heading("Updates"), updates,
        heading("Your data"), card([privacyRows.history, diagRows.data]),
        heading("When something's wrong"), card([diagRows.log]), logCard,
      ],
    },
  ];
  const sleepBox = h("div", "set-sleep", sleepSeg, customRow, h("p", "set-hint", "Pauses the music after a while, or when this song ends. Forgotten when Statusify closes."));
  page.append(
    settingsLayout({
      pages, seg,
      onSync: (fn) => { syncs.push(fn); fn(); },
      banners: [appIdBanner, updateBanner],
      tiles: [
        {
          icon: "discord", name: "Discord status", on: () => !statusOff() && rpcOn(), text: () => statusOff() || (rpcOn() ? "On" : "Paused"),
          press: () => (shell.app_id_set === false ? appIdDialog(false) : void call("core", "toggle_rpc").catch(fail)),
        },
        { icon: "desktop", name: "Lyrics overlay", on: overlayOn, text: () => (overlayOn() ? "On" : "Off"), press: () => void call("windows", "toggle_overlay").catch(fail) },
        { icon: "mini", name: "Mini player", on: miniOpen, text: () => (miniOpen() ? "Open" : "Closed"), press: () => void call("windows", "toggle_mini").catch(fail) },
        { icon: "moon", name: "Sleep timer", on: () => !!core().sleep_label, text: () => String(core().sleep_label || "Off"), opens: sleepBox, find: "pause stop after minutes" },
      ],
    }),
    toastEl,
  );
  return page;
}

// ── dialogs that need page state ─────────────────────────────────
function addProfileDialog() {
  const name = h("input", "set-input block");
  name.placeholder = "e.g. Main";
  const id = h("input", "set-input block");
  id.placeholder = "e.g. 123456789012345678";
  id.inputMode = "numeric";
  const err = h("div", "set-dialog-err");
  dialog("Add a Discord profile", [h("label", "set-label", "Name", name), h("label", "set-label", "Application ID", id), err], [
    { text: "Cancel", kind: "ghost" },
    {
      text: "Save",
      kind: "primary",
      run: async () => {
        try {
          shell = { ...shell, ...(await call("shell", "add_profile", { name: name.value, app_id: id.value })) };
          syncAll();
        } catch (e) {
          err.textContent = String(e);
          return false;
        }
      },
    },
  ]);
}

/**
 * The Discord Application ID, which Statusify shows your music through. On the
 * very first run it opens by itself ("Welcome"), and once the ID is saved it
 * goes on to the Spotify step.
 */
function appIdDialog(firstRun: boolean) {
  const id = h("input", "set-input block");
  id.placeholder = "e.g. 123456789012345678";
  id.inputMode = "numeric";
  id.value = String(shell.active_app_id ?? "");
  const err = h("div", "set-dialog-err");
  const link = h("a", "set-link", "Open the Discord Developer Portal ↗");
  link.href = "#";
  link.addEventListener("click", (e) => {
    e.preventDefault();
    void openLink("https://discord.com/developers/applications");
  });
  const steps = h("ol", "set-steps",
    h("li", "", "In the Developer Portal, click New Application."),
    h("li", "", 'Name it what your status should say, for example "Spotify". Discord shows "Listening to Spotify".'),
    h("li", "", "Open General Information, copy the Application ID and paste it below."));
  dialog(firstRun ? "Welcome to Statusify" : "Discord Application ID", [
    h("p", "set-dialog-text", firstRun
      ? "Statusify shows the song you're playing, with synced lyrics, on your Discord profile. First, Discord needs an application to show it through. It's free and takes a minute."
      : "Statusify shows your music through a Discord application of your own."),
    steps,
    link,
    id,
    err,
    h("p", "set-dialog-text small", "The Discord desktop app has to be running for your status to appear."),
  ], [
    { text: firstRun ? "Later" : "Cancel", kind: "ghost" },
    {
      text: "Save and continue",
      kind: "primary",
      run: async () => {
        try {
          shell = { ...shell, ...(await call("shell", "set_app_id", { app_id: id.value })) };
          syncAll();
        } catch (e) {
          err.textContent = String(e);
          return false;
        }
        // The connection starts straight away; no restart needed.
        window.setTimeout(() => toast(shell.rpc_disabled ? "Saved. Discord sharing stays off." : "Saved. Connecting to Discord…"), 50);
        if (firstRun && !snap?.bridge_connected) window.setTimeout(playerDialog, 400);
      },
    },
  ]);
}

/** A dialog of big buttons, one per choice. */
function pickDialog(title: string, picks: [name: string, desc: string, run: () => void][], note: string, cancel: string) {
  const back = dialog(title, [
    h("div", "set-picks", ...picks.map(([name, desc, run]) => {
      const b = h("button", "set-pick", h("b", "", name), h("span", "", desc));
      b.addEventListener("click", () => {
        back.remove();
        run();
      });
      return b;
    })),
    h("p", "set-dialog-text small", note),
  ], [{ text: cancel, kind: "ghost" }]);
  back.querySelector<HTMLElement>(".set-pick")?.focus();
}

/** First start, after the Application ID: which player to connect. */
function playerDialog() {
  pickDialog("Where do you listen to music?", [
    ["Spotify", "With the Spotify desktop app", () => guideDialog("spotify")],
    ["YouTube Music", "With a free desktop app", ytAppDialog],
    ["Spotifast", "A light Spotify app. Needs Spotify Premium", () => guideDialog("spotifast")],
    ["Riff", "Free. Plays YouTube Music, SoundCloud and your own files", () => guideDialog("riff")],
  ], "You can use more than one. The others are in Settings whenever you want them.", "Later");
}

/** YouTube Music has no app of its own: which of the two that work. */
function ytAppDialog() {
  pickDialog("Which YouTube Music app?", [
    ["Pear Desktop", "Easiest to set up. Pick this if you have neither", () => guideDialog("pear")],
    ["YouTube Music Desktop App", "Also called ytmdesktop", () => guideDialog("ytmdesktop")],
  ], "Both are free and made by the community. YouTube Music in a browser doesn't work.", "Cancel");
}

/** The steps for one player, ticked off live as they get done. */
function guideDialog(player: Player) {
  let started = false;
  const state = (): GuideState => ({
    spotify: spotifyLive(),
    ytmusic: String(snap?.extras?.ytmusic?.status || "off"),
    app: String(snap?.extras?.ytmusic?.app || ""),
    code: String(snap?.extras?.ytmusic?.code || ""),
    uri: snap?.track?.uri ?? "",
    linux: isLinux(),
    riff: String(snap?.extras?.riff || "off"),
    reader: String((snap?.extras?.mpris as Record<string, any> | null | undefined)?.name ?? ""),
  });
  const err = h("div", "set-dialog-err");
  const list = h("ol", "set-guide");
  const rows = guideSteps(player, state()).map((s) => {
    const body = h("div", "", h("b", "", s.title), h("p", "", s.text));
    if (s.link) {
      const { text, url } = s.link;
      const a = h("a", "set-link", text);
      a.href = "#";
      a.addEventListener("click", (e) => {
        e.preventDefault();
        void openLink(url);
      });
      body.append(a);
    }
    const li = h("li", "", h("span", "mark"), body);
    list.append(li);
    return li;
  });
  const status = h("p", "set-guide-status");
  status.setAttribute("role", "status");
  const turnOn = async () => {
    err.textContent = "";
    try {
      if (player === "riff") await setPref("riff", true);
      else if (player === "spotifast") await setPref("mpris", "spotify");
      else await setPref("ytmusic", true);
    } catch (e) {
      err.textContent = String(e);
    }
  };
  const action: DialogBtn = player === "spotify"
    ? {
        text: "Set up (restarts Spotify)",
        kind: "primary",
        run: async () => {
          err.textContent = "";
          try {
            await call("core", "repair_bridge");
            started = true;
          } catch (e) {
            err.textContent = String(e);
          }
          syncAll();
          return false;
        },
      }
    : {
        // An app is only asked again after the setting was off for a moment.
        text: "Ask again",
        kind: "primary",
        run: async () => {
          try {
            await setPref("ytmusic", false);
            await new Promise((r) => window.setTimeout(r, 1500));
          } catch {
            /* turning it on below reports what is wrong */
          }
          await turnOn();
          return false;
        },
      };
  const back = dialog(`Set up ${PLAYER_NAMES[player]}`, [list, status, err], [
    { text: "Close", kind: "ghost" },
    action,
  ]);
  const [closeBtn, actionBtn] = [...back.querySelectorAll<HTMLButtonElement>(".set-dialog-btns button")];
  const run = () => {
    if (!back.isConnected) {
      syncs.splice(syncs.indexOf(run), 1);
      return;
    }
    const s = state();
    const steps = guideSteps(player, s);
    const next = steps.findIndex((x) => !x.done);
    rows.forEach((li, i) => {
      li.classList.toggle("done", steps[i].done);
      li.classList.toggle("next", i === next);
      li.querySelector("p")!.textContent = steps[i].text;
      li.querySelector(".mark")!.textContent = steps[i].done ? "✓" : String(i + 1);
    });
    status.textContent = guideStatus(player, s, started);
    status.classList.toggle("on", next < 0);
    closeBtn.textContent = next < 0 ? "Done" : "Close";
    actionBtn.hidden = player === "spotify" ? next < 0 : !(s.app === player && s.ytmusic === "denied");
  };
  syncs.push(run);
  run();
  const off = player === "riff" ? !P().riff : player === "spotifast" ? P().mpris === "off" : player !== "spotify" && !P().ytmusic;
  if (off) void turnOn();
}

/** True while a key press belongs to a text field (or similar), not to the app. */
function typing(e: KeyboardEvent): boolean {
  const t = e.target as HTMLElement | null;
  if (!t || !t.tagName) return false;
  if (t.isContentEditable) return true;
  if (t.tagName === "TEXTAREA" || t.tagName === "SELECT") return true;
  if (t.tagName === "INPUT") return !["checkbox", "button", "submit", "color"].includes((t as HTMLInputElement).type);
  return false;
}

/** Python's volume step: 5 %, kept on the 5 % grid. */
export function volumeStep(v: number, dir: 1 | -1): number {
  return Math.min(1, Math.max(0, Math.round((v + dir * 0.05) * 20) / 20));
}

/** Where a seek key lands: never past one second before the end (Python's _key_seek). */
export function seekTarget(pos: number, delta: number, dur: number): number {
  return Math.max(0, Math.min(dur - 1000, pos + delta));
}

// Window-scoped keys, ported from App._bind_shortcuts. They only fire while Statusify has
// focus (the global hotkeys are separate), so plain keys are safe, but never while typing.
function bindKeys() {
  const pages = ["now", "history", "stats", "settings"];
  const tab = (id: string) => document.querySelector<HTMLElement>(`.tab[data-page="${id}"]`);
  const quiet = (p: Promise<unknown>) => void p.catch(() => undefined);
  window.addEventListener("keydown", (e) => {
    if (e.defaultPrevented || e.isComposing) return;
    const ctrl = e.ctrlKey && !e.altKey && !e.metaKey;
    const plain = !e.ctrlKey && !e.altKey && !e.metaKey;
    const key = e.key.length === 1 ? e.key.toLowerCase() : e.key;
    const used = () => e.preventDefault();

    if (ctrl && !e.shiftKey && key >= "1" && key <= "4") {
      used();
      tab(pages[Number(key) - 1])?.click();
    } else if (ctrl && key === "t") {
      used();
      void setPref("always_on_top", !P().always_on_top).catch(fail);
    } else if (ctrl && key === "m") {
      used();
      quiet(call("windows", "toggle_mini"));
    } else if (ctrl && key === "f") {
      used();
      tab("history")?.click();
      window.setTimeout(() => {
        const box = document.querySelector<HTMLInputElement>('#page-history input[type="search"]');
        box?.focus();
        box?.select();
      }, 30);
    } else if (e.key === "F11" && !e.ctrlKey && !e.altKey) {
      used();
      quiet(call("shell", "toggle_fullscreen"));
    } else if (e.key === "Escape" && plain) {
      // Dialogs and panels close themselves first; this only leaves fullscreen.
      if (!document.querySelector(".set-modal")) quiet(call("shell", "exit_fullscreen"));
    } else if (ctrl && key === "c") {
      // Copy the current lyric, unless something is selected (then it is a normal copy).
      const line = String(core().line ?? "").trim();
      if (!typing(e) && !window.getSelection()?.toString() && line) {
        used();
        void navigator.clipboard?.writeText(line).catch(() => undefined);
      }
    } else if (typing(e)) {
      return;
    } else if (plain && key === " ") {
      // A focused button keeps Space for itself (it clicks it).
      if ((e.target as HTMLElement).closest?.("button, a, [role=switch], summary")) return;
      used();
      void player("toggle");
    } else if (ctrl && key === "ArrowLeft") {
      used();
      void player("prev");
    } else if (ctrl && key === "ArrowRight") {
      used();
      void player("next");
    } else if (ctrl && (key === "ArrowUp" || key === "ArrowDown")) {
      used();
      const v = Number(snap?.extras?.player?.volume ?? 1);
      quiet(call("nowplaying", "set_volume", { value: volumeStep(Number.isFinite(v) ? v : 1, key === "ArrowUp" ? 1 : -1) }));
    } else if (ctrl && (key === "s" || key === "r" || key === "l")) {
      used();
      void player(key === "s" ? "shuffle" : key === "r" ? "repeat" : "like");
    } else if (plain && (key === "ArrowLeft" || key === "ArrowRight")) {
      // Seeking only makes sense on Now Playing.
      if (document.body.dataset.page !== "now" || !snap || snap.duration_ms <= 0) return;
      used();
      void seek(seekTarget(position(snap), key === "ArrowLeft" ? -5000 : 5000, snap.duration_ms));
    }
  });
}

async function refreshShell() {
  try {
    shell = await call("shell", "get_state");
  } catch {
    /* the shell feature is not up yet */
  }
  syncAll();
}

export function mount(root: HTMLElement) {
  root.append(build());
  onPrefs(syncAll);
  onSnapshot((s) => {
    snap = s;
    // The shell pushes small facts on every change; mirror them without a round trip.
    if (s.extras?.shell) shell = { ...shell, ...s.extras.shell };
    // The timer fired (or was cancelled elsewhere): Python closes Custom and forgets the choice.
    const label = String(core().sleep_label || "");
    if (lastSleepLabel && !label) {
      sleepCustomOpen = false;
      sleepChoice = null;
    }
    lastSleepLabel = label;
    // A newer release opens its dialog by itself, once per version (not while
    // another dialog is up, and not again after Later or Escape).
    const u = update();
    if (u && u.tag !== autoShownTag && shouldAutoShow(u, dismissedTag()) && !document.querySelector(".set-modal")) {
      autoShownTag = u.tag;
      updateDialog(u);
    }
    syncAll();
  });
  call<{ code: string; name: string }[]>("settings", "languages").then((l) => (languages = l)).finally(syncAll).catch(() => undefined);
  call<string[]>("settings", "fonts").then((f) => (fonts = f)).finally(syncAll).catch(() => undefined);
  void refreshPrefs();
  void refreshShell().then(() => {
    if (shell.app_id_set === false && !shell.rpc_disabled) appIdDialog(true);
  });
  bindKeys();
}

export function show() {
  visible = true;
  void pollLog(true);
  // Changes arrive as events; this only makes sure, so not while the page slides in.
  window.clearTimeout(showTimer);
  showTimer = window.setTimeout(() => {
    void refreshPrefs();
    void refreshShell();
  }, SLIDE_MS + 60);
  window.clearInterval(logTimer);
  logTimer = window.setInterval(() => void pollLog(), 1500);
}

export function hide() {
  visible = false;
  window.clearTimeout(showTimer);
  window.clearInterval(logTimer);
}
