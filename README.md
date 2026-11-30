# ForkDownloader

Windows için **saf Rust** (`Edition 2024`) ile geliştirilmiş, **GPUI (`gpui-kit 0.11`)** tabanlı, 120 FPS GPU hızlandırmalı, çok düşük bellek ayak izine sahip modern `yt-dlp` medya indiricisi ve arşivleyicisi.

Electron veya Node.js çalışma zamanı olmadan doğrudan yerli Windows arayüzü olarak çalışır; paralel kuyruk yönetiminden WebView2 YouTube oturumuna, SponsorBlock ve görsel zaman kırpmadan Manifest V3 tarayıcı eklentisine kadar tüm iş akışını tek uygulamada toplar.

---

## Özellikler

- **Yerli 120 FPS GPUI Arayüzü:** Karanlık ve aydınlık tema desteği, sanal kaydırmalı (`v_virtual_list`) indirme kuyruğu kartları ve anlık hız/yüzde/ETA göstergeleri.
- **Sıfır Çerez Çilesi & Gömülü Keşfet (WebView2):**
  - `ICoreWebView2CookieManager` ile uygulama içinden YouTube girişi yapıp oturum çerezlerini otomatik Netscape `cookies.txt` formatında kaydeder (üyelere özel, yaş kısıtlı ve gizli videolar için).
  - İsteğe bağlı **YouTube Keşfet** penceresi aynı oturumu paylaşır ve video/playlist sayfalarına doğrudan **"⬇ ForkDownloader ile İndir"** butonu enjekte eder.
- **Akıllı İndirme Motoru & Donanım Hızlandırma:**
  - `tokio` üzerinde eşzamanlılık sınırlı, duraklatma/devam ettirme/iptal ve kuyrukta **Öncelik Ver** destekli indirme kuyruğu.
  - Opsiyonel `aria2c` (`-x 16 -s 16`) çoklu bağlantı hızlandırması.
  - FFmpeg için sistem GPU algılama (**NVIDIA NVENC**, **AMD AMF**, **Intel QSV**).
  - Açılışta sessiz `yt-dlp -U` (`stable` / `nightly`) ve Ayarlar üzerinden tek tıkla `yt-dlp.exe`, `ffmpeg.exe`, `aria2c.exe` kurulumu.
- **Gelişmiş Format, Kodek, Kırpma & SponsorBlock:**
  - Ön ayarların yanı sıra **H.264 / VP9 / AV1** kodek tercihi, analiz edilmiş ham akışlardan tekil `format_id` seçimi, önbellekli küçük resim önizlemesi ve `--write-subs` / `--embed-subs` altyazı seçimi.
  - Dual-thumb **Timeline Trimmer** (`--download-sections`) ile yalnızca istediğiniz zaman aralığını indirme.
  - Tek tıkla **SponsorBlock** kesme veya chapter işaretleme.
  - Çoklu URL yapıştırma, `.txt` içe aktarma ve pencereye dosya sürükle-bırak desteği; özelleştirilebilir çıktı şablonu.
- **Tarayıcı Eklentisi, Pano İzleme & Akıllı Mod:**
  - `127.0.0.1:48921` üzerinde `X-ForkDownloader-Token` doğrulamalı yerel HTTP/JSON IPC köprüsü (`/health`, `/enqueue`).
  - Chrome / Edge / Brave uyumlu kuruluma hazır **Manifest V3 eklentisi** (`extension/` klasöründe).
  - Pano (Clipboard) YouTube URL algılayıcı ve anında kuyruğa alma (**Akıllı Mod**).
- **Canlı Yayın, Ağ/Proxy, Gece Zamanlayıcısı & PO Token:**
  - `--live-from-start`, `--wait-for-video` ve `live_chat` seçenekleri.
  - `--limit-rate`, `--proxy` (`http://` / `socks5://`), `--retries` ve gece yarısını aşabilen saat aralığı zamanlayıcısı.
  - `bgutil-ytdlp-pot-provider` için sağlık kontrolü (`/ping`) ve GitHub'dan tek tıkla eklenti kurulumu.
- **SQLite Arşivi, Watchlist, `.nfo` & Yerel Yapay Zeka:**
  - Kanal/playlist izleme listesi (arka plan taraması ve `--download-archive` mantığıyla mükerrer indirmeyi engelleme).
  - `downloads_fts` (`FTS5`) ile başlık, kanal, video açıklaması ve `.info.json` yorumlarında anlık tam metin arama.
  - Plex / Jellyfin / Kodi uyumlu `.nfo` yan dosya üreticisi ve tek tıkla kurulan yerel `whisper.cpp` (`.srt` / `.txt`) transkripti.
  - Kapatınca tepside çalışmaya devam eden, tek örnekli uygulama ve "ForkDownloader" adıyla görünen masaüstü bildirimleri.

---

## Kurulum

