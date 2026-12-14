use crate::core::types::{ConnectionState, Profile, ServiceCheckTarget};
use crate::ui::components::connect_button::ConnectButton;
use crate::ui::components::server_card::ServerCard;
use crate::ui::components::zapret_card::ZapretCard;
use crate::ui::draw_icons::DrawIcons;
use crate::ui::theme::Theme;
use crate::ui::widgets::{
    animated_button, draw_progress_wave, icon_button, lerp_color, styled_text_input, BtnStyle,
};
use eframe::egui::{
    self, Align2, Color32, CornerRadius, CursorIcon, FontFamily, FontId, Pos2, Rect, Sense, Stroke,
    Ui, Vec2,
};
use std::collections::HashMap;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ServiceCheckState {
    Checking,
    Reachable(u32),
    Blocked,
}

pub struct DashboardView;

impl DashboardView {
    #[allow(clippy::too_many_arguments)]
    pub fn show(
        ui: &mut Ui,
        theme: &Theme,
        state: &ConnectionState,
        profile: Option<&Profile>,
        zapret_running: bool,
        zapret_busy: bool,
        zapret_script: &str,
        elapsed_secs: Option<u64>,
        rx_speed_bps: f64,
        tx_speed_bps: f64,
        external_ip: Option<&(String, String)>,
        is_checking_ip: bool,
        xray_installed: bool,
        kill_switch_active: bool,
        busy_message: Option<&str>,
        has_error: bool,
        service_checks: &mut Vec<ServiceCheckTarget>,
        service_states: &HashMap<String, ServiceCheckState>,
        is_checking_services: bool,
        show_add_service: &mut bool,
        new_service_input: &mut String,
        mut on_connect_toggle: impl FnMut(),
        mut on_disable_kill_switch: impl FnMut(),
        mut on_server_click: impl FnMut(),
        mut on_zapret_toggle: impl FnMut(),
        mut on_copy_ip: impl FnMut(String),
        mut on_refresh_ip: impl FnMut(),
        mut on_check_services: impl FnMut(),
    ) {
        ui.horizontal(|ui| {
            ui.heading(egui::RichText::new("Соединение").color(theme.text_main));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(
                    egui::RichText::new("CheburNet")
                        .size(14.0)
                        .color(theme.text_muted),
                );
            });
        });
        ui.add_space(12.0);
        let viewport_height = ui.available_height();
        egui::ScrollArea::vertical()
            .id_salt("dashboard_scroll")
            .auto_shrink([false; 2])
            .show(ui, |ui| {
                let content_top = ui.cursor().top();
                ui.vertical_centered(|ui| {
                    ui.add_space(14.0);

                    if let Some(msg) = busy_message {
                        draw_progress_wave(ui, theme, msg);
                        ui.add_space(8.0);
                    } else {
                        ui.add_space(6.0);
                    }

                    // 1. Central Hero Connect Button
                    let btn_resp = ConnectButton::new(state, theme, has_error).show(ui);
                    if btn_resp.clicked() {
                        on_connect_toggle();
                    }

                    ui.add_space(10.0);

                    // 2. Connection Status Readout
                    let status_h = if matches!(state, ConnectionState::Disconnected)
                        && kill_switch_active
                    {
                        96.0
                    } else {
                        78.0
                    };
                    ui.allocate_ui_with_layout(
                        Vec2::new(ui.available_width(), status_h),
                        egui::Layout::top_down(egui::Align::Center),
                        |ui| match state {
                            ConnectionState::Disconnected => {
                                ui.label(
                                    egui::RichText::new("Не подключено")
                                        .font(FontId::new(25.0, FontFamily::Name("heading".into())))
                                        .color(theme.text_main),
                                );
                                ui.add_space(2.0);
                                if kill_switch_active {
                                    ui.label(
                                        egui::RichText::new("Kill Switch блокирует трафик")
                                            .size(13.0)
                                            .color(theme.red),
                                    );
                                    ui.add_space(6.0);
                                    if animated_button(
                                        ui,
                                        theme,
                                        "dash_ks_unlock",
                                        "Снять блокировку",
                                        BtnStyle::Danger,
                                        false,
                                        150.0,
                                    )
                                    .clicked()
                                    {
                                        on_disable_kill_switch();
                                    }
                                } else {
                                    let sub_hint = if profile.is_none() {
                                        "Выберите сервер и подключитесь"
                                    } else if !xray_installed {
                                        "Нажмите для загрузки Xray и подключения"
                                    } else {
                                        "Нажмите для подключения"
                                    };
                                    ui.label(
                                        egui::RichText::new(sub_hint)
                                            .size(13.0)
                                            .color(theme.text_muted),
                                    );
                                }
                            }
                            ConnectionState::Connecting => {
                                ui.label(
                                    egui::RichText::new("Подключение")
                                        .font(FontId::new(25.0, FontFamily::Name("heading".into())))
                                        .color(theme.accent),
                                );
                                ui.add_space(2.0);
                                ui.label(
                                    egui::RichText::new("Повторное нажатие отменит подключение")
                                        .size(13.0)
                                        .color(theme.text_main),
                                );
                            }
                            ConnectionState::Connected => {
                                let timer_str = if let Some(secs) = elapsed_secs {
                                    let h = secs / 3600;
                                    let m = (secs % 3600) / 60;
                                    let s = secs % 60;
                                    if h > 0 {
                                        format!("{:02}:{:02}:{:02}", h, m, s)
                                    } else {
                                        format!("{:02}:{:02}", m, s)
                                    }
                                } else {
                                    "00:00".to_string()
                                };

                                ui.label(
                                    egui::RichText::new("Подключено")
                                        .font(FontId::new(25.0, FontFamily::Name("heading".into())))
                                        .color(theme.green),
                                );
                                ui.add_space(3.0);
                                draw_traffic_readout(
                                    ui,
                                    theme,
                                    &timer_str,
                                    &format_speed(rx_speed_bps),
                                    &format_speed(tx_speed_bps),
                                );

                                ui.add_space(5.0);
                                draw_ip_pill(
                                    ui,
                                    theme,
                                    external_ip,
                                    is_checking_ip,
                                    &mut on_copy_ip,
                                    &mut on_refresh_ip,
                                );
                            }
                            ConnectionState::Disconnecting => {
                                ui.label(
                                    egui::RichText::new("Отключение")
                                        .font(FontId::new(25.0, FontFamily::Name("heading".into())))
                                        .color(theme.amber),
                                );
                                ui.add_space(2.0);
                                ui.label(
                                    egui::RichText::new("Остановка соединений")
                                        .size(13.0)
                                        .color(theme.text_muted),
                                );
                            }
                        },
                    );

                    ui.add_space(12.0);

                    // 3. Selected Server Card
                    if ServerCard::new(profile, theme).show(ui).clicked() {
                        on_server_click();
                    }

                    ui.add_space(12.0);

                    // 4. Zapret DPI Card
                    ZapretCard::new(zapret_running, zapret_script, zapret_busy, theme).show(
                        ui,
                        || {
                            on_zapret_toggle();
                        },
                    );

                    ui.add_space(12.0);

                    // 5. Service Availability Mini-Checker Card
                    draw_service_checker_card(
                        ui,
                        theme,
                        service_checks,
                        service_states,
                        is_checking_services,
                        show_add_service,
                        new_service_input,
                        &mut on_check_services,
                    );
                    let used_height = ui.cursor().top() - content_top;
                    ui.add_space((viewport_height - used_height - 30.0).max(20.0));
                    ui.label(
                        egui::RichText::new("Ctrl + Enter — подключение")
                            .size(11.5)
                            .color(theme.text_dim),
                    );
                });
            });
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_service_checker_card(
    ui: &mut Ui,
    theme: &Theme,
    service_checks: &mut Vec<ServiceCheckTarget>,
    service_states: &HashMap<String, ServiceCheckState>,
    is_checking: bool,
    show_add: &mut bool,
    new_input: &mut String,
    on_check: &mut impl FnMut(),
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
                    egui::RichText::new("Доступность сервисов")
                        .strong()
                        .size(13.0)
                        .color(theme.text_main),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if animated_button(
                        ui,
                        theme,
                        "dash_srv_chk",
                        if is_checking {
                            "Проверка"
                        } else {
                            "Проверить"
                        },
                        BtnStyle::Secondary,
                        is_checking,
                        96.0,
                    )
                    .clicked()
                        && !is_checking
                    {
                        on_check();
                    }

                    if icon_button(
                        ui,
                        theme,
                        "dash_srv_add_toggle",
                        DrawIcons::plus,
                        13.0,
                        theme.text_dim,
                        theme.text_main,
                        "Добавить свой сервис",
                    )
                    .clicked()
                    {
                        *show_add = !*show_add;
                    }
                });
            });

            if *show_add {
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    let w = (ui.available_width() - 96.0).max(100.0);
                    let resp = styled_text_input(
                        ui,
                        theme,
                        "dash_add_svc_in",
                        new_input,
                        "instagram.com, x.com...",
                        w,
                        false,
                    );
                    let enter = resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    if animated_button(
                        ui,
                        theme,
                        "dash_add_svc_ok",
                        "+ Добавить",
                        BtnStyle::Primary,
                        false,
                        88.0,
                    )
                    .clicked()
                        || enter
                    {
                        let raw = new_input.trim();
                        if !raw.is_empty() {
                            let (name, url) = normalize_service_target(raw);
                            if !service_checks
                                .iter()
                                .any(|s| s.url.eq_ignore_ascii_case(&url))
                            {
                                service_checks.push(ServiceCheckTarget { name, url });
                            }
                            new_input.clear();
                            *show_add = false;
                        }
                    }
                });
            }

            ui.add_space(8.0);

            let mut to_remove: Option<usize> = None;
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
                for (idx, svc) in service_checks.iter().enumerate() {
                    let state = service_states.get(&svc.url).copied();
                    let (dot_col, status_str) = match state {
                        Some(ServiceCheckState::Checking) => {
                            ui.ctx()
                                .request_repaint_after(std::time::Duration::from_millis(40));
                            let t = ui.ctx().input(|i| i.time);
                            let pulse = ((t * 5.0 + idx as f64).sin() as f32 + 1.0) * 0.5;
                            (
                                lerp_color(theme.text_dim, theme.accent, pulse),
                                String::new(),
                            )
                        }
                        Some(ServiceCheckState::Reachable(ms)) => {
                            (theme.green, format!(" {} ms", ms))
                        }
                        Some(ServiceCheckState::Blocked) => (theme.red, " нет".to_string()),
                        None => (theme.text_dim, String::new()),
                    };

                    let font = FontId::new(11.5, FontFamily::Proportional);
                    let text = format!("{}{}", svc.name, status_str);
                    let g =
                        ui.painter()
                            .layout_no_wrap(text.clone(), font.clone(), theme.text_main);
                    let pill_w = g.size().x + 42.0;
                    let (rect, resp) =
                        ui.allocate_exact_size(Vec2::new(pill_w, 26.0), Sense::hover());

                    let border = match state {
                        Some(ServiceCheckState::Reachable(_)) => {
                            Color32::from_rgba_unmultiplied(16, 185, 129, 110)
                        }
                        Some(ServiceCheckState::Blocked) => {
                            Color32::from_rgba_unmultiplied(239, 68, 68, 110)
                        }
                        _ => theme.border,
                    };

                    ui.painter().rect(
                        rect,
                        CornerRadius::same(8),
                        theme.input_bg,
                        Stroke::new(1.0_f32, border),
                        eframe::egui::StrokeKind::Middle,
                    );
                    ui.painter().circle_filled(
                        Pos2::new(rect.left() + 11.0, rect.center().y),
                        3.2,
                        dot_col,
                    );
                    ui.painter().text(
                        Pos2::new(rect.left() + 19.0, rect.center().y),
                        Align2::LEFT_CENTER,
                        text,
                        font,
                        if matches!(state, Some(ServiceCheckState::Blocked)) {
                            Color32::from_rgb(252, 165, 165)
                        } else {
                            theme.text_main
                        },
                    );

                    let rm_rect = Rect::from_center_size(
                        Pos2::new(rect.right() - 12.0, rect.center().y),
                        Vec2::splat(16.0),
                    );
                    let rm_resp =
                        ui.interact(rm_rect, ui.id().with(("rm_svc", idx)), Sense::click());
                    if rm_resp.hovered() {
                        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                    }
                    DrawIcons::close(
                        ui.painter(),
                        rm_rect.center(),
                        8.5,
                        if rm_resp.hovered() {
                            theme.red
                        } else {
                            theme.text_dim
                        },
                    );
                    if rm_resp.on_hover_text("Удалить сервис").clicked() {
                        to_remove = Some(idx);
                    }
                    let _ = resp.on_hover_text(&svc.url);
                }
            });

            if let Some(idx) = to_remove {
                service_checks.remove(idx);
            }
        });
}

