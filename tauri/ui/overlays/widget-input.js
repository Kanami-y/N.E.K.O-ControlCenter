(() => {
  "use strict";
  const R = window.OverlayRuntime;
  const W = window.OverlayWidgets;
  if (!R || !W) throw new Error("overlay runtime 未加载");
  const form = document.querySelector("#config-form");
  const title = document.querySelector("#widget-title");
  const type = document.querySelector("#widget-type");
  const size = document.querySelector("#widget-size");
  const monitor = document.querySelector("#widget-monitor");
  const x = document.querySelector("#widget-x");
  const y = document.querySelector("#widget-y");
  const width = document.querySelector("#widget-width");
  const height = document.querySelector("#widget-height");
  const caption = document.querySelector("#widget-caption");
  const note = document.querySelector("#widget-note");
  const noteField = document.querySelector("#note-field");
  const advanced = document.querySelector("#advanced-config");
  const config = document.querySelector("#widget-config");
  const message = document.querySelector("#message");
  let renderedId = null;
  let revision = 0;

  for (const [id, label] of Object.entries(W.WIDGETS)) {
    const option = R.el("option", "", label);
    option.value = id;
    type.append(option);
  }

  function fill(state, placement) {
    renderedId = placement.id;
    title.textContent = W.widgetLabel(placement.widgetType);
    type.value = placement.widgetType;
    size.value = placement.size;
    monitor.replaceChildren();
    for (const item of state.monitors || []) {
      const option = R.el("option", "", `${item.label}${item.primary ? " · 主显示器" : ""}`);
      option.value = item.id;
      monitor.append(option);
    }
    monitor.value = placement.monitor || state.monitors?.find((item) => item.primary)?.id || state.monitors?.[0]?.id || "";
    x.value = Math.round(placement.x);
    y.value = Math.round(placement.y);
    width.value = Math.round(placement.width);
    height.value = Math.round(placement.height);
    const value = placement.config && typeof placement.config === "object" ? placement.config : {};
    caption.value = typeof value.title === "string" ? value.title : "";
    note.value = typeof value.text === "string" ? value.text : "";
    noteField.hidden = placement.widgetType !== "note";
    config.value = JSON.stringify(value, null, 2);
    advanced.open = false;
    message.textContent = "";
  }

  function close() {
    R.invoke("close_widget_input").catch((error) => console.error(error));
  }

  form.addEventListener("submit", async (event) => {
    event.preventDefault();
    message.textContent = "";
    try {
      let value;
      try { value = JSON.parse(config.value || "{}"); }
      catch { throw new Error("高级配置不是有效 JSON"); }
      if (!value || typeof value !== "object" || Array.isArray(value)) throw new Error("组件配置必须是 JSON 对象");
      if (caption.value.trim()) value.title = caption.value.trim();
      else delete value.title;
      if (type.value === "note") value.text = note.value;
      await R.invoke("update_widget_placement", {
        id: renderedId,
        expectedRevision: revision,
        patch: {
          widgetType: type.value, size: size.value, monitor: monitor.value,
          x: Number(x.value), y: Number(y.value), width: Number(width.value), height: Number(height.value),
          config: value,
        },
      });
      await close();
      await R.refresh();
    } catch (error) {
      message.textContent = String(error?.message || error);
    }
  });

  document.querySelector("#delete").addEventListener("click", async () => {
    try {
      await R.invoke("delete_widget_placement", { id: renderedId, expectedRevision: revision });
      await close();
      await R.refresh();
    } catch (error) { message.textContent = String(error?.message || error); }
  });
  document.querySelector("#close").addEventListener("click", close);
  document.querySelector("#cancel").addEventListener("click", close);
  type.addEventListener("change", () => { noteField.hidden = type.value !== "note"; });

  R.start((state) => {
    revision = state?.revision || 0;
    const id = state?.state?.runtime?.widgetInputId;
    const placement = state?.state?.placements?.find((item) => item.id === id);
    if (placement && renderedId !== placement.id) fill(state, placement);
  });
})();
