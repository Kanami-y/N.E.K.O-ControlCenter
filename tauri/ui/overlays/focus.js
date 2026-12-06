(function (root, factory) {
  "use strict";
  const api = factory();
  if (typeof module === "object" && module.exports) module.exports = api;
  root.OverlayFocus = api;
})(typeof globalThis !== "undefined" ? globalThis : this, function () {
  "use strict";

  function configuredMinutes(settings, mode = "focus") {
    const focus = settings?.focus || {};
    const value = mode === "short-break" ? focus.short_break_minutes
      : mode === "long-break" ? focus.long_break_minutes
        : focus.focus_minutes;
    const minutes = Number(value);
    return Number.isFinite(minutes) && minutes > 0 ? minutes : 25;
  }

  function remainingSeconds(session, now = Date.now() / 1000) {
    if (!session) return 0;
    const planned = Math.max(0, Number(session.planned_seconds) || 0);
    const credited = Math.max(0, Number(session.credited_seconds) || 0);
    const live = session.status === "running"
      ? Math.max(0, now - Math.max(0, Number(session.last_accounted_at) || 0))
      : 0;
    return Math.max(0, planned - credited - live);
  }

  function progressPercent(session, now = Date.now() / 1000) {
    const planned = Math.max(0, Number(session?.planned_seconds) || 0);
    if (!planned) return 0;
    const elapsed = planned - remainingSeconds(session, now);
    return Math.max(0, Math.min(100, elapsed / planned * 100));
  }

  return { configuredMinutes, remainingSeconds, progressPercent };
});
