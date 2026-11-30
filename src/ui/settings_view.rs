use crate::engine::ffmpeg::GpuEncoder;
use crate::engine::updater::ReleaseChannel;
use crate::engine::whisper::TranscriptFormat;
use crate::ui::app_shell::AppShell;
use crate::ui::{card_title, page_header, status_pill, surface_card};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::Input;
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{ActiveTheme as _, Icon, IconName, Sizable as _, StyledExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, App, Context, Div, IntoElement, ParentElement as _, SharedString, Styled as _,
    div, px,
};

pub fn render(shell: &AppShell, cx: &mut Context<AppShell>) -> impl IntoElement {
    let power = shell.state.power_mode;

    let header = page_header("Ayarlar", None, cx);

    let page = div()
        .v_flex()
        .w_full()
        .gap_5()
        .child(header)
        .child(
            div()
                .h_flex()
                .w_full()
                .gap_4()
                .items_start()
                .child(render_general_card(shell, cx))
                .child(render_folder_card(shell, cx)),
        )
        .child(
            div()
                .h_flex()
                .w_full()
                .gap_4()
                .items_start()
                .child(render_account_card(shell, cx))
                .child(render_tools_card(shell, cx)),
        );

    if !power {
        return page;
    }

    page.child(
        div()
            .h_flex()
            .w_full()
            .gap_4()
            .items_start()
            .child(render_engine_card(shell, cx))
            .child(render_network_card(shell, cx)),
    )
    .child(
        div()
            .h_flex()
            .w_full()
            .gap_4()
            .items_start()
            .child(render_bridge_card(shell, cx))
            .child(render_whisper_card(shell, cx)),
    )
    .child(render_archive_card(shell, cx))
}

fn row_label(text: &'static str, cx: &App) -> Div {
    div()
        .w(px(96.))
        .flex_shrink_0()
        .text_xs()
        .text_color(cx.theme().muted_foreground)
        .child(text)
}

fn toggle_button(id: impl Into<SharedString>, label: impl Into<SharedString>, selected: bool) -> Button {
    let btn = Button::new(id.into()).small().label(label.into());
    if selected { btn.primary() } else { btn.outline() }
}

fn render_general_card(shell: &AppShell, cx: &mut Context<AppShell>) -> AnyElement {
    let state = &shell.state;

    let mode_simple = toggle_button("settings-mode-simple", "Basit", !state.power_mode)
        .on_click(cx.listener(|this, _, _, cx| this.set_power_mode(false, cx)));
    let mode_power = toggle_button("settings-mode-power", "Gelişmiş", state.power_mode)
        .on_click(cx.listener(|this, _, _, cx| this.set_power_mode(true, cx)));

    let theme_light = toggle_button("settings-theme-light", "Açık", !state.dark_mode)
        .icon(IconName::Sun)
        .on_click(cx.listener(|this, _, window, cx| this.set_dark_mode(false, window, cx)));
    let theme_dark = toggle_button("settings-theme-dark", "Koyu", state.dark_mode)
        .icon(IconName::Moon)
        .on_click(cx.listener(|this, _, window, cx| this.set_dark_mode(true, window, cx)));

    let notif_switch = Switch::new("settings-notif-switch")
        .checked(state.notifications_enabled)
        .label("Masaüstü bildirimleri")
        .on_click(cx.listener(|this, checked: &bool, _, cx| {
            this.set_notifications_enabled(*checked, cx);
        }));

    surface_card(cx)
        .flex_1()
        .child(card_title(IconName::Settings, "Genel", cx))
        .child(
            div()
                .h_flex()
                .items_center()
                .gap_2()
                .child(row_label("Arayüz modu", cx))
                .child(mode_simple)
                .child(mode_power),
        )
        .child(
            div()
                .h_flex()
                .items_center()
                .gap_2()
                .child(row_label("Tema", cx))
                .child(theme_light)
                .child(theme_dark),
        )
        .child(notif_switch)
        .into_any_element()
}

