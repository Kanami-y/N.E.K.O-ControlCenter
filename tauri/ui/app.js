(() => {
  "use strict";

  const $ = (selector, root = document) => root.querySelector(selector);
  const $$ = (selector, root = document) => Array.from(root.querySelectorAll(selector));
  const invoke = (command, args = {}) => window.__TAURI__.core.invoke(command, args);
  const state = {
    view: "overview",
    settingsSection: "general",
    settings: null,
    capabilities: null,
    services: null,
    widgets: [],
    quotas: [],
    media: null,
    todos: [],
    history: [],
    focus: { current: null, completed_focus_sessions: 0, completed_break_sessions: 0, focus_seconds_by_day: {} },
    dataDirectory: "",
    diagnostics: [],
    version: "5.4.0",
    todoFilter: "today",
    focusMode: "focus",
    focusMinutes: 25,
    lyricFiles: [],
    lyricFolder: null,
    activeLyric: null,
    activeLyricPath: null,
    lyricOffset: 0,
    ticking: false,
    completionHandled: false,
    unlisten: null,
  };

  const ICONS = {
    home: '<path d="m3 10 9-7 9 7v10a1 1 0 0 1-1 1h-5v-7H9v7H4a1 1 0 0 1-1-1z"/>',
    "check-square": '<path d="M9 11l3 3L22 4"/><path d="M21 12v7a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h11"/>',
    timer: '<circle cx="12" cy="13" r="8"/><path d="M12 9v4l2 2M9 2h6M12 2v3m6 1 2-2"/>',
    history: '<path d="M3 12a9 9 0 1 0 3-6.7L3 8"/><path d="M3 3v5h5M12 7v5l3 2"/>',
    music: '<path d="M9 18V5l12-2v13"/><circle cx="6" cy="18" r="3"/><circle cx="18" cy="16" r="3"/>',
    puzzle: '<path d="M19 13h-2a3 3 0 1 0-3 3v2a2 2 0 0 1-2 2H8a2 2 0 0 1-2-2v-3a3 3 0 1 0-3-3H1m18-6V3m0 0h-4m4 0v4"/>',
    settings: '<circle cx="12" cy="12" r="3"/><path d="M19.4 15a1.7 1.7 0 0 0 .3 1.9l.1.1-2.8 2.8-.1-.1a1.7 1.7 0 0 0-1.9-.3 1.7 1.7 0 0 0-1 1.6v.2h-4V21a1.7 1.7 0 0 0-1-1.6 1.7 1.7 0 0 0-1.9.3l-.1.1L4.2 17l.1-.1a1.7 1.7 0 0 0 .3-1.9A1.7 1.7 0 0 0 3 14H2.8v-4H3a1.7 1.7 0 0 0 1.6-1 1.7 1.7 0 0 0-.3-1.9L4.2 7 7 4.2l.1.1A1.7 1.7 0 0 0 9 4.6a1.7 1.7 0 0 0 1-1.6v-.2h4V3a1.7 1.7 0 0 0 1 1.6 1.7 1.7 0 0 0 1.9-.3l.1-.1L19.8 7l-.1.1a1.7 1.7 0 0 0-.3 1.9 1.7 1.7 0 0 0 1.6 1h.2v4H21a1.7 1.7 0 0 0-1.6 1z"/>',
    moon: '<path d="M21 12.8A9 9 0 1 1 11.2 3 7 7 0 0 0 21 12.8z"/>',
    sun: '<circle cx="12" cy="12" r="4"/><path d="M12 2v2m0 16v2M4.9 4.9l1.4 1.4m11.4 11.4 1.4 1.4M2 12h2m16 0h2M4.9 19.1l1.4-1.4M17.7 6.3l1.4-1.4"/>',
    refresh: '<path d="M20 7v5h-5M4 17v-5h5"/><path d="M6.1 9a7 7 0 0 1 11.6-2L20 9M4 15l2.3 2A7 7 0 0 0 18 15"/>',
    play: '<path d="m8 5 11 7-11 7z"/>',
    pause: '<path d="M8 5v14M16 5v14"/>',
    stop: '<rect x="6" y="6" width="12" height="12" rx="2"/>',
    plus: '<path d="M12 5v14M5 12h14"/>',
    check: '<path d="m5 12 4 4L19 6"/>',
    shield: '<path d="M12 22s8-4 8-10V5l-8-3-8 3v7c0 6 8 10 8 10z"/><path d="m9 12 2 2 4-4"/>',
    info: '<circle cx="12" cy="12" r="9"/><path d="M12 11v5M12 8h.01"/>',
    alert: '<path d="m10.3 3.9-8 14A2 2 0 0 0 4 21h16a2 2 0 0 0 1.7-3.1l-8-14a2 2 0 0 0-3.4 0z"/><path d="M12 9v4m0 4h.01"/>',
    "bell-off": '<path d="M13.7 21a2 2 0 0 1-3.4 0M18.6 8A6 6 0 0 0 6 6c0 7-3 7-3 9h14M2 2l20 20"/>',
    download: '<path d="M12 3v12m-5-5 5 5 5-5M5 21h14"/>',
    upload: '<path d="M12 15V3m-5 5 5-5 5 5M5 21h14"/>',
    folder: '<path d="M3 7a2 2 0 0 1 2-2h5l2 2h7a2 2 0 0 1 2 2v9a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"/>',
    file: '<path d="M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8z"/><path d="M14 2v6h6M8 13h8M8 17h5"/>',
    trash: '<path d="M3 6h18M8 6V4h8v2M19 6l-1 15H6L5 6M10 11v6m4-6v6"/>',
    edit: '<path d="M12 20h9M16.5 3.5a2.1 2.1 0 0 1 3 3L8 18l-4 1 1-4z"/>',
    close: '<path d="M18 6 6 18M6 6l12 12"/>',
    layers: '<path d="m12 2 9 5-9 5-9-5zM3 12l9 5 9-5M3 17l9 5 9-5"/>',
    bell: '<path d="M18 8a6 6 0 0 0-12 0c0 7-3 7-3 9h18c0-2-3-2-3-9M10 21h4"/>',
    book: '<path d="M4 19.5A2.5 2.5 0 0 1 6.5 17H20V3H6.5A2.5 2.5 0 0 0 4 5.5z"/><path d="M4 5.5v14"/>',
    zap: '<path d="M13 2 3 14h8l-1 8 10-12h-8z"/>',
    refreshcw: '<path d="M23 4v6h-6M1 20v-6h6"/><path d="M3.5 9a9 9 0 0 1 14.9-3L23 10M1 14l4.6 4A9 9 0 0 0 20.5 15"/>',
  };

  const MODULES = {
    core: { label: "核心设置", detail: "设置、数据目录与本地 IPC", icon: "shield" },
    appearance: { label: "外观", detail: "Original 主题、强调色与动态效果", icon: "layers" },
    lyrics: { label: "本地歌词", detail: "LRC / TXT 解析与预览", icon: "music" },
    music: { label: "播放器偏好", detail: "仅保存偏好；Unix 媒体会话不可用", icon: "play" },
    focus: { label: "专注计时", detail: "单计时器、暂停与跨日统计", icon: "timer" },
    todos: { label: "待办", detail: "本地待办、到期时间与优先级", icon: "check-square" },
    notifications: { label: "通知与历史", detail: "本地历史可用；系统监听不可用", icon: "bell" },
    history: { label: "历史", detail: "本机活动记录与保留策略", icon: "history" },
    updates: { label: "更新", detail: "官方 stable 检查与 SHA-256 下载", icon: "download" },
    automation: { label: "自动化", detail: "Unix 版本未移植", icon: "zap" },
    plugins: { label: "插件", detail: "内置模块；原生 DLL 不可用", icon: "puzzle" },
  };

  const STATUS_LABELS = { supported: "可用", degraded: "受限", unavailable: "不可用" };
  const HISTORY_ICONS = {
    "app-started": "zap", "todo-completed": "check-square", "todo-created": "plus",
    "focus-completed": "timer", "focus-started": "play", "focus-stopped": "stop",
    "settings-changed": "settings", "module-changed": "layers",
  };
  const VIEW_TITLES = { overview: "概览", todos: "待办", focus: "专注计时", history: "历史", lyrics: "本地歌词", services: "服务与媒体", plugins: "插件", settings: "设置", capabilities: "跨平台能力" };

  function icon(name, className = "") {
    return `<svg class="${className}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${ICONS[name] || ICONS.info}</svg>`;
  }

  function escapeHtml(value) {
    return String(value ?? "").replace(/[&<>"']/g, (character) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[character]));
  }

  function hydrateIcons(root = document) {
    $$("[data-icon]", root).forEach((element) => { element.innerHTML = icon(element.dataset.icon); });
  }

  function toast(message, type = "success") {
    const element = document.createElement("div");
    element.className = `toast ${type}`;
    element.innerHTML = `${icon(type === "error" ? "alert" : type === "info" ? "info" : "check")}<span>${escapeHtml(message)}</span>`;
    $("#toast-region").append(element);
    setTimeout(() => element.remove(), type === "error" ? 6500 : 3800);
  }

  function errorMessage(error) {
    if (typeof error === "string") return error;
    if (error && typeof error.message === "string") return error.message;
    return "操作失败，请重试";
  }

  async function safely(promise, successMessage) {
    try {
      const result = await promise;
      if (successMessage) toast(successMessage);
      return result;
    } catch (error) {
      toast(errorMessage(error), "error");
      throw error;
    }
  }

  function localDateKey(date = new Date()) {
    const year = date.getFullYear();
    const month = String(date.getMonth() + 1).padStart(2, "0");
    const day = String(date.getDate()).padStart(2, "0");
    return `${year}-${month}-${day}`;
  }

  function formatTime(seconds) {
    const safe = Math.max(0, Math.ceil(Number(seconds) || 0));
    return `${String(Math.floor(safe / 60)).padStart(2, "0")}:${String(safe % 60).padStart(2, "0")}`;
  }

  function formatMinutes(seconds) {
    const minutes = Math.floor((Number(seconds) || 0) / 60);
    return minutes > 0 ? `${minutes} 分钟` : `${Math.floor(Number(seconds) || 0)} 秒`;
  }

  function formatDate(timestamp, withTime = false) {
    const date = new Date(Number(timestamp) * 1000);
    if (Number.isNaN(date.getTime())) return "";
    return new Intl.DateTimeFormat("zh-CN", withTime
      ? { month: "short", day: "numeric", hour: "2-digit", minute: "2-digit", hour12: false }
      : { month: "short", day: "numeric" }).format(date);
  }

  function formatRelative(timestamp) {
    const seconds = Math.floor(Date.now() / 1000) - Number(timestamp);
    if (seconds < 60) return "刚刚";
    if (seconds < 3600) return `${Math.floor(seconds / 60)} 分钟前`;
    if (seconds < 86400) return `${Math.floor(seconds / 3600)} 小时前`;
    return formatDate(timestamp);
  }

  function getPath(object, path) {
    return path.split(".").reduce((value, key) => value?.[key], object);
  }

  function platformName(platform) {
    return { linux: "Linux", macos: "macOS", windows: "Windows" }[platform] || platform || "未知平台";
  }

  function setPath(object, path, value) {
    const keys = path.split(".");
    let target = object;
    for (const key of keys.slice(0, -1)) target = target[key];
    target[keys[keys.length - 1]] = value;
  }

  function focusDuration(mode = state.focusMode) {
    if (!state.settings) return 25;
    if (mode === "short-break") return state.settings.focus.short_break_minutes;
    if (mode === "long-break") return state.settings.focus.long_break_minutes;
    return state.settings.focus.focus_minutes;
  }

  function currentFocus() {
    return state.focus.current || null;
  }

  function liveFocus(session = currentFocus()) {
    if (!session) return null;
    const now = Math.floor(Date.now() / 1000);
    const live = session.status === "running" ? Math.max(0, now - session.last_accounted_at) : 0;
    const elapsed = Math.min(session.planned_seconds, Number(session.credited_seconds || 0) + live);
    return {
      ...session,
      remaining: Math.max(0, session.planned_seconds - elapsed),
      progress: session.planned_seconds ? Math.floor((elapsed * 100) / session.planned_seconds) : 100,
    };
  }

  function todaySeconds() {
    return Number(state.focus.focus_seconds_by_day?.[localDateKey()] || 0);
  }

  function applyAppearance() {
    const settings = state.settings;
    const systemDark = window.matchMedia?.("(prefers-color-scheme: dark)").matches ?? true;
    const theme = settings?.appearance?.theme || "system";
    document.body.dataset.theme = theme === "system" ? (systemDark ? "dark" : "light") : theme;
    document.body.dataset.contrast = settings?.appearance?.high_contrast ? "high" : "normal";
    document.body.dataset.motion = settings?.appearance?.reduced_motion ? "reduced" : "normal";
    const accent = settings?.appearance?.accent_color || "#8b7cff";
    document.documentElement.style.setProperty("--accent", accent);
    const value = accent.replace("#", "");
    const rgb = value.length === 3 ? value.split("").map((character) => character + character).join("") : value;
    if (/^[0-9a-f]{6}$/i.test(rgb)) {
      document.documentElement.style.setProperty("--accent-rgb", `${parseInt(rgb.slice(0, 2), 16)}, ${parseInt(rgb.slice(2, 4), 16)}, ${parseInt(rgb.slice(4, 6), 16)}`);
    }
    $("#quick-theme").innerHTML = icon(document.body.dataset.theme === "dark" ? "moon" : "sun");
  }

  async function refresh(silent = true) {
    const snapshot = await invoke("get_state");
    state.settings = snapshot.settings;
    state.capabilities = snapshot.capabilities;
    state.todos = snapshot.todos || [];
    state.history = snapshot.history || [];
    state.focus = snapshot.focus || state.focus;
    state.dataDirectory = snapshot.dataDirectory || "";
    state.diagnostics = snapshot.diagnostics || [];
    state.version = snapshot.version || state.version;
    if (!state.completionHandled && currentFocus()?.status === "completed") {
      state.completionHandled = true;
      toast("计时完成，已写入本地历史", "info");
    }
    if (currentFocus()?.status !== "completed") state.completionHandled = false;
    if (!silent) toast("已刷新");
    renderAll();
  }

  async function loadServiceCatalogs() {
    const [services, widgets, quotas, media] = await Promise.all([
      invoke("get_service_capabilities"),
      invoke("get_widget_catalog"),
      invoke("get_quota_catalog"),
      invoke("get_media_capabilities"),
    ]);
    state.services = services;
    state.widgets = widgets;
    state.quotas = quotas;
    state.media = media;
    renderServices();
  }

  function renderAll() {
    applyAppearance();
    renderNavigation();
    renderOverview();
    renderTodos();
    renderFocus();
    renderHistory();
    renderLyrics();
    renderServices();
    renderPlugins();
    renderSettings();
    renderCapabilities();
  }

  function renderNavigation() {
    $("#version-label").textContent = state.version;
    $("#platform-label").textContent = platformName(state.capabilities?.platform);
    $("#platform-symbol").textContent = state.capabilities?.platform === "macos" ? "⌘" : state.capabilities?.platform === "linux" ? "◇" : "⊞";
    const remaining = state.todos.filter((todo) => !todo.completed).length;
    $("#nav-todo-count").textContent = remaining;
    const session = liveFocus();
    $("#global-focus-text").textContent = session ? `${formatTime(session.remaining)} · ${modeLabel(session.mode)}` : "开始专注";
    const moduleMap = state.settings?.modules || {};
    const navModules = { todos: "todos", focus: "focus", history: "history", lyrics: "lyrics", plugins: "plugins" };
    $$(".nav-item").forEach((button) => {
      const module = navModules[button.dataset.view];
      button.classList.toggle("hidden", Boolean(module && moduleMap[module] === false));
    });
  }

  function renderOverview() {
    const hour = new Date().getHours();
    const greeting = hour < 6 ? "夜深了" : hour < 11 ? "早上好" : hour < 14 ? "中午好" : hour < 18 ? "下午好" : "晚上好";
    $("#overview-heading").innerHTML = `${greeting}，欢迎回来 <span class="wave">✦</span>`;
    const session = liveFocus();
    const duration = session?.planned_seconds || focusDuration() * 60;
    const remaining = session?.remaining ?? duration;
    $("#overview-time").textContent = formatTime(remaining);
    $("#overview-ring").style.setProperty("--progress", `${session?.progress ?? 0}deg`);
    $("#overview-focus-state").textContent = session ? focusStatus(session.status) : "准备就绪";
    $("#overview-focus-title").textContent = session ? modeLabel(session.mode) : "留一段时间给自己";
    const completed = state.todos.filter((todo) => todo.completed && new Date(Number(todo.completed_at) * 1000).toDateString() === new Date().toDateString()).length;
    $("#overview-completed").textContent = state.focus.completed_focus_sessions || 0;
    $("#overview-todo-done").textContent = completed;
    const goal = state.settings?.focus?.daily_goal_minutes || 0;
    $("#overview-goal").textContent = `${Math.floor(todaySeconds() / 60)} / ${goal} 分钟`;
    $("#overview-platform").textContent = platformName(state.capabilities?.platform);
    if (state.diagnostics?.length) {
      $("#startup-notice").classList.remove("hidden");
      $("#startup-notice").innerHTML = `${icon("info")}<div><strong>启动诊断</strong><span>${escapeHtml(state.diagnostics.join("；"))}</span></div>`;
    } else {
      $("#startup-notice").classList.add("hidden");
    }
    const featured = ["settings", "local_ipc", "todos", "focus", "lyrics_local", "notification_listen"];
    $("#overview-capabilities").innerHTML = featured.map((id) => {
      const capability = state.capabilities?.items?.find((item) => item.id === id);
      if (!capability) return "";
      return `<div class="capability-mini ${capability.status}">${icon(capability.status === "supported" ? "check" : capability.status === "degraded" ? "alert" : "close")}<span>${escapeHtml(capability.label)}</span></div>`;
    }).join("");
    const pending = state.todos.filter((todo) => !todo.completed).sort((a, b) => (a.due_at || Infinity) - (b.due_at || Infinity)).slice(0, 4);
    $("#overview-todos").innerHTML = pending.length ? pending.map((todo) => `
      <div class="compact-item"><div class="compact-icon">${icon("check-square")}</div><div class="compact-copy"><strong>${escapeHtml(todo.title)}</strong><span>${escapeHtml(dueLabel(todo))}</span></div><span class="compact-time">${escapeHtml(todo.due_at ? formatDate(todo.due_at / 1000, true) : "无到期")}</span></div>`).join("")
      : `<div class="empty-state">${icon("check-square")}<p>待办已清空，给自己一点留白。</p></div>`;
    $("#overview-history").innerHTML = state.history.slice(0, 4).map(historyItem).join("") || `<div class="empty-state">${icon("history")}<p>还没有活动记录。</p></div>`;
  }

  function filteredTodos() {
    const now = Date.now();
    const today = localDateKey();
    const windowMs = (state.settings?.todos?.due_soon_minutes ?? 60) * 60_000;
    return state.todos.filter((todo) => {
      if (state.todoFilter === "completed") return todo.completed;
      if (state.todoFilter === "today") return !todo.completed && (!todo.due_at || localDateKey(new Date(todo.due_at)) === today);
      if (state.todoFilter === "upcoming") return !todo.completed && Boolean(todo.due_at) && Number(todo.due_at) >= now && Number(todo.due_at) <= now + windowMs;
      return state.settings?.todos?.show_completed || !todo.completed;
    }).sort((a, b) => {
      if (a.completed !== b.completed) return Number(a.completed) - Number(b.completed);
      return (a.due_at || Infinity) - (b.due_at || Infinity);
    });
  }

  function renderTodos() {
    const list = filteredTodos();
    $("#todo-summary").textContent = `${list.length} 项 · ${state.todos.filter((todo) => todo.completed).length} 项已完成`;
    $("#todo-list").innerHTML = list.length ? list.map((todo) => `
      <article class="todo-item ${todo.completed ? "completed" : ""}" data-id="${escapeHtml(todo.id)}">
        <button class="todo-check" data-action="toggle" aria-label="${todo.completed ? "标记未完成" : "标记完成"}">${icon("check")}</button>
        <div class="todo-main"><div class="todo-title">${escapeHtml(todo.title)}</div>${todo.notes ? `<p class="todo-notes">${escapeHtml(todo.notes)}</p>` : ""}
          <div class="todo-meta"><span class="priority ${escapeHtml(todo.priority)}">${{ low: "低", normal: "普通", high: "高" }[todo.priority] || "普通"}</span><span class="due ${todo.due_at && Number(todo.due_at) < Date.now() && !todo.completed ? "overdue" : ""}">${escapeHtml(dueLabel(todo))}</span>${todo.completed ? `<span>完成于 ${formatDate(todo.completed_at / 1000, true)}</span>` : ""}</div>
        </div>
        <div class="todo-actions"><button class="small-icon-button" data-action="edit" aria-label="编辑待办" title="编辑标题">${icon("edit")}</button><button class="small-icon-button danger" data-action="delete" aria-label="删除待办" title="删除">${icon("trash")}</button></div>
      </article>`).join("")
      : `<div class="empty-state">${icon("check-square")}<p>这个筛选下没有待办。</p></div>`;
    $("#todo-priority").value = state.settings?.todos?.default_priority || "normal";
  }

  function dueLabel(todo) {
    if (!todo.due_at) return "无到期时间";
    const due = new Date(Number(todo.due_at));
    const today = localDateKey() === localDateKey(due) ? "今天 " : "";
    return `${today}${new Intl.DateTimeFormat("zh-CN", { month: "numeric", day: "numeric", hour: "2-digit", minute: "2-digit", hour12: false }).format(due)} 到期`;
  }

  function renderFocus() {
    const session = liveFocus();
    const mode = session?.mode || state.focusMode;
    const duration = session?.planned_seconds || focusDuration(mode) * 60;
    const remaining = session?.remaining ?? duration;
    const progress = session?.progress ?? 0;
    $("#timer-display").textContent = formatTime(remaining);
    $("#timer-mode-label").textContent = `${modeLabel(mode)}时间`;
    $("#timer-status").textContent = session ? focusStatus(session.status) : "准备就绪";
    $("#timer-ring").style.setProperty("--progress", `${progress * 3.6}deg`);
    $("#timer-primary").classList.toggle("wide", !session || session.status !== "running");
    $("#timer-primary").innerHTML = session?.status === "running" ? `${icon("pause")}<span>暂停</span>` : `${icon("play")}<span>${session?.status === "paused" ? "继续" : session?.status === "completed" ? "再来一轮" : "开始"}</span>`;
    $("#timer-reset").disabled = !session;
    $$("#focus-modes button").forEach((button) => {
      button.classList.toggle("active", button.dataset.mode === state.focusMode);
      button.disabled = Boolean(session && session.status !== "completed");
    });
    const seconds = todaySeconds();
    const goal = (state.settings?.focus?.daily_goal_minutes || 0) * 60;
    $("#today-focus-time").textContent = formatMinutes(seconds);
    $("#daily-goal-copy").textContent = goal ? `每日目标 ${state.settings.focus.daily_goal_minutes} 分钟` : "尚未设置每日目标";
    $("#daily-progress").style.width = `${goal ? Math.min(100, (seconds * 100) / goal) : 0}%`;
    $("#focus-rounds").textContent = state.focus.completed_focus_sessions || 0;
    $("#break-rounds").textContent = state.focus.completed_break_sessions || 0;
  }

  function modeLabel(mode) {
    return { focus: "专注", "short-break": "短休息", "long-break": "长休息" }[mode] || "专注";
  }

  function focusStatus(status) {
    return { running: "进行中", paused: "已暂停", completed: "已完成" }[status] || "准备就绪";
  }

  function historyItem(entry) {
    return `<div class="compact-item"><div class="compact-icon">${icon(HISTORY_ICONS[entry.kind] || "history")}</div><div class="compact-copy"><strong>${escapeHtml(entry.title)}</strong><span>${escapeHtml(entry.detail || "本地活动")}</span></div><span class="compact-time">${formatRelative(entry.at)}</span></div>`;
  }

  function renderHistory() {
    $("#history-list").innerHTML = state.history.length ? state.history.map((entry) => `
      <article class="history-item"><div class="history-dot">${icon(HISTORY_ICONS[entry.kind] || "history")}</div><div class="history-main"><strong>${escapeHtml(entry.title)}</strong><p>${escapeHtml(entry.detail || "本地活动")}</p></div><time class="history-time">${formatDate(entry.at, true)}</time></article>`).join("")
      : `<div class="empty-state">${icon("history")}<p>暂无历史记录。完成一次计时或新建待办后，这里会出现本地动态。</p></div>`;
  }

  function renderLyrics() {
    const folders = state.settings?.lyrics?.local_folders || [];
    $("#folder-list").innerHTML = folders.length ? folders.map((folder) => `
      <div class="folder-item" data-folder="${escapeHtml(folder)}">${icon("folder")}<span title="${escapeHtml(folder)}">${escapeHtml(folder)}</span><button class="small-icon-button" data-folder-action="scan" aria-label="扫描目录">${icon("refresh")}</button><button class="small-icon-button danger" data-folder-action="remove" aria-label="移除目录">${icon("close")}</button></div>`).join("")
      : `<div class="empty-state">${icon("folder")}<p>添加一个歌词目录开始。</p></div>`;
    $("#lyric-files").innerHTML = state.lyricFiles.length ? state.lyricFiles.map((file) => `
      <button class="file-item ${state.activeLyricPath === file.path ? "active" : ""}" data-lyric="${escapeHtml(file.path)}">${icon("file")}<span>${escapeHtml(file.name)}</span><small>${formatBytes(file.bytes)}</small></button>`).join("")
      : `<div class="empty-state">${icon("music")}<p>${state.lyricFolder ? "目录中没有 .lrc 或 .txt 文件。" : "添加目录后点击“扫描目录”。"}</p></div>`;
    $("#lyric-file-count").textContent = state.lyricFolder ? `${state.lyricFiles.length} 个文件 · ${state.lyricFolder}` : "尚未扫描";
  }

  function formatBytes(bytes) {
    const value = Number(bytes) || 0;
    return value < 1024 ? `${value} B` : `${(value / 1024).toFixed(1)} KiB`;
  }

  function renderLyricPreview(document, path) {
    state.activeLyric = document;
    state.activeLyricPath = path || null;
    state.lyricOffset = state.settings?.lyrics?.sync_offset_ms || 0;
    $("#lyric-offset-preview").value = state.lyricOffset;
    if (!document?.lines?.length) {
      $("#lyric-preview").innerHTML = `<div class="empty-state">${icon("music")}<p>文件没有可显示的歌词行。</p></div>`;
      $("#lyric-preview-title").textContent = "预览";
      $("#lyric-preview-meta").textContent = "空歌词文件";
      return;
    }
    $("#lyric-preview-title").textContent = document.name || "歌词预览";
    $("#lyric-preview-meta").textContent = `${document.lines.length} 行 · ${document.timed ? "已识别 LRC 时间轴" : "纯文本（无时间轴）"}`;
    renderLyricLines();
  }

  function renderLyricLines() {
    if (!state.activeLyric?.lines?.length) return;
    $("#lyric-offset-output").textContent = `${state.lyricOffset > 0 ? "+" : ""}${state.lyricOffset} ms`;
    const lines = state.activeLyric.lines;
    $("#lyric-preview").innerHTML = lines.map((line) => {
      const timestamp = line.at_ms === null || line.at_ms === undefined ? null : Number(line.at_ms);
      const label = timestamp === null ? "TXT" : `${String(Math.floor(timestamp / 60000)).padStart(2, "0")}:${String(Math.floor((timestamp % 60000) / 1000)).padStart(2, "0")}.${String(Math.floor(timestamp % 1000)).padStart(3, "0")}`;
      return `<div class="lyric-line ${timestamp === null ? "unsynced" : ""}">${timestamp === null ? "" : `<time>${label}</time>`}<span>${escapeHtml(line.text)}</span></div>`;
    }).join("");
  }

  function renderPlugins() {
    const capabilities = state.capabilities?.items || [];
    const unavailable = ["music", "automation", "plugins"];
    $("#plugin-grid").innerHTML = Object.entries(MODULES).filter(([id]) => !["core", "appearance", "notifications", "updates", "history"].includes(id)).map(([id, module]) => {
      const enabled = state.settings?.modules?.[id] !== false;
      const status = unavailable.includes(id) ? "unavailable" : enabled ? "supported" : "degraded";
      const capability = capabilities.find((item) => id === "plugins" ? item.id === "plugins_native" : item.id === id);
      return `<article class="plugin-card glass"><div class="plugin-top"><div class="plugin-icon">${icon(module.icon)}</div><span class="status-badge ${status}">${status === "unavailable" ? "平台不可用" : enabled ? STATUS_LABELS[status] : "已停用"}</span></div><h2>${escapeHtml(module.label)}</h2><p>${escapeHtml(id === "plugins" ? "内置模块可管理；Windows 原生 DLL 加载器未移植。" : module.detail)}</p><div class="plugin-footer"><span>${escapeHtml(capability?.detail || module.detail)}</span><button class="text-button" data-plugin-go="${id === "plugins" ? "settings" : id === "music" ? "settings" : id}">${id === "music" || id === "plugins" ? "查看说明" : "打开"}</button></div></article>`;
    }).join("");
  }

  function renderSettings() {
    if (!state.settings) return;
    $$("[data-setting]").forEach((input) => {
      const value = getPath(state.settings, input.dataset.setting);
      if (input.type === "checkbox") input.checked = Boolean(value);
      else input.value = value ?? "";
      if (input.dataset.setting === "appearance.accent_color") {
        const label = $(`[data-setting-label="${input.dataset.setting}"]`);
        if (label) label.textContent = value;
      }
    });
    $("#module-settings").innerHTML = Object.entries(MODULES).map(([id, module]) => {
      const enabled = state.settings.modules?.[id] !== false;
      return `<div class="module-row">${icon(module.icon)}<div><strong>${escapeHtml(module.label)}</strong><span>${escapeHtml(module.detail)}</span></div>${id === "core" ? '<span class="status-badge supported">始终开启</span>' : `<label class="switch"><input type="checkbox" data-module="${id}" ${enabled ? "checked" : ""}><span></span></label>`}</div>`;
    }).join("");
  }

  function renderCapabilities() {
    if (!state.capabilities) return;
    $("#capability-table").innerHTML = `<div class="capability-row header"><strong>能力</strong><strong>状态</strong><strong>说明</strong></div>${state.capabilities.items.map((item) => `
      <div class="capability-row"><strong>${escapeHtml(item.label)}</strong><span class="status-badge ${item.status}">${STATUS_LABELS[item.status] || item.status}</span><p>${escapeHtml(item.detail)}</p></div>`).join("")}`;
  }

  function renderServices() {
    const capabilityLabels = { implemented: "已实现", requiresIntegration: "待接入", unsupportedPlatform: "平台不支持", notApplicable: "不适用" };
    const capabilityTones = { implemented: "supported", requiresIntegration: "degraded", unsupportedPlatform: "unavailable", notApplicable: "degraded" };
    $("#service-capability-grid").innerHTML = (state.services?.items || []).map((item) => `
      <article class="plugin-card glass"><div class="plugin-top"><div class="plugin-icon">${icon(item.state === "implemented" ? "check" : item.state === "unsupportedPlatform" ? "close" : "alert")}</div><span class="status-badge ${capabilityTones[item.state] || "degraded"}">${capabilityLabels[item.state] || item.state}</span></div><h2>${escapeHtml(item.name)}</h2><p>${escapeHtml(item.detail)}</p></article>`).join("")
      || `<div class="empty-state">${icon("layers")}<p>正在读取服务能力目录。</p></div>`;
    $("#widget-catalog").innerHTML = state.widgets.map((widget) => `<div class="compact-item"><div class="compact-icon">${icon("layers")}</div><div class="compact-copy"><strong>${escapeHtml(widget.name)}</strong><span>${escapeHtml(widget.description)}</span></div><span class="compact-time">${escapeHtml(widget.defaultSize)}</span></div>`).join("")
      || `<div class="empty-state">${icon("layers")}<p>暂无小组件目录。</p></div>`;
    $("#quota-catalog").innerHTML = state.quotas.map((provider) => `<div class="compact-item"><div class="compact-icon">${icon("zap")}</div><div class="compact-copy"><strong>${escapeHtml(provider.name)}</strong><span>${escapeHtml(provider.id)} · ${escapeHtml(provider.kind)}</span></div></div>`).join("")
      || `<div class="empty-state">${icon("zap")}<p>暂无额度来源目录。</p></div>`;
    const media = state.media;
    const mediaItems = media ? [["列表", media.list], ["当前播放", media.current], ["播放", media.play], ["暂停", media.pause], ["下一首", media.next], ["上一首", media.previous], ["进度", media.seek], ["变更通知", media.changeNotifications]] : [];
    $("#media-capabilities").innerHTML = mediaItems.map(([label, supported]) => `<div class="capability-mini ${supported ? "supported" : "unavailable"}">${icon(supported ? "check" : "close")}<span>${label}</span></div>`).join("")
      || `<div class="empty-state">${icon("music")}<p>正在检测媒体适配器。</p></div>`;
    const mediaBadge = $("#media-capability-badge");
    if (mediaBadge) {
      const available = Boolean(media?.current);
      mediaBadge.className = `status-badge ${available ? "supported" : "unavailable"}`;
      mediaBadge.textContent = available ? "适配器可用" : "无可用播放器";
    }
  }

  function go(view, section) {
    if (view === "capabilities") {
      view = "settings";
      section = "capabilities";
    }
    const module = { todos: "todos", focus: "focus", history: "history", lyrics: "lyrics", plugins: "plugins" }[view];
    if (module && state.settings?.modules?.[module] === false) {
      toast(`${MODULES[module]?.label || "该模块"}已停用，请先在模块管理中开启`, "info");
      view = "settings";
      section = "modules";
    }
    state.view = view;
    $$(".view").forEach((element) => element.classList.toggle("active", element.id === `view-${view}`));
    $$(".nav-item").forEach((button) => button.classList.toggle("active", button.dataset.view === view));
    $("#view-title").textContent = VIEW_TITLES[view] || view;
    if (view === "settings" && section) selectSettingsSection(section);
    if (view === "lyrics" && !state.lyricFiles.length && state.settings?.lyrics?.local_folders?.length) {
      scanLyrics(state.settings.lyrics.local_folders[0]).catch(() => {});
    }
    if (view === "services" && !state.services) loadServiceCatalogs().catch((error) => toast(errorMessage(error), "error"));
    window.scrollTo({ top: 0, behavior: state.settings?.appearance?.reduced_motion ? "auto" : "smooth" });
  }

  function selectSettingsSection(section) {
    state.settingsSection = section;
    $$(".settings-nav button").forEach((button) => button.classList.toggle("active", button.dataset.section === section));
    $$(".settings-section").forEach((element) => element.classList.toggle("active", element.dataset.settingsSection === section));
  }

  async function updateSetting(path, value) {
    const patch = {};
    setPath(patch, path, value);
    $("#save-status").className = "save-status saving";
    $("#save-status").innerHTML = '<span class="pulse-dot"></span>保存中…';
    try {
      const settings = await invoke("update_settings", { patch });
      state.settings = settings;
      $("#save-status").className = "save-status";
      $("#save-status").innerHTML = '<span class="pulse-dot"></span>已保存';
      renderAll();
      return settings;
    } catch (error) {
      $("#save-status").className = "save-status error";
      $("#save-status").innerHTML = '<span class="pulse-dot"></span>保存失败';
      toast(errorMessage(error), "error");
      renderSettings();
      throw error;
    }
  }

  function askText({ title, description = "", value = "", confirmText = "确认" }) {
    return new Promise((resolve) => {
      const dialog = $("#path-dialog");
      const input = $("#path-dialog-input");
      $("#path-dialog-title").textContent = title;
      $("#path-dialog-description").textContent = description;
      $("#path-dialog-confirm").textContent = confirmText;
      input.value = value;
      const close = () => {
        dialog.removeEventListener("close", close);
        resolve(dialog.returnValue === "confirm" ? input.value.trim() : null);
      };
      dialog.addEventListener("close", close);
      dialog.showModal();
      setTimeout(() => input.focus(), 30);
    });
  }

  function askConfirm(title, description, confirmText = "确认") {
    return new Promise((resolve) => {
      const dialog = $("#confirm-dialog");
      $("#confirm-dialog-title").textContent = title;
      $("#confirm-dialog-description").textContent = description;
      $("#confirm-dialog-action").textContent = confirmText;
      const close = () => {
        dialog.removeEventListener("close", close);
        resolve(dialog.returnValue === "confirm");
      };
      dialog.addEventListener("close", close);
      dialog.showModal();
    });
  }

  async function addTodo(event) {
    event.preventDefault();
    const title = $("#todo-title").value.trim();
    if (!title) return;
    const due = $("#todo-due").value ? new Date($("#todo-due").value).getTime() : 0;
    const input = {
      title,
      notes: $("#todo-notes").value.trim(),
      due_at: due,
      priority: $("#todo-priority").value,
    };
    try {
      await invoke("create_todo", { input });
      event.target.reset();
      await refresh();
      toast("待办已添加");
    } catch (error) { toast(errorMessage(error), "error"); }
  }

  async function todoAction(event) {
    const button = event.target.closest("[data-action]");
    if (!button) return;
    const item = button.closest("[data-id]");
    const id = item?.dataset.id;
    if (!id) return;
    const todo = state.todos.find((entry) => entry.id === id);
    if (!todo) return;
    if (button.dataset.action === "toggle") {
      try { await invoke("toggle_todo", { id }); await refresh(); } catch (error) { toast(errorMessage(error), "error"); }
    } else if (button.dataset.action === "delete") {
      if (!await askConfirm("删除待办？", `“${todo.title}”将从本机移除，此操作不可撤销。`, "删除")) return;
      try { await invoke("delete_todo", { id }); await refresh(); toast("待办已删除"); } catch (error) { toast(errorMessage(error), "error"); }
    } else if (button.dataset.action === "edit") {
      const title = await askText({ title: "编辑待办", description: "修改标题；备注与到期时间可在重新创建时调整。", value: todo.title });
      if (!title) return;
      try { await invoke("update_todo", { id, patch: { title } }); await refresh(); toast("待办已更新"); } catch (error) { toast(errorMessage(error), "error"); }
    }
  }

  async function primaryFocus() {
    const session = currentFocus();
    try {
      if (!session) {
        await invoke("focus_start", { mode: state.focusMode, minutes: focusDuration() });
      } else if (session.status === "running") {
        await invoke("focus_pause");
      } else if (session.status === "paused") {
        await invoke("focus_resume");
      } else {
        await invoke("focus_dismiss");
        await invoke("focus_start", { mode: state.focusMode, minutes: focusDuration() });
      }
      await refresh();
    } catch (error) { toast(errorMessage(error), "error"); }
  }

  async function focusTick() {
    if (state.ticking) return;
    state.ticking = true;
    try {
      const focus = await invoke("focus_tick");
      state.focus = { ...state.focus, ...focus };
      renderFocus();
      renderOverview();
      renderNavigation();
      if (currentFocus()?.status === "completed" && !state.completionHandled) {
        state.completionHandled = true;
        await refresh();
      }
    } catch (error) {
      // A transient IPC error must not spam one toast per second.
      console.warn("focus tick failed", error);
    } finally {
      state.ticking = false;
    }
  }

  async function scanLyrics(folder) {
    const target = folder || state.lyricFolder || state.settings?.lyrics?.local_folders?.[0];
    if (!target) { toast("请先添加歌词目录", "info"); return; }
    const result = await invoke("list_lyrics", { folder: target });
    state.lyricFolder = result.folder || target;
    state.lyricFiles = result.files || [];
    state.activeLyric = null;
    state.activeLyricPath = null;
    renderLyrics();
  }

  async function readLyrics(path) {
    try {
      const document = await invoke("read_lyrics", { path });
      document.name = path.split("/").pop();
      renderLyricPreview(document, path);
      renderLyrics();
    } catch (error) { toast(errorMessage(error), "error"); }
  }

  async function folderAction(event) {
    const button = event.target.closest("[data-folder-action]");
    if (!button) return;
    const row = button.closest("[data-folder]");
    const folder = row?.dataset.folder;
    if (!folder) return;
    if (button.dataset.folderAction === "scan") {
      try { await scanLyrics(folder); } catch (error) { toast(errorMessage(error), "error"); }
    } else {
      const folders = (state.settings.lyrics.local_folders || []).filter((item) => item !== folder);
      try {
        await updateSetting("lyrics.local_folders", folders);
        if (state.lyricFolder === folder) { state.lyricFiles = []; state.lyricFolder = null; state.activeLyric = null; renderLyrics(); }
      } catch (_) { /* updateSetting already reports */ }
    }
  }

  async function checkUpdates() {
    const button = $("#check-update-button");
    button.disabled = true;
    button.textContent = "检查中…";
    $("#update-status").textContent = "正在访问 GitHub 官方发布接口…";
    try {
      const result = await invoke("check_updates");
      $("#update-status").textContent = result.reason || (result.update_available ? "发现新版本" : "当前已是最新 stable 版本");
      const release = result.latest;
      $("#update-result").innerHTML = release ? `<strong>${escapeHtml(release.tag_name)} · ${escapeHtml(release.name || "官方发布")}</strong><p>${escapeHtml((release.body || "").slice(0, 240))}</p><div class="asset-list">${release.assets.filter((asset) => /\.(appimage|deb|dmg|tar\.gz|exe|msi)$/i.test(asset.name)).map((asset) => `<div class="asset-row"><span title="${escapeHtml(asset.browser_download_url)}">${escapeHtml(asset.name)} · ${formatBytes(asset.size)}</span><button class="button secondary" data-download="${escapeHtml(asset.browser_download_url)}" data-digest="${escapeHtml(asset.digest || "")}">校验并下载</button></div>`).join("")}</div><p class="fine-print">下载仅暂存到数据目录；应用不会自动执行或覆盖当前安装。</p>` : "<p>没有可用发布信息。</p>";
    } catch (error) {
      $("#update-status").textContent = "检查失败";
      $("#update-result").innerHTML = `<p>${escapeHtml(errorMessage(error))}</p>`;
      toast(errorMessage(error), "error");
    } finally {
      button.disabled = false;
      button.textContent = "立即检查";
    }
  }

  async function downloadAsset(button) {
    let expected = button.dataset.digest || null;
    if (expected && !/^sha256:[0-9a-f]{64}$/i.test(expected)) expected = null;
    if (!expected) {
      const entered = await askText({
        title: "输入可信 SHA-256",
        description: "官方发布没有提供可信摘要。请从可信渠道获取该资产的 64 位十六进制 SHA-256；未知时请取消。",
        confirmText: "校验并下载",
      });
      if (!entered) return;
      if (!/^[0-9a-f]{64}$/i.test(entered)) { toast("SHA-256 必须是 64 位十六进制字符", "error"); return; }
      expected = entered;
    }
    button.disabled = true;
    button.textContent = "下载校验中…";
    try {
      const result = await invoke("download_update", { assetUrl: button.dataset.download, expectedSha256: expected });
      toast(`下载完成并通过 SHA-256：${result.path}`);
    } catch (error) {
      toast(errorMessage(error), "error");
    } finally {
      button.disabled = false;
      button.textContent = "校验并下载";
    }
  }

  function bindEvents() {
    $$(".nav-item").forEach((button) => button.addEventListener("click", () => go(button.dataset.view)));
    $$("[data-go]").forEach((button) => button.addEventListener("click", () => go(button.dataset.go)));
    $("#quick-refresh").addEventListener("click", () => refresh(false).catch((error) => toast(errorMessage(error), "error")));
    $("#refresh-services-button").addEventListener("click", () => loadServiceCatalogs().then(() => toast("服务能力已刷新")).catch((error) => toast(errorMessage(error), "error")));
    $("#quick-theme").addEventListener("click", async () => {
      const current = document.body.dataset.theme;
      try { await updateSetting("appearance.theme", current === "dark" ? "light" : "dark"); } catch (_) {}
    });
    $("#global-focus").addEventListener("click", () => go("focus"));
    $("#platform-button").addEventListener("click", () => go("capabilities"));
    $("#version-button").addEventListener("click", () => go("capabilities"));
    $("#focus-settings-button").addEventListener("click", () => go("settings", "focus-todos"));
    $("#history-settings-button").addEventListener("click", () => go("settings", "notifications"));
    $("#add-todo-button").addEventListener("click", () => $("#todo-title").focus());
    $("#todo-form").addEventListener("submit", addTodo);
    $("#todo-list").addEventListener("click", todoAction);
    $$("#todo-filters button").forEach((button) => button.addEventListener("click", () => {
      state.todoFilter = button.dataset.filter;
      $$("#todo-filters button").forEach((item) => item.classList.toggle("active", item === button));
      renderTodos();
    }));
    $$("#focus-modes button").forEach((button) => button.addEventListener("click", () => {
      state.focusMode = button.dataset.mode;
      state.focusMinutes = focusDuration();
      renderFocus();
    }));
    $("#timer-primary").addEventListener("click", primaryFocus);
    $("#timer-reset").addEventListener("click", async () => {
      try { await invoke("focus_stop"); await refresh(); toast("计时已停止"); } catch (error) { toast(errorMessage(error), "error"); }
    });
    $$(".settings-nav button").forEach((button) => button.addEventListener("click", () => selectSettingsSection(button.dataset.section)));
    $$("[data-setting]").forEach((input) => input.addEventListener("change", async () => {
      const path = input.dataset.setting;
      let value = input.type === "checkbox" ? input.checked : input.value;
      if (input.type === "number" || input.type === "range") value = Number(value);
      try { await updateSetting(path, value); } catch (_) {}
    }));
    $("#module-settings").addEventListener("change", async (event) => {
      const input = event.target.closest("[data-module]");
      if (!input) return;
      try {
        await invoke("set_module", { id: input.dataset.module, enabled: input.checked });
        await refresh();
        toast("模块设置已保存");
      } catch (error) { input.checked = !input.checked; toast(errorMessage(error), "error"); }
    });
    $("#folder-form").addEventListener("submit", async (event) => {
      event.preventDefault();
      const folder = $("#lyric-folder").value.trim();
      if (!folder) return;
      const folders = state.settings?.lyrics?.local_folders || [];
      if (folders.includes(folder)) { toast("目录已存在", "info"); return; }
      try {
        await updateSetting("lyrics.local_folders", [...folders, folder]);
        $("#lyric-folder").value = "";
        await scanLyrics(folder);
        toast("歌词目录已添加");
      } catch (_) {}
    });
    $("#scan-lyrics-button").addEventListener("click", () => scanLyrics().catch((error) => toast(errorMessage(error), "error")));
    $("#folder-list").addEventListener("click", folderAction);
    $("#lyric-files").addEventListener("click", (event) => {
      const button = event.target.closest("[data-lyric]");
      if (button) readLyrics(button.dataset.lyric);
    });
    $("#lyric-offset-preview").addEventListener("input", (event) => {
      state.lyricOffset = Number(event.target.value);
      renderLyricLines();
    });
    $("#lyric-offset-preview").addEventListener("change", async (event) => {
      const path = state.activeLyricPath;
      try {
        await updateSetting("lyrics.sync_offset_ms", Number(event.target.value));
        if (path) await readLyrics(path);
      } catch (_) {}
    });
    $("#plugin-grid").addEventListener("click", (event) => {
      const button = event.target.closest("[data-plugin-go]");
      if (!button) return;
      const target = button.dataset.pluginGo;
      go(target === "music" ? "settings" : target, target === "music" ? "lyrics-music" : target === "automation" ? "capabilities" : undefined);
    });
    $("#export-settings-button").addEventListener("click", async () => {
      const path = await askText({ title: "导出设置", description: "输入目标 JSON 文件路径；留空则导出到数据目录的 exports 文件夹。", value: "", confirmText: "导出" });
      if (path === null) return;
      try {
        const result = await invoke("export_settings", { path: path || null });
        toast(`设置已导出：${result.path}`);
      } catch (error) { toast(errorMessage(error), "error"); }
    });
    $("#import-settings-button").addEventListener("click", async () => {
      const path = await askText({ title: "导入设置", description: "输入此前导出的 JSON 文件路径。导入前会自动备份当前设置。", confirmText: "导入" });
      if (!path) return;
      try {
        await invoke("import_settings", { path });
        await refresh();
        toast("设置已导入");
      } catch (error) { toast(errorMessage(error), "error"); }
    });
    $("#open-data-button").addEventListener("click", async () => {
      try { await invoke("open_data_directory"); toast("已请求系统打开数据目录"); } catch (error) { toast(errorMessage(error), "error"); }
    });
    $("#check-update-button").addEventListener("click", checkUpdates);
    $("#update-result").addEventListener("click", (event) => {
      const button = event.target.closest("[data-download]");
      if (button) downloadAsset(button);
    });
  }

  async function initialize() {
    hydrateIcons();
    bindEvents();
    window.matchMedia?.("(prefers-color-scheme: dark)").addEventListener?.("change", applyAppearance);
    try {
      await refresh();
      await loadServiceCatalogs().catch((error) => console.warn("服务能力目录加载失败", error));
      if (window.__TAURI__?.event?.listen) {
        state.unlisten = await window.__TAURI__.event.listen("state-changed", () => refresh().catch(console.warn));
      }
      setInterval(focusTick, 1000);
    } catch (error) {
      toast(`初始化失败：${errorMessage(error)}`, "error");
      $("#startup-notice").classList.remove("hidden");
      $("#startup-notice").innerHTML = `${icon("alert")}<div><strong>无法连接本地核心</strong><span>${escapeHtml(errorMessage(error))}</span></div>`;
    }
  }

  initialize();
})();
