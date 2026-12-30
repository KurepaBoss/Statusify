import test from "node:test";
import assert from "node:assert/strict";
import { movePosition } from "../src/snapshot_position.ts";

const snap = { track: { uri: "a" }, position_ms: 100, position_at_ms: 1000, is_playing: true, lyrics: { synced: [1] }, extras: { queue: [] } };

test("a position report moves the position and keeps the rest", () => {
  const s = movePosition(snap, { uri: "a", position_ms: 600, position_at_ms: 1500 });
  assert.deepEqual(s, { ...snap, position_ms: 600, position_at_ms: 1500 });
  assert.equal(s.lyrics, snap.lyrics); // the same objects, so nothing is worked out again
  assert.equal(s.extras, snap.extras);
  assert.equal(snap.position_ms, 100);
});

test("a report for another song, an older one, or one too early is left out", () => {
  assert.equal(movePosition(snap, { uri: "b", position_ms: 0, position_at_ms: 1500 }), null);
  assert.equal(movePosition(snap, { uri: "a", position_ms: 0, position_at_ms: 900 }), null);
  assert.equal(movePosition(null, { uri: "a", position_ms: 0, position_at_ms: 900 }), null);
  assert.ok(movePosition({ ...snap, track: null }, { uri: "", position_ms: 0, position_at_ms: 1500 }));
});
