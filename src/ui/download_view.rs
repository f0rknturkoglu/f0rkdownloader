use crate::engine::queue::{format_bytes, format_duration};
use crate::engine::storyboard;
use crate::engine::ytdlp::{CodecPreference, QualityPreset, SponsorBlockConfig};
use crate::ui::app_shell::AppShell;
use crate::ui::{card_title, page_header, status_pill, surface_card};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::Input;
use gpui_kit::component::slider::Slider;
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{ActiveTheme as _, Icon, IconName, Sizable as _, StyledExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, Context, IntoElement, ObjectFit, ParentElement as _, SharedString, Styled as _,
    StyledImage as _, div, img, px,
};

pub fn render(shell: &AppShell, cx: &mut Context<AppShell>) -> impl IntoElement {
    let power = shell.state.power_mode;

    let header = page_header("Yeni İndirme", None, cx);
    let url_card = render_url_card(shell, cx);

    let mut page = div()
        .v_flex()
        .w_full()
        .gap_5()
        .child(header)
        .child(url_card);

    if !power {
        return page;
    }

    if let Some(card) = render_analyzed_card(shell, cx) {
        page = page.child(card);
    }
    if let Some(card) = render_trimmer_card(shell, cx) {
        page = page.child(card);
    }

    page.child(
        div()
            .h_flex()
            .w_full()
            .gap_4()
            .items_start()
            .child(render_format_card(shell, cx))
            .child(
                div()
                    .v_flex()
                    .flex_1()
                    .gap_4()
                    .child(render_options_card(shell, cx))
                    .child(render_sponsorblock_card(shell, cx)),
            ),
    )
}

fn toggle_button(
    id: impl Into<SharedString>,
    label: impl Into<SharedString>,
    selected: bool,
) -> Button {
    let btn = Button::new(id.into()).small().label(label.into());
    if selected { btn.primary() } else { btn.outline() }
}

fn preset_buttons(shell: &AppShell, cx: &mut Context<AppShell>) -> Vec<Button> {
    QualityPreset::ALL
        .iter()
        .copied()
        .enumerate()
        .map(|(ix, preset)| {
            toggle_button(
                format!("preset-{ix}"),
                preset.label(),
                shell.state.selected_preset == preset,
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                this.set_quality_preset(preset, cx);
            }))
        })
        .collect()
}

fn render_url_card(shell: &AppShell, cx: &mut Context<AppShell>) -> AnyElement {
    let state = &shell.state;
    let power = state.power_mode;
    let muted_foreground = cx.theme().muted_foreground;

    let download_btn = Button::new("quick-download-btn")
        .primary()
        .icon(IconName::ArrowDown)
        .label("İndir")
        .on_click(cx.listener(|this, _, _, cx| {
            this.quick_download_current_url(cx);
        }));

    let input_row = div()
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
        .when(power, |this| {
            this.child(
                Button::new("analyze-url-btn")
                    .outline()
                    .icon(IconName::Search)
                    .label("Analiz Et")
                    .loading(state.is_analyzing)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.analyze_current_url(cx);
                    })),
            )
        })
        .child(download_btn);

    let mut card = surface_card(cx).child(input_row);

    if power {
        let explore_btn = Button::new("open-explore-btn")
            .ghost()
            .small()
            .icon(IconName::Globe)
            .label("YouTube Keşfet")
            .on_click(cx.listener(|this, _, _, cx| {
                this.open_youtube_explore(cx);
            }));
        let batch_txt_btn = Button::new("import-batch-txt-btn")
            .ghost()
            .small()
            .icon(IconName::FolderOpen)
            .label(".txt'den İçe Aktar")
            .on_click(cx.listener(|this, _, _, cx| {
                this.import_batch_txt_file(cx);
            }));
        let smart_mode_switch = Switch::new("dl-smart-mode-switch")
            .checked(state.smart_mode_enabled)
            .label("Akıllı Mod")
            .on_click(cx.listener(|this, checked: &bool, _, cx| {
                this.set_smart_mode(*checked, cx);
            }));

        card = card.child(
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
                        .gap_1()
                        .child(explore_btn)
                        .child(batch_txt_btn),
                )
                .child(smart_mode_switch),
        );
    } else {
        // Basit Mod: yalnızca kalite seçimi + hedef klasör.
        let folder_text = state.output_dir.display().to_string();
        card = card
            .child(
                div()
                    .h_flex()
                    .items_center()
                    .flex_wrap()
                    .gap_2()
                    .child(
                        div()
                            .text_sm()
                            .text_color(muted_foreground)
                            .mr_1()
                            .child("Kalite"),
                    )
                    .children(preset_buttons(shell, cx)),
            )
            .child(
                div()
                    .h_flex()
                    .w_full()
                    .items_center()
                    .gap_2()
                    .text_xs()
                    .text_color(muted_foreground)
                    .child(Icon::new(IconName::Folder).small())
                    .child(div().flex_1().min_w_0().truncate().child(folder_text))
                    .child(
                        Button::new("simple-pick-dir-btn")
                            .ghost()
                            .xsmall()
                            .label("Değiştir")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.pick_output_directory(cx);
                            })),
                    ),
            );
    }

    card.into_any_element()
}

