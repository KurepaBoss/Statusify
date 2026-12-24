import test from "node:test";
import assert from "node:assert/strict";
import { guideStatus, guideSteps } from "../src/pages/settings_guide.ts";

const base = { spotify: false, ytmusic: "searching", app: "", code: "", uri: "", linux: false };
const done = (p, s) => guideSteps(p, { ...base, ...s }).map((x) => x.done);

test("YouTube Music steps are ticked as Pear Desktop answers", () => {
  assert.deepEqual(done("pear", { }), [false, false, false, false]);
  assert.deepEqual(done("pear", { app: "pear",  ytmusic: "waiting" }), [true, true, false, false]);
  assert.deepEqual(done("pear", { app: "pear",  ytmusic: "denied" }), [true, true, false, false]);
  assert.deepEqual(done("pear", { app: "pear",  ytmusic: "connected" }), [true, true, true, false]);
  assert.deepEqual(done("pear", { app: "pear",  ytmusic: "connected", uri: "ytmusic:track:x" }), [true, true, true, true]);
});

test("one player's song does not finish the other one's guide", () => {
  assert.deepEqual(done("pear", { app: "pear",  ytmusic: "connected", uri: "spotify:track:x" }), [true, true, true, false]);
  assert.deepEqual(done("spotify", { spotify: true, uri: "ytmusic:track:x" }), [true, true, false]);
  assert.deepEqual(done("spotify", { ytmusic: "connected", uri: "ytmusic:track:x" }), [false, false, false]);
});

test("Spotify steps; Linux installs Spicetify itself", () => {
  assert.deepEqual(done("spotify", { spotify: true, uri: "spotify:track:x" }), [true, true, true]);
  assert.equal(guideSteps("spotify", { ...base, linux: true }).length, 4);
  assert.ok(guideSteps("spotify", { ...base, linux: true }).some((s) => s.title === "Install Spicetify"));
});

test("the status line says what to do next", () => {
  assert.equal(guideStatus("spotify", base, false), "");
  assert.match(guideStatus("spotify", base, true), /running/);
  assert.match(guideStatus("pear", base, false), /Looking/);
  assert.match(guideStatus("pear", { ...base, app: "pear", ytmusic: "denied" }, false), /Ask again/);
  assert.match(guideStatus("pear", { ...base, app: "pear", ytmusic: "connected", uri: "ytmusic:track:x" }, false), /All set/);
});

test("the other app has a switch to turn on first and shows a code", () => {
  const d = (x) => done("ytmdesktop", { app: "ytmdesktop", ...x });
  assert.deepEqual(done("ytmdesktop", {}), [false, false, false, false, false]);
  assert.deepEqual(d({ ytmusic: "locked" }), [true, true, false, false, false]);
  assert.deepEqual(d({ ytmusic: "waiting", code: "8135" }), [true, true, true, false, false]);
  assert.deepEqual(d({ ytmusic: "connected", uri: "ytmusic:track:x" }), [true, true, true, true, true]);
  assert.ok(guideSteps("ytmdesktop", { ...base, app: "ytmdesktop", ytmusic: "waiting", code: "8135" })[3].text.includes("8135"));
});

test("one app being connected does not tick the other one's steps", () => {
  assert.deepEqual(done("pear", { app: "ytmdesktop", ytmusic: "connected" }), [false, false, false, false]);
  assert.match(guideStatus("ytmdesktop", { ...base, app: "pear", ytmusic: "waiting" }, false), /Looking/);
});