fn render_folder_card(shell: &AppShell, cx: &mut Context<AppShell>) -> AnyElement {
    let state = &shell.state;
    let muted_foreground = cx.theme().muted_foreground;
    let output_dir_text = state.output_dir.display().to_string();
    let open_output_dir = state.output_dir.clone();

    surface_card(cx)
        .flex_1()
        .child(card_title(IconName::Folder, "İndirme Klasörü", cx))
        .child(
            div()
                .text_sm()
                .text_color(muted_foreground)
                .truncate()
                .child(output_dir_text),
        )
        .child(
            div()
                .h_flex()
                .gap_2()
                .child(
                    Button::new("settings-pick-dir-btn")
                        .outline()
                        .small()
                        .icon(IconName::FolderOpen)
                        .label("Değiştir")
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.pick_output_directory(cx);
                        })),
                )
                .child(
                    Button::new("settings-open-dir-btn")
                        .ghost()
                        .small()
                        .label("Gezginde Aç")
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.open_path_in_explorer(open_output_dir.clone(), cx);
                        })),
                ),
        )
        .into_any_element()
}

fn render_account_card(shell: &AppShell, cx: &mut Context<AppShell>) -> AnyElement {
    let state = &shell.state;
    let power = state.power_mode;
    let (secondary, secondary_foreground, success, success_foreground, warning, warning_foreground) = {
        let theme = cx.theme();
        (
            theme.secondary,
            theme.secondary_foreground,
            theme.success,
            theme.success_foreground,
            theme.warning,
            theme.warning_foreground,
        )
    };
    let signed_in = state.auth_status.is_signed_in();

    let login_btn = Button::new("yt-login-btn")
        .primary()
        .small()
        .loading(state.is_authenticating)
        .label(if signed_in { "Yeniden Giriş Yap" } else { "YouTube'a Giriş Yap" })
        .on_click(cx.listener(|this, _, _, cx| {
            this.start_youtube_login(cx);
        }));

    let logout_btn = signed_in.then(|| {
        Button::new("yt-logout-btn")
            .ghost()
            .small()
            .label("Çıkış Yap")
            .on_click(cx.listener(|this, _, _, cx| {
                this.sign_out_youtube(cx);
            }))
    });

    let mut card = surface_card(cx)
        .flex_1()
        .child(
            div()
                .h_flex()
                .items_center()
                .justify_between()
                .child(card_title(IconName::CircleUser, "YouTube Hesabı", cx))
                .child(status_pill(
                    state.auth_status.summary_label(),
                    if signed_in { success } else { secondary },
                    if signed_in { success_foreground } else { secondary_foreground },
                )),
        )
        .child(
            div()
                .h_flex()
                .gap_2()
                .child(login_btn)
                .when_some(logout_btn, |this, btn| this.child(btn)),
        );

    if power {
        let po_token_switch = Switch::new("po-token-switch")
            .checked(state.po_token_config.enabled)
            .label("PO Token (bgutil)")
            .on_click(cx.listener(|this, checked: &bool, _, cx| {
                this.set_po_token_enabled(*checked, cx);
            }));

        let pot_status_pill = match &state.pot_status {
            Some(st) if st.reachable && st.plugin_installed => {
                status_pill("Hazır", success, success_foreground)
            }
            Some(st) if st.reachable || st.plugin_installed => {
                status_pill(st.detail.clone(), warning, warning_foreground)
            }
            Some(_) => status_pill("Yanıt yok", secondary, secondary_foreground),
            None => status_pill("Bilinmiyor", secondary, secondary_foreground),
        };

        card = card
            .child(
                div()
                    .h_flex()
                    .items_center()
                    .justify_between()
                    .child(po_token_switch)
                    .when(state.po_token_config.enabled, |this| this.child(pot_status_pill)),
            )
            .when(state.po_token_config.enabled, |this| {
                this.child(
                    div()
                        .h_flex()
                        .items_center()
                        .gap_2()
                        .child(div().flex_1().child(Input::new(&shell.po_token_url_input).small()))
                        .child(
                            Button::new("pot-check-btn")
                                .outline()
                                .small()
                                .label("Kontrol Et")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.check_pot_health(cx);
                                })),
                        )
                        .child(
                            Button::new("pot-install-btn")
                                .outline()
                                .small()
                                .loading(state.is_installing_pot_plugin)
                                .label("Eklentiyi Kur")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.install_pot_plugin(cx);
                                })),
                        ),
                )
            });
    }

    card.into_any_element()
}

