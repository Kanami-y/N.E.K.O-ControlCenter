const text = document.getElementById("text");
const accept = document.getElementById("accept");
const decline = document.getElementById("decline");
const hint = document.getElementById("hint");
let readToEnd = false;

function enableIfRead() {
  const atEnd = text.scrollTop + text.clientHeight >= text.scrollHeight - 24;
  if (!atEnd) return;
  readToEnd = true;
  accept.disabled = false;
  hint.textContent = "已读至文末，可以继续。";
}

async function load() {
  try {
    const value = await window.__TAURI__.core.invoke("get_consent_text");
    text.textContent = value;
    requestAnimationFrame(enableIfRead);
  } catch (error) {
    text.textContent = `免责声明载入失败：${error}`;
    hint.textContent = "请关闭窗口后重试。";
  }
}

text.addEventListener("scroll", enableIfRead, { passive: true });
accept.addEventListener("click", async () => {
  if (!readToEnd) return;
  accept.disabled = true;
  decline.disabled = true;
  try {
    await window.__TAURI__.core.invoke("accept_consent");
  } catch (error) {
    hint.textContent = `保存同意记录失败：${error}`;
    accept.disabled = false;
    decline.disabled = false;
  }
});
decline.addEventListener("click", async () => {
  decline.disabled = true;
  await window.__TAURI__.core.invoke("decline_consent");
});

load();