fn normalize_service_target(raw: &str) -> (String, String) {
    let url = if raw.starts_with("http://") || raw.starts_with("https://") {
        raw.to_string()
    } else {
        format!("https://{}", raw)
    };
    let name = url::Url::parse(&url)
        .ok()
        .and_then(|u| {
            u.host_str()
                .map(|h| h.trim_start_matches("www.").to_string())
        })
        .unwrap_or_else(|| raw.to_string());
    (name, url)
}

fn draw_ip_pill(
    ui: &mut Ui,
    theme: &Theme,
    external_ip: Option<&(String, String)>,
    is_checking: bool,
    on_copy_ip: &mut impl FnMut(String),
    on_refresh_ip: &mut impl FnMut(),
) {
    let label = if is_checking {
        "IP: проверка...".to_string()
    } else if let Some((ip, cc)) = external_ip {
        if cc.is_empty() {
            format!("IP: {}", ip)
        } else {
            format!("IP: {} ({})", ip, cc)
        }
    } else {
        "Проверить внешний IP".to_string()
    };

    let font = FontId::new(11.0, FontFamily::Proportional);
    let g = ui
        .painter()
        .layout_no_wrap(label.clone(), font.clone(), theme.text_muted);
    let refresh_space = if is_checking { 0.0 } else { 18.0 };
    let w = g.size().x + 22.0 + refresh_space;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, 24.0), Sense::hover());

    let text_rect = Rect::from_min_max(
        rect.min,
        Pos2::new(rect.right() - refresh_space, rect.max.y),
    );
    let text_resp = ui.interact(text_rect, ui.id().with("ip_copy_btn"), Sense::click());
    if text_resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }

    let hov_t = ui.ctx().animate_bool_with_time(
        ui.make_persistent_id("ip_pill_h"),
        text_resp.hovered(),
        0.12,
    );
    let bg = lerp_color(theme.surface, theme.surface_hover, hov_t);
    let border = lerp_color(
        theme.border,
        theme.green,
        if external_ip.is_some() { 0.45 } else { hov_t },
    );

    let p = ui.painter();
    p.rect(
        rect,
        CornerRadius::same(12),
        bg,
        Stroke::new(1.0_f32, border),
        eframe::egui::StrokeKind::Middle,
    );
    p.text(
        Pos2::new(rect.left() + 11.0, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        font,
        if external_ip.is_some() {
            theme.text_main
        } else {
            theme.text_muted
        },
    );

    if !is_checking {
        let ref_rect = Rect::from_center_size(
            Pos2::new(rect.right() - 12.0, rect.center().y),
            Vec2::splat(18.0),
        );
        let ref_resp = ui.interact(ref_rect, ui.id().with("ip_ref_btn"), Sense::click());
        if ref_resp.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
        DrawIcons::refresh(
            p,
            ref_rect.center(),
            10.5,
            if ref_resp.hovered() {
                theme.accent
            } else {
                theme.text_dim
            },
        );
        if ref_resp.on_hover_text("Обновить внешний IP").clicked() {
            on_refresh_ip();
        }
    }

    if text_resp
        .on_hover_text(if external_ip.is_some() {
            "Нажмите, чтобы скопировать IP"
        } else {
            "Проверить IP"
        })
        .clicked()
    {
        if let Some((ip, _)) = external_ip {
            on_copy_ip(ip.clone());
        } else if !is_checking {
            on_refresh_ip();
        }
    }
}

