use crate::engine::ffmpeg::GpuEncoder;
use crate::engine::updater::ReleaseChannel;
use crate::engine::whisper::TranscriptFormat;
use crate::ui::app_shell::AppShell;
use crate::ui::{page_header, status_pill, surface_card};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::Input;
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{ActiveTheme as _, Icon, IconName, Sizable as _, StyledExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{Context, IntoElement, ParentElement as _, SharedString, Styled as _, div, px};

pub fn render(shell: &AppShell, cx: &mut Context<AppShell>) -> impl IntoElement {
    let state = &shell.state;
    let (
        foreground,
        muted_foreground,
        secondary,
        secondary_foreground,
        success,
        success_foreground,
        warning,
        warning_foreground,
    ) = {
        let theme = cx.theme();
        (
            theme.foreground,
            theme.muted_foreground,
            theme.secondary,
            theme.secondary_foreground,
            theme.success,
            theme.success_foreground,
            theme.warning,
            theme.warning_foreground,
        )
    };
    let bin_dir_text = state.binary_status.bin_dir.display().to_string();
    let db_path_text = state
        .db
        .as_ref()
        .map(|d| d.db_path.display().to_string())
        .unwrap_or_else(|| "Veritabanı devre dışı".to_string());
    let detected_gpu_label = state
        .detected_gpu
        .map(|g| format!("Algılanan: {}", g.short_label()))
        .unwrap_or_else(|| "Algılama bekleniyor".to_string());

    let header = page_header(
        "Ayarlar",
        "Harici araçlar, GPU donanım hızlandırma, paralel kuyruk, oturum, Whisper ve bildirimler.",
        Some(
            Button::new("refresh-bins-btn")
                .secondary()
                .small()
                .label("Araçları Yeniden Tara")
                .on_click(cx.listener(|this, _, _, cx| {
                    this.refresh_binaries(cx);
                }))
                .into_any_element(),
        ),
        cx,
    );

    let bin_card = surface_card(cx)
        .child(
            div()
                .h_flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .v_flex()
                        .gap_1()
                        .child(
                            div()
                                .text_sm()
                                .font_semibold()
                                .text_color(foreground)
                                .child("Harici Araçlar (bin/ Klasörü)"),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(muted_foreground)
                                .child(
                                    state
                                        .binary_download_note
                                        .clone()
                                        .unwrap_or(bin_dir_text),
                                ),
                        ),
                )
                .child(
                    Button::new("download-bins-btn")
                        .primary()
                        .small()
                        .loading(state.is_downloading_binaries)
                        .label(if state.is_downloading_binaries {
                            "İndiriliyor..."
                        } else if state.binary_status.all_ready() {
                            "Tüm Araçlar Hazır"
                        } else {
                            "Eksik Araçları İndir"
                        })
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.download_missing_binaries(cx);
                        })),
                ),
        )
        .child(
            div()
                .h_flex()
                .w_full()
                .gap_3()
                .child(binary_row("yt-dlp.exe", state.binary_status.yt_dlp_found, cx))
                .child(binary_row("ffmpeg.exe", state.binary_status.ffmpeg_found, cx))
                .child(binary_row("aria2c.exe", state.binary_status.aria2c_found, cx)),
        );

    let gpu_buttons: Vec<_> = GpuEncoder::ALL
        .iter()
        .copied()
        .enumerate()
        .map(|(ix, enc)| {
            let selected = state.gpu_encoder == enc;
            let btn = Button::new(SharedString::from(format!("gpu-enc-{ix}")))
                .small()
                .label(enc.short_label())
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.set_gpu_encoder(enc, cx);
                }));
            if selected {
                btn.primary()
            } else {
                btn.secondary()
            }
        })
        .collect();

    let gpu_card = surface_card(cx)
        .flex_1()
        .child(
            div()
                .h_flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .h_flex()
                        .items_center()
                        .gap_2()
                        .text_sm()
                        .font_semibold()
                        .text_color(foreground)
                        .child(Icon::new(IconName::Cpu).small())
                        .child("GPU Donanım Hızlandırma (FFmpeg)"),
                )
                .child(status_pill(
                    detected_gpu_label,
                    secondary,
                    secondary_foreground,
                )),
        )
        .child(
            div()
                .text_xs()
                .text_color(muted_foreground)
                .child("Birleştirme ve dönüştürme işlemlerinde kullanılacak donanım kodlayıcıyı seçin."),
        )
        .child(div().h_flex().flex_wrap().gap_2().children(gpu_buttons));

    let channel_stable_btn = channel_button(
        "channel-stable",
        ReleaseChannel::Stable,
        state.release_channel == ReleaseChannel::Stable,
        cx,
    );
    let channel_nightly_btn = channel_button(
        "channel-nightly",
        ReleaseChannel::Nightly,
        state.release_channel == ReleaseChannel::Nightly,
        cx,
    );

    let concurrency_buttons: Vec<_> = [1usize, 2, 3, 5]
        .into_iter()
        .map(|n| {
            let selected = state.max_concurrent == n;
            let btn = Button::new(SharedString::from(format!("conc-{n}")))
                .small()
                .label(format!("{n} Paralel"))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.set_max_concurrent(n, cx);
                }));
            if selected {
                btn.primary()
            } else {
                btn.secondary()
            }
        })
        .collect();

    let default_aria2_switch = Switch::new("settings-aria2c-switch")
        .checked(state.use_aria2c)
        .label("Varsayılan olarak aria2c çoklu bağlantı kullan")
        .on_click(cx.listener(|this, checked: &bool, _, cx| {
            this.set_use_aria2c(*checked, cx);
        }));

    let notif_switch = Switch::new("settings-notif-switch")
        .checked(state.notifications_enabled)
        .label("Windows masaüstü bildirimleri ve Sistem Tepsisi aktif")
        .on_click(cx.listener(|this, checked: &bool, _, cx| {
            this.set_notifications_enabled(*checked, cx);
        }));

    let output_dir_text = state.output_dir.display().to_string();
    let open_output_dir = state.output_dir.clone();
    let pick_dir_btn = Button::new("settings-pick-dir-btn")
        .secondary()
        .small()
        .icon(IconName::FolderOpen)
        .label("Klasör Seç")
        .on_click(cx.listener(|this, _, _, cx| {
            this.pick_output_directory(cx);
        }));
    let open_dir_btn = Button::new("settings-open-dir-btn")
        .ghost()
        .small()
        .label("Gezginde Aç")
        .on_click(cx.listener(move |this, _, _, cx| {
            this.open_path_in_explorer(open_output_dir.clone(), cx);
        }));

    let channel_card = surface_card(cx)
        .flex_1()
        .child(
            div()
                .h_flex()
                .items_center()
                .gap_2()
                .text_sm()
                .font_semibold()
                .text_color(foreground)
                .child(Icon::new(IconName::ArrowDown).small())
                .child("yt-dlp Kanalı, Kuyruk & Klasör"),
        )
        .child(
            div()
                .text_xs()
                .text_color(muted_foreground)
                .child(format!("SQLite: {db_path_text}")),
        )
        .child(
            div()
                .h_flex()
                .items_center()
                .justify_between()
                .gap_2()
                .child(
                    div()
                        .flex_1()
                        .text_xs()
                        .text_color(muted_foreground)
                        .truncate()
                        .child(format!("Çıktı: {output_dir_text}")),
                )
                .child(pick_dir_btn)
                .child(open_dir_btn),
        )
        .child(
            div()
                .h_flex()
                .gap_2()
                .child(channel_stable_btn)
                .child(channel_nightly_btn),
        )
        .child(div().h_flex().flex_wrap().gap_2().children(concurrency_buttons))
        .child(default_aria2_switch)
        .child(notif_switch);

    let auth_pill_bg = if state.auth_status.is_signed_in() {
        success
    } else {
        secondary
    };
    let auth_pill_fg = if state.auth_status.is_signed_in() {
        success_foreground
    } else {
        secondary_foreground
    };

    let login_btn = Button::new("yt-login-btn")
        .primary()
        .small()
        .icon(IconName::Bot)
        .loading(state.is_authenticating)
        .label(if state.is_authenticating {
            "Giriş Penceresi Açık..."
        } else if state.auth_status.is_signed_in() {
            "Yeniden Giriş Yap"
        } else {
            "YouTube'a Giriş Yap"
        })
        .on_click(cx.listener(|this, _, _, cx| {
            this.start_youtube_login(cx);
        }));

    let logout_btn = state.auth_status.is_signed_in().then(|| {
        Button::new("yt-logout-btn")
            .secondary()
            .small()
            .label("Oturumu Kapat")
            .on_click(cx.listener(|this, _, _, cx| {
                this.sign_out_youtube(cx);
            }))
    });

    let po_token_switch = Switch::new("po-token-switch")
        .checked(state.po_token_config.enabled)
        .label("PO Token Koruması Etkin (bgutil-ytdlp-pot-provider)")
        .on_click(cx.listener(|this, checked: &bool, _, cx| {
            this.set_po_token_enabled(*checked, cx);
        }));

    let pot_status_pill = match &state.pot_status {
        Some(st) if st.reachable && st.plugin_installed => {
            status_pill("PO Hazır", success, success_foreground)
        }
        Some(st) if st.reachable || st.plugin_installed => {
            status_pill(st.detail.clone(), warning, warning_foreground)
        }
        Some(_) => status_pill("PO Yanıt Yok", secondary, secondary_foreground),
        None => status_pill("Kontrol edilmedi", secondary, secondary_foreground),
    };

    let pot_check_btn = Button::new("pot-check-btn")
        .secondary()
        .small()
        .label("Sağlık Kontrolü")
        .on_click(cx.listener(|this, _, _, cx| {
            this.check_pot_health(cx);
        }));

    let pot_install_btn = Button::new("pot-install-btn")
        .secondary()
        .small()
        .loading(state.is_installing_pot_plugin)
        .label(if state.is_installing_pot_plugin {
            "Kuruluyor..."
        } else {
            "PO Eklentisini Kur"
        })
        .on_click(cx.listener(|this, _, _, cx| {
            this.install_pot_plugin(cx);
        }));

    let auth_card = surface_card(cx)
        .flex_1()
        .child(
            div()
                .h_flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .h_flex()
                        .items_center()
                        .gap_2()
                        .text_sm()
                        .font_semibold()
                        .text_color(foreground)
                        .child(Icon::new(IconName::CircleUser).small())
                        .child("YouTube Oturumu & Bot Koruması (PO Token)"),
                )
                .child(status_pill(
                    state.auth_status.summary_label(),
                    auth_pill_bg,
                    auth_pill_fg,
                )),
        )
        .child(
            div()
                .text_xs()
                .text_color(muted_foreground)
                .child(format!(
                    "Netscape cookies.txt: {}",
                    state.cookies_path.display()
                )),
        )
        .child(
            div()
                .h_flex()
                .gap_2()
                .child(login_btn)
                .when_some(logout_btn, |this, btn| this.child(btn)),
        )
        .child(po_token_switch)
        .child(
            div()
                .h_flex()
                .items_center()
                .gap_2()
                .child(div().flex_1().child(Input::new(&shell.po_token_url_input)))
                .child(pot_check_btn)
                .child(pot_install_btn),
        )
        .child(
            div()
                .h_flex()
                .items_center()
                .justify_between()
                .text_xs()
                .text_color(muted_foreground)
                .child("bgutil HTTP sunucusu (varsayılan :4416)")
                .child(pot_status_pill),
        );

    let whisper_switch = Switch::new("whisper-enable-switch")
        .checked(state.whisper_config.enabled)
        .label("Altyazısız videolarda otomatik yerel transkript üret")
        .on_click(cx.listener(|this, checked: &bool, _, cx| {
            this.set_whisper_enabled(*checked, cx);
        }));

    let whisper_srt_btn = whisper_format_button(
        "whisper-srt",
        ".SRT",
        TranscriptFormat::Srt,
        state.whisper_config.format == TranscriptFormat::Srt,
        cx,
    );
    let whisper_txt_btn = whisper_format_button(
        "whisper-txt",
        ".TXT",
        TranscriptFormat::Txt,
        state.whisper_config.format == TranscriptFormat::Txt,
        cx,
    );

    let whisper_card = surface_card(cx)
        .flex_1()
        .child(
            div()
                .h_flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .h_flex()
                        .items_center()
                        .gap_2()
                        .text_sm()
                        .font_semibold()
                        .text_color(foreground)
                        .child(Icon::new(IconName::Mic).small())
                        .child("Yerel Yapay Zeka (faster-whisper)"),
                )
                .child(status_pill(
                    if state.whisper_config.enabled {
                        "Aktif"
                    } else {
                        "Opsiyonel · Pasif"
                    },
                    secondary,
                    secondary_foreground,
                )),
        )
        .child(
            div()
                .text_xs()
                .text_color(muted_foreground)
                .child(format!(
                    "İndirme sonrası yerel CLI kancası (Model: {}).",
                    state.whisper_config.model
                )),
        )
        .child(whisper_switch)
        .child(
            div()
                .h_flex()
                .gap_2()
                .child(whisper_srt_btn)
                .child(whisper_txt_btn),
        );

    // Faz 6: Tarayıcı Eklentisi IPC & Pano İzleme
    let ipc_switch = Switch::new("settings-ipc-switch")
        .checked(state.ipc_enabled)
        .label(format!(
            "Yerel Tarayıcı IPC Sunucusu (127.0.0.1:{})",
            state.ipc_port
        ))
        .on_click(cx.listener(|this, checked: &bool, _, cx| {
            this.set_ipc_enabled(*checked, cx);
        }));

    let clip_switch = Switch::new("settings-clip-switch")
        .checked(state.clipboard_watch_enabled)
        .label("Panoyu İzle (YouTube URL'si kopyalandığında algıla)")
        .on_click(cx.listener(|this, checked: &bool, _, cx| {
            this.set_clipboard_watch(*checked, cx);
        }));

    let smart_switch = Switch::new("settings-smart-switch")
        .checked(state.smart_mode_enabled)
        .label("Akıllı Mod (Pano/Keşfet URL'lerini otomatik indir)")
        .on_click(cx.listener(|this, checked: &bool, _, cx| {
            this.set_smart_mode(*checked, cx);
        }));

    let copy_token_btn = Button::new("ipc-copy-token-btn")
        .secondary()
        .small()
        .label("Token Kopyala")
        .on_click(cx.listener(|this, _, _, cx| {
            this.copy_ipc_token(cx);
        }));

    let regen_token_btn = Button::new("ipc-regen-token-btn")
        .ghost()
        .small()
        .label("Yenile")
        .on_click(cx.listener(|this, _, _, cx| {
            this.regenerate_ipc_token(cx);
        }));

    let token_preview: String = if state.ipc_token.len() > 12 {
        format!(
            "{}••••{}",
            &state.ipc_token[..6],
            &state.ipc_token[state.ipc_token.len() - 4..]
        )
    } else {
        state.ipc_token.clone()
    };

    let bridge_card = surface_card(cx)
        .flex_1()
        .child(
            div()
                .h_flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .h_flex()
                        .items_center()
                        .gap_2()
                        .text_sm()
                        .font_semibold()
                        .text_color(foreground)
                        .child(Icon::new(IconName::Globe).small())
                        .child("Tarayıcı Eklentisi & Pano Köprüsü"),
                )
                .child(status_pill(
                    if state.ipc_enabled {
                        "IPC Açık"
                    } else {
                        "Kapalı"
                    },
                    if state.ipc_enabled {
                        success
                    } else {
                        secondary
                    },
                    if state.ipc_enabled {
                        success_foreground
                    } else {
                        secondary_foreground
                    },
                )),
        )
        .child(
            div()
                .text_xs()
                .text_color(muted_foreground)
                .child("Chrome/Edge eklentisi proje içindeki extension/ klasöründen yüklenebilir."),
        )
        .child(ipc_switch)
        .child(
            div()
                .h_flex()
                .items_center()
                .justify_between()
                .gap_2()
                .child(
                    div()
                        .text_xs()
                        .text_color(muted_foreground)
                        .child(format!("IPC Token: {token_preview}")),
                )
                .child(
                    div()
                        .h_flex()
                        .gap_2()
                        .child(copy_token_btn)
                        .child(regen_token_btn),
                ),
        )
        .child(clip_switch)
        .child(smart_switch);

    // Faz 7: Ağ, Proxy, Hız Sınırı & Gece Zamanlayıcı
    let retry_buttons: Vec<_> = [1u32, 5, 10, 20]
        .into_iter()
        .map(|n| {
            let selected = state.max_retries == n;
            let btn = Button::new(SharedString::from(format!("retry-{n}")))
                .small()
                .label(format!("{n} Deneme"))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.set_max_retries(n, cx);
                }));
            if selected {
                btn.primary()
            } else {
                btn.secondary()
            }
        })
        .collect();

    let schedule_switch = Switch::new("settings-schedule-switch")
        .checked(state.schedule_enabled)
        .label("Gece / Zaman Penceresi Zamanlayıcısı Etkin")
        .on_click(cx.listener(|this, checked: &bool, _, cx| {
            this.set_schedule_enabled(*checked, cx);
        }));

    let network_card = surface_card(cx)
        .flex_1()
        .child(
            div()
                .h_flex()
                .items_center()
                .gap_2()
                .text_sm()
                .font_semibold()
                .text_color(foreground)
                .child(Icon::new(IconName::Settings).small())
                .child("Ağ, Proxy, Hız Sınırı & Zamanlayıcı"),
        )
        .child(
            div()
                .h_flex()
                .w_full()
                .gap_2()
                .items_center()
                .child(
                    div()
                        .w(px(170.))
                        .child(Input::new(&shell.rate_limit_input)),
                )
                .child(div().flex_1().child(Input::new(&shell.proxy_url_input))),
        )
        .child(
            div()
                .h_flex()
                .items_center()
                .gap_2()
                .flex_wrap()
                .child(
                    div()
                        .text_xs()
                        .text_color(muted_foreground)
                        .child("Yeniden Deneme (--retries):"),
                )
                .children(retry_buttons),
        )
        .child(schedule_switch)
        .child(
            div()
                .h_flex()
                .items_center()
                .gap_2()
                .child(
                    div()
                        .text_xs()
                        .text_color(muted_foreground)
                        .child("Başlangıç–Bitiş (HH:MM):"),
                )
                .child(
                    div()
                        .w(px(90.))
                        .child(Input::new(&shell.schedule_start_input)),
                )
                .child("→")
                .child(
                    div()
                        .w(px(90.))
                        .child(Input::new(&shell.schedule_end_input)),
                ),
        );

    // Faz 5 & 8: Dosya İsimlendirme & Plex/Jellyfin Arşiv
    let tpl_reset_btn = Button::new("tpl-reset-btn")
        .secondary()
        .small()
        .label("Varsayılan")
        .on_click(cx.listener(|this, _, window, cx| {
            this.reset_filename_template(window, cx);
        }));

    let nfo_settings_switch = Switch::new("settings-nfo-switch")
        .checked(state.generate_nfo)
        .label("Plex / Jellyfin / Kodi uyumlu .nfo yan dosyası üret")
        .on_click(cx.listener(|this, checked: &bool, _, cx| {
            this.set_generate_nfo(*checked, cx);
        }));

    let comments_settings_switch = Switch::new("settings-comments-switch")
        .checked(state.fetch_comments)
        .label("Yorumları .info.json ile indirip SQLite FTS5 aramasına ekle")
        .on_click(cx.listener(|this, checked: &bool, _, cx| {
            this.set_fetch_comments(*checked, cx);
        }));

    let archive_card = surface_card(cx)
        .child(
            div()
                .h_flex()
                .items_center()
                .gap_2()
                .text_sm()
                .font_semibold()
                .text_color(foreground)
                .child(Icon::new(IconName::Folder).small())
                .child("Dosya İsimlendirme Şablonu & Medya Sunucusu Arşivi"),
        )
        .child(
            div()
                .h_flex()
                .w_full()
                .gap_2()
                .items_center()
                .child(
                    div()
                        .flex_1()
                        .child(Input::new(&shell.filename_template_input)),
                )
                .child(tpl_reset_btn),
        )
        .child(nfo_settings_switch)
        .child(comments_settings_switch);

    div()
        .v_flex()
        .w_full()
        .gap_5()
        .child(header)
        .child(bin_card)
        .child(
            div()
                .h_flex()
                .w_full()
                .gap_4()
                .items_start()
                .child(gpu_card)
                .child(channel_card),
        )
        .child(
            div()
                .h_flex()
                .w_full()
                .gap_4()
                .items_start()
                .child(auth_card)
                .child(whisper_card),
        )
        .child(
            div()
                .h_flex()
                .w_full()
                .gap_4()
                .items_start()
                .child(bridge_card)
                .child(network_card),
        )
        .child(archive_card)
}

