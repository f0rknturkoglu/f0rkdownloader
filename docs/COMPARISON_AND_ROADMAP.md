# ForkDownloader — Piyasa Karşılaştırması ve Yol Haritası (v0.2.1)

Bu doküman; Windows ekosistemindeki başlıca açık kaynak `yt-dlp` arayüzlerini, ticari video indiricileri, çok amaçlı indirme yöneticilerini, self-hosted YouTube arşivleyicilerini ve macOS UX referansını **ForkDownloader** ile karşılaştırır; tamamlanan yetenekleri ve kalan kalemleri özetler.

> **Son gözden geçirme: 2026-12-01.** ForkDownloader satırı, tamamlananlar ve kalanlar listesi koda karşı tek tek doğrulandı. Rakip satırları son araştırmadaki haliyle bırakıldı; yeniden doğrulanmadı.

---

## 1. Kapsamlı Rakip Karşılaştırma Tablosu (21 Rakip + ForkDownloader v0.2)

> **Not:** Tablodaki **ForkDownloader (v0.2)** satırı yalnızca projede fiilen geliştirilen ve test edilen modülleri yansıtır (`gpui-kit 0.11`, `webview2-com 0.39`, `rusqlite 0.43` FTS5, `tray-icon 0.27`, `notify-rust 4.19`, `aria2c`, GPU `ffmpeg`, `faster-whisper`, yerel IPC + MV3 eklenti, PO Token yöneticisi, `.nfo` üreticisi, WebView2 Explore).

