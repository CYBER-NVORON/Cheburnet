use crate::core::ping::decode_qr_from_clipboard;
use crate::core::subscription::SubscriptionManager;
use crate::core::system::copy_to_clipboard;
use crate::core::types::{Profile, Subscription};
use crate::core::wireguard::WireGuardParser;
use crate::ui::draw_icons::DrawIcons;
use crate::ui::theme::Theme;
use crate::ui::widgets::{
    animated_button, draw_clipped_text, draw_ping_wave, header_icon_button, icon_button,
    lerp_color, styled_text_input, BtnStyle,
};
use eframe::egui::{
    self, Align2, Color32, CornerRadius, CursorIcon, FontFamily, FontId, Pos2, Rect, Sense, Stroke,
    Ui, Vec2,
};
use qrcode::{Color as QrColor, QrCode};
use std::collections::HashSet;

pub struct ServersView;

impl ServersView {
    #[allow(clippy::too_many_arguments)]
    pub fn show(
        ui: &mut Ui,
        theme: &Theme,
        profiles: &mut Vec<Profile>,
        subscriptions: &mut Vec<Subscription>,
        selected_id: &mut String,
        search_query: &mut String,
        show_import_modal: &mut bool,
        import_name_input: &mut String,
        import_text_input: &mut String,
        import_status_msg: &mut String,
        renaming_profile_id: &mut Option<String>,
        renaming_sub_idx: &mut Option<usize>,
        rename_buffer: &mut String,
        qr_modal: &mut Option<(String, String)>,
        is_pinging: bool,
        pending_ping_ids: &HashSet<String>,
        failed_ping_ids: &HashSet<String>,
        is_updating_sub: bool,
        on_ping_all: impl FnOnce(),
        on_select_fastest: impl FnOnce(),
        mut on_add_sub: impl FnMut(Option<String>, String),
        mut on_update_sub: impl FnMut(String),
        mut on_select_server: impl FnMut(String),
        mut on_edit_routing: impl FnMut(String),
        mut on_copied_link: impl FnMut(),
    ) {
        ui.vertical(|ui| {
            // Header bar: Star (pick fastest), Speedometer (URL-test ping), Plus (add)
            ui.horizontal(|ui| {
                ui.heading(egui::RichText::new("Серверы").color(theme.text_main));

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if header_icon_button(
                        ui,
                        theme,
                        "srv_plus_btn",
                        DrawIcons::plus,
                        true,
                        false,
                        "Добавить сервер или подписку",
                    )
                    .clicked()
                    {
                        *show_import_modal = !*show_import_modal;
                        import_status_msg.clear();
                    }

                    if header_icon_button(
                        ui,
                        theme,
                        "srv_ping_btn",
                        DrawIcons::speedometer,
                        false,
                        is_pinging,
                        "Тест задержки (URL-test)",
                    )
                    .clicked()
                    {
                        on_ping_all();
                    }

                    if profiles.iter().any(|p| p.latency_ms.is_some())
                        && header_icon_button(
                            ui,
                            theme,
                            "srv_best_btn",
                            DrawIcons::star,
                            false,
                            false,
                            "Выбрать самый быстрый сервер",
                        )
                        .clicked()
                    {
                        on_select_fastest();
                    }
                });
            });

            ui.add_space(10.0);

            // Integrated 34px Search Bar
            styled_text_input(
                ui,
                theme,
                "srv_search_box",
                search_query,
                "Поиск по имени, протоколу или адресу...",
                ui.available_width(),
                true,
            );

            ui.add_space(10.0);

            // Unified Smart Import Modal
            if *show_import_modal {
                egui::Frame::NONE
                    .fill(theme.surface_hover)
                    .corner_radius(CornerRadius::same(12))
                    .stroke(Stroke::new(1.0_f32, theme.accent))
                    .inner_margin(14)
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(egui::RichText::new("Добавить сервер или подписку").strong().color(theme.text_main));
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if icon_button(
                                    ui,
                                    theme,
                                    "imp_close",
                                    DrawIcons::close,
                                    12.0,
                                    theme.text_dim,
                                    theme.text_main,
                                    "Закрыть",
                                )
                                .clicked()
                                {
                                    *show_import_modal = false;
                                    import_status_msg.clear();
                                }
                            });
                        });

                        ui.add_space(8.0);
                        styled_text_input(
                            ui,
                            theme,
                            "imp_name_in",
                            import_name_input,
                            "Название (необязательно — определится само)",
                            ui.available_width(),
                            false,
                        );

                        ui.add_space(8.0);
                        egui::Frame::NONE
                            .fill(theme.input_bg)
                            .corner_radius(CornerRadius::same(8))
                            .stroke(Stroke::new(1.0_f32, theme.border))
                            .inner_margin(8)
                            .show(ui, |ui| {
                                ui.add(
                                    egui::TextEdit::multiline(import_text_input)
                                        .frame(false)
                                        .hint_text(
                                            egui::RichText::new(
                                                "https://... (подписка) или vless://, vmess://, trojan://, ss://, hy2://, WireGuard .conf",
                                            )
                                            .color(theme.text_dim),
                                        )
                                        .desired_rows(3)
                                        .desired_width(ui.available_width()),
                                );
                            });

                        if !import_status_msg.is_empty() {
                            ui.add_space(6.0);
                            ui.label(egui::RichText::new(import_status_msg.as_str()).size(11.5).color(theme.amber));
                        }

                        ui.add_space(10.0);
                        ui.horizontal(|ui| {
                            if animated_button(ui, theme, "imp_paste", "Из буфера", BtnStyle::Secondary, false, 90.0).clicked() {
                                if let Ok(mut clipboard) = arboard::Clipboard::new() {
                                    if let Ok(text) = clipboard.get_text() {
                                        *import_text_input = text.trim().to_string();
                                        import_status_msg.clear();
                                    }
                                }
                            }

                            if animated_button(ui, theme, "imp_qr", "QR из буфера", BtnStyle::Secondary, false, 108.0).clicked() {
                                match decode_qr_from_clipboard() {
                                    Ok(decoded) => {
                                        *import_text_input = decoded;
                                        import_status_msg.clear();
                                    }
                                    Err(err) => {
                                        *import_status_msg = err;
                                    }
                                }
                            }

                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                let raw = import_text_input.trim();
                                let looks_like_url = !raw.contains('\n')
                                    && (raw.starts_with("https://") || raw.starts_with("http://"));
                                let action_lbl = if looks_like_url { "Загрузить" } else { "Сохранить" };

                                if animated_button(ui, theme, "imp_submit", action_lbl, BtnStyle::Success, is_updating_sub, 104.0)
                                    .clicked()
                                    && !is_updating_sub
                                {
                                    if raw.is_empty() {
                                        *import_status_msg = "Вставьте ссылку или конфиг".to_string();
                                    } else if looks_like_url {
                                        let custom_name = if import_name_input.trim().is_empty() {
                                            None
                                        } else {
                                            Some(import_name_input.trim().to_string())
                                        };
                                        on_add_sub(custom_name, raw.to_string());
                                    } else {
                                        let custom_name = import_name_input.trim();
                                        let mut added_count = 0usize;
                                        let mut first_added_id: Option<String> = None;

                                        if raw.contains("[Interface]") && raw.contains("[Peer]") {
                                            let hint = if custom_name.is_empty() { "WireGuard" } else { custom_name };
                                            if let Some(p) = WireGuardParser::parse_conf(raw, hint) {
                                                first_added_id = Some(p.id.clone());
                                                if !profiles.iter().any(|e| e.id == p.id) {
                                                    profiles.push(p);
                                                    added_count += 1;
                                                }
                                            }
                                        } else {
                                            let parsed = SubscriptionManager::parse_multi_content(raw, "manual");
                                            let total_parsed = parsed.len();
                                            for mut p in parsed {
                                                if total_parsed == 1 && !custom_name.is_empty() {
                                                    p.name = custom_name.to_string();
                                                }
                                                if first_added_id.is_none() {
                                                    first_added_id = Some(p.id.clone());
                                                }
                                                if !profiles.iter().any(|e| e.id == p.id) {
                                                    profiles.push(p);
                                                    added_count += 1;
                                                }
                                            }
                                        }

                                        if added_count > 0 || first_added_id.is_some() {
                                            if selected_id.is_empty() {
                                                if let Some(id) = first_added_id {
                                                    *selected_id = id;
                                                }
                                            }
                                            import_text_input.clear();
                                            import_name_input.clear();
                                            import_status_msg.clear();
                                            *show_import_modal = false;
                                        } else {
                                            *import_status_msg = "Не удалось распознать ссылку или конфиг".to_string();
                                        }
                                    }
                                }
                            });
                        });
                    });
                ui.add_space(10.0);
            }

            // Server & Subscription List
            egui::ScrollArea::vertical().auto_shrink([false; 2]).show(ui, |ui| {
                if profiles.is_empty() && subscriptions.is_empty() {
                    ui.add_space(60.0);
                    ui.vertical_centered(|ui| {
                        let (icon_rect, _) = ui.allocate_exact_size(Vec2::splat(42.0), Sense::hover());
                        DrawIcons::globe(ui.painter(), icon_rect.center(), 36.0, theme.text_dim);
                        ui.add_space(10.0);
                        ui.label(egui::RichText::new("Серверы не добавлены").strong().color(theme.text_muted));
                        ui.add_space(4.0);
                        ui.label(egui::RichText::new("Нажмите + чтобы добавить конфиг или подписку").size(12.0).color(theme.text_dim));
                    });
                    return;
                }

                let query = search_query.to_lowercase();
                let mut to_delete_profile = None;
                let mut to_delete_sub = None;
                let mut newly_selected: Option<String> = None;
                let mut rename_sub_commit: Option<(usize, String)> = None;
                let mut rename_profile_commit: Option<(String, String)> = None;
                let mut row_seed_counter = 0usize;

                // 1. Subscriptions
                for (sub_idx, sub) in subscriptions.iter().enumerate() {
                    let sub_profiles: Vec<&Profile> = profiles
                        .iter()
                        .filter(|p| p.source == sub.name)
                        .filter(|p| {
                            query.is_empty()
                                || p.name.to_lowercase().contains(&query)
                                || p.host.to_lowercase().contains(&query)
                                || p.protocol.to_lowercase().contains(&query)
                                || sub.name.to_lowercase().contains(&query)
                        })
                        .collect();
                    if !query.is_empty() && sub_profiles.is_empty() { continue; }

                    let is_renaming_this_sub = *renaming_sub_idx == Some(sub_idx);

                    egui::Frame::NONE
                        .fill(theme.surface)
                        .corner_radius(CornerRadius::same(12))
                        .stroke(Stroke::new(1.0_f32, theme.border))
                        .inner_margin(12)
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal(|ui| {
                                if is_renaming_this_sub {
                                    let w = (ui.available_width() - 72.0).max(120.0);
                                    let resp = styled_text_input(
                                        ui,
                                        theme,
                                        "sub_ren_in",
                                        rename_buffer,
                                        "Название подписки",
                                        w,
                                        false,
                                    );
                                    let enter = resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                                    if icon_button(
                                        ui,
                                        theme,
                                        "sub_ren_ok",
                                        DrawIcons::check,
                                        13.0,
                                        theme.green,
                                        theme.green,
                                        "Сохранить",
                                    )
                                    .clicked()
                                        || enter
                                    {
                                        let trimmed = rename_buffer.trim().to_string();
                                        if !trimmed.is_empty() {
                                            rename_sub_commit = Some((sub_idx, trimmed));
                                        }
                                        *renaming_sub_idx = None;
                                    }
                                    if icon_button(
                                        ui,
                                        theme,
                                        "sub_ren_cancel",
                                        DrawIcons::close,
                                        12.0,
                                        theme.text_dim,
                                        theme.text_main,
                                        "Отмена",
                                    )
                                    .clicked()
                                    {
                                        *renaming_sub_idx = None;
                                    }
                                } else {
                                    ui.vertical(|ui| {
                                        ui.label(egui::RichText::new(&sub.name).strong().size(14.0).color(theme.text_main));
                                        let traffic_str = format_sub_meta(sub, sub_profiles.len());
                                        ui.label(
                                            egui::RichText::new(traffic_str)
                                                .size(11.0)
                                                .color(theme.text_dim),
                                        );
                                    });

                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                        if icon_button(
                                            ui,
                                            theme,
                                            &format!("sub_del_{}", sub_idx),
                                            DrawIcons::trash,
                                            14.0,
                                            theme.text_dim,
                                            theme.red,
                                            "Удалить подписку",
                                        )
                                        .clicked()
                                        {
                                            to_delete_sub = Some(sub_idx);
                                        }

                                        if icon_button(
                                            ui,
                                            theme,
                                            &format!("sub_ren_{}", sub_idx),
                                            DrawIcons::pencil,
                                            13.0,
                                            theme.text_dim,
                                            theme.text_main,
                                            "Переименовать подписку",
                                        )
                                        .clicked()
                                        {
                                            *renaming_sub_idx = Some(sub_idx);
                                            *renaming_profile_id = None;
                                            *rename_buffer = sub.name.clone();
                                        }

                                        if icon_button(
                                            ui,
                                            theme,
                                            &format!("sub_qr_{}", sub_idx),
                                            DrawIcons::qr,
                                            13.0,
                                            theme.text_dim,
                                            theme.accent,
                                            "Показать QR подписки",
                                        )
                                        .clicked()
                                        {
                                            *qr_modal = Some((sub.name.clone(), sub.url.clone()));
                                        }

                                        let ref_col = if is_updating_sub { theme.accent } else { theme.text_dim };
                                        if icon_button(
                                            ui,
                                            theme,
                                            &format!("sub_ref_{}", sub_idx),
                                            DrawIcons::refresh,
                                            15.0,
                                            ref_col,
                                            theme.accent,
                                            "Обновить подписку",
                                        )
                                        .clicked()
                                            && !is_updating_sub
                                        {
                                            on_update_sub(sub.url.clone());
                                        }
                                    });
                                }
                            });

                            if sub.total_bytes > 0 {
                                ui.add_space(6.0);
                                let used = sub.upload_bytes.saturating_add(sub.download_bytes);
                                let ratio = (used as f32 / sub.total_bytes as f32).clamp(0.0, 1.0);
                                let bar_w = ui.available_width();
                                let (bar_rect, _) = ui.allocate_exact_size(Vec2::new(bar_w, 3.0), Sense::hover());
                                ui.painter().rect_filled(bar_rect, CornerRadius::same(2), theme.surface_active);
                                let fill_col = if ratio > 0.9 { theme.red } else if ratio > 0.75 { theme.amber } else { theme.accent };
                                let fill_rect = Rect::from_min_size(bar_rect.min, Vec2::new(bar_w * ratio, 3.0));
                                ui.painter().rect_filled(fill_rect, CornerRadius::same(2), fill_col);
                            }

                            ui.add_space(8.0);

                            for p in sub_profiles {
                                row_seed_counter += 1;
                                let pinging_this = is_pinging && pending_ping_ids.contains(&p.id);
                                let failed_this = !pinging_this && failed_ping_ids.contains(&p.id);
                                render_server_item(
                                    ui,
                                    theme,
                                    p,
                                    row_seed_counter,
                                    pinging_this,
                                    failed_this,
                                    selected_id,
                                    renaming_profile_id,
                                    renaming_sub_idx,
                                    rename_buffer,
                                    &mut rename_profile_commit,
                                    qr_modal,
                                    &mut newly_selected,
                                    &mut on_edit_routing,
                                    &mut to_delete_profile,
                                    &mut on_copied_link,
                                );
                                ui.add_space(5.0);
                            }
                        });

                    ui.add_space(10.0);
                }

                // 2. Manual profiles
                let manual_profiles: Vec<&Profile> = profiles
                    .iter()
                    .filter(|p| {
                        p.source.is_empty()
                            || p.source == "manual"
                            || p.source == "wireguard"
                            || !subscriptions.iter().any(|s| s.name == p.source)
                    })
                    .filter(|p| {
                        query.is_empty()
                            || p.name.to_lowercase().contains(&query)
                            || p.host.to_lowercase().contains(&query)
                            || p.protocol.to_lowercase().contains(&query)
                    })
                    .collect();

                if !manual_profiles.is_empty() {
                    if !subscriptions.is_empty() {
                        ui.label(egui::RichText::new("Пользовательские").size(12.0).strong().color(theme.text_muted));
                        ui.add_space(4.0);
                    }
                    for p in manual_profiles {
                        row_seed_counter += 1;
                        let pinging_this = is_pinging && pending_ping_ids.contains(&p.id);
                        let failed_this = !pinging_this && failed_ping_ids.contains(&p.id);
                        render_server_item(
                            ui,
                            theme,
                            p,
                            row_seed_counter,
                            pinging_this,
                            failed_this,
                            selected_id,
                            renaming_profile_id,
                            renaming_sub_idx,
                            rename_buffer,
                            &mut rename_profile_commit,
                            qr_modal,
                            &mut newly_selected,
                            &mut on_edit_routing,
                            &mut to_delete_profile,
                            &mut on_copied_link,
                        );
                        ui.add_space(5.0);
                    }
                }

                if let Some((idx, new_name)) = rename_sub_commit {
                    let base = new_name.clone();
                    let mut new_name = new_name;
                    let mut suffix = 2;
                    while subscriptions.iter().enumerate().any(|(i, s)| i != idx && s.name == new_name) {
                        new_name = format!("{} ({})", base, suffix);
                        suffix += 1;
                    }
                    if let Some(sub) = subscriptions.get_mut(idx) {
                        let old_name = sub.name.clone();
                        sub.name = new_name.clone();
                        for p in profiles.iter_mut() {
                            if p.source == old_name {
                                p.source = new_name.clone();
                            }
                        }
                    }
                }
                if row_seed_counter == 0 && !query.is_empty() {
                    ui.add_space(36.0);
                    ui.vertical_centered(|ui| {
                        ui.label(egui::RichText::new("Серверы не найдены").color(theme.text_muted));
                        ui.label(egui::RichText::new("Измените запрос или очистите поиск").small().color(theme.text_dim));
                    });
                }
                if let Some((pid, new_name)) = rename_profile_commit {
                    if let Some(p) = profiles.iter_mut().find(|p| p.id == pid) {
                        p.name = new_name;
                    }
                }
                if let Some(id) = newly_selected {
                    on_select_server(id);
                }
                if let Some(id) = to_delete_profile {
                    profiles.retain(|p| p.id != id);
                    if *selected_id == id {
                        *selected_id = profiles.first().map(|p| p.id.clone()).unwrap_or_default();
                        on_select_server(selected_id.clone());
                    }
                }
                if let Some(idx) = to_delete_sub {
                    let sub_name = subscriptions[idx].name.clone();
                    subscriptions.remove(idx);
                    profiles.retain(|p| p.source != sub_name);
                    if !profiles.iter().any(|p| p.id == *selected_id) {
                        *selected_id = profiles.first().map(|p| p.id.clone()).unwrap_or_default();
                        on_select_server(selected_id.clone());
                    }
                }
            });
        });

        // Centered QR Modal Overlay
        if let Some((title, payload)) = qr_modal.clone() {
            let screen = ui.ctx().screen_rect();
            egui::Area::new(egui::Id::new("qr_modal_backdrop"))
                .order(egui::Order::Foreground)
                .fixed_pos(screen.min)
                .show(ui.ctx(), |ui| {
                    let (bg_rect, bg_resp) = ui.allocate_exact_size(screen.size(), Sense::click());
                    ui.painter().rect_filled(
                        bg_rect,
                        CornerRadius::ZERO,
                        Color32::from_rgba_unmultiplied(5, 8, 14, 195),
                    );
                    if bg_resp.clicked() {
                        *qr_modal = None;
                    }
                });

            let card_w = 290.0_f32;
            let card_pos = Pos2::new(screen.center().x - card_w * 0.5, screen.center().y - 175.0);
            egui::Area::new(egui::Id::new("qr_modal_card"))
                .order(egui::Order::Tooltip)
                .fixed_pos(card_pos)
                .show(ui.ctx(), |ui| {
                    ui.set_width(card_w);
                    egui::Frame::NONE
                        .fill(theme.surface)
                        .corner_radius(CornerRadius::same(14))
                        .stroke(Stroke::new(1.0_f32, theme.accent))
                        .inner_margin(16)
                        .show(ui, |ui| {
                            ui.vertical_centered(|ui| {
                                ui.horizontal(|ui| {
                                    ui.add(
                                        egui::Label::new(
                                            egui::RichText::new(&title)
                                                .strong()
                                                .size(14.0)
                                                .color(theme.text_main),
                                        )
                                        .truncate(),
                                    );
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            if icon_button(
                                                ui,
                                                theme,
                                                "qr_close_btn",
                                                DrawIcons::close,
                                                12.0,
                                                theme.text_dim,
                                                theme.text_main,
                                                "Закрыть",
                                            )
                                            .clicked()
                                            {
                                                *qr_modal = None;
                                            }
                                        },
                                    );
                                });

                                ui.add_space(10.0);

                                if let Ok(code) = QrCode::new(payload.as_bytes()) {
                                    let width = code.width();
                                    let quiet = 3usize;
                                    let total_mods = width + quiet * 2;
                                    let qr_px = 220.0_f32;
                                    let mod_px = qr_px / total_mods as f32;

                                    let (qr_rect, _) =
                                        ui.allocate_exact_size(Vec2::splat(qr_px), Sense::hover());
                                    ui.painter().rect_filled(
                                        qr_rect,
                                        CornerRadius::same(10),
                                        Color32::WHITE,
                                    );

                                    for y in 0..width {
                                        for x in 0..width {
                                            if code[(x, y)] == QrColor::Dark {
                                                let px_x =
                                                    qr_rect.left() + (x + quiet) as f32 * mod_px;
                                                let px_y =
                                                    qr_rect.top() + (y + quiet) as f32 * mod_px;
                                                let mrect = Rect::from_min_size(
                                                    Pos2::new(px_x, px_y),
                                                    Vec2::splat(mod_px + 0.35),
                                                );
                                                ui.painter().rect_filled(
                                                    mrect,
                                                    CornerRadius::ZERO,
                                                    Color32::from_rgb(12, 16, 24),
                                                );
                                            }
                                        }
                                    }
                                } else {
                                    ui.label(
                                        egui::RichText::new("Слишком длинный конфиг для QR")
                                            .color(theme.red),
                                    );
                                }

                                ui.add_space(12.0);
                                ui.horizontal(|ui| {
                                    if animated_button(
                                        ui,
                                        theme,
                                        "qr_copy_btn",
                                        "Копировать ссылку",
                                        BtnStyle::Primary,
                                        false,
                                        150.0,
                                    )
                                    .clicked()
                                    {
                                        copy_to_clipboard(&payload);
                                        on_copied_link();
                                    }
                                    if animated_button(
                                        ui,
                                        theme,
                                        "qr_done_btn",
                                        "Закрыть",
                                        BtnStyle::Secondary,
                                        false,
                                        90.0,
                                    )
                                    .clicked()
                                    {
                                        *qr_modal = None;
                                    }
                                });
                            });
                        });
                });
        }
    }
}

