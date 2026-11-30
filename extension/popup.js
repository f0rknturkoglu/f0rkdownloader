const portInput = document.getElementById("port");
const tokenInput = document.getElementById("token");
const statusEl = document.getElementById("status");

chrome.storage.local.get(["port", "token"], (data) => {
  portInput.value = data.port || 48921;
  tokenInput.value = data.token || "";
  checkStatus();
});

function checkStatus() {
  chrome.runtime.sendMessage({ type: "CHECK_FORKDL_HEALTH" }, (res) => {
    if (res && res.ok) {
      statusEl.textContent = `Bağlı: ForkDownloader (${res.version})`;
      statusEl.style.color = "#4ade80";
    } else {
      statusEl.textContent = "ForkDownloader çalışmıyor veya port kapalı.";
      statusEl.style.color = "#fbbf24";
    }
  });
}

document.getElementById("save").addEventListener("click", async () => {
  await chrome.storage.local.set({
    port: Number(portInput.value) || 48921,
    token: tokenInput.value.trim()
  });
  statusEl.textContent = "Ayarlar kaydedildi.";
  statusEl.style.color = "#4ade80";
  checkStatus();
});

document.getElementById("send").addEventListener("click", async () => {
  const [tab] = await chrome.tabs.query({ active: true, currentWindow: true });
  if (!tab?.url) return;
  chrome.runtime.sendMessage(
    {
      type: "ENQUEUE_FORKDL",
      payload: { url: tab.url, title: tab.title || null, auto_start: true }
    },
    (res) => {
      if (res && res.ok) {
        statusEl.textContent = "Video kuyruğa gönderildi!";
        statusEl.style.color = "#4ade80";
      } else {
        statusEl.textContent = res?.error || "Gönderim başarısız.";
        statusEl.style.color = "#f87171";
      }
    }
  );
});
