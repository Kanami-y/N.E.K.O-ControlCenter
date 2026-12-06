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
    overlays: null,
    ticking: false,
    completionHandled: false,
    unlisten: null,
    runtime: {
      autostart: null,
      reminders: null,
      reminderScheduler: null,
      notificationAccess: null,
      sedentaryReminder: null,
      plugins: null,
      recoveryPoints: null,
      systemSnapshot: null,
      batteryStatus: null,
      bluetoothDevices: null,
    },
    loading: {},
    errors: {},
    busy: {},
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
    "more-horizontal": '<circle cx="5" cy="12" r="1"/><circle cx="12" cy="12" r="1"/><circle cx="19" cy="12" r="1"/>',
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
    music: { label: "播放器偏好", detail: "跨平台媒体会话与播放控制；能力取决于当前系统", icon: "play" },
    focus: { label: "专注计时", detail: "单计时器、暂停与跨日统计", icon: "timer" },
    todos: { label: "待办", detail: "本地待办、到期时间与优先级", icon: "check-square" },
    notifications: { label: "通知与历史", detail: "系统通知、提醒调度与本地历史；监听能力受限", icon: "bell" },
    history: { label: "历史", detail: "本机活动记录与保留策略", icon: "history" },
    updates: { label: "更新", detail: "官方 stable 检查与 SHA-256 下载", icon: "download" },
    automation: { label: "自动化", detail: "自启动、提醒、恢复点与数据插件已接入", icon: "zap" },
    plugins: { label: "插件", detail: "本地数据插件；原生二进制能力取决于平台", icon: "puzzle" },
  };

  const STATUS_LABELS = { supported: "可用", degraded: "受限", "based-on-platform": "取决于平台", implemented: "已实现", unavailable: "不可用" };
  const REMINDER_STATUS_LABELS = { scheduled: "已排程", snoozed: "已延后", fired: "已触发", cancelled: "已取消" };
  const REMINDER_KIND_LABELS = { timed: "定时", tododue: "待办到期", focuscomplete: "专注完成", quick: "快捷", sedentary: "久坐" };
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

  function statusTone(status) {
    if (status === "implemented") return "supported";
    if (status === "based-on-platform") return "degraded";
    return STATUS_LABELS[status] ? status : "degraded";
  }

  function formatBytes(bytes) {
    if (bytes === null || bytes === undefined || !Number.isFinite(Number(bytes)) || Number(bytes) < 0) return "—";
    const units = ["B", "KB", "MB", "GB", "TB"];
    let value = Number(bytes);
    let index = 0;
    while (value >= 1024 && index < units.length - 1) { value /= 1024; index += 1; }
    return `${value >= 10 || index === 0 ? value.toFixed(0) : value.toFixed(1)} ${units[index]}`;
  }

  function formatDateTime(value) {
    if (value === null || value === undefined || value === "") return "—";
    const date = new Date(typeof value === "number" ? value * 1000 : value);
    if (Number.isNaN(date.getTime())) return "—";
    return new Intl.DateTimeFormat("zh-CN", { year: "numeric", month: "2-digit", day: "2-digit", hour: "2-digit", minute: "2-digit", second: "2-digit", hour12: false }).format(date);
  }

  function formatUptime(seconds) {
    if (seconds === null || seconds === undefined || !Number.isFinite(Number(seconds))) return "—";
    const total = Math.max(0, Math.floor(Number(seconds)));
    const days = Math.floor(total / 86400);
    const hours = Math.floor((total % 86400) / 3600);
    const minutes = Math.floor((total % 3600) / 60);
    return days ? `${days} 天 ${hours} 小时` : hours ? `${hours} 小时 ${minutes} 分钟` : `${minutes} 分钟`;
  }

  function localDateTimeInput(timestamp = Date.now() / 1000) {
    const date = new Date(Number(timestamp) * 1000);
    if (Number.isNaN(date.getTime())) return "";
    return new Date(date.getTime() - date.getTimezoneOffset() * 60000).toISOString().slice(0, 16);
  }

  function pathBasename(path) {
    if (!path) return "—";
    return String(path).split(/[\\/]/).filter(Boolean).pop() || path;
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
    await refreshOverlayState();
    renderAll();
  }

  async function refreshOverlayState() {
    try { state.overlays = await invoke("get_overlay_snapshot"); }
    catch (error) { console.warn("浮层状态加载失败", error); }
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
    renderOverlaySettings();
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
    renderOverlaySettings();
    renderAutostart();
    renderNotifications();
    renderPluginsRuntime();
    renderRecoveryPoints();
    renderSystemMetrics();
    renderCapabilities();
  }

  async function loadRuntime(key, loader, renderer) {
    if (state.loading[key]) return;
    state.loading[key] = true;
    state.errors[key] = null;
    renderer?.();
    try {
      await loader();
      return true;
    } catch (error) {
      state.errors[key] = errorMessage(error);
      return false;
    } finally {
      state.loading[key] = false;
      renderer?.();
    }
  }

  function loadAutostart() {
    return loadRuntime("autostart", async () => {
      state.runtime.autostart = await invoke("get_autostart_status");
    }, renderAutostart);
  }

  function loadReminders() {
    return Promise.all([
      loadRuntime("reminders", async () => {
        const reminders = await invoke("list_reminders");
        state.runtime.reminders = reminders;
        state.runtime.sedentaryReminder = reminders.find((item) => item.kind === "sedentary" && ["scheduled", "snoozed"].includes(item.status)) || null;
      }, renderReminders),
      loadRuntime("reminderScheduler", async () => {
        state.runtime.reminderScheduler = await invoke("get_reminder_scheduler_status");
      }, renderReminders),
    ]).then((results) => results.every(Boolean));
  }

  function loadNotificationAccess() {
    return loadRuntime("notificationAccess", async () => {
      state.runtime.notificationAccess = await invoke("get_notification_access");
    }, renderNotificationAccess);
  }

  function loadPlugins() {
    return loadRuntime("plugins", async () => {
      state.runtime.plugins = await invoke("list_plugins");
    }, renderPluginsRuntime);
  }

  function loadRecoveryPoints() {
    return loadRuntime("recoveryPoints", async () => {
      state.runtime.recoveryPoints = await invoke("list_recovery_points");
    }, renderRecoveryPoints);
  }

  function loadSystemMetrics() {
    return Promise.all([
      loadRuntime("systemSnapshot", async () => {
        state.runtime.systemSnapshot = await invoke("get_system_snapshot");
      }, renderSystemMetrics),
      loadRuntime("batteryStatus", async () => {
        state.runtime.batteryStatus = await invoke("get_battery_status");
      }, renderSystemMetrics),
      loadRuntime("bluetoothDevices", async () => {
        state.runtime.bluetoothDevices = await invoke("get_bluetooth_devices");
      }, renderBluetooth),
    ]).then((results) => results.every(Boolean));
  }

  function loadSettingsSection(section) {
    if (section === "general") return loadAutostart();
    if (section === "notifications") return Promise.all([loadReminders(), loadNotificationAccess()]);
    if (section === "modules") return loadPlugins();
    if (section === "data") return loadRecoveryPoints();
    if (section === "system") return loadSystemMetrics();
    return Promise.resolve();
  }

  function renderAutostart() {
    const input = $("#autostart-toggle");
    const badge = $("#autostart-badge");
    if (!input || !badge) return;
    const status = state.runtime.autostart;
    const error = state.errors.autostart;
    if (error) {
      input.disabled = true;
      input.checked = false;
      badge.className = "status-badge unavailable";
      badge.textContent = "不可用";
      $("#autostart-status").textContent = error;
      $("#autostart-details").textContent = "无法读取或修改系统自启动项；可点击“刷新状态”重试。";
      return;
    }
    if (!status) {
      input.disabled = true;
      badge.className = "status-badge degraded";
      badge.textContent = state.loading.autostart ? "检测中" : "未读取";
      $("#autostart-status").textContent = state.loading.autostart ? "正在读取系统注册状态…" : "尚未读取系统自启动状态。";
      return;
    }
    const missingExecutable = status.registered && !status.enabled;
    input.checked = Boolean(status.enabled);
    input.disabled = Boolean(state.loading.autostart || state.busy.autostart);
    badge.className = `status-badge ${status.enabled ? "supported" : missingExecutable ? "unavailable" : "degraded"}`;
    badge.textContent = status.enabled ? "已启用" : missingExecutable ? "可执行文件丢失" : "未注册";
    $("#autostart-status").textContent = status.enabled ? "系统自启动项已注册，可执行文件存在。" : missingExecutable ? "已注册，但记录的可执行文件不存在。" : "系统尚未注册登录启动项。";
    $("#autostart-details").textContent = [status.entryPath ? `注册项：${status.entryPath}` : "", status.executable ? `可执行文件：${status.executable}` : "未记录可执行文件路径。"].filter(Boolean).join(" · ");
  }

  function renderNotificationAccess() {
    const callout = $("#notification-access");
    if (!callout) return;
    const report = state.runtime.notificationAccess;
    const error = state.errors.notificationAccess;
    const badge = $("#notification-access-badge");
    if (error || (report && !report.available)) {
      callout.className = "capability-callout unavailable";
      badge.className = "status-badge unavailable";
      badge.textContent = "不可用";
      $("#notification-access-title").textContent = "系统通知不可用";
      $("#notification-access-message").textContent = error || report?.message || "当前平台没有可用的系统通知适配器。";
      return;
    }
    if (!report) {
      callout.className = "capability-callout degraded";
      badge.className = "status-badge degraded";
      badge.textContent = state.loading.notificationAccess ? "检测中" : "未读取";
      $("#notification-access-title").textContent = "正在检测系统通知";
      $("#notification-access-message").textContent = state.loading.notificationAccess ? "正在读取平台通知适配器…" : "尚未读取系统通知状态。";
      return;
    }
    callout.className = "capability-callout supported";
    badge.className = "status-badge supported";
    badge.textContent = "可用";
    $("#notification-access-title").textContent = "系统通知适配器可用";
    $("#notification-access-message").textContent = `${report.message || "通知请求将被交给系统适配器。"}${report.realtimeLinux ? " Linux 实时通知通道已就绪。" : ""} 受理回执不代表系统已展示。`;
  }

  function renderNotifications() {
    renderNotificationAccess();
    renderReminders();
    renderOsd();
  }

  function renderReminders() {
    const list = $("#reminder-list");
    if (!list) return;
    const scheduler = state.runtime.reminderScheduler;
    const schedulerError = state.errors.reminderScheduler;
    $("#reminder-scheduler-status").textContent = schedulerError
      ? `调度器状态不可用：${schedulerError}`
      : scheduler
        ? `${scheduler.running ? "运行中" : "已停止"} · 待处理 ${scheduler.pending} · 最近同步 ${formatDateTime(scheduler.lastSyncAt)}${scheduler.degraded ? ` · 降级：${scheduler.recovery}` : ""}${scheduler.lastError ? ` · 最近错误：${scheduler.lastError}` : ""}`
        : state.loading.reminderScheduler ? "正在读取调度器状态…" : "尚未读取调度器状态。";
    const reminders = state.runtime.reminders;
    const error = state.errors.reminders;
    if (error) list.innerHTML = `<div class="empty-state">${icon("alert")}<p>${escapeHtml(error)}</p></div>`;
    else if (!reminders) list.innerHTML = `<div class="empty-state">${state.loading.reminders ? "正在读取提醒…" : "尚未读取提醒。"}</div>`;
    else if (!reminders.length) list.innerHTML = `<div class="empty-state">${icon("bell")}<p>暂无提醒。可用快捷输入创建，例如“30分钟后 喝水”。</p></div>`;
    else list.innerHTML = reminders.map((reminder) => {
      const pending = ["scheduled", "snoozed"].includes(reminder.status);
      const due = reminder.snoozeUntil || reminder.dueAt;
      const repeat = reminder.repeatIntervalSeconds ? ` · 每 ${formatMinutes(reminder.repeatIntervalSeconds)} 重复` : "";
      return `<article class="runtime-row"><div class="runtime-row-copy"><div class="runtime-row-title"><strong>${escapeHtml(reminder.title)}</strong><span class="status-badge ${reminder.status === "scheduled" ? "supported" : reminder.status === "cancelled" ? "unavailable" : "degraded"}">${REMINDER_STATUS_LABELS[reminder.status] || escapeHtml(reminder.status)}</span></div><span>${escapeHtml(REMINDER_KIND_LABELS[reminder.kind] || reminder.kind)} · ${formatDateTime(due)}${repeat}</span>${reminder.body ? `<p>${escapeHtml(reminder.body)}</p>` : ""}${reminder.lastError ? `<p class="error-text">最近错误：${escapeHtml(reminder.lastError)}</p>` : ""}</div>${pending ? `<div class="runtime-row-actions"><button class="button secondary" type="button" data-reminder-snooze="${escapeHtml(reminder.id)}">延后 5 分钟</button><button class="button danger" type="button" data-reminder-cancel="${escapeHtml(reminder.id)}">取消</button></div>` : ""}</article>`;
    }).join("");
    const sedentary = state.runtime.sedentaryReminder;
    const toggle = $("#sedentary-toggle");
    if (toggle) {
      toggle.checked = Boolean(sedentary);
      toggle.disabled = Boolean(state.loading.reminders || state.busy.sedentary);
    }
    const interval = $("#sedentary-interval");
    if (interval && document.activeElement !== interval) interval.value = sedentary?.repeatIntervalSeconds ? sedentary.repeatIntervalSeconds / 60 : 45;
    $("#sedentary-status").textContent = state.errors.reminders ? `久坐状态不可用：${state.errors.reminders}` : sedentary ? `已启用 · 下次提醒 ${formatDateTime(sedentary.snoozeUntil || sedentary.dueAt)}` : "未启用。启用后会按间隔持续创建提醒。";
  }

  function renderPluginsRuntime() {
    const list = $("#plugin-list");
    if (!list) return;
    const plugins = state.runtime.plugins;
    const error = state.errors.plugins;
    if (error) list.innerHTML = `<div class="empty-state">${icon("alert")}<p>${escapeHtml(error)}</p></div>`;
    else if (!plugins) list.innerHTML = `<div class="empty-state">${state.loading.plugins ? "正在读取数据插件…" : "尚未读取数据插件。"}</div>`;
    else if (!plugins.length) list.innerHTML = `<div class="empty-state">${icon("puzzle")}<p>尚未安装本地数据插件。</p></div>`;
    else list.innerHTML = plugins.map((plugin) => {
      const manifest = plugin.manifest;
      const views = Object.entries(manifest.views || {}).filter(([, blocks]) => Array.isArray(blocks) && blocks.length).map(([name, blocks]) => `${name} (${blocks.length})`).join(" · ") || "无视图";
      const id = escapeHtml(manifest.id);
      return `<article class="runtime-row"><div class="runtime-row-copy"><div class="runtime-row-title"><strong>${escapeHtml(manifest.name)}</strong><span class="status-badge ${plugin.enabled ? "supported" : "degraded"}">${plugin.enabled ? "已启用" : "已停用"}</span></div><span>${id} · v${escapeHtml(manifest.version)} · API ${escapeHtml(manifest.apiVersion)} · ${escapeHtml(views)}</span><p>${escapeHtml(manifest.description || "无描述")}</p></div><div class="runtime-row-actions"><label class="switch"><input type="checkbox" data-plugin-toggle="${id}" ${plugin.enabled ? "checked" : ""} ${state.busy[`plugin:${manifest.id}:toggle`] ? "disabled" : ""}><span></span></label><button class="button secondary" type="button" data-plugin-state="${id}">查看状态</button><button class="button danger" type="button" data-plugin-remove="${id}" ${state.busy[`plugin:${manifest.id}:remove`] ? "disabled" : ""}>移除</button></div></article>`;
    }).join("");
  }

  function renderRecoveryPoints() {
    const directory = $("#recovery-data-directory");
    if (directory) directory.textContent = state.dataDirectory ? `数据目录：${state.dataDirectory}` : "尚未读取数据目录；创建恢复点前需要先连接本地核心。";
    const list = $("#recovery-list");
    if (!list) return;
    const points = state.runtime.recoveryPoints;
    const error = state.errors.recoveryPoints;
    if (error) list.innerHTML = `<div class="empty-state">${icon("alert")}<p>${escapeHtml(error)}</p></div>`;
    else if (!points) list.innerHTML = `<div class="empty-state">${state.loading.recoveryPoints ? "正在读取恢复点…" : "尚未读取恢复点。"}</div>`;
    else if (!points.length) list.innerHTML = `<div class="empty-state">${icon("shield")}<p>暂无恢复点。创建一个设置快照后再试回滚。</p></div>`;
    else list.innerHTML = points.map((point) => {
      const executable = point.executable;
      return `<article class="runtime-row"><div class="runtime-row-copy"><div class="runtime-row-title"><strong>${formatDateTime(point.createdAt)}</strong><span class="status-badge supported">设置快照</span></div><span>${escapeHtml(point.settings.targetPath)} · ${formatBytes(point.settings.sizeBytes)}</span><p><code title="${escapeHtml(point.settings.sha256)}">SHA-256 ${escapeHtml(point.settings.sha256.slice(0, 16))}…</code></p>${executable ? `<p>可执行文件：${escapeHtml(executable.path)} · ${formatBytes(executable.sizeBytes)} · <code title="${escapeHtml(executable.sha256)}">${escapeHtml(executable.sha256.slice(0, 16))}…</code></p>` : "<p>未包含可执行文件。</p>"}</div><div class="runtime-row-actions"><button class="button danger" type="button" data-recovery-rollback="${escapeHtml(point.id)}" ${state.busy[`recovery:${point.id}`] ? "disabled" : ""}>回滚到此点</button></div></article>`;
    }).join("");
  }

  function renderSystemMetrics() {
    const snapshot = state.runtime.systemSnapshot;
    const error = state.errors.systemSnapshot;
    $("#system-cpu").textContent = snapshot?.cpuUsagePercent === null || snapshot?.cpuUsagePercent === undefined ? "—" : `${snapshot.cpuUsagePercent.toFixed(1)}%`;
    $("#system-memory").textContent = snapshot?.memoryUsedBytes === null || snapshot?.memoryUsedBytes === undefined ? "—" : formatBytes(snapshot.memoryUsedBytes);
    $("#system-memory-detail").textContent = snapshot?.memoryTotalBytes ? `共 ${formatBytes(snapshot.memoryTotalBytes)}` : "总量未知";
    $("#system-uptime").textContent = formatUptime(snapshot?.uptimeSeconds);
    $("#system-collected").textContent = snapshot ? `采样 ${formatDateTime(snapshot.collectedAt)}` : "—";
    $("#system-adapter").textContent = snapshot?.adapter || (error ? "不可用" : "检测中");
    $("#system-status").textContent = error || snapshot?.message || (snapshot ? `指标来自 ${snapshot.adapter}；未报告的值保持为空。` : state.loading.systemSnapshot ? "正在读取系统指标…" : "尚未读取系统指标。");
    $("#system-status").className = `settings-note${error || snapshot?.availability === "unavailable" ? " error-text" : ""}`;
    const disks = snapshot?.disks || [];
    $("#disk-list").innerHTML = error ? `<div class="empty-state">${escapeHtml(error)}</div>` : disks.length ? disks.map((disk) => `<div class="runtime-row"><div class="runtime-row-copy"><strong>${escapeHtml(disk.name)} · ${escapeHtml(disk.mountPoint)}</strong><span>${escapeHtml(disk.fileSystem)} · 已用 ${formatBytes(Math.max(0, Number(disk.totalBytes) - Number(disk.availableBytes)))} / ${formatBytes(disk.totalBytes)} · 可用 ${formatBytes(disk.availableBytes)}${disk.removable ? " · 可移动" : ""}${disk.readOnly ? " · 只读" : ""}</span></div></div>`).join("") : `<div class="empty-state">${snapshot ? "适配器未报告磁盘。" : "—"}</div>`;
    const networks = snapshot?.networks || [];
    $("#network-list").innerHTML = error ? `<div class="empty-state">${escapeHtml(error)}</div>` : networks.length ? networks.map((network) => `<div class="runtime-row"><div class="runtime-row-copy"><strong>${escapeHtml(network.name)}</strong><span>↓ ${network.receivedBytesPerSecond === null ? "—" : `${formatBytes(network.receivedBytesPerSecond)}/s`} · ↑ ${network.transmittedBytesPerSecond === null ? "—" : `${formatBytes(network.transmittedBytesPerSecond)}/s`}</span></div></div>`).join("") : `<div class="empty-state">${snapshot ? "适配器未报告网络接口。" : "—"}</div>`;
    renderBattery(snapshot?.battery);
    renderBluetooth();
  }

  function renderBattery(fallback) {
    const battery = state.runtime.batteryStatus || fallback;
    const error = state.errors.batteryStatus;
    const unavailable = error || !battery || battery.availability === "unavailable";
    $("#battery-percent").textContent = unavailable || battery?.percent === null || battery?.percent === undefined ? "—" : `${battery.percent}%`;
    $("#battery-charging").textContent = unavailable || battery?.charging === null || battery?.charging === undefined ? "—" : battery.charging ? "充电中" : "未充电";
    $("#battery-power").textContent = unavailable || battery?.externalPower === null || battery?.externalPower === undefined ? "—" : battery.externalPower ? "已接入" : "电池供电";
    $("#battery-badge").className = `status-badge ${unavailable ? "unavailable" : battery.availability === "degraded" ? "degraded" : "supported"}`;
    $("#battery-badge").textContent = unavailable ? "不可用" : battery.availability === "degraded" ? "受限" : "可用";
    $("#battery-status").textContent = error || battery?.message || (battery ? `来源：${battery.source}` : state.loading.batteryStatus ? "正在读取电池…" : "尚未读取电池。");
  }

  function renderBluetooth() {
    const list = $("#bluetooth-list");
    if (!list) return;
    const devices = state.runtime.bluetoothDevices;
    const error = state.errors.bluetoothDevices;
    const connection = state.capabilities?.items?.find((item) => item.id === "bluetooth_control");
    const canConnect = connection?.status === "supported";
    $("#bluetooth-status").textContent = error || (!connection ? "正在读取蓝牙连接能力…" : !canConnect ? "当前平台仅支持只读枚举蓝牙设备；请在系统设置中手动连接。" : devices ? `枚举到 ${devices.length} 个已配对或已知设备；连接结果由系统适配器返回。` : state.loading.bluetoothDevices ? "正在检测蓝牙适配器…" : "尚未读取蓝牙设备。");
    $("#bluetooth-status").className = `settings-note${error ? " error-text" : ""}`;
    if (error) list.innerHTML = `<div class="empty-state">${icon("alert")}<p>${escapeHtml(error)}</p></div>`;
    else if (!devices) list.innerHTML = `<div class="empty-state">${state.loading.bluetoothDevices ? "正在读取蓝牙设备…" : "尚未读取蓝牙设备。"}</div>`;
    else if (!devices.length) list.innerHTML = `<div class="empty-state">没有已配对或已知蓝牙设备。</div>`;
    else list.innerHTML = devices.map((device) => `<article class="runtime-row"><div class="runtime-row-copy"><div class="runtime-row-title"><strong>${escapeHtml(device.name || "未命名设备")}</strong><span class="status-badge ${device.connected ? "supported" : "degraded"}">${device.connected ? "已连接" : "未连接"}</span></div><span>${escapeHtml(device.address)} · ${device.paired === null || device.paired === undefined ? "配对状态未知" : device.paired ? "已配对" : "未配对"} · 电量 ${device.batteryPercent === null || device.batteryPercent === undefined ? "未知" : `${device.batteryPercent}%`}</span></div><div class="runtime-row-actions">${device.connected || !canConnect ? "" : `<button class="button secondary" type="button" data-bluetooth-connect="${escapeHtml(device.address)}" ${state.busy[`bluetooth:${device.address}`] ? "disabled" : ""}>连接</button>`}</div></article>`).join("");
  }

  function renderOsd() {
    const badge = $("#osd-badge");
    if (!badge) return;
    const snapshot = state.overlays;
    const available = Boolean(snapshot?.platform?.available && snapshot?.state?.config?.island?.enabled);
    const capability = state.capabilities?.items?.find((item) => item.id === "osd");
    badge.className = `status-badge ${available ? "supported" : snapshot ? "unavailable" : "degraded"}`;
    badge.textContent = available ? "可用" : snapshot ? "不可用" : "检测中";
    $("#osd-status").textContent = snapshot ? !snapshot.state?.config?.island?.enabled ? "灵动岛已禁用；请先启用灵动岛后再使用 OSD。" : available ? `浮层后端：${snapshot.platform.backend}。${capability?.detail || "OSD 命令已就绪。"}` : `不可用：${snapshot.platform.notes?.join("；") || "当前会话没有可用的图形浮层。"}${capability?.detail ? ` ${capability.detail}` : ""}` : "正在读取浮层能力…";
    $("#osd-test").disabled = !available || Boolean(state.busy.osd);
  }

  function renderOverlaySettings() {
    if (!state.overlays) return;
    const snapshot = state.overlays;
    const config = snapshot.state.config;
    const runtime = snapshot.state.runtime;
    const statusLabels = { disabled: "已禁用", hidden: "已隐藏", visible: "显示中", starting: "启动中", unsupported: "平台不可用", error: "错误", unknown: "未知" };
    const visibleState = !config.island.enabled ? "disabled" : runtime.visible ? "visible" : "hidden";
    const status = $("#overlay-status");
    if (status) status.textContent = `状态：${statusLabels[visibleState] || visibleState} · 后端：${snapshot.platform.backend} · 显示器 ${snapshot.monitors.length} · 组件 ${snapshot.state.placements.length} · 配置修订 ${snapshot.revision}。${snapshot.platform.notes?.join("；") || ""}`;
    const display = $("#overlay-display");
    if (display) {
      const selected = config.island.displayId || "";
      const monitorKey = snapshot.monitors.map((item) => item.id).join("|");
      if (display.dataset.monitorKey !== monitorKey) {
        const options = ['<option value="">自动（主显示器）</option>'];
        for (const item of snapshot.monitors) options.push(`<option value="${escapeHtml(item.id)}">${escapeHtml(item.label)}${item.primary ? " · 主显示器" : ""}</option>`);
        display.innerHTML = options.join("");
        display.dataset.monitorKey = monitorKey;
      }
      if (document.activeElement !== display) display.value = selected;
    }
    $$("[data-overlay]").forEach((input) => {
      if (document.activeElement === input) return;
      const value = getPath(config, input.dataset.overlay);
      if (input.type === "checkbox") input.checked = Boolean(value);
      else input.value = value ?? "";
    });
    const placements = $("#overlay-placements");
    if (placements && placements.dataset.revision !== String(snapshot.revision)) {
      placements.dataset.revision = String(snapshot.revision);
      placements.innerHTML = snapshot.state.placements.length ? snapshot.state.placements.map((placement) => {
        const name = state.widgets.find((item) => item.id === placement.widgetType)?.name || placement.widgetType;
        const label = snapshot.monitors.find((item) => item.id === placement.monitor)?.label || placement.monitor;
        return `<div class="overlay-placement"><div><strong>${escapeHtml(name)}</strong><span>${escapeHtml(label)} · ${Math.round(placement.width)}×${Math.round(placement.height)} · x ${Math.round(placement.x)}, y ${Math.round(placement.y)}</span></div><button class="button secondary" data-overlay-configure="${escapeHtml(placement.id)}" type="button">配置</button></div>`;
      }).join("") : '<div class="empty-state">尚未放置组件；打开桌面编辑后可从目录添加。</div>';
    }
    const components = $("#overlay-components");
    if (components && components.dataset.revision !== String(snapshot.revision)) {
      const labels = { music: "音乐", lyrics: "歌词", todos: "待办", focus: "专注", notifications: "通知" };
      const enabled = config.island?.components || [];
      components.dataset.revision = String(snapshot.revision);
      components.innerHTML = Object.entries(labels).map(([id, label]) => `<button class="button ${enabled.includes(id) ? "primary" : "secondary"}" data-island-component="${id}" type="button">${label}</button>`).join("");
    }
  }

  async function updateOverlay(path, value) {
    try {
      const patch = {};
      setPath(patch, path, value);
      state.overlays = await invoke("update_overlay_config", { patch, expectedRevision: state.overlays?.revision });
      renderOverlaySettings();
    } catch (error) { renderOverlaySettings(); toast(errorMessage(error), "error"); }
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
    $$("[data-nav-view]").forEach((button) => {
      const module = navModules[button.dataset.view];
      button.classList.toggle("hidden", Boolean(module && moduleMap[module] === false));
    });
  }

  function setMobileMenu(open) {
    const button = $("#nav-more");
    const menu = $("#nav-more-menu");
    if (!button || !menu) return;
    button.setAttribute("aria-expanded", String(open));
    menu.hidden = !open;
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
    const musicAvailable = Boolean(state.media?.current);
    $("#plugin-grid").innerHTML = Object.entries(MODULES).filter(([id]) => !["core", "appearance", "notifications", "updates", "history"].includes(id)).map(([id, module]) => {
      const enabled = state.settings?.modules?.[id] !== false;
      const status = id === "automation" ? "degraded" : id === "music" ? enabled ? musicAvailable ? "supported" : "unavailable" : "degraded" : enabled ? "supported" : "degraded";
      const capability = capabilities.find((item) => id === "plugins" ? item.id === "plugins_native" : id === "music" ? item.id === "music_media" : item.id === id);
      const description = id === "plugins" ? "本地数据插件可安装、启停与移除；原生 DLL 加载器不可用。" : id === "automation" ? "自启动、提醒、恢复点与数据插件已接入；自动设备事件仍受平台 API 限制。" : id === "music" && !musicAvailable ? "当前没有检测到可控制的媒体播放器；媒体适配器会按平台能力探测。" : module.detail;
      return `<article class="plugin-card glass"><div class="plugin-top"><div class="plugin-icon">${icon(module.icon)}</div><span class="status-badge ${status}">${!enabled ? "已停用" : status === "unavailable" ? "平台不可用" : STATUS_LABELS[status]}</span></div><h2>${escapeHtml(module.label)}</h2><p>${escapeHtml(description)}</p><div class="plugin-footer"><span>${escapeHtml(capability?.detail || module.detail)}</span><button class="text-button" data-plugin-go="${id === "plugins" ? "settings" : id === "music" ? "settings" : id}">${id === "music" || id === "plugins" ? "查看说明" : "打开"}</button></div></article>`;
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
      <div class="capability-row"><strong>${escapeHtml(item.label)}</strong><span class="status-badge ${statusTone(item.status)}">${STATUS_LABELS[item.status] || item.status}</span><p>${escapeHtml(item.detail)}</p></div>`).join("")}`;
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
    setMobileMenu(false);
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
    $$("[data-nav-view]").forEach((button) => {
      const active = button.dataset.view === view;
      button.classList.toggle("active", active);
      if (active) button.setAttribute("aria-current", "page");
      else button.removeAttribute("aria-current");
    });
    const more = $("#nav-more");
    const moreCurrent = ["history", "lyrics", "services", "plugins", "settings"].includes(view);
    more?.classList.toggle("active", moreCurrent);
    if (moreCurrent) more?.setAttribute("aria-current", "page");
    else more?.removeAttribute("aria-current");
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
    loadSettingsSection(section).catch((error) => toast(errorMessage(error), "error"));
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
      await refreshOverlayState();
      renderOverlaySettings();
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
      $("#update-result").innerHTML = release ? `<strong>${escapeHtml(release.tag_name)} · ${escapeHtml(release.name || "官方发布")}</strong><p>${escapeHtml((release.body || "").slice(0, 240))}</p><div class="asset-list">${release.assets.filter((asset) => /\.(appimage|deb|dmg|tar\.gz|exe|msi)$/i.test(asset.name)).map((asset) => `<div class="asset-row"><span title="${escapeHtml(asset.browser_download_url)}">${escapeHtml(asset.name)} · ${formatBytes(asset.size)}</span><button class="button secondary" data-download="${escapeHtml(asset.browser_download_url)}" data-digest="${escapeHtml(asset.digest || "")}" ${asset.digest ? "" : "disabled title=\"官方发布未提供 SHA-256，无法安全下载\""}>校验并下载</button></div>`).join("")}</div><p class="fine-print">下载仅暂存到数据目录；应用不会自动执行或覆盖当前安装。</p>` : "<p>没有可用发布信息。</p>";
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
      toast("官方发布未提供 SHA-256，无法安全下载", "error");
      return;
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

  function setBusy(key, value) {
    if (value) state.busy[key] = true;
    else delete state.busy[key];
  }

  async function changeAutostart(enabled) {
    if (state.busy.autostart) return;
    setBusy("autostart", true);
    renderAutostart();
    try {
      const status = await invoke("set_autostart", { enabled });
      state.runtime.autostart = status;
      state.errors.autostart = null;
      try { await updateSetting("startup.launch_at_login", status.enabled); } catch (_) {}
      toast(status.enabled ? "系统自启动已启用" : "系统自启动已停用");
    } catch (error) {
      state.errors.autostart = errorMessage(error);
      toast(`自启动操作失败：${errorMessage(error)}`, "error");
    } finally {
      setBusy("autostart", false);
      renderAutostart();
    }
  }

  async function submitQuickReminder(text, clearInput = true) {
    const value = text.trim();
    if (!value) { toast("请输入提醒内容", "error"); return false; }
    if (state.busy.quickReminder) return false;
    setBusy("quickReminder", true);
    try {
      const reminder = await invoke("schedule_quick_reminder", { request: { text: value } });
      if (clearInput) $("#quick-reminder-text").value = "";
      toast(`提醒已创建：${reminder.title} · ${formatDateTime(reminder.snoozeUntil || reminder.dueAt)}`);
      await loadReminders();
      return true;
    } catch (error) {
      toast(`创建提醒失败：${errorMessage(error)}`, "error");
      return false;
    } finally {
      setBusy("quickReminder", false);
    }
  }

  async function submitReminder(event) {
    event.preventDefault();
    if (state.busy.reminder) return;
    const due = $("#reminder-due").value;
    const repeatUntil = $("#reminder-repeat-until").value;
    const dueDate = new Date(due);
    if (!due || Number.isNaN(dueDate.getTime())) { toast("请选择有效的提醒时间", "error"); return; }
    const repeat = Number($("#reminder-repeat").value);
    if ($("#reminder-repeat").value && (!Number.isInteger(repeat) || repeat < 1 || repeat > 2592000)) { toast("重复间隔需为 1–2592000 秒", "error"); return; }
    const request = {
      title: $("#reminder-title").value.trim(),
      body: $("#reminder-body").value.trim(),
      dueAt: dueDate.toISOString(),
      repeatIntervalSeconds: $("#reminder-repeat").value ? repeat : null,
      repeatUntil: repeatUntil ? new Date(repeatUntil).toISOString() : null,
    };
    if (!request.title) { toast("请输入提醒标题", "error"); return; }
    setBusy("reminder", true);
    try {
      await invoke("schedule_reminder", { request });
      $("#reminder-form").reset();
      $("#reminder-due").value = localDateTimeInput(Date.now() / 1000 + 300);
      toast("提醒已创建");
      await loadReminders();
    } catch (error) {
      toast(`创建提醒失败：${errorMessage(error)}`, "error");
    } finally {
      setBusy("reminder", false);
    }
  }

  async function runReminderTick() {
    if (state.busy.reminderTick) return;
    setBusy("reminderTick", true);
    try {
      const result = await invoke("tick_reminders");
      const confirmed = result.results.filter((item) => item.deliveryConfirmed).length;
      toast(`调度器已运行：尝试 ${result.attempted}，受理 ${result.accepted}，失败 ${result.failed}，确认展示 ${confirmed}`);
      await loadReminders();
    } catch (error) {
      toast(`调度器运行失败：${errorMessage(error)}`, "error");
    } finally {
      setBusy("reminderTick", false);
    }
  }

  async function changeSedentary(enabled) {
    if (state.busy.sedentary) return;
    const intervalMinutes = Number($("#sedentary-interval").value);
    if (!Number.isInteger(intervalMinutes) || intervalMinutes < 5 || intervalMinutes > 720) { toast("久坐提醒间隔需为 5–720 分钟", "error"); return; }
    setBusy("sedentary", true);
    renderReminders();
    try {
      const reminder = await invoke("set_sedentary_reminder", { request: { enabled, intervalMinutes } });
      state.runtime.sedentaryReminder = reminder;
      toast(enabled ? "久坐提醒已启用" : "久坐提醒已停用");
      await loadReminders();
    } catch (error) {
      toast(`久坐提醒操作失败：${errorMessage(error)}`, "error");
    } finally {
      setBusy("sedentary", false);
      renderReminders();
    }
  }

  async function reminderAction(event) {
    const snoozeButton = event.target.closest("[data-reminder-snooze]");
    const cancelButton = event.target.closest("[data-reminder-cancel]");
    const button = snoozeButton || cancelButton;
    if (!button) return;
    const id = snoozeButton?.dataset.reminderSnooze || cancelButton.dataset.reminderCancel;
    if (snoozeButton) {
      setBusy(`reminder:${id}`, true);
      renderReminders();
      try {
        await invoke("snooze_reminder", { request: { id, minutes: 5 } });
        toast("提醒已延后 5 分钟");
        await loadReminders();
      } catch (error) { toast(`延后失败：${errorMessage(error)}`, "error"); }
      finally { setBusy(`reminder:${id}`, false); renderReminders(); }
      return;
    }
    const confirmed = await askConfirm("取消提醒", "确定取消这条提醒吗？已触发的提醒不能取消。", "取消提醒");
    if (!confirmed) return;
    setBusy(`reminder:${id}`, true);
    renderReminders();
    try {
      await invoke("cancel_reminder", { id });
      toast("提醒已取消");
      await loadReminders();
    } catch (error) { toast(`取消失败：${errorMessage(error)}`, "error"); }
    finally { setBusy(`reminder:${id}`, false); renderReminders(); }
  }

  async function postTestNotification(title, body) {
    if (state.busy.notification) return null;
    setBusy("notification", true);
    try {
      const id = typeof crypto !== "undefined" && crypto.randomUUID ? crypto.randomUUID() : `notification-${Date.now()}`;
      const receipt = await invoke("post_local_notification", { request: { id, title, body } });
      await loadNotificationAccess();
      return receipt;
    } catch (error) {
      toast(`通知发送失败：${errorMessage(error)}`, "error");
      await loadNotificationAccess();
      return null;
    } finally {
      setBusy("notification", false);
    }
  }

  async function testOsd() {
    if (state.busy.osd) return;
    const text = $("#osd-text").value.trim();
    const durationMs = Number($("#osd-duration").value);
    if (!text) { toast("OSD 文本不能为空", "error"); return; }
    if (!Number.isFinite(durationMs) || durationMs < 250 || durationMs > 30000) { toast("OSD 时长需为 250–30000 毫秒", "error"); return; }
    setBusy("osd", true);
    renderOsd();
    try {
      await invoke("show_osd", { request: { text, icon: "info", durationMs } });
      toast("OSD 已提交给应用内浮层");
    } catch (error) { toast(`OSD 不可用：${errorMessage(error)}`, "error"); }
    finally { setBusy("osd", false); renderOsd(); }
  }

  async function installPlugin() {
    const source = await askText({ title: "安装本地数据插件", description: "输入包含 manifest.json 与 state.json 的目录。Rust 只复制声明式数据，不执行脚本。", confirmText: "安装" });
    if (!source) return;
    if (state.busy.pluginInstall) return;
    setBusy("pluginInstall", true);
    $("#plugin-install").disabled = true;
    try {
      await invoke("install_plugin", { source });
      toast("本地数据插件已安装并启用");
      await loadPlugins();
    } catch (error) { toast(`插件安装失败：${errorMessage(error)}`, "error"); }
    finally { setBusy("pluginInstall", false); $("#plugin-install").disabled = false; }
  }

  async function togglePlugin(id, enabled) {
    if (state.busy[`plugin:${id}:toggle`]) return;
    setBusy(`plugin:${id}:toggle`, true);
    renderPluginsRuntime();
    try {
      await invoke("set_plugin_enabled", { id, enabled });
      toast(enabled ? "插件已启用" : "插件已停用");
      await loadPlugins();
    } catch (error) { toast(`插件状态修改失败：${errorMessage(error)}`, "error"); }
    finally { setBusy(`plugin:${id}:toggle`, false); renderPluginsRuntime(); }
  }

  async function showPluginState(id) {
    try {
      const pluginState = await invoke("get_plugin_state", { id });
      $("#plugin-state-title").textContent = `插件状态 · ${id}`;
      $("#plugin-state-content").textContent = JSON.stringify(pluginState, null, 2);
      $("#plugin-state-dialog").showModal();
    } catch (error) { toast(`读取插件状态失败：${errorMessage(error)}`, "error"); }
  }

  async function removePlugin(id) {
    const confirmed = await askConfirm("移除插件", `确定移除本地数据插件“${id}”吗？该操作会删除已安装的数据副本。`, "移除插件");
    if (!confirmed || state.busy[`plugin:${id}:remove`]) return;
    setBusy(`plugin:${id}:remove`, true);
    renderPluginsRuntime();
    try {
      await invoke("remove_plugin", { id });
      toast("插件已移除");
      await loadPlugins();
    } catch (error) { toast(`插件移除失败：${errorMessage(error)}`, "error"); }
    finally { setBusy(`plugin:${id}:remove`, false); renderPluginsRuntime(); }
  }

  async function createRecoveryPoint() {
    if (!state.dataDirectory) { toast("尚未读取数据目录，无法创建恢复点", "error"); return; }
    if (state.busy.recoveryCreate) return;
    const executablePath = $("#recovery-executable-path").value.trim() || null;
    setBusy("recoveryCreate", true);
    $("#recovery-create").disabled = true;
    try {
      const point = await invoke("create_recovery_point", { settingsPath: `${state.dataDirectory.replace(/[\\/]$/, "")}/settings.json`, executablePath });
      toast(`恢复点已创建：${formatDateTime(point.createdAt)}`);
      await loadRecoveryPoints();
    } catch (error) { toast(`创建恢复点失败：${errorMessage(error)}`, "error"); }
    finally { setBusy("recoveryCreate", false); $("#recovery-create").disabled = false; }
  }

  async function rollbackRecoveryPoint(id) {
    const point = state.runtime.recoveryPoints?.find((item) => item.id === id);
    if (!point || state.busy[`recovery:${id}`]) return;
    const confirmed = await askConfirm("回滚恢复点", `将恢复 ${point.settings.targetPath}${point.executable ? ` 与 ${point.executable.path}` : ""}。当前目标会先自动备份，此操作不可撤销。`, "确认回滚");
    if (!confirmed) return;
    setBusy(`recovery:${id}`, true);
    renderRecoveryPoints();
    try {
      await invoke("rollback_recovery_point", { id, settingsPath: point.settings.targetPath, executablePath: point.executable?.path || null });
      toast("恢复点已回滚");
      await Promise.all([refresh().catch((error) => toast(`设置刷新失败：${errorMessage(error)}`, "error")), loadRecoveryPoints()]);
    } catch (error) { toast(`回滚失败：${errorMessage(error)}`, "error"); }
    finally { setBusy(`recovery:${id}`, false); renderRecoveryPoints(); }
  }

  async function connectBluetooth(address) {
    if (state.busy[`bluetooth:${address}`]) return;
    setBusy(`bluetooth:${address}`, true);
    renderBluetooth();
    try {
      const result = await invoke("connect_bluetooth_device", { address });
      if (!result.connected) throw new Error("系统适配器未确认连接成功");
      const device = state.runtime.bluetoothDevices?.find((item) => item.address === address);
      let note = "系统通知不可用，未发送连接提醒。";
      try {
        const access = await invoke("get_notification_access");
        state.runtime.notificationAccess = access;
        if (access.available) {
          const receipt = await invoke("post_local_notification", { request: { id: `bluetooth-${Date.now()}`, title: "蓝牙设备已连接", body: device?.name ? `${device.name} 已连接。` : `${address} 已连接。` } });
          note = receipt.deliveryConfirmed ? "连接提醒已确认展示。" : "连接提醒已被系统受理，展示未确认。";
        } else note = `连接成功，但通知不可用：${access.message}`;
      } catch (error) { note = `连接成功，但连接提醒发送失败：${errorMessage(error)}`; }
      toast(`已连接 ${device?.name || address}；${note}`, note.includes("失败") || note.includes("不可用") ? "info" : "success");
      await Promise.all([loadNotificationAccess(), loadSystemMetrics()]);
    } catch (error) { toast(`蓝牙连接失败：${errorMessage(error)}`, "error"); }
    finally { setBusy(`bluetooth:${address}`, false); renderBluetooth(); }
  }

  async function testBluetoothReminder() {
    const receipt = await postTestNotification("蓝牙连接提醒测试", "这是一条通知通道测试，不代表任何设备已连接。");
    if (receipt) toast(receipt.deliveryConfirmed ? "连接提醒测试已确认展示" : "连接提醒测试已被系统受理，展示未确认", receipt.deliveryConfirmed ? "success" : "info");
  }

  function runtimeTick() {
    if (document.hidden || state.view !== "settings") return;
    if (state.settingsSection === "system") loadSystemMetrics().catch(console.warn);
    if (state.settingsSection === "notifications") loadReminders().catch(console.warn);
  }

  function bindEvents() {
    $$("[data-nav-view]").forEach((button) => button.addEventListener("click", () => go(button.dataset.view)));
    $("#nav-more")?.addEventListener("click", () => setMobileMenu($("#nav-more").getAttribute("aria-expanded") !== "true"));
    document.addEventListener("click", (event) => {
      if (!event.target.closest("#nav-more, #nav-more-menu")) setMobileMenu(false);
    });
    document.addEventListener("keydown", (event) => {
      if (event.key === "Escape" && $("#nav-more")?.getAttribute("aria-expanded") === "true") {
        setMobileMenu(false);
        $("#nav-more").focus();
      }
    });
    const platformCard = $("#platform-card");
    const compactLayout = window.matchMedia("(max-width: 1180px)");
    if (platformCard && compactLayout) {
      platformCard.open = !compactLayout.matches;
      platformCard.querySelector("summary")?.addEventListener("click", () => { platformCard.dataset.userToggled = "true"; });
      compactLayout.addEventListener?.("change", (event) => {
        if (platformCard.dataset.userToggled !== "true") platformCard.open = !event.matches;
      });
    }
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
    $("#autostart-toggle").addEventListener("change", (event) => changeAutostart(event.target.checked));
    $("#autostart-refresh").addEventListener("click", () => loadAutostart().then((ok) => toast(ok ? "自启动状态已刷新" : state.errors.autostart, ok ? "success" : "error")));
    $("#notification-test").addEventListener("click", async () => {
      const receipt = await postTestNotification("Neko 通知测试", "这是一条来自控制中心的真实系统通知测试。");
      if (receipt) toast(receipt.deliveryConfirmed ? "测试通知已确认展示" : "测试通知已被系统受理，展示未确认", receipt.deliveryConfirmed ? "success" : "info");
    });
    $("#notification-refresh").addEventListener("click", () => Promise.all([loadReminders(), loadNotificationAccess()]).then((results) => toast(results.every(Boolean) ? "提醒与通知状态已刷新" : state.errors.reminders || state.errors.reminderScheduler || state.errors.notificationAccess, results.every(Boolean) ? "success" : "error")));
    $("#quick-reminder-form").addEventListener("submit", (event) => { event.preventDefault(); submitQuickReminder($("#quick-reminder-text").value); });
    $("#quick-reminder-test").addEventListener("click", () => submitQuickReminder("5秒后 Neko 提醒测试", false));
    $("#reminder-form").addEventListener("submit", submitReminder);
    $("#reminder-list").addEventListener("click", reminderAction);
    $("#sedentary-toggle").addEventListener("change", (event) => changeSedentary(event.target.checked));
    $("#sedentary-apply").addEventListener("click", () => changeSedentary($("#sedentary-toggle").checked));
    $("#osd-test").addEventListener("click", testOsd);
    $("#plugin-install").addEventListener("click", installPlugin);
    $("#plugin-refresh").addEventListener("click", () => loadPlugins().then((ok) => toast(ok ? "插件列表已刷新" : state.errors.plugins, ok ? "success" : "error")));
    $("#plugin-list").addEventListener("change", (event) => {
      const input = event.target.closest("[data-plugin-toggle]");
      if (input) togglePlugin(input.dataset.pluginToggle, input.checked);
    });
    $("#plugin-list").addEventListener("click", (event) => {
      const stateButton = event.target.closest("[data-plugin-state]");
      const removeButton = event.target.closest("[data-plugin-remove]");
      if (stateButton) showPluginState(stateButton.dataset.pluginState);
      if (removeButton) removePlugin(removeButton.dataset.pluginRemove);
    });
    $("#system-refresh").addEventListener("click", () => loadSystemMetrics().then((ok) => toast(ok ? "系统指标已刷新" : state.errors.systemSnapshot || state.errors.batteryStatus || state.errors.bluetoothDevices, ok ? "success" : "error")));
    $("#bluetooth-list").addEventListener("click", (event) => {
      const button = event.target.closest("[data-bluetooth-connect]");
      if (button) connectBluetooth(button.dataset.bluetoothConnect);
    });
    $("#bluetooth-reminder-test").addEventListener("click", testBluetoothReminder);
    $("#recovery-create").addEventListener("click", createRecoveryPoint);
    $("#recovery-refresh").addEventListener("click", () => loadRecoveryPoints().then((ok) => toast(ok ? "恢复点列表已刷新" : state.errors.recoveryPoints, ok ? "success" : "error")));
    $("#recovery-list").addEventListener("click", (event) => {
      const button = event.target.closest("[data-recovery-rollback]");
      if (button) rollbackRecoveryPoint(button.dataset.recoveryRollback);
    });
    $$("[data-setting]").forEach((input) => input.addEventListener("change", async () => {
      const path = input.dataset.setting;
      let value = input.type === "checkbox" ? input.checked : input.value;
      if (input.type === "number" || input.type === "range") value = Number(value);
      try { await updateSetting(path, value); } catch (_) {}
    }));
    $$("[data-overlay]").forEach((input) => input.addEventListener("change", async () => {
      let value = input.type === "checkbox" ? input.checked : input.value;
      if (input.type === "number" || input.type === "range") value = Number(value);
      await updateOverlay(input.dataset.overlay, value);
    }));
    $("#overlay-placements")?.addEventListener("click", (event) => {
      const button = event.target.closest("[data-overlay-configure]");
      if (button) invoke("open_widget_input", { id: button.dataset.overlayConfigure }).catch((error) => toast(errorMessage(error), "error"));
    });
    $("#overlay-components")?.addEventListener("click", async (event) => {
      const button = event.target.closest("[data-island-component]");
      if (!button) return;
      const id = button.dataset.islandComponent;
      const components = [...(state.settings?.island?.components || [])];
      const index = components.indexOf(id);
      if (index >= 0) {
        if (components.length === 1) { toast("至少保留一个灵动岛轮播组件", "error"); return; }
        components.splice(index, 1);
      }
      else components.push(id);
      try { await updateSetting("island.components", components); }
      catch (error) { toast(errorMessage(error), "error"); }
    });
    $("#overlay-show")?.addEventListener("click", async () => {
      try {
        if (state.settings?.island?.enabled === false) await updateSetting("island.enabled", true);
        state.overlays = await invoke("set_overlay_visibility", { visible: true });
        renderOverlaySettings();
      }
      catch (error) { toast(errorMessage(error), "error"); }
    });
    $("#overlay-hide")?.addEventListener("click", async () => {
      try { state.overlays = await invoke("set_overlay_visibility", { visible: false }); renderOverlaySettings(); }
      catch (error) { toast(errorMessage(error), "error"); }
    });
    $("#overlay-refresh-monitors")?.addEventListener("click", async () => {
      try { state.overlays = await invoke("refresh_overlay_monitors"); renderOverlaySettings(); toast("显示器已刷新"); }
      catch (error) { toast(errorMessage(error), "error"); }
    });
    $("#overlay-edit-desktop")?.addEventListener("click", () => updateOverlay("desktop", { enabled: true, editMode: true }));
    $("#overlay-finish-desktop")?.addEventListener("click", () => updateOverlay("desktop", { editMode: false }));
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
      const section = target === "music" ? "lyrics-music" : target === "automation" ? "notifications" : target === "plugins" ? "modules" : undefined;
      go(target === "music" || target === "plugins" ? "settings" : target, section);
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
      await loadSettingsSection(state.settingsSection).catch((error) => console.warn("设置运行时状态加载失败", error));
      if (window.__TAURI__?.event?.listen) {
        state.unlisten = await window.__TAURI__.event.listen("state-changed", () => refresh().catch(console.warn));
        await window.__TAURI__.event.listen("overlay-state-changed", (event) => {
          state.overlays = event.payload;
          renderOverlaySettings();
          renderOsd();
        });
      }
      setInterval(focusTick, 1000);
      setInterval(runtimeTick, 2000);
      $("#reminder-due").value = localDateTimeInput(Date.now() / 1000 + 300);
    } catch (error) {
      toast(`初始化失败：${errorMessage(error)}`, "error");
      $("#startup-notice").classList.remove("hidden");
      $("#startup-notice").innerHTML = `${icon("alert")}<div><strong>无法连接本地核心</strong><span>${escapeHtml(errorMessage(error))}</span></div>`;
    }
  }

  initialize();
})();