fn format_sub_meta(sub: &Subscription, count: usize) -> String {
    let mut parts = vec![sub.updated_at.clone(), format!("{} шт.", count)];

    let used = sub.upload_bytes.saturating_add(sub.download_bytes);
    if used > 0 || sub.total_bytes > 0 {
        if sub.total_bytes > 0 {
            parts.push(format!(
                "{} / {}",
                format_bytes(used),
                format_bytes(sub.total_bytes)
            ));
        } else {
            parts.push(format!("{} / Безлимит", format_bytes(used)));
        }
    }

    if sub.expire_ts > 0 {
        if let Some(dt) = chrono::DateTime::from_timestamp(sub.expire_ts as i64, 0) {
            let local_dt: chrono::DateTime<chrono::Local> = dt.into();
            parts.push(format!("до {}", local_dt.format("%d.%m.%Y")));
        }
    }

    parts.join("  •  ")
}

fn format_bytes(bytes: u64) -> String {
    const GB: f64 = 1024.0 * 1024.0 * 1024.0;
    const MB: f64 = 1024.0 * 1024.0;
    let b = bytes as f64;
    if b >= GB {
        format!("{:.1} ГБ", b / GB)
    } else {
        format!("{:.0} МБ", (b / MB).max(1.0))
    }
}

