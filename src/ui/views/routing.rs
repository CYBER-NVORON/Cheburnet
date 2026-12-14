use crate::core::system::pick_exe_file;
use crate::core::types::{
    HappRouting, PerAppMode, Profile, ProfileRouting, ProfileRoutingMode, RoutingSettings,
};
use crate::ui::draw_icons::DrawIcons;
use crate::ui::theme::Theme;
use crate::ui::widgets::{
    animated_button, icon_button, lerp_color, styled_text_input, toggle_switch, BtnStyle,
};
use eframe::egui::{
    self, Color32, CornerRadius, CursorIcon, FontFamily, FontId, Sense, Stroke, Ui, Vec2,
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum DomainListTab {
    Direct,
    Proxy,
    Block,
}

pub struct RoutingView;

impl RoutingView {
    #[allow(clippy::too_many_arguments)]
    pub fn show(
        ui: &mut Ui,
        theme: &Theme,
        settings: &mut RoutingSettings,
        profiles: &mut [Profile],
        selected_profile_id: &str,
        target_profile_id: &mut Option<String>,
        active_happ_routing: Option<&HappRouting>,
        domain_tab: &mut DomainListTab,
        new_domain_input: &mut String,
        new_app_input: &mut String,
    ) {
        // Clear target_profile_id if that profile was deleted
        if let Some(ref tid) = *target_profile_id {
            if !profiles.iter().any(|p| p.id == *tid) {
                *target_profile_id = None;
            }
        }

        ui.vertical(|ui| {
            ui.horizontal(|ui| {
                ui.heading(egui::RichText::new("Маршрутизация").color(theme.text_main));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if target_profile_id.is_some() {
                        if animated_button(
                            ui,
                            theme,
                            "rt_back_glob",
                            "Общие правила",
                            BtnStyle::Secondary,
                            false,
                            114.0,
                        )
                        .clicked()
                        {
                            *target_profile_id = None;
                        }
                    } else if let Some(cur) = profiles.iter().find(|p| p.id == selected_profile_id)
                    {
                        let has_custom = cur.custom_routing.as_ref().is_some_and(|r| r.enabled);
                        let lbl = if has_custom {
                            "Конфиг (свой)"
                        } else {
                            "Для текущего"
                        };
                        if animated_button(
                            ui,
                            theme,
                            "rt_for_cur",
                            lbl,
                            BtnStyle::Secondary,
                            false,
                            114.0,
                        )
                        .clicked()
                        {
                            *target_profile_id = Some(cur.id.clone());
                        }
                    }
                });
            });

            ui.add_space(8.0);

            // Scope selector: Global OR any individual config
            egui::Frame::NONE
                .fill(theme.surface)
                .corner_radius(CornerRadius::same(12))
                .stroke(Stroke::new(1.0_f32, theme.border))
                .inner_margin(10)
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        ui.label(
                            egui::RichText::new("Профиль:")
                                .size(12.5)
                                .color(theme.text_muted),
                        );
                        let current_label = match target_profile_id.as_deref() {
                            None => "Общие правила (по умолчанию)".to_string(),
                            Some(pid) => profiles
                                .iter()
                                .find(|p| p.id == pid)
                                .map(|p| {
                                    if p.custom_routing.as_ref().is_some_and(|r| r.enabled) {
                                        format!("{} [свой роутинг]", p.name)
                                    } else {
                                        p.name.clone()
                                    }
                                })
                                .unwrap_or_else(|| "Общие правила".to_string()),
                        };

                        egui::ComboBox::from_id_salt("rt_scope_combo")
                            .width((ui.available_width() - 8.0).max(160.0))
                            .truncate()
                            .selected_text(current_label)
                            .show_ui(ui, |ui| {
                                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);
                                ui.selectable_value(
                                    target_profile_id,
                                    None,
                                    "Общие правила (по умолчанию)",
                                );
                                for p in profiles.iter() {
                                    let lbl =
                                        if p.custom_routing.as_ref().is_some_and(|r| r.enabled) {
                                            format!("{}  [свой]", p.name)
                                        } else {
                                            p.name.clone()
                                        };
                                    ui.selectable_value(target_profile_id, Some(p.id.clone()), lbl);
                                }
                            });
                    });
                });

            ui.add_space(10.0);

            egui::ScrollArea::vertical()
                .auto_shrink([false; 2])
                .show(ui, |ui| {
                    if let Some(pid) = target_profile_id.clone() {
                        if let Some(prof) = profiles.iter_mut().find(|p| p.id == pid) {
                            show_profile_routing_editor(
                                ui,
                                theme,
                                prof,
                                domain_tab,
                                new_domain_input,
                                new_app_input,
                            );
                            return;
                        }
                    }

                    show_global_routing_editor(
                        ui,
                        theme,
                        settings,
                        active_happ_routing,
                        domain_tab,
                        new_domain_input,
                        new_app_input,
                    );
                });
        });
    }
}