fn render_tools_card(shell: &AppShell, cx: &mut Context<AppShell>) -> AnyElement {
    let state = &shell.state;
    let muted_foreground = cx.theme().muted_foreground;
    let all_ready = state.binary_status.all_ready();

    surface_card(cx)
        .flex_1()
        .child(
            div()
                .h_flex()
                .items_center()
                .justify_between()
                .child(card_title(IconName::HardDrive, "Araçlar", cx))
                .child(
                    div()
                        .h_flex()
                        .gap_1()
                        .child(
                            Button::new("refresh-bins-btn")
                                .ghost()
                                .small()
                                .icon(IconName::RefreshCw)
                                .tooltip("Yeniden tara")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.refresh_binaries(cx);
                                })),
                        )
                        .when(!all_ready, |this| {
                            this.child(
                                Button::new("download-bins-btn")
                                    .primary()
                                    .small()
                                    .loading(state.is_downloading_binaries)
                                    .label("Eksikleri İndir")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.download_missing_binaries(cx);
                                    })),
                            )
                        }),
                ),
        )
        .child(
            div()
                .h_flex()
                .w_full()
                .gap_2()
                .child(binary_row("yt-dlp", state.binary_status.yt_dlp_found, cx))
                .child(binary_row("ffmpeg", state.binary_status.ffmpeg_found, cx))
                .child(binary_row("aria2c", state.binary_status.aria2c_found, cx)),
        )
        .when_some(state.binary_download_note.clone(), |this, note| {
            this.child(div().text_xs().text_color(muted_foreground).truncate().child(note))
        })
        .into_any_element()
}

fn render_engine_card(shell: &AppShell, cx: &mut Context<AppShell>) -> AnyElement {
    let state = &shell.state;
    let (secondary, secondary_foreground) = {
        let theme = cx.theme();
        (theme.secondary, theme.secondary_foreground)
    };

    let gpu_buttons: Vec<_> = GpuEncoder::ALL
        .iter()
        .copied()
        .enumerate()
        .map(|(ix, enc)| {
            toggle_button(format!("gpu-enc-{ix}"), enc.short_label(), state.gpu_encoder == enc)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.set_gpu_encoder(enc, cx);
                }))
        })
        .collect();

    let channel_buttons: Vec<_> = [ReleaseChannel::Stable, ReleaseChannel::Nightly]
        .into_iter()
        .enumerate()
        .map(|(ix, channel)| {
            toggle_button(
                format!("channel-{ix}"),
                channel.display_name(),
                state.release_channel == channel,
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                this.set_release_channel(channel, cx);
            }))
        })
        .collect();

    let concurrency_buttons: Vec<_> = [1usize, 2, 3, 5]
        .into_iter()
        .map(|n| {
            toggle_button(format!("conc-{n}"), n.to_string(), state.max_concurrent == n)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.set_max_concurrent(n, cx);
                }))
        })
        .collect();

    let detected = state.detected_gpu.map(|g| g.short_label());

    surface_card(cx)
        .flex_1()
        .child(card_title(IconName::Cpu, "İndirme Motoru", cx))
        .child(
            div()
                .h_flex()
                .items_center()
                .gap_2()
                .child(row_label("GPU kodlayıcı", cx))
                .child(div().h_flex().flex_wrap().gap_2().children(gpu_buttons))
                .when_some(detected, |this, d| {
                    this.child(status_pill(
                        format!("Algılanan: {d}"),
                        secondary,
                        secondary_foreground,
                    ))
                }),
        )
        .child(
            div()
                .h_flex()
                .items_center()
                .gap_2()
                .child(row_label("Eşzamanlı", cx))
                .children(concurrency_buttons),
        )
        .child(
            div()
                .h_flex()
                .items_center()
                .gap_2()
                .child(row_label("yt-dlp kanalı", cx))
                .children(channel_buttons),
        )
        .into_any_element()
}

