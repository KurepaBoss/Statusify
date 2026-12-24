import test from "node:test";
import assert from "node:assert/strict";
import { guideStatus, guideSteps } from "../src/pages/settings_guide.ts";

const base = { spotify: false, ytmusic: "searching", uri: "", linux: false };
const done = (p, s) => guideSteps(p, { ...base, ...s }).map((x) => x.done);

test("YouTube Music steps are ticked as Pear Desktop answers", () => {
  assert.deepEqual(done("ytmusic", {}), [false, false, false, false]);
  assert.deepEqual(done("ytmusic", { ytmusic: "waiting" }), [true, true, false, false]);
  assert.deepEqual(done("ytmusic", { ytmusic: "denied" }), [true, true, false, false]);
  assert.deepEqual(done("ytmusic", { ytmusic: "connected" }), [true, true, true, false]);
  assert.deepEqual(done("ytmusic", { ytmusic: "connected", uri: "ytmusic:track:x" }), [true, true, true, true]);
});

test("one player's song does not finish the other one's guide", () => {
  assert.deepEqual(done("ytmusic", { ytmusic: "connected", uri: "spotify:track:x" }), [true, true, true, false]);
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
  assert.match(guideStatus("ytmusic", base, false), /Looking/);
  assert.match(guideStatus("ytmusic", { ...base, ytmusic: "denied" }, false), /Ask again/);
  assert.match(guideStatus("ytmusic", { ...base, ytmusic: "connected", uri: "ytmusic:track:x" }, false), /All set/);
});