fn binary_row(name: &'static str, found: bool, cx: &gpui_kit::App) -> impl IntoElement {
    let theme = cx.theme();
    let (badge_bg, badge_fg, status_text, icon) = if found {
        (
            theme.success,
            theme.success_foreground,
            "Mevcut",
            IconName::CircleCheck,
        )
    } else {
        (
            theme.secondary,
            theme.muted_foreground,
            "Eksik",
            IconName::CircleAlert,
        )
    };

    div()
        .flex_1()
        .h_flex()
        .items_center()
        .justify_between()
        .px_3()
        .py_2()
        .rounded(theme.radius)
        .bg(theme.background)
        .border_1()
        .border_color(theme.border)
        .child(
            div()
                .h_flex()
                .items_center()
                .gap_2()
                .text_sm()
                .text_color(theme.foreground)
                .child(Icon::new(icon).small())
                .child(name),
        )
        .child(status_pill(status_text, badge_bg, badge_fg))
}

fn channel_button(
    id: &'static str,
    channel: ReleaseChannel,
    selected: bool,
    cx: &mut Context<AppShell>,
) -> impl IntoElement + use<> {
    let btn = Button::new(id)
        .small()
        .label(channel.display_name())
        .on_click(cx.listener(move |this, _, _, cx| {
            this.set_release_channel(channel, cx);
        }));
    if selected {
        btn.primary()
    } else {
        btn.secondary()
    }
}

fn whisper_format_button(
    id: &'static str,
    label: &'static str,
    fmt: TranscriptFormat,
    selected: bool,
    cx: &mut Context<AppShell>,
) -> impl IntoElement + use<> {
    let btn = Button::new(id)
        .small()
        .label(label)
        .on_click(cx.listener(move |this, _, _, cx| {
            this.set_whisper_format(fmt, cx);
        }));
    if selected {
        btn.primary()
    } else {
        btn.secondary()
    }
}
