(() => {
  "use strict";

  const listeners = new Set();
  let snapshot = null;
  let started = false;
  let carouselTimer = null;
  let clockTimer = null;
  let carouselSeconds = 6;
  let carouselKey = "";
  const surface = document.body.dataset.surface || "island";
  const layer = new URLSearchParams(location.search).get("layer");
  document.body.dataset.layer = layer || "visual";
  const ownsTimers = surface === "island" && layer !== "input";

  const invoke = (command, args = {}) => {
    if (!window.__TAURI__?.core?.invoke) return Promise.reject(new Error("Tauri IPC 不可用"));
    return window.__TAURI__.core.invoke(command, args);
  };

  const el = (tag, className, text) => {
    const node = document.createElement(tag);
    if (className) node.className = className;
    if (text !== undefined && text !== null) node.textContent = String(text);
    return node;
  };

  const setText = (node, value) => {
    if (node && node.textContent !== String(value ?? "")) node.textContent = String(value ?? "");
  };

  const seconds = (duration) => typeof duration === "number" ? duration : Number(duration?.secs) || 0;
  const currentFocus = (state, now = Date.now() / 1000) => {
    const session = state?.core?.focus?.current;
    if (!session) return null;
    return {
      ...session,
      remaining_seconds: window.OverlayFocus.remainingSeconds(session, now),
      progress_percent: window.OverlayFocus.progressPercent(session, now),
    };
  };
  const currentMedia = (state) => state?.state?.media?.session || null;
  const todoItems = (state) => Array.isArray(state?.core?.todos) ? state.core.todos : [];
  const formatTime = (date = new Date(), showSeconds = true) => {
    const options = { hour: "2-digit", minute: "2-digit" };
    if (showSeconds) options.second = "2-digit";
    return new Intl.DateTimeFormat("zh-CN", options).format(date);
  };
  const formatRemaining = (value) => {
    const total = Math.max(0, Math.round(Number(value) || 0));
    return `${String(Math.floor(total / 60)).padStart(2, "0")}:${String(total % 60).padStart(2, "0")}`;
  };

  function applyAppearance(state) {
    const appearance = state?.core?.settings?.appearance || {};
    const theme = appearance.theme;
    document.body.dataset.theme = theme === "light" || theme === "dark" ? theme : "dark";
    document.body.dataset.contrast = appearance.high_contrast ? "high" : "normal";
    const reduced = Boolean(state?.state?.config?.island?.reducedMotion);
    document.body.dataset.motion = reduced || appearance.reduced_motion || matchMedia("(prefers-reduced-motion: reduce)").matches ? "reduced" : "full";
  }

  function emitSnapshot(next) {
    snapshot = next;
    applyAppearance(next);
    for (const listener of listeners) {
      try { listener(next); } catch (error) { console.error("overlay render failed", error); }
    }
    updateTimers(next);
  }

  function clearCarousel() {
    if (carouselTimer) clearTimeout(carouselTimer);
    carouselTimer = null;
  }

  function scheduleCarousel(state, force = false) {
    carouselSeconds = Number(state?.state?.config?.island?.carouselSeconds) || 6;
    const pauseHidden = state?.state?.config?.island?.pauseAnimationsWhenHidden !== false;
    const active = ownsTimers
      && (Boolean(state?.state?.runtime?.visible) || !pauseHidden)
      && state?.state?.config?.island?.enabled !== false
      && !document.hidden
      && document.body.dataset.motion !== "reduced";
    const key = `${active}:${carouselSeconds}`;
    if (!force && key === carouselKey) return;
    clearCarousel();
    carouselKey = key;
    if (!active) return;
    carouselTimer = setTimeout(async () => {
      carouselKey = "";
      try { await invoke("overlay_island_action", { action: "next-slide" }); }
      catch (error) { console.error("overlay carousel failed", error); }
      finally { if (snapshot) scheduleCarousel(snapshot, true); }
    }, carouselSeconds * 1000);
  }

  function updateTimers(state) {
    const pauseHidden = state?.state?.config?.island?.pauseAnimationsWhenHidden !== false;
    document.body.dataset.paused = String(pauseHidden && !state?.state?.runtime?.visible);
    scheduleCarousel(state);
    const islandClock = ownsTimers && (Boolean(state?.state?.runtime?.visible) || !pauseHidden);
    const desktopClock = surface === "desktop" && Boolean(state?.state?.config?.desktop?.enabled);
    const clockActive = !document.hidden && (islandClock || desktopClock);
    if (clockActive && !clockTimer) {
      clockTimer = setInterval(() => document.dispatchEvent(new CustomEvent("overlay-clock")), 1000);
    } else if (!clockActive && clockTimer) {
      clearInterval(clockTimer);
      clockTimer = null;
    }
  }

  async function refresh() {
    const next = await invoke("get_overlay_snapshot");
    emitSnapshot(next);
    return next;
  }

  async function start(onSnapshot) {
    if (typeof onSnapshot === "function") listeners.add(onSnapshot);
    if (started) return;
    started = true;
    if (window.__TAURI__?.event?.listen) {
      await window.__TAURI__.event.listen("overlay-state-changed", (event) => emitSnapshot(event.payload));
      await window.__TAURI__.event.listen("tauri://drag-drop", (event) => {
        const paths = event.payload?.paths || [];
        const position = event.payload?.position;
        for (const node of document.querySelectorAll(".widget-dropzone")) {
          if (!position) continue;
          const rect = node.getBoundingClientRect();
          const x = position.x / window.devicePixelRatio;
          const y = position.y / window.devicePixelRatio;
          if (x < rect.left || x > rect.right || y < rect.top || y > rect.bottom) continue;
          node.dispatchEvent(new CustomEvent("overlay-files-dropped", { detail: { paths } }));
        }
      });
    }
    document.addEventListener("visibilitychange", () => {
      if (document.hidden) {
        clearCarousel();
        carouselKey = "";
        if (clockTimer) clearInterval(clockTimer);
        clockTimer = null;
      } else if (snapshot) updateTimers(snapshot);
    });
    try { await refresh(); }
    catch (error) {
      console.error("overlay snapshot failed", error);
      window.__overlayError = String(error);
    }
  }

  const action = (name, value) => invoke("overlay_island_action", { action: name, value });
  const mediaControl = (name) => invoke("overlay_media_control", { action: name });
  const toggleTodo = (id) => invoke("toggle_todo", { id });
  const focusStart = (minutes) => invoke("focus_start", {
    mode: "focus",
    minutes: minutes ?? window.OverlayFocus.configuredMinutes(snapshot?.core?.settings, "focus"),
  });
  const focusPause = () => invoke("focus_pause");
  const focusResume = () => invoke("focus_resume");
  const focusStop = () => invoke("focus_stop");
  const openPath = (path) => invoke("overlay_open_target", { target: path });
  const updateWidgetPlacement = async (id, config) => {
    const next = await invoke("update_widget_placement", {
      id,
      patch: { config },
      expectedRevision: snapshot?.revision,
    });
    emitSnapshot(next);
    return next;
  };

  window.OverlayRuntime = {
    invoke, start, refresh, action, mediaControl, toggleTodo,
    focusStart, focusPause, focusResume, focusStop, el, setText,
    openPath, updateWidgetPlacement,
    currentFocus, currentMedia, todoItems, formatTime, formatRemaining,
    seconds, configuredFocusMinutes: (mode) => window.OverlayFocus.configuredMinutes(snapshot?.core?.settings, mode),
    get snapshot() { return snapshot; },
    get carouselSeconds() { return carouselSeconds; },
  };
})();
