"use strict";

const test = require("node:test");
const assert = require("node:assert/strict");
const { configuredMinutes, remainingSeconds, progressPercent } = require("./focus.js");

test("focus durations follow user settings for every mode", () => {
  const settings = { focus: { focus_minutes: 45, short_break_minutes: 7, long_break_minutes: 20 } };
  assert.equal(configuredMinutes(settings, "focus"), 45);
  assert.equal(configuredMinutes(settings, "short-break"), 7);
  assert.equal(configuredMinutes(settings, "long-break"), 20);
});

test("remaining time uses credited and live seconds, not a hardcoded duration", () => {
  const session = { planned_seconds: 2700, credited_seconds: 600, last_accounted_at: 1000, status: "running" };
  assert.equal(remainingSeconds(session, 1120), 1980);
  assert.equal(progressPercent(session, 1120), 100 * 720 / 2700);
});

test("paused sessions do not accumulate uncredited wall-clock time", () => {
  const session = { planned_seconds: 1500, credited_seconds: 300, last_accounted_at: 1000, status: "paused" };
  assert.equal(remainingSeconds(session, 9000), 1200);
});

test("remaining time is clamped when a session is complete or malformed", () => {
  assert.equal(remainingSeconds({ planned_seconds: 60, credited_seconds: 90, status: "paused" }, 1000), 0);
  assert.equal(remainingSeconds(null, 1000), 0);
  assert.equal(progressPercent({ planned_seconds: 0 }, 1000), 0);
});
