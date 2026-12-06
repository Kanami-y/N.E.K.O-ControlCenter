(() => {
  "use strict";
  const R = window.OverlayRuntime;
  const root = document.getElementById("island");
  const text = (id, value) => R.setText(document.getElementById(id), value);
  let recentNotifications = [];

  function activeLyric(state) {
    const media = R.currentMedia(state);
    const lines = state?.state?.lyrics?.lines;
    if (!media || !Array.isArray(lines) || !lines.length) return [null, null];
    const positionMs = Math.round(R.seconds(media.position) * 1000);
    let index = -1;
    if (state.state.lyrics.timed) {
      index = -1;
      lines.forEach((line, i) => {
        if (Number(line.at_ms) <= positionMs) index = i;
      });
    } else index = 0;
    return [index >= 0 ? lines[index] : null, lines[index + 1] || null];
  }

  function renderNotifications(state) {
    const latest = recentNotifications[0];
    if (latest) {
      text("notice-title", latest.title || latest.app_name || "新通知");
      text("notice-body", latest.body || "来自本进程已观察到的通知");
      return;
    }
    const banner = state?.state?.runtime?.banner;
    if (banner) {
      text("notice-title", "临时提醒");
      text("notice-body", banner.message);
      return;
    }
    text("notice-title", "通知捕获尚未接入");
    text("notice-body", "当前仅展示真实系统能力与临时提醒");
  }

  function render(state) {
    const runtime = state?.state?.runtime || {};
    const config = state?.state?.config || {};
    root.hidden = !runtime.visible;
    root.setAttribute("aria-hidden", String(!runtime.visible));
    root.dataset.mode = runtime.mode || "normal";
    root.dataset.slide = runtime.slide || "music";
    root.dataset.activity = runtime.activity || "manual";
    root.dataset.expanded = String(Boolean(runtime.expanded));
    document.body.dataset.visible = String(Boolean(runtime.visible));

    const media = R.currentMedia(state);
    text("media-title", media?.title || "等待播放");
    text("media-artist", media ? [media.artist, media.album].filter(Boolean).join(" · ") || "正在播放" : "音乐与歌词会在这里出现");
    const toggle = root.querySelector('[data-action="media-toggle"]');
    R.setText(toggle, media?.status === "playing" ? "Ⅱ" : "▶");
    toggle.disabled = !media;

    const [current, next] = activeLyric(state);
    text("lyric-current", current?.text || "匹配本地歌词后显示");
    text("lyric-next", next?.text || (state?.state?.lyrics?.message || "在设置中选择歌词文件夹"));

    const todos = R.todoItems(state);
    const pending = todos.filter((todo) => !todo.done);
    text("todo-current", pending[0]?.title || "今天没有待办");
    text("todo-progress", `${todos.length - pending.length} / ${todos.length} 已完成`);

    const focus = R.currentFocus(state);
    text("focus-value", focus ? R.formatRemaining(focus.remaining_seconds) : R.formatRemaining(R.configuredFocusMinutes("focus") * 60));
    text("focus-label", focus ? `${focus.mode === "short-break" ? "短休息" : focus.mode === "long-break" ? "长休息" : "专注"} · ${focus.status}` : "准备开始专注");
    renderNotifications(state);

    text("detail-title", media?.title || focus ? (media?.title || "专注计时") : "N.E.K.O 控制中心");
    text("detail-focus", focus ? R.formatRemaining(focus.remaining_seconds) : "未开始");
    text("detail-todos", `${pending.length} 项待办`);
    text("detail-media", media ? `${media.status === "playing" ? "播放中" : "已暂停"}` : "未检测到");
    text("detail-system", `${state?.platform?.os || "—"} · ${state?.system?.logicalCores || state?.system?.logical_cores || "—"} 核`);
    const clock = new Date().toLocaleTimeString("zh-CN", { hour: "2-digit", minute: "2-digit", hour12: false });
    text("island-clock", clock);
    text("detail-clock", clock);
    const progress = focus ? focus.progress_percent || 0 : media && media.duration ? R.seconds(media.position) / Math.max(1, R.seconds(media.duration)) * 100 : 0;
    document.getElementById("detail-progress-fill").style.width = `${progress}%`;

    for (const panel of root.querySelectorAll("[data-slide-panel]")) {
      panel.hidden = panel.dataset.slidePanel !== runtime.slide;
    }
    for (const dot of root.querySelectorAll("[data-action^='slide:']")) {
      const active = dot.dataset.action === `slide:${runtime.slide}`;
      dot.hidden = !(config.island?.components || []).includes(dot.dataset.action.slice(6));
      dot.classList.toggle("is-active", active);
      dot.setAttribute("aria-current", active ? "true" : "false");
    }
    const banner = root.querySelector(".banner");
    banner.hidden = !runtime.banner;
    if (runtime.banner) {
      text("banner-title", "N.E.K.O 提醒");
      text("banner-message", runtime.banner.message);
    }
    root.querySelector(".island-expanded").hidden = !runtime.expanded && runtime.mode !== "card";
    root.querySelector(".island-content").hidden = runtime.expanded && runtime.mode === "card";
    if (config.island?.enabled === false) root.hidden = true;
  }

  for (const control of root.querySelectorAll("[data-action]")) {
    control.addEventListener("click", async () => {
      const action = control.dataset.action;
      try {
        if (action === "media-toggle") {
          await R.mediaControl(R.currentMedia(R.snapshot)?.status === "playing" ? "pause" : "play");
        } else if (action === "media-prev") await R.mediaControl("previous");
        else if (action === "media-next") await R.mediaControl("next");
        else if (action.startsWith("slide:")) await R.action("set-slide", action.slice(6));
        else await R.action(action);
      } catch (error) {
        console.error("island action failed", error);
      }
    });
  }

  let hoverExpanded = false;
  root.addEventListener("mouseenter", async () => {
    if (!R.snapshot?.state?.config?.island?.hoverExpand || R.snapshot.state.runtime.expanded) return;
    hoverExpanded = true;
    try { await R.action("expand"); } catch (_) {}
  });
  root.addEventListener("mouseleave", async () => {
    if (!hoverExpanded) return;
    hoverExpanded = false;
    try { await R.action("collapse"); } catch (_) {}
  });

  async function loadNotifications() {
    try {
      const response = await R.invoke("get_recent_notifications");
      if (Array.isArray(response?.items)) {
        recentNotifications = response.items;
        if (R.snapshot) render(R.snapshot);
      }
    } catch (error) {
      console.warn("notification history unavailable", error);
    }
  }

  if (window.__TAURI__?.event?.listen) {
    window.__TAURI__.event.listen("notifications-observed", (event) => {
      if (!Array.isArray(event.payload?.items)) return;
      recentNotifications = [...event.payload.items, ...recentNotifications].slice(0, 20);
      if (R.snapshot) render(R.snapshot);
    });
  }

  document.addEventListener("overlay-clock", () => {
    if (R.snapshot) render(R.snapshot);
  });
  R.start(render).then(loadNotifications);
})();