fn render_analyzed_card(shell: &AppShell, cx: &mut Context<AppShell>) -> Option<AnyElement> {
    let state = &shell.state;
    let meta = state.analyzed_media.as_ref()?;
    let (foreground, muted_foreground, secondary, secondary_foreground, border, background) = {
        let theme = cx.theme();
        (
            theme.foreground,
            theme.muted_foreground,
            theme.secondary,
            theme.secondary_foreground,
            theme.border,
            theme.background,
        )
    };

    let duration_text = meta
        .duration_seconds
        .map(format_duration)
        .unwrap_or_else(|| "Canlı".to_string());
    let channel_text = meta
        .channel
        .clone()
        .unwrap_or_else(|| "Bilinmeyen Kanal".to_string());
    let format_summary = if meta.is_playlist {
        format!("Oynatma listesi · {} video", meta.entry_count.unwrap_or(0))
    } else {
        String::new()
    };

    let start_btn = Button::new("enqueue-analyzed-btn")
        .primary()
        .icon(IconName::ArrowDown)
        .label("İndir")
        .on_click(cx.listener(|this, _, _, cx| {
            this.start_download_from_analyzed(cx);
        }));

    let thumb_frame = div()
        .flex_shrink_0()
        .w(px(160.))
        .h(px(90.))
        .rounded_md()
        .overflow_hidden()
        .border_1()
        .border_color(border)
        .bg(background);
    let thumb_box = match state.analyzed_thumbnail_path.clone() {
        Some(path) => thumb_frame.child(
            img(path)
                .w(px(160.))
                .h(px(90.))
                .object_fit(ObjectFit::Cover),
        ),
        None => thumb_frame
            .flex()
            .items_center()
            .justify_center()
            .text_color(muted_foreground)
            .child(Icon::new(IconName::Play)),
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
                .map(|v| format!(" {}fps", v.round() as u32))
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
            let label = format!("{res}{fps} · {codec}{size_str}");

            toggle_button(format!("fmt-pick-{ix}"), label, is_selected).on_click(cx.listener(
                move |this, _, _, cx| {
                    this.select_custom_format(Some(fmt_id.clone()), cx);
                },
            ))
        })
        .collect();

    let card = surface_card(cx)
        .child(
            div()
                .h_flex()
                .w_full()
                .items_center()
                .gap_4()
                .child(thumb_box)
                .child(
                    div()
                        .v_flex()
                        .flex_1()
                        .min_w_0()
                        .gap_1()
                        .child(
                            div()
                                .text_base()
                                .font_semibold()
                                .text_color(foreground)
                                .line_clamp(2)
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
                                .when(!format_summary.is_empty(), |this| {
                                    this.child("·").child(format_summary)
                                }),
                        ),
                )
                .child(start_btn),
        )
        .when(!top_formats.is_empty(), |this| {
            this.child(
                div()
                    .v_flex()
                    .gap_2()
                    .child(
                        div()
                            .h_flex()
                            .items_center()
                            .gap_2()
                            .text_xs()
                            .text_color(muted_foreground)
                            .child("Akış seçimi (isteğe bağlı)")
                            .when_some(state.selected_custom_format_id.as_ref(), |this, id| {
                                this.child(status_pill(
                                    format!("#{id}"),
                                    secondary,
                                    secondary_foreground,
                                ))
                            }),
                    )
                    .child(div().h_flex().flex_wrap().gap_2().children(top_formats)),
            )
        });

    Some(card.into_any_element())
}

