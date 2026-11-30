use crate::engine::queue::{format_bytes, format_duration};
use crate::engine::ytdlp::{CodecPreference, QualityPreset, SponsorBlockConfig};
use crate::ui::app_shell::AppShell;
use crate::ui::{page_header, status_pill, surface_card};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::Input;
use gpui_kit::component::slider::Slider;
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{ActiveTheme as _, Icon, IconName, Sizable as _, StyledExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    Context, IntoElement, ObjectFit, ParentElement as _, SharedString, Styled as _,
    StyledImage as _, div, img, px,
};

pub fn render(shell: &AppShell, cx: &mut Context<AppShell>) -> impl IntoElement {
    let state = &shell.state;
    let (
        foreground,
        muted_foreground,
        secondary,
        secondary_foreground,
        success,
        success_foreground,
        border,
        background,
    ) = {
        let theme = cx.theme();
        (
            theme.foreground,
            theme.muted_foreground,
            theme.secondary,
            theme.secondary_foreground,
            theme.success,
            theme.success_foreground,
            theme.border,
            theme.background,
        )
    };

    let header = page_header(
        "Yeni İndirme",
        "YouTube video, oynatma listesi veya kanal URL'sini analiz edin ya da hemen indirin.",
        Some(
            div()
                .h_flex()
                .items_center()
                .gap_2()
                .child(status_pill(
                    state.auth_status.summary_label(),
                    if state.auth_status.is_signed_in() {
                        success
                    } else {
                        secondary
                    },
                    if state.auth_status.is_signed_in() {
                        success_foreground
                    } else {
                        secondary_foreground
                    },
                ))
                .child(status_pill(
                    format!("Kodlayıcı: {}", state.gpu_encoder.short_label()),
                    secondary,
                    secondary_foreground,
                ))
                .into_any_element(),
        ),
        cx,
    );

    let analyze_btn = Button::new("analyze-url-btn")
        .secondary()
        .icon(IconName::Search)
        .label(if state.is_analyzing {
            "Analiz Ediliyor..."
        } else {
            "Analiz Et"
        })
        .loading(state.is_analyzing)
        .on_click(cx.listener(|this, _, _, cx| {
            this.analyze_current_url(cx);
        }));

    let quick_dl_btn = Button::new("quick-download-btn")
        .primary()
        .icon(IconName::ArrowDown)
        .label("Hızlı İndir")
        .on_click(cx.listener(|this, _, _, cx| {
            this.quick_download_current_url(cx);
        }));

    let explore_btn = Button::new("open-explore-btn")
        .secondary()
        .small()
        .icon(IconName::Globe)
        .label("YouTube Keşfet")
        .on_click(cx.listener(|this, _, _, cx| {
            this.open_youtube_explore(cx);
        }));

    let batch_txt_btn = Button::new("import-batch-txt-btn")
        .secondary()
        .small()
        .icon(IconName::FolderOpen)
        .label("Toplu .txt İçe Aktar")
        .on_click(cx.listener(|this, _, _, cx| {
            this.import_batch_txt_file(cx);
        }));

    let smart_mode_switch = Switch::new("dl-smart-mode-switch")
        .checked(state.smart_mode_enabled)
        .label("Akıllı Mod (Pano/Keşfet anında başlar)")
        .on_click(cx.listener(|this, checked: &bool, _, cx| {
            this.set_smart_mode(*checked, cx);
        }));

    let url_card = surface_card(cx)
        .child(
            div()
                .h_flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .text_sm()
                        .font_medium()
                        .text_color(foreground)
                        .child("Medya URL'si (Tekli, Çoklu veya .txt Sürükle-Bırak)"),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(muted_foreground)
                        .child("Enter veya Analiz Et · yt-dlp --dump-single-json"),
                ),
        )
        .child(
            div()
                .h_flex()
                .w_full()
                .gap_3()
                .items_center()
                .child(
                    div().flex_1().child(
                        Input::new(&shell.url_input)
                            .prefix(Icon::new(IconName::Search).small())
                            .cleanable(true),
                    ),
                )
                .child(analyze_btn)
                .child(quick_dl_btn),
        )
        .child(
            div()
                .h_flex()
                .w_full()
                .items_center()
                .justify_between()
                .gap_3()
                .child(
                    div()
                        .h_flex()
                        .items_center()
                        .gap_2()
                        .child(explore_btn)
                        .child(batch_txt_btn),
                )
                .child(smart_mode_switch),
        );

    let analyzed_card = state.analyzed_media.as_ref().map(|meta| {
        let duration_text = meta
            .duration_seconds
            .map(format_duration)
            .unwrap_or_else(|| "Canlı / Bilinmiyor".to_string());
        let channel_text = meta
            .channel
            .clone()
            .unwrap_or_else(|| "Bilinmeyen Kanal".to_string());
        let format_summary = if meta.is_playlist {
            format!(
                "Oynatma Listesi ({} video)",
                meta.entry_count.unwrap_or(0)
            )
        } else {
            format!("{} akış bulundu", meta.formats.len())
        };

        let start_btn = Button::new("enqueue-analyzed-btn")
            .primary()
            .icon(IconName::Play)
            .label("Kuyruğa Ekle & İndir")
            .on_click(cx.listener(|this, _, _, cx| {
                this.start_download_from_analyzed(cx);
            }));

        let thumb_box = match state.analyzed_thumbnail_path.clone() {
            Some(path) => div()
                .w(px(160.))
                .h(px(90.))
                .rounded_md()
                .overflow_hidden()
                .border_1()
                .border_color(border)
                .bg(background)
                .child(
                    img(path)
                        .w(px(160.))
                        .h(px(90.))
                        .object_fit(ObjectFit::Cover),
                )
                .into_any_element(),
            None => div()
                .w(px(160.))
                .h(px(90.))
                .rounded_md()
                .border_1()
                .border_color(border)
                .bg(background)
                .flex()
                .items_center()
                .justify_center()
                .text_color(muted_foreground)
                .child(Icon::new(IconName::Play))
                .into_any_element(),
        };

        let top_formats: Vec<_> = meta
            .formats
            .iter()
            .rev()
            .filter(|f| f.vcodec.is_some() || f.acodec.is_some())
            .take(8)
            .cloned()
            .enumerate()
            .map(|(ix, fmt)| {
                let fmt_id = fmt.format_id.clone();
                let is_selected = state.selected_custom_format_id.as_deref() == Some(&fmt_id);
                let res = fmt.resolution.as_deref().unwrap_or("Ses");
                let fps = fmt
                    .fps
                    .map(|v| format!("@{}fps", v.round() as u32))
                    .unwrap_or_default();
                let size_str = fmt
                    .filesize_approx
                    .map(|b| format!(" · {}", format_bytes(b)))
                    .unwrap_or_default();
                let codec = fmt
                    .vcodec
                    .as_deref()
                    .and_then(|v| v.split('.').next())
                    .unwrap_or(fmt.ext.as_str());
                let label = format!("#{} {res}{fps} ({codec}){size_str}", fmt.format_id);

                let btn = Button::new(SharedString::from(format!("fmt-pick-{ix}")))
                    .small()
                    .label(label)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.select_custom_format(Some(fmt_id.clone()), cx);
                    }));
                if is_selected {
                    btn.primary()
                } else {
                    btn.secondary()
                }
            })
            .collect();

        let sub_preview = if !meta.subtitle_langs.is_empty() {
            Some(format!(
                "Mevcut altyazılar: {}",
                meta.subtitle_langs.join(", ")
            ))
        } else {
            None
        };

        let active_target_label = state
            .selected_custom_format_id
            .as_ref()
            .map(|id| format!("Özel Akış: #{id}"))
            .unwrap_or_else(|| format!("Hedef: {}", state.selected_preset.label()));

        surface_card(cx)
            .child(
                div()
                    .h_flex()
                    .w_full()
                    .items_center()
                    .justify_between()
                    .gap_4()
                    .child(thumb_box)
                    .child(
                        div()
                            .v_flex()
                            .flex_1()
                            .gap_1()
                            .child(
                                div()
                                    .text_base()
                                    .font_semibold()
                                    .text_color(foreground)
                                    .child(meta.title.clone()),
                            )
                            .child(
                                div()
                                    .h_flex()
                                    .gap_2()
                                    .text_xs()
                                    .text_color(muted_foreground)
                                    .child(channel_text)
                                    .child("·")
                                    .child(duration_text)
                                    .child("·")
                                    .child(format_summary),
                            )
                            .when_some(sub_preview, |this, s| {
                                this.child(div().text_xs().text_color(muted_foreground).child(s))
                            }),
                    )
                    .child(start_btn),
            )
            .child(
                div()
                    .h_flex()
                    .flex_wrap()
                    .gap_2()
                    .child(status_pill("Hazır", success, success_foreground))
                    .child(status_pill(
                        active_target_label,
                        secondary,
                        secondary_foreground,
                    )),
            )
            .when(!top_formats.is_empty(), |this| {
                this.child(
                    div()
                        .v_flex()
                        .gap_1()
                        .child(
                            div()
                                .text_xs()
                                .text_color(muted_foreground)
                                .child("İsteğe bağlı özel akış seçimi (tekrar tıklayarak sıfırlanır):"),
                        )
                        .child(div().h_flex().flex_wrap().gap_2().children(top_formats)),
                )
            })
    });

    let preset_buttons: Vec<_> = QualityPreset::ALL
        .iter()
        .copied()
        .enumerate()
        .map(|(ix, preset)| {
            let selected = state.selected_preset == preset;
            let btn = Button::new(SharedString::from(format!("preset-{ix}")))
                .small()
                .label(preset.label())
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.set_quality_preset(preset, cx);
                }));
            if selected {
                btn.primary()
            } else {
                btn.secondary()
            }
        })
        .collect();

    let codec_buttons: Vec<_> = CodecPreference::ALL
        .iter()
        .copied()
        .enumerate()
        .map(|(ix, codec)| {
            let selected = state.codec_preference == codec;
            let btn = Button::new(SharedString::from(format!("codec-{ix}")))
                .small()
                .label(codec.label())
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.set_codec_preference(codec, cx);
                }));
            if selected {
                btn.primary()
            } else {
                btn.secondary()
            }
        })
        .collect();

    let write_subs_switch = Switch::new("dl-write-subs-switch")
        .checked(state.write_subtitles)
        .label("Altyazı İndir (--write-subs)")
        .on_click(cx.listener(|this, checked: &bool, _, cx| {
            this.set_write_subtitles(*checked, cx);
        }));

    let embed_subs_switch = Switch::new("dl-embed-subs-switch")
        .checked(state.embed_subtitles)
        .label("Altyazıyı Göm (--embed-subs)")
        .on_click(cx.listener(|this, checked: &bool, _, cx| {
            this.set_embed_subtitles(*checked, cx);
        }));

    let format_card = surface_card(cx)
        .flex_1()
        .child(
            div()
                .h_flex()
                .items_center()
                .gap_2()
                .text_sm()
                .font_semibold()
                .text_color(foreground)
                .child(Icon::new(IconName::LayoutDashboard).small())
                .child("Format, Kodek & Altyazı Seçici"),
        )
        .child(
            div()
                .text_xs()
                .text_color(muted_foreground)
                .child("Kalite ön ayarı, video kodeki (AV1/VP9/H.264) ve altyazı dillerini seçin."),
        )
        .child(div().h_flex().flex_wrap().gap_2().children(preset_buttons))
        .child(
            div()
                .h_flex()
                .items_center()
                .gap_2()
                .flex_wrap()
                .child(div().text_xs().text_color(muted_foreground).child("Kodek:"))
                .children(codec_buttons),
        )
        .child(
            div()
                .h_flex()
                .items_center()
                .flex_wrap()
                .gap_3()
                .child(write_subs_switch)
                .child(embed_subs_switch)
                .child(
                    div()
                        .w(px(120.))
                        .child(Input::new(&shell.subtitle_langs_input)),
                ),
        );

    let aria2_switch = Switch::new("dl-aria2c-switch")
        .checked(state.use_aria2c)
        .label("aria2c Çoklu Parça Hızlandırma (-x 16)")
        .on_click(cx.listener(|this, checked: &bool, _, cx| {
            this.set_use_aria2c(*checked, cx);
        }));

    let metadata_switch = Switch::new("dl-metadata-switch")
        .checked(state.embed_metadata)
        .label("Video Metadata Göm (--embed-metadata)")
        .on_click(cx.listener(|this, checked: &bool, _, cx| {
            this.set_embed_metadata(*checked, cx);
        }));

    let thumb_switch = Switch::new("dl-thumb-switch")
        .checked(state.embed_thumbnail)
        .label("Kapak Görseli Göm (--embed-thumbnail)")
        .on_click(cx.listener(|this, checked: &bool, _, cx| {
            this.set_embed_thumbnail(*checked, cx);
        }));

    let live_start_switch = Switch::new("dl-live-start-switch")
        .checked(state.live_from_start)
        .label("Canlı Yayını Baştan Kaydet (--live-from-start)")
        .on_click(cx.listener(|this, checked: &bool, _, cx| {
            this.set_live_from_start(*checked, cx);
        }));

    let live_chat_switch = Switch::new("dl-live-chat-switch")
        .checked(state.download_live_chat)
        .label("Canlı Sohbet Akışını İndir (live_chat)")
        .on_click(cx.listener(|this, checked: &bool, _, cx| {
            this.set_download_live_chat(*checked, cx);
        }));

    let wait_live_btn = Button::new("dl-wait-live-btn")
        .secondary()
        .small()
        .label(if state.wait_for_video_secs == 0 {
            "Prömiyer Bekle: Kapalı".to_string()
        } else {
            format!("Prömiyer Bekle: {}sn", state.wait_for_video_secs)
        })
        .on_click(cx.listener(|this, _, _, cx| {
            this.cycle_wait_for_video(cx);
        }));

    let nfo_switch = Switch::new("dl-nfo-switch")
        .checked(state.generate_nfo)
        .label("Plex/Jellyfin .nfo Yaz")
        .on_click(cx.listener(|this, checked: &bool, _, cx| {
            this.set_generate_nfo(*checked, cx);
        }));

    let comments_switch = Switch::new("dl-comments-switch")
        .checked(state.fetch_comments)
        .label("Yorumları FTS5 Arşive Kaydet")
        .on_click(cx.listener(|this, checked: &bool, _, cx| {
            this.set_fetch_comments(*checked, cx);
        }));

    let options_card = surface_card(cx)
        .flex_1()
        .child(
            div()
                .h_flex()
                .items_center()
                .gap_2()
                .text_sm()
                .font_semibold()
                .text_color(foreground)
                .child(Icon::new(IconName::Globe).small())
                .child("İndirme Seçenekleri, Canlı Yayın & Arşiv"),
        )
        .child(
            div()
                .v_flex()
                .gap_2()
                .child(aria2_switch)
                .child(metadata_switch)
                .child(thumb_switch)
                .child(live_start_switch)
                .child(
                    div()
                        .h_flex()
                        .items_center()
                        .flex_wrap()
                        .gap_3()
                        .child(live_chat_switch)
                        .child(wait_live_btn),
                )
                .child(
                    div()
                        .h_flex()
                        .items_center()
                        .flex_wrap()
                        .gap_3()
                        .child(nfo_switch)
                        .child(comments_switch),
                ),
        );

    // Faz 4: Timeline Trimmer (--download-sections)
    let trim_switch = Switch::new("trim-enable-switch")
        .checked(state.trim_enabled)
        .label("Kısmi İndirme (Timeline Trimmer)")
        .on_click(cx.listener(|this, checked: &bool, _, cx| {
            this.set_trim_enabled(*checked, cx);
        }));

    let trim_start_str = format_duration(state.trim_start_sec);
    let trim_end_val = state.trim_end_sec.unwrap_or(state.trim_duration_sec);
    let trim_end_str = format_duration(trim_end_val);
    let trim_arg_preview = state
        .active_trim_range()
        .map(|r| r.to_ytdlp_section())
        .unwrap_or_else(|| "Tam video".to_string());

    let trimmer_card = surface_card(cx)
        .flex_1()
        .child(
            div()
                .h_flex()
                .items_center()
                .justify_between()
                .child(trim_switch)
                .child(status_pill(
                    format!("{trim_start_str} → {trim_end_str}"),
                    secondary,
                    secondary_foreground,
                )),
        )
        .child(Slider::new(&shell.trim_slider))
        .child(
            div()
                .h_flex()
                .items_center()
                .justify_between()
                .text_xs()
                .text_color(muted_foreground)
                .child(format!("Toplam: {}", format_duration(state.trim_duration_sec)))
                .child(format!("--download-sections {trim_arg_preview}")),
        );

    // Faz 4: SponsorBlock
    let sb_remove_switch = Switch::new("sb-remove-switch")
        .checked(state.sponsorblock.remove_sponsors)
        .label("Sponsorlu bölümleri kesip at (--sponsorblock-remove)")
        .on_click(cx.listener(|this, checked: &bool, _, cx| {
            this.toggle_sponsorblock_remove(*checked, cx);
        }));

    let sb_mark_switch = Switch::new("sb-mark-switch")
        .checked(state.sponsorblock.mark_chapters)
        .label("Bölüm işareti olarak ekle (--sponsorblock-mark)")
        .on_click(cx.listener(|this, checked: &bool, _, cx| {
            this.toggle_sponsorblock_mark(*checked, cx);
        }));

    let sb_category_buttons: Vec<_> = SponsorBlockConfig::ALL_CATEGORIES
        .iter()
        .copied()
        .enumerate()
        .map(|(ix, (key, label))| {
            let active = state.sponsorblock.categories.iter().any(|c| c == key);
            let btn = Button::new(SharedString::from(format!("sb-cat-{ix}")))
                .small()
                .label(label)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.toggle_sponsorblock_category(key, cx);
                }));
            if active {
                btn.primary()
            } else {
                btn.secondary()
            }
        })
        .collect();

    let sponsorblock_card = surface_card(cx)
        .flex_1()
        .child(
            div()
                .h_flex()
                .items_center()
                .gap_2()
                .text_sm()
                .font_semibold()
                .text_color(foreground)
                .child(Icon::new(IconName::Check).small())
                .child("SponsorBlock Otomatik Temizlik"),
        )
        .child(
            div()
                .v_flex()
                .gap_2()
                .child(sb_remove_switch)
                .child(sb_mark_switch),
        )
        .child(div().h_flex().flex_wrap().gap_2().children(sb_category_buttons));

    div()
        .v_flex()
        .w_full()
        .gap_5()
        .child(header)
        .child(url_card)
        .when_some(analyzed_card, |this, card| this.child(card))
        .child(
            div()
                .h_flex()
                .w_full()
                .gap_4()
                .items_start()
                .child(format_card)
                .child(options_card),
        )
        .child(
            div()
                .h_flex()
                .w_full()
                .gap_4()
                .items_start()
                .child(trimmer_card)
                .child(sponsorblock_card),
        )
}