#[allow(clippy::too_many_arguments)]
fn render_server_item(
    ui: &mut Ui,
    theme: &Theme,
    p: &Profile,
    row_seed: usize,
    pinging_this: bool,
    failed_this: bool,
    selected_id: &mut String,
    renaming_profile_id: &mut Option<String>,
    renaming_sub_idx: &mut Option<usize>,
    rename_buffer: &mut String,
    rename_profile_commit: &mut Option<(String, String)>,
    qr_modal: &mut Option<(String, String)>,
    newly_selected: &mut Option<String>,
    on_edit_routing: &mut impl FnMut(String),
    to_delete: &mut Option<String>,
    on_copied_link: &mut impl FnMut(),
) {
    if renaming_profile_id.as_deref() == Some(&p.id) {
        egui::Frame::NONE
            .fill(theme.surface_hover)
            .corner_radius(CornerRadius::same(9))
            .stroke(Stroke::new(1.0_f32, theme.accent))
            .inner_margin(egui::Margin::symmetric(10, 9))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    let w = (ui.available_width() - 72.0).max(120.0);
                    let resp = styled_text_input(
                        ui,
                        theme,
                        "prof_ren_in",
                        rename_buffer,
                        "Название сервера",
                        w,
                        false,
                    );
                    let enter = resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    if icon_button(
                        ui,
                        theme,
                        "prof_ren_ok",
                        DrawIcons::check,
                        13.0,
                        theme.green,
                        theme.green,
                        "Сохранить",
                    )
                    .clicked()
                        || enter
                    {
                        let trimmed = rename_buffer.trim().to_string();
                        if !trimmed.is_empty() {
                            *rename_profile_commit = Some((p.id.clone(), trimmed));
                        }
                        *renaming_profile_id = None;
                    }
                    if icon_button(
                        ui,
                        theme,
                        "prof_ren_cancel",
                        DrawIcons::close,
                        12.0,
                        theme.text_dim,
                        theme.text_main,
                        "Отмена",
                    )
                    .clicked()
                    {
                        *renaming_profile_id = None;
                    }
                });
            });
        return;
    }

    let is_selected = p.id == *selected_id;
    let (card_rect, resp) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), 54.0), Sense::click());
    if !ui.is_rect_visible(card_rect) {
        return;
    }
    if resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }

    let id = ui.make_persistent_id(("srv_card", &p.id));
    let hover_t = ui
        .ctx()
        .animate_bool_with_time(id.with("h"), resp.hovered(), 0.10);
    let press_t =
        ui.ctx()
            .animate_bool_with_time(id.with("p"), resp.is_pointer_button_down_on(), 0.06);

    let draw_rect = card_rect.translate(Vec2::new(0.0, press_t * 0.9));
    let painter = ui.painter();
    let base_bg = if is_selected {
        theme.surface_hover
    } else {
        theme.surface
    };
    let bg = lerp_color(base_bg, theme.surface_active, hover_t * 0.65);
    let border = if is_selected {
        theme.accent
    } else {
        lerp_color(theme.border, theme.border_hover, hover_t)
    };

    painter.rect(
        draw_rect,
        CornerRadius::same(9),
        bg,
        Stroke::new(1.0_f32, border),
        eframe::egui::StrokeKind::Middle,
    );

    if is_selected {
        let bar_rect = Rect::from_min_size(
            draw_rect.left_top() + Vec2::new(1.5, 6.0),
            Vec2::new(3.0, draw_rect.height() - 12.0),
        );
        painter.rect_filled(bar_rect, CornerRadius::same(2), theme.accent);
    }

    let globe_center = Pos2::new(draw_rect.left() + 25.0, draw_rect.center().y);
    painter.circle_filled(
        globe_center,
        13.5,
        if is_selected {
            Color32::from_rgba_unmultiplied(155, 138, 251, 35)
        } else {
            theme.surface_active
        },
    );
    DrawIcons::globe(
        painter,
        globe_center,
        14.0,
        if is_selected {
            theme.accent
        } else {
            theme.text_dim
        },
    );

    // Right side buttons: [ping/wave] [selected check] [copy] [rename] [delete]
    let del_rect = Rect::from_center_size(
        Pos2::new(draw_rect.right() - 17.0, draw_rect.center().y),
        Vec2::splat(22.0),
    );
    let del_resp = ui.interact(del_rect, ui.id().with(("del_p", &p.id)), Sense::click());
    if del_resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        painter.rect_filled(
            del_rect,
            CornerRadius::same(6),
            Color32::from_rgba_unmultiplied(239, 68, 68, 28),
        );
    }
    DrawIcons::trash(
        painter,
        del_rect.center(),
        12.5,
        if del_resp.hovered() {
            theme.red
        } else {
            theme.text_dim
        },
    );
    let del_clicked = del_resp.on_hover_text("Удалить").clicked();
    if del_clicked {
        *to_delete = Some(p.id.clone());
    }

    let ren_rect = Rect::from_center_size(
        Pos2::new(del_rect.left() - 13.0, draw_rect.center().y),
        Vec2::splat(22.0),
    );
    let ren_resp = ui.interact(ren_rect, ui.id().with(("ren_p", &p.id)), Sense::click());
    if ren_resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        painter.rect_filled(ren_rect, CornerRadius::same(6), theme.surface_active);
    }
    DrawIcons::pencil(
        painter,
        ren_rect.center(),
        12.0,
        if ren_resp.hovered() {
            theme.text_main
        } else {
            theme.text_dim
        },
    );
    let ren_clicked = ren_resp.on_hover_text("Переименовать").clicked();
    if ren_clicked {
        *renaming_profile_id = Some(p.id.clone());
        *renaming_sub_idx = None;
        *rename_buffer = p.name.clone();
    }

    let cpy_rect = Rect::from_center_size(
        Pos2::new(ren_rect.left() - 13.0, draw_rect.center().y),
        Vec2::splat(22.0),
    );
    let cpy_resp = ui.interact(cpy_rect, ui.id().with(("cpy_p", &p.id)), Sense::click());
    if cpy_resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        painter.rect_filled(cpy_rect, CornerRadius::same(6), theme.surface_active);
    }
    DrawIcons::copy(
        painter,
        cpy_rect.center(),
        12.0,
        if cpy_resp.hovered() {
            theme.accent
        } else {
            theme.text_dim
        },
    );
    let cpy_clicked = cpy_resp.on_hover_text("Копировать ссылку/конфиг").clicked();
    if cpy_clicked {
        let payload = if !p.raw.trim().is_empty() {
            p.raw.clone()
        } else {
            serde_json::to_string_pretty(&p.outbound).unwrap_or_default()
        };
        copy_to_clipboard(&payload);
        on_copied_link();
    }

    let qr_rect = Rect::from_center_size(
        Pos2::new(cpy_rect.left() - 12.0, draw_rect.center().y),
        Vec2::splat(21.0),
    );
    let qr_resp = ui.interact(qr_rect, ui.id().with(("qr_p", &p.id)), Sense::click());
    if qr_resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        painter.rect_filled(qr_rect, CornerRadius::same(6), theme.surface_active);
    }
    DrawIcons::qr(
        painter,
        qr_rect.center(),
        12.0,
        if qr_resp.hovered() {
            theme.accent
        } else {
            theme.text_dim
        },
    );
    let qr_clicked = qr_resp.on_hover_text("Показать QR-код").clicked();
    if qr_clicked {
        let payload = if !p.raw.trim().is_empty() {
            p.raw.clone()
        } else {
            serde_json::to_string_pretty(&p.outbound).unwrap_or_default()
        };
        *qr_modal = Some((p.name.clone(), payload));
    }

    let has_custom_rt = p.custom_routing.as_ref().is_some_and(|r| r.enabled);
    let rt_rect = Rect::from_center_size(
        Pos2::new(qr_rect.left() - 12.0, draw_rect.center().y),
        Vec2::splat(21.0),
    );
    let rt_resp = ui.interact(rt_rect, ui.id().with(("rt_p", &p.id)), Sense::click());
    if rt_resp.hovered() || has_custom_rt {
        if rt_resp.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
        let bg_rt = if has_custom_rt && !rt_resp.hovered() {
            Color32::from_rgba_unmultiplied(155, 138, 251, 28)
        } else {
            theme.surface_active
        };
        painter.rect_filled(rt_rect, CornerRadius::same(6), bg_rt);
    }
    DrawIcons::routing(
        painter,
        rt_rect.center(),
        12.0,
        if has_custom_rt || rt_resp.hovered() {
            theme.accent
        } else {
            theme.text_dim
        },
    );
    let rt_tip = if has_custom_rt {
        "Свой роутинг активен — нажмите для настройки"
    } else {
        "Настроить свой роутинг для этого конфига"
    };
    let rt_clicked = rt_resp.on_hover_text(rt_tip).clicked();
    if rt_clicked {
        on_edit_routing(p.id.clone());
    }

    let mut right_cursor = rt_rect.left() - 6.0;

    if is_selected {
        let chk_center = Pos2::new(right_cursor - 7.0, draw_rect.center().y);
        DrawIcons::check(painter, chk_center, 12.5, theme.accent);
        right_cursor -= 20.0;
    }

    let ping_font = FontId::new(11.0, FontFamily::Proportional);
    if pinging_this {
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(30));
        let time = ui.ctx().input(|i| i.time);
        draw_ping_wave(
            painter,
            Pos2::new(right_cursor, draw_rect.center().y),
            time,
            row_seed,
            theme,
        );
        right_cursor -= 38.0;
    } else if failed_this {
        let g = painter.layout_no_wrap("таймаут".to_string(), ping_font.clone(), theme.red);
        painter.text(
            Pos2::new(right_cursor, draw_rect.center().y),
            Align2::RIGHT_CENTER,
            "таймаут",
            ping_font,
            theme.red,
        );
        right_cursor -= g.size().x + 10.0;
    } else if let Some(ms) = p.latency_ms {
        let dot_color = if ms < 150 {
            theme.green
        } else if ms < 400 {
            theme.amber
        } else {
            theme.red
        };
        let ping_str = format!("{} ms", ms);
        let g = painter.layout_no_wrap(ping_str.clone(), ping_font.clone(), dot_color);
        let ping_w = g.size().x;
        painter.text(
            Pos2::new(right_cursor, draw_rect.center().y),
            Align2::RIGHT_CENTER,
            ping_str,
            ping_font,
            dot_color,
        );
        painter.circle_filled(
            Pos2::new(right_cursor - ping_w - 6.0, draw_rect.center().y),
            3.0,
            dot_color,
        );
        right_cursor -= ping_w + 18.0;
    } else {
        let g = painter.layout_no_wrap("— ms".to_string(), ping_font.clone(), theme.text_dim);
        painter.text(
            Pos2::new(right_cursor, draw_rect.center().y),
            Align2::RIGHT_CENTER,
            "— ms",
            ping_font,
            theme.text_dim,
        );
        right_cursor -= g.size().x + 12.0;
    }

    let text_left = draw_rect.left() + 48.0;
    let max_text_w = (right_cursor - text_left - 6.0).max(40.0);

    draw_clipped_text(
        painter,
        Pos2::new(text_left, draw_rect.center().y - 9.0),
        Align2::LEFT_CENTER,
        max_text_w,
        &p.name,
        FontId::new(13.0, FontFamily::Proportional),
        if is_selected {
            theme.text_main
        } else {
            theme.text_muted
        },
    );

    let subtitle = format!("{} • {}:{}", p.protocol.to_uppercase(), p.host, p.port);
    draw_clipped_text(
        painter,
        Pos2::new(text_left, draw_rect.center().y + 9.0),
        Align2::LEFT_CENTER,
        max_text_w,
        &subtitle,
        FontId::new(10.5, FontFamily::Proportional),
        theme.text_dim,
    );

    if resp.clicked()
        && !del_clicked
        && !ren_clicked
        && !cpy_clicked
        && !qr_clicked
        && !rt_clicked
        && *selected_id != p.id
    {
        *selected_id = p.id.clone();
        *newly_selected = Some(p.id.clone());
    }
}