fn show_profile_routing_editor(
    ui: &mut Ui,
    theme: &Theme,
    profile: &mut Profile,
    domain_tab: &mut DomainListTab,
    new_domain_input: &mut String,
    new_app_input: &mut String,
) {
    let cr = profile
        .custom_routing
        .get_or_insert_with(ProfileRouting::default);

    // 1. Enable + Mode card
    egui::Frame::NONE
        .fill(theme.surface)
        .corner_radius(CornerRadius::same(12))
        .stroke(Stroke::new(
            1.0_f32,
            if cr.enabled {
                theme.accent
            } else {
                theme.border
            },
        ))
        .inner_margin(12)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                toggle_switch(
                    ui,
                    theme,
                    &format!("rt_prof_en_{}", profile.id),
                    &mut cr.enabled,
                    theme.accent,
                );
                let lbl = if cr.enabled {
                    format!("Свой роутинг для «{}»", profile.name)
                } else {
                    format!("Использовать общий роутинг для «{}»", profile.name)
                };
                let resp = ui
                    .add(
                        egui::Label::new(
                            egui::RichText::new(lbl.clone())
                                .size(13.0)
                                .color(theme.text_main),
                        )
                        .truncate()
                        .sense(Sense::click()),
                    )
                    .on_hover_text(lbl);
                if resp.hovered() {
                    ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                }
                if resp.clicked() {
                    cr.enabled = !cr.enabled;
                }
            });

            if cr.enabled {
                ui.add_space(10.0);
                ui.horizontal_wrapped(|ui| {
                    mini_pill(
                        ui,
                        theme,
                        cr.mode == ProfileRoutingMode::MergeWithGlobal,
                        "Свои + общие",
                        || cr.mode = ProfileRoutingMode::MergeWithGlobal,
                    );
                    mini_pill(
                        ui,
                        theme,
                        cr.mode == ProfileRoutingMode::CustomOnly,
                        "Только свои",
                        || cr.mode = ProfileRoutingMode::CustomOnly,
                    );
                    mini_pill(
                        ui,
                        theme,
                        cr.mode == ProfileRoutingMode::NoRouting,
                        "Без роутинга",
                        || cr.mode = ProfileRoutingMode::NoRouting,
                    );
                });

                let hint = match cr.mode {
                    ProfileRoutingMode::MergeWithGlobal => {
                        "Правила ниже срабатывают первыми, остальное — по общим правилам."
                    }
                    ProfileRoutingMode::CustomOnly => {
                        "Общие правила и подписка игнорируются — работают только правила ниже."
                    }
                    ProfileRoutingMode::NoRouting => {
                        "Весь трафик этого сервера идёт через VPN (кроме локальной сети и Zapret)."
                    }
                };
                ui.add_space(6.0);
                ui.label(egui::RichText::new(hint).size(11.0).color(theme.text_dim));

                if cr.mode != ProfileRoutingMode::NoRouting {
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        toggle_switch(
                            ui,
                            theme,
                            &format!("rt_prof_ads_{}", profile.id),
                            &mut cr.block_ads,
                            theme.accent,
                        );
                        let resp = ui.add(
                            egui::Label::new(
                                egui::RichText::new("Блокировка рекламы (GeoSite Ads)")
                                    .size(13.0)
                                    .color(theme.text_main),
                            )
                            .sense(Sense::click()),
                        );
                        if resp.hovered() {
                            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                        }
                        if resp.clicked() {
                            cr.block_ads = !cr.block_ads;
                        }
                    });
                }
            }
        });

    if cr.enabled && cr.mode != ProfileRoutingMode::NoRouting {
        ui.add_space(10.0);
        draw_per_app_card(
            ui,
            theme,
            "prof",
            &mut cr.per_app_mode,
            &mut cr.per_app_list,
            new_app_input,
        );
        ui.add_space(10.0);
        draw_domain_rules_card(
            ui,
            theme,
            "prof",
            domain_tab,
            &mut cr.direct_domains,
            &mut cr.proxy_domains,
            &mut cr.block_domains,
            new_domain_input,
        );
    }
}

