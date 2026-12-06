const test = require("node:test");
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");

const source = fs.readFileSync(path.join(__dirname, "widgets.js"), "utf8");

test("dropzone uses real Tauri drag-drop persistence and file opening", () => {
  assert.match(source, /addEventListener\("dragover"/);
  assert.match(source, /addEventListener\("drop"/);
  assert.match(source, /overlay-files-dropped|event\.detail\?\.paths/);
  assert.match(source, /addEventListener\("overlay-files-dropped"/);
  assert.match(source, /R\.updateWidgetPlacement\(/);
  assert.match(source, /R\.openPath\(item\.path\)/);
});

test("native drops are hit-tested before reaching a dropzone", () => {
  const runtime = fs.readFileSync(path.join(__dirname, "runtime.js"), "utf8");
  assert.match(runtime, /event\.payload\?\.position/);
  assert.match(runtime, /getBoundingClientRect\(\)/);
  assert.match(runtime, /x < rect\.left \|\| x > rect\.right/);
});

test("screen-time is not advertised as collected platform data", () => {
  const realWidgets = source.match(/const REAL_WIDGETS = new Set\(\[([\s\S]*?)\]\);/)?.[1] || "";
  assert.doesNotMatch(realWidgets, /screen-time/);
  assert.match(source, /系统级用机时长尚未接入/);
});