| Rakip | Kategori | Teknoloji / Motor | Lisans | YouTube Giriş (Auth) & Bot Koruması | Hızlandırma (`aria2c` / Çoklu Parça / GPU) | Kesme & SponsorBlock | Kanal / Playlist Takibi & Arşiv | Tarayıcı Eklentisi / Pano Yakalama | RAM / Performans | En Güçlü Yanı | En Büyük Eksisi |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
| **Arroxy** | Modern `yt-dlp` GUI | Electron / TS (`yt-dlp`) | Açık Kaynak | Gömülü tarayıcı (Explore) | Standart `yt-dlp` | Var (Görsel kesim + SB) | Kısıtlı | Dahili Explore tarayıcı | Yüksek RAM (Electron) | Gömülü reklam engelleme + UX | Yüksek RAM, büyük kuyrukta ağırlık |
| **Stacher** | Modern `yt-dlp` GUI | Electron (`yt-dlp`) | Kapalı (Freemium) | Tarayıcıdan çerez okuma | Standart `yt-dlp` | Var (SponsorBlock + zaman) | Var (Abonelik) | Pano yakalama | Yüksek RAM (Electron) | Çok temiz arayüz, güçlü format seçici | Kapalı kaynak, bazı özellikler ücretli |
| **Parabolic** | Hafif `yt-dlp` GUI | C++ / GTK4 (`yt-dlp`) | Açık Kaynak | Manuel `cookies.txt` | Var (`aria2c`) | Var (Zaman aralığı) | Yok | Yok | Düşük RAM | Hızlı, temiz, `aria2c` ve altyazı desteği | Windows'ta yabancı GTK görünümü, gömülü giriş yok |
| **Tartube** | Arşiv Odaklı GUI | Python / GTK (`yt-dlp`) | Açık Kaynak | Manuel `cookies.txt` / tarayıcı | Standart `yt-dlp` | Var (SB + kesim) | Çok Güçlü (Zamanlanmış + DB) | Pano izleyici | Orta | Kanal arşivleme ve canlı yayın takibi | 2000'lerden kalma aşırı karmaşık arayüz |
| **yt-dlp-interface** | Win32 Power-User GUI | C++ / Win32 (`yt-dlp`) | Açık Kaynak | Tarayıcı çerezi / dosya | Standart `yt-dlp` | Var (Kesim + SB) | Kısıtlı | Yok | Çok Düşük (Native) | `yt-dlp`'nin neredeyse tüm bayrakları açık | Eski görünüm, son kullanıcı için teknik |
| **Open Video Downloader** | Basit `yt-dlp` GUI | Electron (`yt-dlp`) | Açık Kaynak | Yok / Manuel | Standart `yt-dlp` | Yok | Yok | Yok | Yüksek RAM | Kur-unut sadelik | Geliştirmesi yavaş, gelişmiş özellik yok |
| **OmniGet** | Hepsi Bir Arada Suite | Masaüstü Suite (`yt-dlp`) | Açık Kaynak | Eklenti / Çerez | Var (`aria2c`) | Kısıtlı | Kısıtlı | Eklenti desteği | Orta-Yüksek | Torrent + kurs + galeri + MCP desteği | Dağınık kapsam, saf video için kalabalık |
| **YoutubeDownloader (Tyrrrz)** | Native .NET GUI | C# / Avalonia (`YoutubeExplode`) | Açık Kaynak | Gömülü WebView girişi | Dahili parçalama | Yok | Kısıtlı (Playlist) | Yok | Düşük-Orta | `yt-dlp` bağımlılığı olmadan tek dosya | `yt-dlp` ekosistemi (SB, PO Token, 1000+ site) yok |
| **MediaDownloader** | Güç Kullanıcısı GUI | C++ / Qt (`yt-dlp` / `aria2c`) | Açık Kaynak | `cookies.txt` / tarayıcı | Var (`aria2c`) | Kısıtlı | Var (Abonelik + toplu) | Yok | Düşük | Çok kararlı toplu indirme ve motor seçimi | Eski Qt arayüzü, gömülü modern giriş yok |
| **Hitomi Downloader** | Çok Amaçlı Hızlı GUI | Python / PyQt (`yt-dlp` + özel) | Ücretsiz (Kapalı) | Tarayıcı çerezi | Çoklu bağlantı + torrent | Kısıtlı | Var (Takip listesi) | Pano + script | Orta | Çok hızlı toplu URL/galeri/torrent akışı | Kapalı kaynak, görsel video düzenleme yok |
| **4K Video Downloader+** | Ticari Video Lideri | C++ / Qt (Özel motor) | Ticari (Ücretli) | Gömülü tarayıcı | Kendi çoklu akışı | Yok | Var (Smart Mode + abonelik) | Pano + Smart Mode | Orta | Tek tıkla Smart Mode ve akıcı UX | Ücretsiz günlük limit, kapalı kaynak, SB yok |
| **SnapDownloader** | Ticari Video Aracı | Electron / Özel (`yt-dlp` tabanlı) | Ticari (Ücretli) | Dahili tarayıcı / çerez | Çoklu akış | Var (Dahili kesici) | Kısıtlı | Pano yakalama | Orta-Yüksek | Dahili proxy kurulumu ve 8K/VR kesici | Ücretli lisans, ağır Electron paket boyutu |
| **MediaHuman** | Ticari Müzik/Video | C++ / Qt (Özel motor) | Ticari (Freemium) | Uygulama içi giriş | Kısıtlı | Yok | Var (Otomatik takip) | Pano izleyici | Düşük-Orta | MP3/M4A etiketleme ve iTunes/playlist akışı | Codec/format kontrolü zayıf, ücretli |
| **Internet Download Manager (IDM)** | Saf İndirme Yöneticisi | C++ / Win32 (Özel motor) | Ticari (Ücretli) | Tarayıcı eklentisi (HLS/DASH) | Çok Güçlü (32 parça) | Yok | Yok | En Güçlü Eklenti | Çok Düşük | Rakipsiz ham HTTP hızı ve tarayıcı yakalama | `yt-dlp` esnekliği, SB, PO Token, arşiv yok |
| **Free Download Manager (FDM)** | Ücretsiz İndirme Yön. | C++ / Qt (Özel + BitTorrent) | Ücretsiz (Kapalı) | Tarayıcı eklentisi | Güçlü (Çoklu + hız limiti) | Yok | Yok | Güçlü Tarayıcı Eklentisi | Düşük-Orta | Ücretsiz IDM alternatifi, zamanlayıcı/torrent | YouTube özel akış/SB/arşiv desteği zayıf |
| **AB Download Manager** | Modern Açık Kaynak DM | Kotlin / Compose Desktop | Açık Kaynak | Tarayıcı eklentisi | Güçlü (Çoklu bağlantı) | Yok | Yok | Güçlü Chrome/Firefox Ekl. | Orta (JVM) | Modern arayüz + açık kaynak tarayıcı eklentisi | YouTube `yt-dlp` özellikleri (SB, trim, PO Token) yok |
| **JDownloader 2** | Güçlü LinkGrabber | Java (Özel motor) | Ücretsiz (Reklamlı) | Hesap yöneticisi | Çok Güçlü (Çoklu + proxy) | Yok | Kısıtlı | LinkGrabber + Eklenti | Yüksek RAM (JVM) | Yüzlerce host, toplu şifre/arşiv, otomatik yeniden deneme | Hantal Java arayüzü ve adware geçmişi |
| **Cobalt** | Web / Self-Host | Web / Node API (`yt-dlp` dışı) | Açık Kaynak | Yok | Sunucu taraflı | Yok | Yok | Yok (Web URL) | Tarayıcı tabanlı | Kurulumsuz, reklamsız en hızlı tekil indirme | Auth gereken/özel videolar ve toplu arşiv yok |
| **Pinchflat** | Self-Hosted Arşiv | Elixir / Phoenix (`yt-dlp`) | Açık Kaynak | `cookies.txt` | Standart `yt-dlp` | Var (SB + özel kural) | Çok Güçlü (Cron + NFO) | Web UI | Sunucu (Docker) | Plex/Jellyfin `.nfo` üretimi, kural motoru | Masaüstü Windows uygulaması değil |
| **TubeArchivist** | Self-Hosted Medya Sunucusu | Python / Django / ES (`yt-dlp`) | Açık Kaynak | Çerez içe aktarma | Standart `yt-dlp` | Var (SponsorBlock) | Çok Güçlü (Tam kütüphane) | Tarayıcı eklentisi | Yüksek (Docker + ES) | YouTube için tam self-hosted Netflix deneyimi | Kurulumu ağır (Docker + Elasticsearch + Redis) |
| **Downie** | macOS UX Referansı | Swift / Native (`yt-dlp` + özel) | Ticari (macOS) | Dahili tarayıcı | Çoklu parça | Var (Post-process) | Kısıtlı | Sürükle-bırak + Safari/Chrome ekl. | Düşük (Native) | Sıfır sürtünmeli UX ve tarayıcı entegrasyonu | Yalnızca macOS, Windows'ta yok |
| **ForkDownloader (v0.2.1 · Güncel)** | **Native Windows `yt-dlp` Hub** | **Saf Rust / GPUI (`gpui-kit 0.11`)** | **Açık Kaynak** | **WebView2 `CookieManager` + PO Token (Sağlık/Eklenti Kurulumu)** | **`aria2c` (`-x 16`) + GPU FFmpeg (yalnızca birleştirmede) + Proxy/Hız Limiti** | **Thumbnail Kartı + Dual-thumb Slider + SponsorBlock** | **SQLite Watchlist + `.nfo` + FTS5 Yorum/Açıklama Arşivi** | **MV3 Tarayıcı Eklentisi + IPC + Pano/Smart Mode + Keşfet** | **Çok Düşük (Native)** | **Basit/Gelişmiş mod: tek ekranda kalite seç-indir veya tüm `yt-dlp` gücü; WebView2 Auth + MV3 Eklenti + FTS5/.nfo** | **Kurulum paketi yok; pencere kapanınca tepsiye küçülmüyor; bildirimler "Windows PowerShell" adıyla görünüyor** |