fn render_network_card(shell: &AppShell, cx: &mut Context<AppShell>) -> AnyElement {
    let state = &shell.state;

    let retry_buttons: Vec<_> = [1u32, 5, 10, 20]
        .into_iter()
        .map(|n| {
            toggle_button(format!("retry-{n}"), n.to_string(), state.max_retries == n)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.set_max_retries(n, cx);
                }))
        })
        .collect();

    let schedule_switch = Switch::new("settings-schedule-switch")
        .checked(state.schedule_enabled)
        .label("Yalnızca belirli saatlerde indir")
        .on_click(cx.listener(|this, checked: &bool, _, cx| {
            this.set_schedule_enabled(*checked, cx);
        }));

    surface_card(cx)
        .flex_1()
        .child(card_title(IconName::Globe, "Ağ", cx))
        .child(
            div()
                .h_flex()
                .items_center()
                .gap_2()
                .child(row_label("Hız sınırı", cx))
                .child(div().w(px(140.)).child(Input::new(&shell.rate_limit_input).small())),
        )
        .child(
            div()
                .h_flex()
                .items_center()
                .gap_2()
                .child(row_label("Proxy", cx))
                .child(div().flex_1().child(Input::new(&shell.proxy_url_input).small())),
        )
        .child(
            div()
                .h_flex()
                .items_center()
                .gap_2()
                .child(row_label("Yeniden deneme", cx))
                .children(retry_buttons),
        )
        .child(schedule_switch)
        .when(state.schedule_enabled, |this| {
            this.child(
                div()
                    .h_flex()
                    .items_center()
                    .gap_2()
                    .child(row_label("Saat aralığı", cx))
                    .child(div().w(px(80.)).child(Input::new(&shell.schedule_start_input).small()))
                    .child("–")
                    .child(div().w(px(80.)).child(Input::new(&shell.schedule_end_input).small())),
            )
        })
        .into_any_element()
}

fn render_bridge_card(shell: &AppShell, cx: &mut Context<AppShell>) -> AnyElement {
    let state = &shell.state;
    let muted_foreground = cx.theme().muted_foreground;

    let ipc_switch = Switch::new("settings-ipc-switch")
        .checked(state.ipc_enabled)
        .label(format!("Tarayıcı eklentisi köprüsü (:{})", state.ipc_port))
        .on_click(cx.listener(|this, checked: &bool, _, cx| {
            this.set_ipc_enabled(*checked, cx);
        }));

    let clip_switch = Switch::new("settings-clip-switch")
        .checked(state.clipboard_watch_enabled)
        .label("Panodaki YouTube bağlantılarını algıla")
        .on_click(cx.listener(|this, checked: &bool, _, cx| {
            this.set_clipboard_watch(*checked, cx);
        }));

    let smart_switch = Switch::new("settings-smart-switch")
        .checked(state.smart_mode_enabled)
        .label("Akıllı Mod (algılanan bağlantıyı hemen indir)")
        .on_click(cx.listener(|this, checked: &bool, _, cx| {
            this.set_smart_mode(*checked, cx);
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

    surface_card(cx)
        .flex_1()
        .child(card_title(IconName::Globe, "Tarayıcı & Pano", cx))
        .child(ipc_switch)
        .when(state.ipc_enabled, |this| {
            this.child(
                div()
                    .h_flex()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(
                        div()
                            .text_xs()
                            .text_color(muted_foreground)
                            .child(format!("Token: {token_preview}")),
                    )
                    .child(
                        div()
                            .h_flex()
                            .gap_1()
                            .child(
                                Button::new("ipc-copy-token-btn")
                                    .outline()
                                    .xsmall()
                                    .label("Kopyala")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.copy_ipc_token(cx);
                                    })),
                            )
                            .child(
                                Button::new("ipc-regen-token-btn")
                                    .ghost()
                                    .xsmall()
                                    .label("Yenile")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.regenerate_ipc_token(cx);
                                    })),
                            ),
                    ),
            )
        })
        .child(clip_switch)
        .child(smart_switch)
        .into_any_element()
}