fn show_global_routing_editor(
    ui: &mut Ui,
    theme: &Theme,
    settings: &mut RoutingSettings,
    active_happ_routing: Option<&HappRouting>,
    domain_tab: &mut DomainListTab,
    new_domain_input: &mut String,
    new_app_input: &mut String,
) {
    // 1. Master Routing Controls (Happ-style)
    egui::Frame::NONE
        .fill(theme.surface)
        .corner_radius(CornerRadius::same(12))
        .stroke(Stroke::new(1.0_f32, theme.border))
        .inner_margin(12)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());

            ui.horizontal(|ui| {
                toggle_switch(ui, theme, "rt_master", &mut settings.enabled, theme.accent);
                let lbl = if settings.enabled {
                    "Маршрутизация включена (по правилам)"
                } else {
                    "Без роутинга (весь трафик в VPN)"
                };
                let resp = ui.add(
                    egui::Label::new(egui::RichText::new(lbl).size(13.0).color(theme.text_main))
                        .sense(Sense::click()),
                );
                if resp.hovered() {
                    ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                }
                if resp.clicked() {
                    settings.enabled = !settings.enabled;
                }
            });

            if settings.enabled {
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    toggle_switch(
                        ui,
                        theme,
                        "rt_sub",
                        &mut settings.use_subscription_rules,
                        theme.accent,
                    );
                    let resp = ui.add(
                        egui::Label::new(
                            egui::RichText::new("Правила от подписки (Happ)")
                                .size(13.0)
                                .color(theme.text_main),
                        )
                        .sense(Sense::click()),
                    );
                    if resp.hovered() {
                        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                    }
                    if resp.clicked() {
                        settings.use_subscription_rules = !settings.use_subscription_rules;
                    }
                });

                if settings.use_subscription_rules {
                    if let Some(hr) = active_happ_routing {
                        ui.add_space(4.0);
                        let summary = format!(
                            "{}: Direct {} • Proxy {} • Block {}",
                            if hr.name.is_empty() {
                                "Подписка"
                            } else {
                                &hr.name
                            },
                            hr.direct_sites.len() + hr.direct_ip.len(),
                            hr.proxy_sites.len() + hr.proxy_ip.len(),
                            hr.block_sites.len() + hr.block_ip.len()
                        );
                        ui.label(egui::RichText::new(summary).size(11.0).color(theme.green));
                    }
                }

                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    toggle_switch(
                        ui,
                        theme,
                        "rt_adblock",
                        &mut settings.block_ads,
                        theme.accent,
                    );
                    let resp = ui.add(
                        egui::Label::new(
                            egui::RichText::new("Блокировка рекламы (GeoSite Ads)")
                                .size(13.0)
                                .color(theme.text_main),
                        )
                        .sense(Sense::click()),
                    );
                    if resp.hovered() {
                        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                    }
                    if resp.clicked() {
                        settings.block_ads = !settings.block_ads;
                    }
                });
            }
        });

    ui.add_space(10.0);
    draw_per_app_card(
        ui,
        theme,
        "glob",
        &mut settings.per_app_mode,
        &mut settings.per_app_list,
        new_app_input,
    );

    if settings.enabled {
        ui.add_space(10.0);
        draw_domain_rules_card(
            ui,
            theme,
            "glob",
            domain_tab,
            &mut settings.direct_domains,
            &mut settings.proxy_domains,
            &mut settings.block_domains,
            new_domain_input,
        );
    }
}