---

## 2. Faz Bazlı Tamamlanma Durumu (Faz 1 – Faz 8)

```mermaid
flowchart LR
    F1["Faz 1–4: Çekirdek, Auth, Kuyruk, SQLite ✅"] --> F5["Faz 5: Güç Kullanıcısı & Görsel UX ✅"]
    F5 --> F6["Faz 6: Tarayıcı Eklentisi & Smart Mode ✅"]
    F6 --> F7["Faz 7: Canlı Yayın, Ağ/Proxy & PO Token ✅"]
    F7 --> F8["Faz 8: .nfo, FTS5 Arşiv & Explore ✅"]
    F8 --> F9["v0.2.1: Basit/Gelişmiş Mod, Tema & Hata Düzeltmeleri ✅"]
    F9 --> F10["v0.3: Arka Plan/Tepsi, Paketleme & Dağıtım ⏳"]
```

### Tamamlanan Fazlar (v0.1 → v0.2)

- [x] **Faz 1–4 — Çekirdek Uygulama, WebView2 Auth, Paralel Kuyruk, SQLite & Sistem Entegrasyonu:**
  - `gpui-kit 0.11` 120 FPS karanlık/aydınlık tema, sanal kuyruk listesi (`v_virtual_list`), dual-thumb `SliderState` trimmer, SponsorBlock, `aria2c`, GPU FFmpeg (`NVENC`/`AMF`/`QSV`), WebView2 `ICoreWebView2CookieManager`, SQLite geçmiş/watchlist/kuyruk kalıcılığı, sistem tepsisi + Windows yerel bildirimler ve opsiyonel `faster-whisper` kancası.