fn render_whisper_card(shell: &AppShell, cx: &mut Context<AppShell>) -> AnyElement {
    let state = &shell.state;

    let whisper_switch = Switch::new("whisper-enable-switch")
        .checked(state.whisper_config.enabled)
        .label("İndirme sonrası transkript üret")
        .on_click(cx.listener(|this, checked: &bool, _, cx| {
            this.set_whisper_enabled(*checked, cx);
        }));

    let format_buttons: Vec<_> = [(TranscriptFormat::Srt, ".srt"), (TranscriptFormat::Txt, ".txt")]
        .into_iter()
        .enumerate()
        .map(|(ix, (fmt, label))| {
            toggle_button(
                format!("whisper-fmt-{ix}"),
                label,
                state.whisper_config.format == fmt,
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                this.set_whisper_format(fmt, cx);
            }))
        })
        .collect();

    surface_card(cx)
        .flex_1()
        .child(card_title(IconName::Mic, "Transkript (Whisper)", cx))
        .child(whisper_switch)
        .when(state.whisper_config.enabled, |this| {
            this.child(div().h_flex().gap_2().children(format_buttons))
        })
        .into_any_element()
}

fn render_archive_card(shell: &AppShell, cx: &mut Context<AppShell>) -> AnyElement {
    let state = &shell.state;

    let tpl_reset_btn = Button::new("tpl-reset-btn")
        .ghost()
        .small()
        .label("Varsayılan")
        .on_click(cx.listener(|this, _, window, cx| {
            this.reset_filename_template(window, cx);
        }));

    let nfo_settings_switch = Switch::new("settings-nfo-switch")
        .checked(state.generate_nfo)
        .label("Plex / Jellyfin / Kodi için .nfo üret")
        .on_click(cx.listener(|this, checked: &bool, _, cx| {
            this.set_generate_nfo(*checked, cx);
        }));

    let comments_settings_switch = Switch::new("settings-comments-switch")
        .checked(state.fetch_comments)
        .label("Yorumları indirip aramaya ekle")
        .on_click(cx.listener(|this, checked: &bool, _, cx| {
            this.set_fetch_comments(*checked, cx);
        }));

    surface_card(cx)
        .child(card_title(IconName::Folder, "Dosya Adı & Arşiv", cx))
        .child(
            div()
                .h_flex()
                .w_full()
                .gap_2()
                .items_center()
                .child(row_label("Dosya adı şablonu", cx))
                .child(div().flex_1().child(Input::new(&shell.filename_template_input).small()))
                .child(tpl_reset_btn),
        )
        .child(nfo_settings_switch)
        .child(comments_settings_switch)
        .into_any_element()
}

fn binary_row(name: &'static str, found: bool, cx: &App) -> impl IntoElement {
    let theme = cx.theme();
    let (icon, icon_color) = if found {
        (IconName::CircleCheck, theme.success)
    } else {
        (IconName::CircleAlert, theme.danger)
    };

    div()
        .flex_1()
        .h_flex()
        .items_center()
        .gap_2()
        .px_3()
        .py_2()
        .rounded(theme.radius)
        .bg(theme.background)
        .border_1()
        .border_color(theme.border)
        .text_sm()
        .text_color(theme.foreground)
        .child(div().text_color(icon_color).child(Icon::new(icon).small()))
        .child(name)
}
