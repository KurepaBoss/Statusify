// Status templates: what the two text lines of the Discord status say.
// Free of the DOM and of imports, so it is testable on its own
// (tests-ts/settings_status.test.mjs). The rules mirror presence.rs
// (render_template); this copy only draws the preview in Settings.

export const DEFAULT_DETAILS = "{title} — {artist}";
export const DEFAULT_STATE = "{lyric}";

export type StatusVars = { title: string; artist: string; album: string; lyric: string };
export type StatusPreset = { id: string; name: string; details: string; state: string };

/** Ready-made layouts. The first is what Statusify has always shown. */
export const STATUS_PRESETS: StatusPreset[] = [
  { id: "default", name: "Standard", details: DEFAULT_DETAILS, state: DEFAULT_STATE },
  { id: "note", name: "With a note", details: DEFAULT_DETAILS, state: "♪ {lyric}" },
  { id: "quote", name: "Quoted", details: DEFAULT_DETAILS, state: "“{lyric}”" },
  { id: "artist", name: "Artist first", details: "{artist} — {title}", state: DEFAULT_STATE },
  { id: "lyric-top", name: "Lyric on top", details: "{lyric}", state: "{title} — {artist}" },
];

/** {title}, {artist}, {album} and {lyric} are filled in; anything else stays as typed. */
export function renderTemplate(template: string, v: StatusVars): string {
  return template.replace(/\{(title|artist|album|lyric)\}/g, (_, k: keyof StatusVars) => v[k] ?? "");
}

const MAX = 128;
const cut = (s: string, n: number) => [...s].slice(0, n).join("");

/** The two lines as Discord will show them (fallbacks included). */
export function previewStatus(details: string, state: string, v: StatusVars): { details: string; state: string } {
  const label = cut(`${v.title} — ${v.artist}`, MAX);
  const d = cut(renderTemplate(details.trim() || DEFAULT_DETAILS, v).trim(), MAX);
  const st = state.trim() || DEFAULT_STATE;
  const fixed = [...renderTemplate(st, { ...v, lyric: "" })].length;
  const room = st.includes("{lyric}") ? Math.max(32, MAX - fixed) : MAX;
  const s = cut(renderTemplate(st, { ...v, lyric: cut(v.lyric, room) }).trim(), MAX);
  return {
    details: [...d].length >= 2 ? d : label,
    state: /[\p{L}\p{N}]/u.test(s) && [...s].length >= 2 ? s : "—",
  };
}

/** The preset these two templates are, or null for a custom pair. */
export function presetOf(details: string, state: string): StatusPreset | null {
  const [d, s] = [details.trim() || DEFAULT_DETAILS, state.trim() || DEFAULT_STATE];
  return STATUS_PRESETS.find((p) => p.details === d && p.state === s) ?? null;
}