- [x] **Faz 5 — Güç Kullanıcısı & Görsel UX:**
  - `CodecPreference` (`Auto`, `H.264`, `VP9`, `AV1`) + `MediaMetadata.formats` içinden tekil akış (`custom_format_id`) seçimi, `--write-subs` / `--embed-subs` / `--sub-langs` kontrolleri (`src/engine/ytdlp.rs`, `src/ui/download_view.rs`).
  - Önbellekli küçük resim indirici (`download_thumbnail_to_cache`) ve analiz kartında `gpui_kit::img(...)` görsel önizleme.
  - Çoklu URL yapıştırma, `.txt` dosya seçici / pencereye sürükle-bırak (`ExternalPaths` `on_drop`), ve kuyrukta `"Öncelik Ver"` (`promote_queue_item`) butonu (`src/ui/queue_view.rs`, `src/ui/app_shell.rs`).
  - Özelleştirilebilir `filename_template` şablon düzenleyici ve `"Varsayılan"` sıfırlama (`src/ui/settings_view.rs`).
- [x] **Faz 6 — Tarayıcı Eklentisi, Pano İzleyici & Smart Mode:**
  - `127.0.0.1:48921` üzerinde `X-ForkDownloader-Token` doğrulamalı loopback HTTP/JSON IPC sunucusu (`src/system/ipc.rs`).
  - Chrome / Edge / Brave için kuruluma hazır Manifest V3 eklentisi (`extension/`: `manifest.json`, `background.js`, `content.js`, `popup.html`, `popup.js`, `README.md`).
  - 1.2 sn aralıklı pano (clipboard) YouTube URL algılayıcı ve Smart Mode (panodan/eklentiden gelen bağlantıyı analiz beklemeden anında başlatma).
- [x] **Faz 7 — Canlı Yayın, Ağ/Proxy, Gece Zamanlayıcı & PO Token Yönetimi:**
  - Canlı yayın ve prömiyer seçenekleri (`--live-from-start`, `--wait-for-video`, `live_chat`).
  - Bant genişliği (`--limit-rate`), proxy (`--proxy`), yeniden deneme (`--retries`) ve gece yarısını aşabilen zaman penceresi zamanlayıcısı (`is_within_schedule_window`).
  - `src/engine/potoken.rs`: `bgutil` `/ping` sağlık kontrolü, GitHub release'den `%APPDATA%\yt-dlp\plugins\bgutil-ytdlp-pot-provider` otomatik eklenti kurulumu ve `ManagedPotServer` süreci.
- [x] **Faz 8 — Medya Sunucusu Arşivi & Gömülü WebView2 Keşfet:**
  - `src/engine/nfo.rs`: `.info.json` verisinden Plex / Jellyfin / Kodi uyumlu `<movie>` `.nfo` yan dosya üreticisi.
  - `src/db/sqlite.rs`: `downloads.description` sütunu + `downloads_fts` (`FTS5`) sanal tablosu ve otomatik senkronizasyon tetikleyicileri (`--write-info-json`, `--write-comments`, LIKE geri dönüşlü güvenli FTS5 arama).
  - `src/auth/webview_login.rs`: `launch_youtube_explore` — ana bellek ayak izini bozmadan isteğe bağlı açılan, giriş yapmış WebView2 profilini paylaşan ve sayfalara `"⬇ ForkDownloader ile İndir"` butonu enjekte eden Keşfet tarayıcısı.
- [x] **v0.2.1 — Basit/Gelişmiş Mod, Tema & Kararlılık:**
  - **Basit Mod** (varsayılan): yalnızca bağlantı + kalite + klasör. Enter doğrudan indirir. Gizli gelişmiş seçenekler (kırpma, SponsorBlock, kodek, altyazı, canlı yayın, GPU, NFO/yorum, Whisper) indirmeye uygulanmaz. **Gelişmiş Mod**: tüm seçenekler. Seçim kalıcıdır.
  - Açık/koyu tema düzeltildi. Asıl hata: başlık çubuğu Windows'ta `HTCAPTION` sürükleme alanı olduğundan üstündeki butonlar tıklanamıyordu (`occlude`).
  - `windows_subsystem = "windows"`: açılışta arkada konsol penceresi açılmıyor.
  - Gereksiz bilgi metinleri ve onay bildirimleri kaldırıldı. Bildirimler kendiliğinden kapanıyor ve elle kapatılabiliyor.
  - GPU `--postprocessor-args` yalnızca `Merger`'a uygulanıyor. Önceden MP3 çıkarma ve kapak gömmeyi bozabiliyordu.
  - Gezgin `/select` boşluklu yollarda düzeltildi. `bin/` exe'nin üst klasörlerinde de aranıyor. Varsayılan klasör `Downloads\ForkDownloader`.
  - Kuyruk: duraklatılmış/geri yüklenmiş görev iptali, zamanlayıcıda bekleyen görevin duraklatılması, çift "Devam et" ve üst üste binen hata kartları düzeltildi.