fn draw_per_app_card(
    ui: &mut Ui,
    theme: &Theme,
    scope: &str,
    per_app_mode: &mut PerAppMode,
    per_app_list: &mut Vec<String>,
    new_app_input: &mut String,
) {
    egui::Frame::NONE
        .fill(theme.surface)
        .corner_radius(CornerRadius::same(12))
        .stroke(Stroke::new(1.0_f32, theme.border))
        .inner_margin(12)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new("Приложения (.exe)")
                        .strong()
                        .color(theme.text_main),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    mini_pill(
                        ui,
                        theme,
                        *per_app_mode == PerAppMode::OnlyVpn,
                        "Только VPN",
                        || *per_app_mode = PerAppMode::OnlyVpn,
                    );
                    mini_pill(
                        ui,
                        theme,
                        *per_app_mode == PerAppMode::BypassVpn,
                        "Мимо VPN",
                        || *per_app_mode = PerAppMode::BypassVpn,
                    );
                });
            });

            ui.add_space(8.0);

            ui.horizontal(|ui| {
                let w = (ui.available_width() - 148.0).max(90.0);
                let resp = styled_text_input(
                    ui,
                    theme,
                    &format!("rt_app_in_{}", scope),
                    new_app_input,
                    "steam.exe, cs2.exe...",
                    w,
                    false,
                );
                let enter = resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));

                if icon_button(
                    ui,
                    theme,
                    &format!("rt_pick_exe_{}", scope),
                    DrawIcons::folder,
                    14.0,
                    theme.text_dim,
                    theme.text_main,
                    "Выбрать .exe файл",
                )
                .clicked()
                {
                    if let Some(path) = pick_exe_file("Выберите приложение (.exe)")
                    {
                        if let Some(name) = path.file_name() {
                            let exe = name.to_string_lossy().to_string();
                            if !per_app_list.contains(&exe) {
                                per_app_list.push(exe);
                            }
                        }
                    }
                }

                if animated_button(
                    ui,
                    theme,
                    &format!("rt_add_app_{}", scope),
                    "+ Добавить",
                    BtnStyle::Secondary,
                    false,
                    88.0,
                )
                .clicked()
                    || enter
                {
                    let trimmed = new_app_input.trim();
                    if !trimmed.is_empty() && !per_app_list.contains(&trimmed.to_string()) {
                        per_app_list.push(trimmed.to_string());
                        new_app_input.clear();
                    }
                }
            });

            if !per_app_list.is_empty() {
                ui.add_space(6.0);
                let mut rm_app = None;
                for (idx, app) in per_app_list.iter().enumerate() {
                    ui.horizontal(|ui| {
                        ui.add_sized(
                            Vec2::new((ui.available_width() - 36.0).max(20.0), 22.0),
                            egui::Label::new(
                                egui::RichText::new(app).size(12.5).color(theme.text_main),
                            )
                            .truncate(),
                        )
                        .on_hover_text(app);
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if icon_button(
                                ui,
                                theme,
                                &format!("rt_del_app_{}_{}", scope, idx),
                                DrawIcons::close,
                                11.0,
                                theme.text_dim,
                                theme.red,
                                "Удалить",
                            )
                            .clicked()
                            {
                                rm_app = Some(idx);
                            }
                        });
                    });
                    if idx + 1 < per_app_list.len() {
                        ui.separator();
                    }
                }
                if let Some(idx) = rm_app {
                    per_app_list.remove(idx);
                }
            }
        });
}

#[allow(clippy::too_many_arguments)]
fn draw_domain_rules_card(
    ui: &mut Ui,
    theme: &Theme,
    scope: &str,
    domain_tab: &mut DomainListTab,
    direct_domains: &mut Vec<String>,
    proxy_domains: &mut Vec<String>,
    block_domains: &mut Vec<String>,
    new_domain_input: &mut String,
) {
    egui::Frame::NONE
        .fill(theme.surface)
        .corner_radius(CornerRadius::same(12))
        .stroke(Stroke::new(1.0_f32, theme.border))
        .inner_margin(12)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                mini_pill(
                    ui,
                    theme,
                    *domain_tab == DomainListTab::Direct,
                    "Direct",
                    || {
                        *domain_tab = DomainListTab::Direct;
                    },
                );
                mini_pill(
                    ui,
                    theme,
                    *domain_tab == DomainListTab::Proxy,
                    "Proxy",
                    || {
                        *domain_tab = DomainListTab::Proxy;
                    },
                );
                mini_pill(
                    ui,
                    theme,
                    *domain_tab == DomainListTab::Block,
                    "Block",
                    || {
                        *domain_tab = DomainListTab::Block;
                    },
                );

                let count = match domain_tab {
                    DomainListTab::Direct => direct_domains.len(),
                    DomainListTab::Proxy => proxy_domains.len(),
                    DomainListTab::Block => block_domains.len(),
                };
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(
                        egui::RichText::new(format!("{} шт.", count))
                            .size(11.0)
                            .color(theme.text_dim),
                    );
                });
            });
            ui.add_space(8.0);

            let target_list = match domain_tab {
                DomainListTab::Direct => direct_domains,
                DomainListTab::Proxy => proxy_domains,
                DomainListTab::Block => block_domains,
            };

            ui.horizontal(|ui| {
                let input_w = (ui.available_width() - 112.0).max(100.0);
                let resp = styled_text_input(
                    ui,
                    theme,
                    &format!("rt_domain_in_{}", scope),
                    new_domain_input,
                    ".ru, vk.com, geosite:...",
                    input_w,
                    false,
                );
                let enter = resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                if animated_button(
                    ui,
                    theme,
                    &format!("rt_add_dom_{}", scope),
                    "+ Добавить",
                    BtnStyle::Primary,
                    false,
                    94.0,
                )
                .clicked()
                    || enter
                {
                    let trimmed = new_domain_input.trim();
                    if !trimmed.is_empty() && !target_list.contains(&trimmed.to_string()) {
                        target_list.push(trimmed.to_string());
                        new_domain_input.clear();
                    }
                }
            });

            ui.add_space(6.0);
            let mut to_remove = None;
            let len = target_list.len();
            for (idx, domain) in target_list.iter().enumerate() {
                ui.horizontal(|ui| {
                    ui.add_sized(
                        Vec2::new((ui.available_width() - 36.0).max(20.0), 22.0),
                        egui::Label::new(
                            egui::RichText::new(domain)
                                .size(12.5)
                                .color(theme.text_main),
                        )
                        .truncate(),
                    )
                    .on_hover_text(domain);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if icon_button(
                            ui,
                            theme,
                            &format!("rt_del_{}_{}_{}", scope, *domain_tab as u8, idx),
                            DrawIcons::close,
                            11.0,
                            theme.text_dim,
                            theme.red,
                            "Удалить",
                        )
                        .clicked()
                        {
                            to_remove = Some(idx);
                        }
                    });
                });
                if idx + 1 < len {
                    ui.separator();
                }
            }
            if let Some(idx) = to_remove {
                target_list.remove(idx);
            }
        });
}

