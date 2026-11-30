(function () {
  const BTN_ID = "forkdownloader-floating-download-btn";

  function ensureButton() {
    if (!location.pathname.startsWith("/watch") && !location.pathname.startsWith("/playlist")) {
      const existing = document.getElementById(BTN_ID);
      if (existing) existing.remove();
      return;
    }
    if (document.getElementById(BTN_ID)) return;

    const btn = document.createElement("button");
    btn.id = BTN_ID;
    btn.textContent = "⬇ ForkDownloader ile İndir";
    Object.assign(btn.style, {
      position: "fixed",
      right: "20px",
      bottom: "20px",
      zIndex: "99999",
      padding: "10px 16px",
      borderRadius: "10px",
      border: "1px solid rgba(255,255,255,0.2)",
      background: "#e11d48",
      color: "#ffffff",
      fontSize: "13px",
      fontWeight: "600",
      cursor: "pointer",
      boxShadow: "0 8px 24px rgba(0,0,0,0.45)"
    });

    btn.addEventListener("click", () => {
      btn.textContent = "Gönderiliyor...";
      chrome.runtime.sendMessage(
        {
          type: "ENQUEUE_FORKDL",
          payload: {
            url: location.href,
            title: document.title.replace(" - YouTube", ""),
            auto_start: true
          }
        },
        (res) => {
          if (res && res.ok) {
            btn.textContent = "✓ ForkDownloader Kuyruğuna Eklendi";
            btn.style.background = "#16a34a";
          } else {
            btn.textContent = "⚠ " + (res?.error || "Bağlantı hatası");
            btn.style.background = "#b45309";
          }
          setTimeout(() => {
            btn.textContent = "⬇ ForkDownloader ile İndir";
            btn.style.background = "#e11d48";
          }, 2600);
        }
      );
    });

    document.body.appendChild(btn);
  }

  ensureButton();
  window.addEventListener("yt-navigate-finish", ensureButton);
  setInterval(ensureButton, 2000);
})();