---

## 3. Kalanlar

Faz 1–8 ve v0.2.1 kalemleri kodlandı. 36 birim testi geçiyor. Gözden geçirmede aşağıdaki eksikler bulundu (öncelik sırasıyla).

### 3.1 Öncelikli (kullanıcıyı doğrudan etkileyen)

- [ ] **Tepsiye küçültme / arka planda çalışma:** Pencerenin X butonu uygulamayı tamamen kapatıyor. Bu yüzden tepsi menüsü, İzleme Listesi'nin 15 dakikalık taraması, eklenti/IPC köprüsü ve zamanlayıcı pencere kapanınca duruyor. Tepsideki "Göster" küçültülmüş pencereyi de geri getirmiyor (yalnızca `cx.activate`).
- [ ] **Tek örnek (single-instance) kilidi:** İkinci açılış yeni bir süreç başlatıyor. IPC portu (48921) çakışıyor ve iki örnek aynı SQLite ayarlarını üzerine yazıyor. İkinci açılış mevcut pencereyi öne getirmeli.
- [ ] **Bildirim kimliği (AUMID):** `notify-rust`'a `app_id` verilmediği için Windows bildirimleri "Windows PowerShell" adıyla görünüyor. Kurulum paketinin Başlat menüsü kısayolu + AUMID kaydı ile birlikte çözülmeli.
- [ ] **Uygulama ikonu:** exe'ye gömülü `.ico` (ve `build.rs`/kaynak dosyası) yok. Görev çubuğunda ve Gezgin'de varsayılan ikon görünüyor.

### 3.2 İzleme Listesi & Kuyruk

- [ ] Kaynak başına `interval_minutes` saklanıyor ama kullanılmıyor; tarama sabit 15 dakikada bir.
- [ ] Arka plan taramasında bulunan videolar zamanlayıcı penceresine bakmadan hemen başlatılıyor.
- [ ] Tek bir kaynağın hatası (`?`) tüm taramayı durduruyor; hatalı kaynak atlanıp diğerleri taranmalı.
- [ ] Kaynak başına yalnızca son 10 video kontrol ediliyor; ilk eklemede geçmiş videoları "arşivlendi" sayma seçeneği yok.
- [ ] Eşzamanlı indirme limiti değişince yeni bir semafor oluşturuluyor. Sırada bekleyen görevler eski limitle kalıyor, toplam eşzamanlılık kısa süre limiti aşabiliyor.

### 3.3 Dağıtım & Cila

- [ ] **Windows Kurulum & Paketleme:** WiX/MSI yükleyici, taşınabilir ZIP release pipeline'ı ve `winget` manifesti.
- [ ] **Tarayıcı Eklentisi Mağaza Yayını & Native Messaging:** `extension/` paketinin Chrome Web Store / Edge Add-ons / Firefox AMO için paketlenip imzalanması; istenirse portless Native Messaging host kaydı.
- [ ] **Dahili `bgutil` Sunucu Başlatıcı UI:** `ManagedPotServer` altyapısının Ayarlar kartında yerel sunucu ikilisini tek tıkla başlat/durdur düğmesiyle sunulması.
- [ ] **Video Kareli (Storyboard) Timeline Scrubber:** Analiz sırasında `storyboard` kare şeridini indirip Dual-thumb slider üzerinde görsel zaman önizlemesi sunmak.
- [ ] **Whisper ikilisi:** `faster-whisper-xxl.exe` paketlenmiyor ve araç indirici tarafından indirilmiyor. Ayarlar'da yol seçici yok, yalnızca PATH'te aranıyor.
- [ ] **Gerçek `yt-dlp` / WebView2 Etkileşimli Smoke Testleri:** Harici `bin/yt-dlp.exe` ile canlı YouTube akışı, Edge WebView2 penceresi ve tarayıcı eklentisi uçtan uca manuel/otomasyon doğrulaması.
