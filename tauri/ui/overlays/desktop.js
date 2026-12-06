(() => {
  "use strict";
  const R = window.OverlayRuntime;
  const W = window.OverlayWidgets;
  if (!R || !W) throw new Error("overlay runtime 未加载");

  const surface = document.querySelector("#surface");
  const empty = document.querySelector("#empty");
  const toolbar = document.querySelector("#edit-toolbar");
  const catalog = document.querySelector("#catalog");
  const catalogList = document.querySelector("#catalog-list");
  const catalogSearch = document.querySelector("#catalog-search");
  const nodes = new Map();
  let catalogItems = [];
  let revision = 0;
  let drag = null;
  let renderedMonitor = "";

  const currentLabel = () => window.__TAURI__?.webviewWindow?.getCurrentWebviewWindow?.().label || "desktop-canvas";
  const currentMonitor = (state) => {
    const primary = state?.monitors?.find((monitor) => monitor.primary) || state?.monitors?.[0];
    if (currentLabel() === "desktop-canvas") return state?.monitors?.[0] || primary;
    const index = Number(currentLabel().split("-").pop()) || 0;
    return state?.monitors?.[index] || primary;
  };
  const scaleOf = (state) => Number(state?.state?.config?.desktop?.scale) || 1;
  const signature = (state, placement, edit) => JSON.stringify([
    placement.widgetType, placement.size, placement.style, placement.config, edit,
    placement.widgetType === "todos" ? state?.core?.todos : null,
    placement.widgetType === "focus" ? state?.core?.focus : null,
    placement.widgetType === "music" ? state?.state?.media : null,
    placement.widgetType === "system" ? state?.system : null,
    placement.widgetType === "battery" ? state?.battery : null,
    placement.widgetType === "today" ? [state?.core?.todos, state?.core?.focus, state?.reminders] : null,
    ["storage", "system-pro"].includes(placement.widgetType) ? state?.metrics : null,
    placement.widgetType === "focus-stats" ? state?.core?.focus : null,
    placement.widgetType === "wireless" ? state?.bluetooth : null,
    placement.widgetType === "schedule" ? [state?.reminders, Math.floor(Date.now() / 60000)] : null,
    placement.widgetType === "activity-rings" ? [state?.core?.focus, state?.core?.todos, state?.core?.settings?.focus] : null,
    placement.widgetType === "quick-dock" ? [state?.core?.focus, state?.state?.media] : null,
    placement.widgetType === "plugin" ? state?.plugins : null,
  ]);

  function contentFor(placement, state, edit) {
    return W.renderWidgetBody(placement.widgetType, placement, state, edit);
  }

  function hydrateWeather(node) {
    for (const element of node.querySelectorAll("[data-weather-location]")) {
      if (element.dataset.hydrated === "true") continue;
      element.dataset.hydrated = "true";
      const location = JSON.parse(element.dataset.weatherLocation);
      R.invoke("overlay_weather", { location }).then((result) => {
        if (!element.isConnected) return;
        const reading = result?.snapshot?.reading;
        if (!reading) throw new Error("天气接口未返回真实读数");
        const values = R.el("div", "weather-reading");
        values.append(R.el("div", "weather-temperature", `${reading.temperatureC}°`));
        values.append(R.el("div", "weather-condition", reading.condition || "实时天气"));
        const apparent = reading.apparentTemperatureC == null ? "—" : `${reading.apparentTemperatureC}°`;
        const humidity = reading.humidityPercent == null ? "—" : `${reading.humidityPercent}%`;
        const low = reading.lowC == null ? "—" : `${reading.lowC}°`;
        const high = reading.highC == null ? "—" : `${reading.highC}°`;
        values.append(R.el("div", "widget-subtle", `体感 ${apparent} · 湿度 ${humidity}`));
        values.append(R.el("div", "widget-subtle", `${low} – ${high} · ${result.provider}`));
        if (result.stale) values.append(R.el("div", "widget-subtle", "缓存读数（可能已过期）"));
        element.replaceChildren(R.el("div", "weather-city", reading.location?.city || location.city), ...values.children);
      }).catch((error) => {
        if (!element.isConnected) return;
        element.replaceChildren(R.el("div", "widget-unavailable", `天气读取失败：${error.message || error}`));
      });
    }
  }

  function createNode(placement, state, edit) {
    const node = R.el("article", `overlay-widget widget-shell widget-${placement.widgetType}`);
    node.dataset.widgetId = placement.id;
    const header = R.el("header", "widget-header");
    const title = R.el("span", "widget-title", placement.config?.title || W.widgetLabel(placement.widgetType));
    const provider = R.el("span", "widget-provider", W.REAL_WIDGETS.has(placement.widgetType) ? "真实数据" : "基础信息");
    header.append(title, provider);
    const body = R.el("div", "widget-body");
    body.append(contentFor(placement, state, edit));
    node.append(header, body);
    if (edit) {
      const configure = R.el("button", "widget-configure", "配置");
      configure.type = "button";
      configure.addEventListener("click", (event) => {
        event.stopPropagation();
        R.invoke("open_widget_input", { id: placement.id }).catch((error) => console.error(error));
      });
      node.append(configure);
      const resize = R.el("button", "widget-resize", "调整大小");
      resize.type = "button";
      resize.setAttribute("aria-label", `调整${W.widgetLabel(placement.widgetType)}大小`);
      resize.addEventListener("pointerdown", (event) => beginDrag(event, placement, node, true));
      node.append(resize);
    }
    node.addEventListener("pointerdown", (event) => beginDrag(event, placement, node, false));
    return node;
  }

  function beginDrag(event, placement, node, resizing) {
    if (drag || event.button !== 0) return;
    event.preventDefault();
    event.stopPropagation();
    node.setPointerCapture(event.pointerId);
    drag = {
      pointerId: event.pointerId, placement, node, resizing,
      startX: event.clientX, startY: event.clientY,
      x: placement.x, y: placement.y, width: placement.width, height: placement.height,
      scale: scaleOf(R.snapshot), moved: false,
    };
  }

  function moveDrag(event) {
    if (!drag || event.pointerId !== drag.pointerId) return;
    const dx = (event.clientX - drag.startX) / drag.scale;
    const dy = (event.clientY - drag.startY) / drag.scale;
    drag.moved ||= Math.abs(dx) + Math.abs(dy) > 2;
    if (drag.resizing) {
      drag.width = Math.max(120, Math.round(drag.width + dx));
      drag.height = Math.max(90, Math.round(drag.height + dy));
      drag.node.style.width = `${drag.width}px`;
      drag.node.style.height = `${drag.height}px`;
    } else {
      drag.x = Math.round(drag.x + dx);
      drag.y = Math.round(drag.y + dy);
      drag.node.style.left = `${drag.x}px`;
      drag.node.style.top = `${drag.y}px`;
    }
  }

  async function endDrag(event) {
    if (!drag || event.pointerId !== drag.pointerId) return;
    const finished = drag;
    drag = null;
    if (finished.node.hasPointerCapture(event.pointerId)) finished.node.releasePointerCapture(event.pointerId);
    if (!finished.moved) return;
    const patch = finished.resizing
      ? { width: finished.width, height: finished.height }
      : { x: finished.x, y: finished.y };
    try {
      await R.invoke("update_widget_placement", {
        id: finished.placement.id, patch, expectedRevision: revision,
      });
      await R.refresh();
    } catch (error) {
      console.error("保存组件位置失败", error);
      R.refresh().catch(() => {});
    }
  }

  function renderCatalog(state) {
    const monitor = currentMonitor(state);
    catalogList.replaceChildren();
    const query = catalogSearch.value.trim().toLowerCase();
    for (const item of catalogItems) {
      if (query && !`${item.id} ${item.name} ${item.description}`.toLowerCase().includes(query)) continue;
      const button = R.el("button", "catalog-item", item.name);
      button.type = "button";
      button.title = item.description;
      button.addEventListener("click", async () => {
        button.disabled = true;
        try {
          const id = `${item.id}-${Date.now()}`;
          const count = state?.state?.placements?.length || 0;
          await R.invoke("create_widget_placement", {
            expectedRevision: revision,
            input: {
              id, widgetType: item.id, monitor: monitor?.id || "", x: 32 + (count % 5) * 36,
              y: 32 + (count % 5) * 36, size: item.defaultSize || "small", config: {},
            },
          });
          await R.invoke("open_widget_input", { id });
          catalog.hidden = true;
        } catch (error) {
          console.error("添加组件失败", error);
          button.disabled = false;
        }
      });
      catalogList.append(button);
    }
  }

  async function setEdit(edit) {
    await R.invoke("update_overlay_config", {
      patch: { desktop: { editMode: edit } }, expectedRevision: revision,
    });
    await R.refresh();
  }

  function render(state) {
    revision = state?.revision || 0;
    const config = state?.state?.config?.desktop || {};
    const edit = Boolean(config.editMode && config.enabled);
    document.body.dataset.edit = String(edit);
    const scale = scaleOf(state);
    surface.style.setProperty("--desktop-scale", scale);
    toolbar.hidden = !edit;
    const monitor = currentMonitor(state);
    const monitorId = monitor?.id || "";
    if (monitorId !== renderedMonitor) {
      for (const node of nodes.values()) node.remove();
      nodes.clear();
      renderedMonitor = monitorId;
    }
    const placements = (state?.state?.placements || []).filter((placement) => placement.monitor === monitor?.id);
    empty.hidden = !edit || placements.length > 0;
    const ids = new Set(placements.map((placement) => placement.id));
    for (const [id, node] of nodes) {
      if (!ids.has(id)) {
        node.remove();
        nodes.delete(id);
      }
    }
    for (const placement of placements) {
      let node = nodes.get(placement.id);
      if (!node) {
        node = createNode(placement, state, edit);
        nodes.set(placement.id, node);
        surface.append(node);
      }
      node.style.left = `${placement.x}px`;
      node.style.top = `${placement.y}px`;
      node.style.width = `${placement.width}px`;
      node.style.height = `${placement.height}px`;
      node.style.setProperty("--widget-scale", scale);
      const nextSignature = signature(state, placement, edit);
      if (node.dataset.contentSignature !== nextSignature) {
        node.dataset.contentSignature = nextSignature;
        const body = node.querySelector(".widget-body");
        body.replaceChildren(contentFor(placement, state, edit));
      }
      if (node.dataset.editMode !== String(edit)) {
        node.dataset.editMode = String(edit);
        const replacement = createNode(placement, state, edit);
        replacement.style.left = `${placement.x}px`;
        replacement.style.top = `${placement.y}px`;
        replacement.style.width = `${placement.width}px`;
        replacement.style.height = `${placement.height}px`;
        replacement.style.setProperty("--widget-scale", scale);
        replacement.dataset.contentSignature = nextSignature;
        node.replaceWith(replacement);
        nodes.set(placement.id, replacement);
        node = replacement;
      }
      hydrateWeather(node);
    }
    const primary = state?.monitors?.find((item) => item.primary) || state?.monitors?.[0];
    if (catalog.hidden === false && monitor?.id !== primary?.id) catalog.hidden = true;
    if (edit && catalog.hidden === false) renderCatalog(state);
  }

  document.querySelector("#catalog-toggle").addEventListener("click", () => {
    catalog.hidden = !catalog.hidden;
    if (!catalog.hidden) renderCatalog(R.snapshot);
  });
  document.querySelector("#catalog-close").addEventListener("click", () => { catalog.hidden = true; });
  catalogSearch.addEventListener("input", () => renderCatalog(R.snapshot));
  document.querySelector("#edit-done").addEventListener("click", () => setEdit(false).catch(console.error));
  document.addEventListener("pointermove", moveDrag);
  document.addEventListener("pointerup", endDrag);
  document.addEventListener("pointercancel", endDrag);
  document.addEventListener("overlay-clock", () => {
    for (const node of nodes.values()) {
      if (!node.querySelector("[data-clock]")) continue;
      const placement = R.snapshot?.state?.placements?.find((item) => item.id === node.dataset.widgetId);
      if (placement) node.querySelector(".widget-body").replaceChildren(contentFor(placement, R.snapshot, Boolean(R.snapshot?.state?.config?.desktop?.editMode)));
    }
  });

  R.start(render).then(async () => {
    try {
      const items = await R.invoke("get_widget_catalog");
      catalogItems = Array.isArray(items) ? items : [];
    } catch (error) {
      console.error("读取组件目录失败", error);
    }
  });
})();