fn render_format_card(shell: &AppShell, cx: &mut Context<AppShell>) -> AnyElement {
    let state = &shell.state;
    let muted_foreground = cx.theme().muted_foreground;

    let codec_buttons: Vec<_> = CodecPreference::ALL
        .iter()
        .copied()
        .enumerate()
        .map(|(ix, codec)| {
            toggle_button(
                format!("codec-{ix}"),
                codec.label(),
                state.codec_preference == codec,
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                this.set_codec_preference(codec, cx);
            }))
        })
        .collect();

    let write_subs_switch = Switch::new("dl-write-subs-switch")
        .checked(state.write_subtitles)
        .label("Altyazı indir")
        .on_click(cx.listener(|this, checked: &bool, _, cx| {
            this.set_write_subtitles(*checked, cx);
        }));

    let embed_subs_switch = Switch::new("dl-embed-subs-switch")
        .checked(state.embed_subtitles)
        .label("Altyazıyı göm")
        .on_click(cx.listener(|this, checked: &bool, _, cx| {
            this.set_embed_subtitles(*checked, cx);
        }));

    let label = |text: &'static str| {
        div()
            .w(px(56.))
            .flex_shrink_0()
            .text_xs()
            .text_color(muted_foreground)
            .child(text)
    };

    surface_card(cx)
        .flex_1()
        .child(card_title(IconName::LayoutDashboard, "Format", cx))
        .child(
            div()
                .h_flex()
                .items_center()
                .gap_2()
                .child(label("Kalite"))
                .child(
                    div()
                        .h_flex()
                        .flex_wrap()
                        .gap_2()
                        .children(preset_buttons(shell, cx)),
                ),
        )
        .child(
            div()
                .h_flex()
                .items_center()
                .gap_2()
                .child(label("Kodek"))
                .child(div().h_flex().flex_wrap().gap_2().children(codec_buttons)),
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
                        .w(px(110.))
                        .child(Input::new(&shell.subtitle_langs_input).small()),
                ),
        )
        .into_any_element()
}

fn render_options_card(shell: &AppShell, cx: &mut Context<AppShell>) -> AnyElement {
    let state = &shell.state;

    let switch = |id: &'static str, checked: bool, label: &'static str| {
        Switch::new(id).checked(checked).label(label)
    };

    let wait_live_btn = Button::new("dl-wait-live-btn")
        .outline()
        .xsmall()
        .label(if state.wait_for_video_secs == 0 {
            "Prömiyer bekleme: Kapalı".to_string()
        } else {
            format!("Prömiyer bekleme: {} sn", state.wait_for_video_secs)
        })
        .on_click(cx.listener(|this, _, _, cx| {
            this.cycle_wait_for_video(cx);
        }));

    surface_card(cx)
        .flex_1()
        .child(card_title(IconName::Settings, "Seçenekler", cx))
        .child(
            div()
                .v_flex()
                .gap_2()
                .child(
                    switch("dl-aria2c-switch", state.use_aria2c, "aria2c hızlandırma")
                        .on_click(cx.listener(|this, checked: &bool, _, cx| {
                            this.set_use_aria2c(*checked, cx);
                        })),
                )
                .child(
                    switch("dl-metadata-switch", state.embed_metadata, "Metadata göm")
                        .on_click(cx.listener(|this, checked: &bool, _, cx| {
                            this.set_embed_metadata(*checked, cx);
                        })),
                )
                .child(
                    switch("dl-thumb-switch", state.embed_thumbnail, "Kapak görseli göm")
                        .on_click(cx.listener(|this, checked: &bool, _, cx| {
                            this.set_embed_thumbnail(*checked, cx);
                        })),
                )
                .child(
                    switch(
                        "dl-live-start-switch",
                        state.live_from_start,
                        "Canlı yayını baştan kaydet",
                    )
                    .on_click(cx.listener(|this, checked: &bool, _, cx| {
                        this.set_live_from_start(*checked, cx);
                    })),
                )
                .child(
                    switch(
                        "dl-live-chat-switch",
                        state.download_live_chat,
                        "Canlı sohbeti indir",
                    )
                    .on_click(cx.listener(|this, checked: &bool, _, cx| {
                        this.set_download_live_chat(*checked, cx);
                    })),
                )
                .child(
                    switch("dl-nfo-switch", state.generate_nfo, ".nfo dosyası yaz")
                        .on_click(cx.listener(|this, checked: &bool, _, cx| {
                            this.set_generate_nfo(*checked, cx);
                        })),
                )
                .child(
                    switch(
                        "dl-comments-switch",
                        state.fetch_comments,
                        "Yorumları arşive kaydet",
                    )
                    .on_click(cx.listener(|this, checked: &bool, _, cx| {
                        this.set_fetch_comments(*checked, cx);
                    })),
                )
                .child(div().h_flex().pt_1().child(wait_live_btn)),
        )
        .into_any_element()
}

