const DEFAULT_PORT = 48921;

chrome.runtime.onInstalled.addListener(() => {
  chrome.contextMenus.create({
    id: "send-to-forkdownloader",
    title: "ForkDownloader ile İndir",
    contexts: ["page", "link", "video"]
  });
});

chrome.contextMenus.onClicked.addListener(async (info, tab) => {
  if (info.menuItemId !== "send-to-forkdownloader") return;
  const targetUrl = info.linkUrl || info.pageUrl || tab?.url;
  if (!targetUrl) return;
  await sendToForkDownloader({
    url: targetUrl,
    title: tab?.title || null,
    auto_start: true
  });
});

chrome.runtime.onMessage.addListener((msg, _sender, sendResponse) => {
  if (msg?.type === "ENQUEUE_FORKDL") {
    sendToForkDownloader(msg.payload)
      .then((res) => sendResponse(res))
      .catch((err) => sendResponse({ ok: false, error: String(err) }));
    return true;
  }
  if (msg?.type === "CHECK_FORKDL_HEALTH") {
    checkHealth()
      .then((res) => sendResponse(res))
      .catch((err) => sendResponse({ ok: false, error: String(err) }));
    return true;
  }
});

async function getConfig() {
  const data = await chrome.storage.local.get(["port", "token"]);
  return {
    port: Number(data.port) || DEFAULT_PORT,
    token: (data.token || "").trim()
  };
}

async function checkHealth() {
  const { port } = await getConfig();
  const res = await fetch(`http://127.0.0.1:${port}/health`);
  return await res.json();
}

async function sendToForkDownloader(payload) {
  const { port, token } = await getConfig();
  if (!token) {
    return {
      ok: false,
      error: "ForkDownloader Ayarlar sayfasındaki IPC anahtarını eklenti penceresine yapıştırın."
    };
  }
  const res = await fetch(`http://127.0.0.1:${port}/enqueue`, {
    method: "POST",
    headers: {
      "Content-Type": "application/json",
      "X-ForkDownloader-Token": token
    },
    body: JSON.stringify(payload)
  });
  return await res.json();
}
