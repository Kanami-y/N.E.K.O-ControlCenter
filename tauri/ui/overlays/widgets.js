(() => {
  "use strict";
  const R = window.OverlayRuntime;
  if (!R) throw new Error("OverlayRuntime 未加载");

  const WIDGETS = {
    clock: ["时钟", "让时间，慢慢走"],
    calendar: ["日历", "今天，也值得期待"],
    todos: ["待办", "给重要的小事一个位置"],
    focus: ["专注计时", "留一段时间给自己"],
    music: ["音乐", "让喜欢的歌近一点"],
    system: ["系统状态", "电脑的状态，一眼知晓"],
    note: ["便签", "随手记下，不必打开另一个窗口"],
    anniversary: ["纪念日倒数", "让重要的日子一直在眼前"],
    weather: ["天气", "抬眼看看城市的天气"],
    today: ["今日概览", "今天的安排与正在进行的事"],
    battery: ["电量", "电量与供电状态，清楚可见"],
    storage: ["存储空间", "为文件留出一点余地"],
    "world-clock": ["世界时钟", "把远方的时间放在身边"],
    launcher: ["快捷启动", "常用程序、文件夹和网页，一点即达"],
    "focus-stats": ["专注统计", "把投入的时间，慢慢积累起来"],
    wireless: ["无线设备电量", "已连接的耳机、鼠标和键盘电量"],
    schedule: ["日程倒计时", "距离下一件重要的事，还有多久"],
    "screen-time": ["用机时长", "看看今天与过去一周的用机时长"],
    "photo-frame": ["拍立得相框", "把喜欢的桌搭图或回忆摆在桌面"],
    dropzone: ["文件暂存台", "拖放文件集中暂存，随手取用整理"],
    "system-pro": ["性能探针 Pro", "CPU、内存、磁盘与网络真实指标；不提供 GPU 或吞吐波形"],
    "analog-clock": ["模拟表盘", "精工表盘刻度与经典橙色秒针"],
    "activity-rings": ["效率三环", "专注、待办与活跃度同心进度三环"],
    "quick-dock": ["快捷控制", "控制中心风格的专注、播控与待办快捷磁贴"],
    quote: ["杂志日签", "极简杂志大留白排版，点击切换灵感语录"],
    "app-folder": ["应用文件夹", "四宫格或九宫格收纳常用应用，一点即开"],
    plugin: ["数据插件", "只读展示本地数据插件的声明式桌面视图，不执行脚本"],
  };
  const REAL_WIDGETS = new Set([
    "clock", "calendar", "todos", "focus", "music", "system", "note", "anniversary", "weather",
    "today", "battery", "storage", "world-clock", "launcher", "focus-stats", "wireless", "schedule",
    "photo-frame", "system-pro", "analog-clock", "activity-rings", "quick-dock", "quote", "app-folder",
    "dropzone", "plugin",
  ]);
  const widgetLabel = (type) => WIDGETS[type]?.[0] || type;
  const widgetDescription = (type) => WIDGETS[type]?.[1] || "";

  function unavailable(message) {
    const node = R.el("div", "widget-unavailable", message || "平台数据尚未接入");
    node.setAttribute("role", "status");
    return node;
  }

  function button(label, className, onClick) {
    const node = R.el("button", className, label);
    node.type = "button";
    node.addEventListener("click", (event) => {
      event.stopPropagation();
      Promise.resolve(onClick()).catch((error) => console.error("overlay action failed", error));
    });
    return node;
  }

  function clockWidget(placement) {
    const config = placement.config || {};
    const showSeconds = config.showSeconds !== false;
    const time = R.el("div", "widget-clock", R.formatTime(new Date(), showSeconds));
    time.dataset.clock = String(showSeconds);
    const date = R.el("div", "widget-subtle", new Intl.DateTimeFormat("zh-CN", { month: "long", day: "numeric", weekday: "short" }).format(new Date()));
    const wrapper = R.el("div", "widget-clock-wrap");
    wrapper.append(time, date);
    return wrapper;
  }

  function todosWidget(state, placement, interactive) {
    const config = placement.config || {};
    const items = R.todoItems(state).slice(0, Math.max(1, Math.min(10, Number(config.maxItems) || 4)));
    const list = R.el("div", "widget-todo-list");
    if (!items.length) list.append(R.el("div", "widget-subtle", "今天还没有待办"));
    for (const item of items) {
      const row = R.el("div", `widget-todo-row${item.done ? " is-done" : ""}`);
      row.append(R.el("span", "widget-todo-mark", item.done ? "✓" : "○"), R.el("span", "widget-todo-text", item.title));
      if (interactive) row.append(button(item.done ? "恢复" : "完成", "widget-mini-button", () => R.toggleTodo(item.id)));
      list.append(row);
    }
    return list;
  }

  function focusWidget(state, interactive) {
    const focus = R.currentFocus(state);
    const idleMinutes = R.configuredFocusMinutes("focus");
    const value = R.el("div", "widget-focus-value", focus ? R.formatRemaining(focus.remaining_seconds) : R.formatRemaining(idleMinutes * 60));
    value.dataset.focusValue = focus ? "active" : "idle";
    const label = R.el("div", "widget-subtle", focus
      ? `${focus.mode === "short-break" ? "短休息" : focus.mode === "long-break" ? "长休息" : "专注"} · ${focus.status}`
      : `准备开始 ${idleMinutes} 分钟专注`);
    const wrapper = R.el("div", "widget-focus");
    wrapper.append(value, label);
    if (interactive) {
      const controls = R.el("div", "widget-controls");
      if (!focus) controls.append(button("开始", "widget-mini-button", () => R.focusStart()));
      else if (focus.status === "running") controls.append(button("暂停", "widget-mini-button", R.focusPause));
      else controls.append(button("继续", "widget-mini-button", R.focusResume), button("停止", "widget-mini-button", R.focusStop));
      wrapper.append(controls);
    }
    return wrapper;
  }

  function musicWidget(state, interactive) {
    const media = R.currentMedia(state);
    if (!media) return unavailable(window.OverlayWidgets?.snapshot?.()?.state?.media?.message || "未检测到可用播放器");
    const wrapper = R.el("div", "widget-music");
    wrapper.append(R.el("div", "widget-music-title", media.title || "未知曲目"), R.el("div", "widget-subtle", media.artist || "未知艺术家"));
    wrapper.append(R.el("div", "widget-status", media.status === "playing" ? "正在播放" : media.status === "paused" ? "已暂停" : media.status));
    if (interactive) {
      const controls = R.el("div", "widget-controls");
      controls.append(
        button("上一首", "widget-mini-button", () => R.mediaControl("previous")),
        button(media.status === "playing" ? "暂停" : "播放", "widget-mini-button", () => R.mediaControl("play-pause")),
        button("下一首", "widget-mini-button", () => R.mediaControl("next")),
      );
      wrapper.append(controls);
    }
    return wrapper;
  }

  function systemWidget(state) {
    const system = state?.system || {};
    if (!system.available) return unavailable(system.message);
    const rows = [["系统", system.os], ["架构", system.arch], ["逻辑核心", system.logical_cores ?? system.logicalCores], ["主机", system.hostname || "未提供"]];
    const list = R.el("div", "widget-keyvalues");
    for (const [key, value] of rows) {
      const row = R.el("div", "widget-keyvalue");
      row.append(R.el("span", "widget-key", key), R.el("span", "widget-value", value));
      list.append(row);
    }
    return list;
  }

  function batteryWidget(state) {
    const battery = state?.battery || {};
    if (!battery.available) return unavailable(battery.message);
    const wrapper = R.el("div", "widget-battery");
    wrapper.append(R.el("div", "widget-battery-value", `${battery.percent}%`));
    const track = R.el("div", "widget-battery-track");
    track.append(R.el("span", "widget-battery-fill"));
    track.style.setProperty("--battery-level", `${Math.max(0, Math.min(100, battery.percent))}%`);
    wrapper.append(track, R.el("div", "widget-subtle", battery.charging ? "正在充电" : battery.status || "使用电池"));
    return wrapper;
  }

  function weatherWidget(placement) {
    const config = placement.config || {};
    const location = config.location && typeof config.location === "object" ? config.location : config;
    const city = typeof location.city === "string" ? location.city.trim() : "";
    const latitude = typeof location.latitude === "number" ? location.latitude : Number.NaN;
    const longitude = typeof location.longitude === "number" ? location.longitude : Number.NaN;
    if (!city || !Number.isFinite(latitude) || !Number.isFinite(longitude) || Math.abs(latitude) > 90 || Math.abs(longitude) > 180) {
      return unavailable("在组件高级配置中设置 location：{ city, latitude, longitude }");
    }
    const wrapper = R.el("div", "widget-weather");
    wrapper.dataset.weatherLocation = JSON.stringify({ city, latitude, longitude });
    wrapper.append(R.el("div", "weather-loading", "正在读取真实天气…"), R.el("div", "weather-city", city));
    return wrapper;
  }

  function keyValues(rows) {
    const list = R.el("div", "widget-keyvalues");
    for (const [key, value] of rows) {
      const row = R.el("div", "widget-keyvalue");
      row.append(R.el("span", "widget-key", key), R.el("span", "widget-value", value));
      list.append(row);
    }
    return list;
  }

  function calendarWidget() {
    const now = new Date();
    const wrapper = R.el("div", "widget-calendar");
    wrapper.dataset.clock = "false";
    wrapper.append(
      R.el("div", "widget-calendar-day", String(now.getDate()).padStart(2, "0")),
      R.el("div", "widget-subtle", new Intl.DateTimeFormat("zh-CN", { month: "long", year: "numeric", weekday: "long" }).format(now)),
    );
    return wrapper;
  }

  function todayWidget(state) {
    const todos = R.todoItems(state);
    const remaining = todos.filter((item) => !item.done).length;
    const focus = state?.core?.focus || {};
    const date = new Date().toLocaleDateString("sv-SE");
    const focusMinutes = Math.round((focus.focus_seconds_by_day?.[date] || 0) / 60);
    const goal = Number(state?.core?.settings?.focus?.daily_goal_minutes) || 0;
    const next = (state?.reminders?.items || []).filter((item) => ["scheduled", "snoozed"].includes(item.status)).sort((a, b) => String(a.dueAt).localeCompare(String(b.dueAt)))[0];
    return keyValues([
      ["待办", `${remaining} 项待完成`],
      ["专注", `${focusMinutes} 分钟${goal ? ` / 目标 ${goal}` : ""}`],
      ["下一日程", next?.title || "暂无日程"],
    ]);
  }

  function storageWidget(state) {
    const disks = state?.metrics?.disks || [];
    if (!disks.length) return unavailable(state?.metrics?.message || "当前平台未提供磁盘数据");
    const disk = disks[0];
    const total = Number(disk.totalBytes) || 0;
    const available = Number(disk.availableBytes) || 0;
    const used = Math.max(0, total - available);
    const wrapper = R.el("div", "widget-storage");
    wrapper.append(R.el("div", "widget-focus-value", `${(used / Math.max(1, total) * 100).toFixed(0)}%`));
    const track = R.el("div", "widget-battery-track");
    track.append(R.el("span", "widget-battery-fill"));
    track.style.setProperty("--battery-level", `${used / Math.max(1, total) * 100}%`);
    wrapper.append(track, R.el("div", "widget-subtle", `${disk.mountPoint || disk.name} · 可用 ${(available / 1024 ** 3).toFixed(1)} GB`));
    return wrapper;
  }

  function worldClockWidget(placement) {
    const configured = Array.isArray(placement.config?.timezones) ? placement.config.timezones : [];
    const zones = configured.length ? configured : [Intl.DateTimeFormat().resolvedOptions().timeZone, "UTC"];
    const wrapper = R.el("div", "widget-world-clock");
    wrapper.dataset.clock = "false";
    for (const zone of zones.slice(0, 4)) {
      try {
        wrapper.append(R.el("div", "widget-world-time", new Intl.DateTimeFormat("zh-CN", { timeZone: zone, hour: "2-digit", minute: "2-digit" }).format(new Date())));
        wrapper.append(R.el("div", "widget-subtle", zone));
      } catch { wrapper.append(R.el("div", "widget-unavailable", `无效时区：${zone}`)); }
    }
    return wrapper;
  }

  function configuredLinks(placement, interactive, emptyMessage) {
    const items = Array.isArray(placement.config?.items) ? placement.config.items : [];
    if (!items.length) return unavailable(emptyMessage);
    const wrapper = R.el("div", "widget-links");
    for (const item of items.slice(0, 9)) {
      const target = typeof item === "string" ? item : item.target || item.path || item.url;
      const label = typeof item === "string" ? item : item.label || item.name || target;
      if (!target) continue;
      const row = R.el("div", "widget-link-row");
      row.append(R.el("span", "widget-link-label", label || target));
      if (interactive) row.append(button("打开", "widget-mini-button", () => R.invoke("overlay_open_target", { target })));
      else row.append(R.el("span", "widget-subtle", "编辑模式可打开"));
      wrapper.append(row);
    }
    return wrapper;
  }

  function focusStatsWidget(state) {
    const focus = state?.core?.focus || {};
    const days = Object.entries(focus.focus_seconds_by_day || {}).sort(([a], [b]) => b.localeCompare(a)).slice(0, 5);
    const totalMinutes = Math.round(days.reduce((sum, [, seconds]) => sum + Number(seconds || 0), 0) / 60);
    const wrapper = R.el("div", "widget-focus-stats");
    wrapper.append(R.el("div", "widget-focus-value", `${totalMinutes} 分钟`), R.el("div", "widget-subtle", `完成 ${focus.completed_focus_sessions || 0} 次专注`));
    wrapper.append(keyValues(days.map(([day, seconds]) => [day.slice(5), `${Math.round(Number(seconds || 0) / 60)} 分钟`])));
    return wrapper;
  }

  function wirelessWidget(state) {
    const items = state?.bluetooth?.items || [];
    if (state?.bluetooth?.availability === "unavailable") return unavailable(state.bluetooth.message || "当前平台未提供无线设备数据");
    if (!items.length) return unavailable("当前没有已配对或已连接的无线设备");
    return keyValues(items.slice(0, 6).map((item) => [item.name || item.address, item.batteryPercent != null ? `${Math.round(item.batteryPercent)}%` : item.connected ? "已连接" : "未连接"]));
  }

  function scheduleWidget(state) {
    const now = Date.now();
    const next = (state?.reminders?.items || []).filter((item) => ["scheduled", "snoozed"].includes(item.status)).map((item) => ({ ...item, due: Date.parse(item.snoozeUntil || item.dueAt) })).filter((item) => Number.isFinite(item.due) && item.due >= now).sort((a, b) => a.due - b.due)[0];
    if (!next) return unavailable("暂无即将到来的日程");
    const seconds = Math.max(0, Math.floor((next.due - now) / 1000));
    const remaining = seconds >= 86400 ? `${Math.floor(seconds / 86400)} 天 ${Math.floor(seconds % 86400 / 3600)} 小时` : seconds >= 3600 ? `${Math.floor(seconds / 3600)} 小时 ${Math.floor(seconds % 3600 / 60)} 分` : `${Math.floor(seconds / 60)} 分钟`;
    const wrapper = R.el("div", "widget-schedule");
    wrapper.append(R.el("div", "widget-focus-value", remaining), R.el("div", "widget-music-title", next.title));
    return wrapper;
  }

  function anniversaryWidget(placement) {
    const dates = Array.isArray(placement.config?.dates) ? placement.config.dates : [];
    if (!dates.length) return unavailable("在高级配置中设置 dates：[{ label, date }]");
    const wrapper = R.el("div", "widget-anniversary");
    const now = new Date();
    for (const item of dates.slice(0, 3)) {
      const date = new Date(`${item.date}T00:00:00`);
      if (!Number.isFinite(date.getTime())) continue;
      let next = new Date(now.getFullYear(), date.getMonth(), date.getDate());
      if (next < new Date(now.getFullYear(), now.getMonth(), now.getDate())) next = new Date(now.getFullYear() + 1, date.getMonth(), date.getDate());
      const days = Math.ceil((next - new Date(now.getFullYear(), now.getMonth(), now.getDate())) / 86400000);
      wrapper.append(R.el("div", "widget-link-row", `${item.label || "纪念日"} · ${days} 天`));
    }
    return wrapper;
  }

  function systemProWidget(state) {
    const metrics = state?.metrics || {};
    if (metrics.availability === "unavailable") return unavailable(metrics.message || "当前平台未提供性能指标");
    const cpu = metrics.cpuUsagePercent;
    const memory = metrics.memoryTotalBytes ? (Number(metrics.memoryUsedBytes || 0) / metrics.memoryTotalBytes * 100) : null;
    return keyValues([
      ["CPU", cpu == null ? "未提供" : `${cpu.toFixed(0)}%`],
      ["内存", memory == null ? "未提供" : `${memory.toFixed(0)}%`],
      ["运行", metrics.uptimeSeconds == null ? "未提供" : `${Math.floor(metrics.uptimeSeconds / 3600)} 小时`],
      ["网卡", `${(metrics.networks || []).length} 个`],
    ]);
  }

  function analogClockWidget() {
    const now = new Date();
    const face = R.el("div", "analog-face");
    face.dataset.clock = "true";
    for (let index = 0; index < 12; index += 1) {
      const tick = R.el("span", "analog-tick");
      tick.style.transform = `rotate(${index * 30}deg)`;
      face.append(tick);
    }
    const hand = (className, degrees) => {
      const node = R.el("span", className);
      node.style.transform = `rotate(${degrees}deg)`;
      face.append(node);
    };
    hand("analog-hour", (now.getHours() % 12 + now.getMinutes() / 60) * 30);
    hand("analog-minute", now.getMinutes() * 6);
    hand("analog-second", now.getSeconds() * 6);
    face.append(R.el("span", "analog-pin"));
    return face;
  }

  function activityRingsWidget(state) {
    const focus = state?.core?.focus || {};
    const date = new Date().toLocaleDateString("sv-SE");
    const goal = Math.max(1, Number(state?.core?.settings?.focus?.daily_goal_minutes) || 120) * 60;
    const focusRatio = Math.min(1, (focus.focus_seconds_by_day?.[date] || 0) / goal);
    const todos = R.todoItems(state);
    const done = todos.filter((item) => item.done).length;
    const todoRatio = todos.length ? done / todos.length : 0;
    const wrapper = R.el("div", "activity-rings");
    wrapper.append(
      R.el("div", "activity-ring ring-focus"),
      R.el("div", "activity-ring ring-todos"),
      R.el("div", "activity-ring ring-goal"),
      R.el("div", "activity-ring-label", `专注 ${Math.round(focusRatio * 100)}% · 待办 ${Math.round(todoRatio * 100)}%`),
    );
    wrapper.style.setProperty("--ring-focus", `${focusRatio * 360}deg`);
    wrapper.style.setProperty("--ring-todos", `${todoRatio * 360}deg`);
    wrapper.style.setProperty("--ring-goal", `${Math.min(1, done / Math.max(1, Number(state?.core?.settings?.focus?.daily_goal_minutes) || 12)) * 360}deg`);
    return wrapper;
  }

  function quickDockWidget(state, interactive) {
    const wrapper = R.el("div", "widget-quick-dock");
    const focus = R.currentFocus(state);
    const actions = [
      ["专注", focus?.status === "running" ? R.focusPause : focus ? R.focusResume : () => R.focusStart()],
      ["播控", () => R.mediaControl("play-pause")],
      ["待办", () => {
        const item = R.todoItems(state).find((todo) => !todo.done);
        return item ? R.toggleTodo(item.id) : Promise.reject(new Error("没有待完成的待办"));
      }],
    ];
    for (const [label, action] of actions) wrapper.append(button(label, "widget-dock-button", action));
    if (!interactive) wrapper.append(R.el("div", "widget-subtle", "编辑模式可操作"));
    return wrapper;
  }

  function quoteWidget(placement) {
    const custom = Array.isArray(placement.config?.quotes) ? placement.config.quotes.filter((item) => typeof item === "string" && item.trim()) : [];
    const quotes = custom.length ? custom : ["把重要的小事，放在眼前。", "慢一点，也是在向前。", "留一段时间，给自己。"];
    const index = Math.floor(Date.now() / 86400000) % quotes.length;
    return R.el("div", "widget-quote", quotes[index]);
  }

  function photoWidget(placement) {
    const path = placement.config?.imagePath;
    if (typeof path !== "string" || !path.trim()) return unavailable("在高级配置中设置 imagePath 为本地图片绝对路径");
    const src = window.__TAURI__?.core?.convertFileSrc ? window.__TAURI__.core.convertFileSrc(path) : path;
    const image = R.el("img", "widget-photo");
    image.src = src;
    image.alt = "用户配置的桌面图片";
    image.addEventListener("error", () => image.replaceWith(unavailable("图片无法读取，请检查路径与权限")));
    return image;
  }

  function screenTimeWidget(placement) {
    const wrapper = R.el("div", "widget-screen-time");
    const samples = Array.isArray(placement.config?.samples) ? placement.config.samples : [];
    if (!samples.length) return unavailable("系统级用机时长尚未接入；此处仅预览配置数据。");
    const today = samples.find((sample) => sample?.label === "今天")?.minutes;
    const total = samples.reduce((sum, sample) => sum + (Number(sample?.minutes) || 0), 0);
    wrapper.append(
      R.el("div", "widget-metric", `${Number(today) || 0}m`),
      R.el("div", "widget-subtle", `已记录 ${Number(total) || 0} 分钟`),
    );
    if (!samples.length) wrapper.append(R.el("div", "widget-subtle", "系统级用机时长需平台授权；接入后显示真实记录。"));
    return wrapper;
  }

  function dropzoneWidget(placement, interactive) {
    const wrapper = R.el("div", "widget-dropzone");
    const files = Array.isArray(placement.config?.files) ? placement.config.files : [];
    const acceptPaths = (paths) => {
      if (!interactive || !paths.length) return;
      const nextFiles = [...files, ...paths.map((path) => ({ path }))];
      Promise.resolve(R.updateWidgetPlacement(placement.id, { ...(placement.config || {}), files: nextFiles }))
        .then(() => wrapper.append(R.el("div", "widget-subtle", `已暂存 ${paths.length} 个文件`)))
        .catch((error) => wrapper.append(R.el("div", "widget-subtle", `暂存失败：${error.message || error}`)));
    };
    wrapper.addEventListener("dragover", (event) => {
      if (!interactive) return;
      event.preventDefault();
      wrapper.classList.add("is-drag-over");
    });
    wrapper.addEventListener("dragleave", () => wrapper.classList.remove("is-drag-over"));
    wrapper.addEventListener("drop", (event) => {
      if (!interactive) return;
      event.preventDefault();
      wrapper.classList.remove("is-drag-over");
      const paths = event.detail?.paths || [...(event.dataTransfer?.files || [])].map((file) => file.path).filter(Boolean);
      acceptPaths(paths);
    });
    wrapper.addEventListener("overlay-files-dropped", (event) => acceptPaths(event.detail?.paths || []));
    if (!files.length) wrapper.append(R.el("div", "widget-subtle", "拖放文件到这里集中暂存。"));
    for (const file of files) {
      const item = typeof file === "string" ? { path: file } : file;
      if (!item?.path) continue;
      const row = R.el("div", "widget-dropzone-file");
      row.append(R.el("span", "widget-dropzone-name", item.name || item.path.split(/[\\/]/).pop() || item.path));
      if (interactive) row.append(button("打开", "widget-small-button", () => R.openPath(item.path)));
      wrapper.append(row);
    }
    return wrapper;
  }

  function renderWidgetBody(type, placement, state, interactive) {
    const config = placement.config || {};
    if (type === "clock") return clockWidget(placement);
    if (type === "todos") return todosWidget(state, placement, interactive);
    if (type === "focus") return focusWidget(state, interactive);
    if (type === "music") return musicWidget(state, interactive);
    if (type === "note") return R.el("div", "widget-note", typeof config.text === "string" && config.text.trim() ? config.text : "在编辑模式中打开配置，写下这一刻。");
    if (type === "system") return systemWidget(state);
    if (type === "battery") return batteryWidget(state);
    if (type === "weather") return weatherWidget(placement);
    if (type === "calendar") return calendarWidget();
    if (type === "today") return todayWidget(state);
    if (type === "storage") return storageWidget(state);
    if (type === "world-clock") return worldClockWidget(placement);
    if (type === "launcher") return configuredLinks(placement, interactive, "在高级配置中设置 items：[{ label, target }]");
    if (type === "app-folder") return configuredLinks(placement, interactive, "在高级配置中设置 items：[{ label, target }]");
    if (type === "focus-stats") return focusStatsWidget(state);
    if (type === "wireless") return wirelessWidget(state);
    if (type === "schedule") return scheduleWidget(state);
    if (type === "anniversary") return anniversaryWidget(placement);
    if (type === "system-pro") return systemProWidget(state);
    if (type === "analog-clock") return analogClockWidget();
    if (type === "activity-rings") return activityRingsWidget(state);
    if (type === "quick-dock") return quickDockWidget(state, interactive);
    if (type === "quote") return quoteWidget(placement);
    if (type === "photo-frame") return photoWidget(placement);
    if (type === "screen-time") return screenTimeWidget(placement);
    if (type === "dropzone") return dropzoneWidget(placement, interactive);
    if (type === "plugin") return pluginWidget(placement, state);
    const wrapper = R.el("div", "widget-basic");
    wrapper.append(R.el("div", "widget-basic-badge", "基础信息"), unavailable("平台数据尚未接入；保留真实目录与配置，不生成演示指标。"));
    return wrapper;
  }

  function pluginWidget(placement, state) {
    const id = placement.config?.pluginId;
    if (typeof id !== "string" || !id.trim()) {
      return unavailable("在高级配置中设置 pluginId 为已启用数据插件的 ID。");
    }
    const plugin = state?.plugins?.plugins?.find((item) => item.id === id);
    if (!plugin) return unavailable("未找到已启用的数据插件，或插件已被移除。");
    const wrapper = R.el("div", "widget-plugin");
    if (plugin.error) wrapper.append(R.el("div", "widget-plugin-error", plugin.error));
    const blocks = Array.isArray(plugin.blocks) ? plugin.blocks : [];
    if (!blocks.length && !plugin.error) wrapper.append(unavailable("该插件没有声明桌面视图。"));
    for (const block of blocks.slice(0, 64)) {
      if (!block || typeof block !== "object") continue;
      if (block.type === "text" && typeof block.text === "string") wrapper.append(R.el("p", "widget-plugin-text", block.text));
      else if (block.type === "metric" && typeof block.label === "string" && Number.isFinite(block.value)) {
        const row = R.el("div", "widget-plugin-metric");
        row.append(R.el("span", "widget-plugin-label", block.label), R.el("strong", "widget-plugin-value", `${block.value}${typeof block.unit === "string" ? block.unit : ""}`));
        wrapper.append(row);
      } else if (block.type === "progress" && typeof block.label === "string" && Number.isFinite(block.value) && Number.isFinite(block.max) && block.max > 0) {
        const row = R.el("div", "widget-plugin-progress");
        const ratio = Math.min(1, Math.max(0, block.value / block.max));
        row.append(R.el("span", "widget-plugin-label", block.label), R.el("span", "widget-plugin-value", `${block.value} / ${block.max}${typeof block.unit === "string" ? block.unit : ""}`));
        const track = R.el("div", "widget-plugin-track");
        track.append(R.el("div", "widget-plugin-fill"));
        track.firstChild.style.width = `${ratio * 100}%`;
        row.append(track);
        wrapper.append(row);
      } else if (block.type === "divider") wrapper.append(R.el("hr", "widget-plugin-divider"));
    }
    return wrapper;
  }

  function configTitle(placement) {
    const custom = placement.config?.title;
    return typeof custom === "string" && custom.trim() ? custom.trim() : widgetLabel(placement.widgetType);
  }

  function renderWidget(placement, state, interactive = false) {
    const type = placement.widgetType;
    const root = R.el("article", `overlay-widget widget-${type}`);
    root.dataset.widgetId = placement.id;
    root.dataset.widgetType = type;
    root.style.left = `${placement.x}px`;
    root.style.top = `${placement.y}px`;
    root.style.width = `${placement.width}px`;
    root.style.height = `${placement.height}px`;
    root.style.setProperty("--widget-scale", state?.state?.config?.desktop?.scale || 1);
    const header = R.el("header", "widget-header");
    header.append(R.el("span", "widget-title", configTitle(placement)), R.el("span", "widget-provider", REAL_WIDGETS.has(type) ? "真实数据" : "基础信息"));
    const body = R.el("div", "widget-body");
    body.append(renderWidgetBody(type, placement, state, interactive));
    root.append(header, body);
    return root;
  }

  window.OverlayWidgets = { WIDGETS, REAL_WIDGETS, widgetLabel, widgetDescription, renderWidgetBody, renderWidget };
})();