/// Kısmi indirme kartı: yalnızca analiz edilmiş tekil video için gösterilir.
/// Storyboard varsa kaydırıcının üstünde kare şeridi, altında başlangıç/bitiş önizlemesi çizilir.
fn render_trimmer_card(shell: &AppShell, cx: &mut Context<AppShell>) -> Option<AnyElement> {
    let state = &shell.state;
    let meta = state.analyzed_media.as_ref()?;
    if meta.is_playlist || meta.duration_seconds.unwrap_or(0) == 0 {
        return None;
    }
    let (muted_foreground, secondary, secondary_foreground, border, background) = {
        let theme = cx.theme();
        (
            theme.muted_foreground,
            theme.secondary,
            theme.secondary_foreground,
            theme.border,
            theme.background,
        )
    };

    let trim_switch = Switch::new("trim-enable-switch")
        .checked(state.trim_enabled)
        .label("Kısmi indirme")
        .on_click(cx.listener(|this, checked: &bool, _, cx| {
            this.set_trim_enabled(*checked, cx);
        }));

    let start_sec = state.trim_start_sec;
    let end_sec = state.trim_end_sec.unwrap_or(state.trim_duration_sec);
    let total = state.trim_duration_sec as f64;
    let frames = &state.storyboard_frames;

    let thumb = |path: Option<std::path::PathBuf>, w: f32, h: f32| {
        let frame = div()
            .flex_shrink_0()
            .w(px(w))
            .h(px(h))
            .rounded_sm()
            .overflow_hidden()
            .border_1()
            .border_color(border)
            .bg(background);
        match path {
            Some(p) => frame.child(img(p).size_full().object_fit(ObjectFit::Cover)),
            None => frame,
        }
    };

    let mut card = surface_card(cx).child(
        div()
            .h_flex()
            .items_center()
            .justify_between()
            .child(trim_switch)
            .child(status_pill(
                format!(
                    "{} → {}  ·  {}",
                    format_duration(start_sec),
                    format_duration(end_sec),
                    format_duration(end_sec.saturating_sub(start_sec))
                ),
                secondary,
                secondary_foreground,
            )),
    );

    if !state.trim_enabled {
        return Some(card.into_any_element());
    }

    // Kare şeridi
    let strip = storyboard::filmstrip(frames, total, 12);
    if !strip.is_empty() {
        card = card.child(
            div().h_flex().w_full().gap_1().children(strip.into_iter().map(|f| {
                div()
                    .flex_1()
                    .h(px(48.))
                    .rounded_sm()
                    .overflow_hidden()
                    .bg(background)
                    .child(img(f.path.clone()).size_full().object_fit(ObjectFit::Cover))
            })),
        );
    } else if state.storyboard_loading {
        card = card.child(
            div()
                .text_xs()
                .text_color(muted_foreground)
                .child("Önizleme kareleri yükleniyor..."),
        );
    }

    card = card.child(Slider::new(&shell.trim_slider));

    // Başlangıç / bitiş önizlemesi
    if !frames.is_empty() {
        let at = |sec: u64| storyboard::frame_at(frames, sec as f64).map(|f| f.path.clone());
        let preview = |label: &'static str, sec: u64| {
            div()
                .h_flex()
                .items_center()
                .gap_2()
                .child(thumb(at(sec), 128., 72.))
                .child(
                    div()
                        .v_flex()
                        .text_xs()
                        .text_color(muted_foreground)
                        .child(label)
                        .child(
                            div()
                                .text_sm()
                                .font_semibold()
                                .text_color(secondary_foreground)
                                .child(format_duration(sec)),
                        ),
                )
        };
        card = card.child(
            div()
                .h_flex()
                .w_full()
                .justify_between()
                .child(preview("Başlangıç", start_sec))
                .child(preview("Bitiş", end_sec)),
        );
    }

    Some(card.into_any_element())
}

fn render_sponsorblock_card(shell: &AppShell, cx: &mut Context<AppShell>) -> AnyElement {
    let state = &shell.state;

    let sb_remove_switch = Switch::new("sb-remove-switch")
        .checked(state.sponsorblock.remove_sponsors)
        .label("Sponsorlu bölümleri kes")
        .on_click(cx.listener(|this, checked: &bool, _, cx| {
            this.toggle_sponsorblock_remove(*checked, cx);
        }));

    let sb_mark_switch = Switch::new("sb-mark-switch")
        .checked(state.sponsorblock.mark_chapters)
        .label("Bölüm olarak işaretle")
        .on_click(cx.listener(|this, checked: &bool, _, cx| {
            this.toggle_sponsorblock_mark(*checked, cx);
        }));

    let sb_active = state.sponsorblock.remove_sponsors || state.sponsorblock.mark_chapters;
    let sb_category_buttons: Vec<_> = SponsorBlockConfig::ALL_CATEGORIES
        .iter()
        .copied()
        .enumerate()
        .map(|(ix, (key, label))| {
            let active = state.sponsorblock.categories.iter().any(|c| c == key);
            toggle_button(format!("sb-cat-{ix}"), label, active).on_click(cx.listener(
                move |this, _, _, cx| {
                    this.toggle_sponsorblock_category(key, cx);
                },
            ))
        })
        .collect();

    surface_card(cx)
        .flex_1()
        .child(card_title(IconName::Check, "SponsorBlock", cx))
        .child(
            div()
                .v_flex()
                .gap_2()
                .child(sb_remove_switch)
                .child(sb_mark_switch),
        )
        .when(sb_active, |this| {
            this.child(div().h_flex().flex_wrap().gap_2().children(sb_category_buttons))
        })
        .into_any_element()
}
