// setup-spicetify.ps1 only runs on users' PCs, where a mistake is a dead end.
// v3.0.0 shipped with backspace characters where "\b" belonged in a regex, so
// the first Spotify backup was never made. tests/windows runs it for real.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";

const text = readFileSync(new URL("../src-tauri/resources/setup-spicetify.ps1", import.meta.url), "utf8");

test("the setup script has no hidden control characters", () => {
  const bad = [...text.matchAll(/[\x00-\x08\x0b\x0c\x0e-\x1f\x7f]/g)].map((m) => m.index);
  assert.deepEqual(bad, []);
});

test("the backup check recognises what Spicetify prints", () => {
  assert.ok(text.includes(String.raw`"(?i)\b(error|warn\w*)\b"`));
  assert.ok(text.includes("data is outdated"));
});

test("a refusal without the word error is not taken for success", () => {
  assert.ok(text.includes("$script:SpiceCode = $LASTEXITCODE"));
  assert.ok(text.includes('if ($SpiceCode -ne 0 -or $out -match "(?i)error") { $out = Spice backup apply }'));
});
