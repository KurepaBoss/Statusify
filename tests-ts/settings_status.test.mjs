// node --test: the status templates as Settings previews them.
import test from "node:test";
import assert from "node:assert/strict";
import * as S from "../src/pages/settings_status.ts";

const song = { title: "GODS", artist: "Lil Peep", album: "X", lyric: "I'm a god" };

test("placeholders are filled and everything else is kept", () => {
  assert.equal(S.renderTemplate(S.DEFAULT_DETAILS, song), "GODS — Lil Peep");
  assert.equal(S.renderTemplate("♪ {lyric} · {artist} ({album})", song), "♪ I'm a god · Lil Peep (X)");
  assert.equal(S.renderTemplate("{nope} {title} {", song), "{nope} GODS {");
  // One pass: a title that looks like a placeholder is not filled again.
  assert.equal(S.renderTemplate("{title} / {lyric}", { ...song, title: "{lyric}" }), "{lyric} / I'm a god");
});

test("the preview falls back the way the status does", () => {
  assert.deepEqual(S.previewStatus("", "", song), { details: "GODS — Lil Peep", state: "I'm a god" });
  // The lyric on the first line, between lines: the song instead of nothing.
  assert.equal(S.previewStatus("{lyric}", "{title}", { ...song, lyric: "" }).details, "GODS — Lil Peep");
  // Quotes around nothing are not a status.
  assert.equal(S.previewStatus(S.DEFAULT_DETAILS, "“{lyric}”", { ...song, lyric: "" }).state, "—");
  const long = S.previewStatus(S.DEFAULT_DETAILS, "♪ {lyric} · {artist}", { ...song, lyric: "la ".repeat(100).trim() }).state;
  assert.ok([...long].length <= 128 && long.endsWith("· Lil Peep"), long);
});

test("a pair of templates is recognised as its preset", () => {
  for (const p of S.STATUS_PRESETS) assert.equal(S.presetOf(p.details, p.state)?.id, p.id);
  assert.equal(S.presetOf("", "")?.id, "default", "blank means the default");
  assert.equal(S.presetOf("{title}", "{lyric} !"), null);
  assert.equal(new Set(S.STATUS_PRESETS.map((p) => p.id)).size, S.STATUS_PRESETS.length);
});