fn draw_traffic_readout(ui: &mut Ui, theme: &Theme, timer: &str, rx: &str, tx: &str) {
    let font = FontId::new(13.0, FontFamily::Proportional);
    let painter = ui.painter();

    let prefix = format!("{}  •  ", timer);
    let g_pre = painter.layout_no_wrap(prefix.clone(), font.clone(), theme.text_main);
    let g_rx = painter.layout_no_wrap(rx.to_string(), font.clone(), theme.text_main);
    let g_tx = painter.layout_no_wrap(tx.to_string(), font.clone(), theme.text_main);

    let icon_w = 12.0;
    let gap = 4.0;
    let mid_gap = 12.0;
    let total_w =
        g_pre.size().x + icon_w + gap + g_rx.size().x + mid_gap + icon_w + gap + g_tx.size().x;

    let (rect, _) = ui.allocate_exact_size(Vec2::new(total_w.max(120.0), 20.0), Sense::hover());
    let mut x = rect.center().x - total_w * 0.5;
    let cy = rect.center().y;

    let p = ui.painter();
    p.text(
        Pos2::new(x, cy),
        Align2::LEFT_CENTER,
        prefix,
        font.clone(),
        theme.text_main,
    );
    x += g_pre.size().x;

    DrawIcons::arrow_down(p, Pos2::new(x + icon_w * 0.5, cy), 11.0, theme.green);
    x += icon_w + gap;
    p.text(
        Pos2::new(x, cy),
        Align2::LEFT_CENTER,
        rx,
        font.clone(),
        theme.text_main,
    );
    x += g_rx.size().x + mid_gap;

    DrawIcons::arrow_up(p, Pos2::new(x + icon_w * 0.5, cy), 11.0, theme.accent);
    x += icon_w + gap;
    p.text(
        Pos2::new(x, cy),
        Align2::LEFT_CENTER,
        tx,
        font,
        theme.text_main,
    );
}

fn format_speed(bps: f64) -> String {
    if bps < 1024.0 {
        format!("{:.0} B/s", bps)
    } else if bps < 1024.0 * 1024.0 {
        format!("{:.1} KB/s", bps / 1024.0)
    } else {
        format!("{:.1} MB/s", bps / (1024.0 * 1024.0))
    }
}