fn mini_pill(ui: &mut Ui, theme: &Theme, active: bool, label: &str, mut on_click: impl FnMut()) {
    let font = FontId::new(11.5, FontFamily::Proportional);
    let g = ui
        .painter()
        .layout_no_wrap(label.to_string(), font.clone(), Color32::WHITE);
    let w = (g.size().x + 18.0).max(54.0);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 26.0), Sense::click());
    resp.widget_info(|| {
        egui::WidgetInfo::labeled(egui::WidgetType::Button, ui.is_enabled(), label)
    });
    if resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }

    let id = ui.make_persistent_id(("rt_mp", label));
    let act_t = ui.ctx().animate_bool_with_time(id.with("a"), active, 0.12);
    let hov_t = ui
        .ctx()
        .animate_bool_with_time(id.with("h"), resp.hovered(), 0.10);

    let bg = lerp_color(
        lerp_color(theme.surface_active, theme.surface_hover, hov_t),
        theme.accent,
        act_t,
    );
    let border = lerp_color(theme.border, theme.accent, act_t);
    let text_col = lerp_color(theme.text_muted, theme.bg, (act_t + hov_t * 0.4).min(1.0));

    ui.painter().rect(
        rect,
        CornerRadius::same(7),
        bg,
        Stroke::new(1.0_f32, border),
        eframe::egui::StrokeKind::Middle,
    );
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        label,
        font,
        text_col,
    );

    if resp.clicked() {
        on_click();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_profile_and_rule_names_fit_the_minimum_window_width() {
        let context = egui::Context::default();
        let theme = Theme::default();
        theme.apply(&context);
        let mut profile =
            crate::core::parser::LinkParser::parse("hy2://demo@server.example:443#Example")
                .unwrap();
        profile.name = "Very long server name ".repeat(30);
        profile.custom_routing = Some(ProfileRouting {
            enabled: true,
            direct_domains: vec!["long-domain.example.".repeat(30)],
            per_app_list: vec![format!("C:\\{}\\game.exe", "long-folder\\".repeat(30))],
            ..Default::default()
        });
        let selected = profile.id.clone();
        let mut profiles = vec![profile];
        let mut target = Some(selected.clone());
        let mut routing = RoutingSettings::default();
        let mut tab = DomainListTab::Direct;
        let mut domain = String::new();
        let mut app = String::new();
        for _ in 0..3 {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    Vec2::new(470.0, 600.0),
                )),
                ..Default::default()
            };
            let _ = context.run(input, |ctx| {
                egui::SidePanel::left("nav")
                    .exact_width(58.0)
                    .show(ctx, |_| {});
                egui::CentralPanel::default()
                    .frame(egui::Frame::NONE.inner_margin(20))
                    .show(ctx, |ui| {
                        let right = ui.max_rect().right();
                        RoutingView::show(
                            ui,
                            &theme,
                            &mut routing,
                            &mut profiles,
                            &selected,
                            &mut target,
                            None,
                            &mut tab,
                            &mut domain,
                            &mut app,
                        );
                        assert!(
                            ui.min_rect().right() <= right + 1.0,
                            "Routing expanded beyond its viewport: {} > {}",
                            ui.min_rect().right(),
                            right
                        );
                    });
            });
        }
    }
}