[GitHub Releases](https://github.com/f0rknturkoglu/f0rkdownloader/releases) sayfasından:

- **`ForkDownloader-<sürüm>-x64.msi`**: Önerilen. Yönetici izni istemez, Başlat menüsüne kısayol ekler.
- **`ForkDownloader-<sürüm>-x64-portable.zip`** veya **`.exe`**: Kurulumsuz kullanım.

İlk açılışta `yt-dlp`, `ffmpeg` ve `aria2c` otomatik olarak `%LOCALAPPDATA%\ForkDownloader\bin` klasörüne indirilir. Uygulama imzasız olduğundan Windows SmartScreen uyarı verebilir ("Ek bilgi → Yine de çalıştır").

---

## Proje Yapısı

```text
forkdownloader/
├── Cargo.toml
├── src/
│   ├── main.rs                 # GPUI uygulama başlatıcı ve Tokio çalışma zamanı
│   ├── state/mod.rs            # Uygulama durumu, SQLite ayar kalıcılığı ve olay döngüsü
│   ├── auth/webview_login.rs   # Windows WebView2 giriş + YouTube Keşfet penceresi
│   ├── db/sqlite.rs            # SQLite şeması, FTS5 tam metin arama, watchlist ve kuyruk
│   ├── engine/
│   │   ├── ytdlp.rs            # yt-dlp argüman üretici, ilerleme/format ayrıştırıcı, batch/thumb
│   │   ├── queue.rs            # Tokio paralel indirme kuyruğu yöneticisi
│   │   ├── ffmpeg.rs           # NVIDIA/AMD/Intel GPU kodlayıcı algılama
│   │   ├── updater.rs          # bin/ araç indiricisi ve yt-dlp kendini güncelleme
│   │   ├── potoken.rs          # PO Token yerel sunucusu, sağlık kontrolü, eklenti kurulumu, zamanlayıcı
│   │   ├── storyboard.rs       # YouTube storyboard karelerini indirip bölme
│   │   ├── nfo.rs              # Plex / Jellyfin / Kodi .nfo üreticisi
│   │   └── whisper.rs          # whisper.cpp kurulumu ve transkript üretimi
│   ├── system/
│   │   ├── mod.rs              # Sistem tepsisi ve gömülü ikonlar
│   │   ├── win.rs              # Tek örnek kilidi, tepsiye gizleme, bildirim kimliği, job object
│   │   └── ipc.rs              # Tarayıcı eklentisi için token korumalı loopback HTTP IPC sunucusu
│   └── ui/
│       ├── app_shell.rs        # Ana kabuk, pano izleyici, sürükle-bırak ve zamanlayıcı döngüsü
│       ├── download_view.rs    # Analiz, thumbnail, kodek/altyazı, trimmer, SponsorBlock, canlı yayın
│       ├── queue_view.rs       # 120 FPS sanal indirme kuyruğu ve önceliklendirme
│       ├── watchlist_view.rs   # Kanal/playlist takip ekranı
│       ├── history_view.rs     # FTS5 aramalı indirme geçmişi
│       └── settings_view.rs    # Araçlar, GPU, WebView2, IPC köprüsü, ağ/proxy, PO Token, .nfo
├── assets/                     # Uygulama ikonu (scripts/make_icon.py ile üretilir)
├── installer/main.wxs          # WiX v5 MSI tanımı
├── .github/workflows/release.yml  # Etiketle exe/zip/msi derleyip Release'e yükler
├── extension/                  # Chrome / Edge Manifest V3 tarayıcı eklentisi
└── docs/
    └── COMPARISON_AND_ROADMAP.md
```

---

## Derleme ve Çalıştırma (Windows)

### Gereksinimler
- Windows 10 / 11 (x64)
- **Rust (MSVC araç zinciri):** `stable-x86_64-pc-windows-msvc`
- **Visual Studio 2022 Build Tools** (`Desktop development with C++` / `VCTools` + Windows SDK)
- **CMake** (`PATH` içinde)
- **Microsoft Edge WebView2 Runtime** (Windows 11'de yerleşik gelir)

### Derleme Komutları

```powershell
# Birim testlerini çalıştır
cargo test --release

# Release ikilisini derle
cargo build --release

# Uygulamayı başlat
.\target\release\forkdownloader.exe
```

İlk açılışta `yt-dlp.exe` bulunamazsa `yt-dlp.exe`, `ffmpeg.exe` ve `aria2c.exe` otomatik indirilir (**Ayarlar > Araçlar** üzerinden de yapılabilir).

### Release Yayınlama

`Cargo.toml` sürümünü artırıp aynı sürümle etiket gönderin; GitHub Actions exe, zip ve msi dosyalarını Release'e yükler:

```powershell
git tag v0.3.0
git push origin v0.3.0
```

### Tarayıcı Eklentisi Kurulumu
1. Chrome veya Edge'de `chrome://extensions` / `edge://extensions` adresini açıp **Geliştirici modu**nu etkinleştirin.
2. **Paketlenmemiş öğe yükle** diyerek repo içindeki [`extension/`](extension/README.md) klasörünü seçin.
3. ForkDownloader içinde **Ayarlar > Tarayıcı Eklentisi & Pano Köprüsü** bölümünden **Token Kopyala**'ya basıp eklenti açılır penceresine yapıştırın.

---

## Yol Haritası ve Karşılaştırma

Ayrıntılı rakip karşılaştırması ve faz durumu için [docs/COMPARISON_AND_ROADMAP.md](docs/COMPARISON_AND_ROADMAP.md) dosyasına göz atabilirsiniz.
