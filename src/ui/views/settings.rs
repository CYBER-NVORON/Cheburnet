use crate::core::system::{copy_to_clipboard, pick_exe_file, pick_folder};
use crate::core::types::Settings;
use crate::ui::draw_icons::DrawIcons;
use crate::ui::theme::Theme;
use crate::ui::widgets::{
    animated_button, draw_clipped_text, draw_progress_wave, icon_button, lerp_color, toggle_switch,
    BtnStyle,
};
use eframe::egui::{
    self, Align2, CornerRadius, CursorIcon, FontFamily, FontId, Pos2, Sense, Stroke, Ui, Vec2,
};

pub struct SettingsView;

impl SettingsView {
    #[allow(clippy::too_many_arguments)]
    pub fn show(
        ui: &mut Ui,
        theme: &Theme,
        settings: &mut Settings,
        detected_xray_path: &str,
        xray_version: &str,
        is_downloading_xray: bool,
        download_msg: &str,
        mut on_download_xray: impl FnMut(),
        mut on_xray_path_picked: impl FnMut(String),
        mut on_zapret_dir_picked: impl FnMut(String),
        mut on_copied: impl FnMut(),
    ) {
        ui.vertical(|ui| {
            ui.heading(egui::RichText::new("Настройки").color(theme.text_main));
            ui.add_space(10.0);

            if is_downloading_xray {
                draw_progress_wave(ui, theme, download_msg);
                ui.add_space(8.0);
            }

            egui::ScrollArea::vertical()
                .auto_shrink([false; 2])
                .show(ui, |ui| {
                    // 1. Core Paths & Downloader Card
                    egui::Frame::NONE
                        .fill(theme.surface)
                        .corner_radius(CornerRadius::same(12))
                        .stroke(Stroke::new(1.0_f32, theme.border))
                        .inner_margin(12)
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal(|ui| {
                                ui.label(
                                    egui::RichText::new("Xray-core")
                                        .strong()
                                        .color(theme.text_main),
                                );
                                let ver_label = if xray_version.is_empty() {
                                    if detected_xray_path.is_empty() {
                                        "не найден"
                                    } else {
                                        "проверка версии"
                                    }
                                } else {
                                    xray_version
                                };
                                ui.label(
                                    egui::RichText::new(format!("({})", ver_label))
                                        .size(11.5)
                                        .color(if xray_version.is_empty() {
                                            theme.amber
                                        } else {
                                            theme.green
                                        }),
                                );

                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        let btn_txt = if detected_xray_path.is_empty() {
                                            "Скачать Xray"
                                        } else {
                                            "Обновить Xray"
                                        };
                                        if animated_button(
                                            ui,
                                            theme,
                                            "set_dl_xray",
                                            btn_txt,
                                            BtnStyle::Primary,
                                            is_downloading_xray,
                                            118.0,
                                        )
                                        .clicked()
                                            && !is_downloading_xray
                                        {
                                            on_download_xray();
                                        }
                                    },
                                );
                            });

                            ui.add_space(8.0);
                            let display_xray = if !settings.xray_binary_path.is_empty() {
                                settings.xray_binary_path.as_str()
                            } else if !detected_xray_path.is_empty() {
                                detected_xray_path
                            } else {
                                "Авто (%APPDATA%\\CheburNet\\tools\\xray\\xray.exe)"
                            };
                            let has_xray = !settings.xray_binary_path.is_empty()
                                || !detected_xray_path.is_empty();

                            ui.horizontal(|ui| {
                                let w = (ui.available_width() - 36.0).max(120.0);
                                if clickable_path_box(
                                    ui,
                                    theme,
                                    "set_xray_copy",
                                    display_xray,
                                    has_xray,
                                    w,
                                )
                                .clicked()
                                    && has_xray
                                {
                                    copy_to_clipboard(display_xray);
                                    on_copied();
                                }

                                if icon_button(
                                    ui,
                                    theme,
                                    "set_pick_xray",
                                    DrawIcons::folder,
                                    14.0,
                                    theme.text_dim,
                                    theme.text_main,
                                    "Выбрать xray.exe",
                                )
                                .clicked()
                                {
                                    if let Some(path) = pick_exe_file("Выберите xray.exe") {
                                        on_xray_path_picked(path.to_string_lossy().to_string());
                                    }
                                }
                            });

                            ui.add_space(10.0);

                            ui.label(
                                egui::RichText::new("Папка Zapret:")
                                    .size(12.0)
                                    .color(theme.text_muted),
                            );
                            ui.add_space(4.0);
                            let display_zp = if !settings.zapret.install_dir.is_empty() {
                                settings.zapret.install_dir.as_str()
                            } else {
                                "Авто (%APPDATA%\\CheburNet\\tools\\zapret)"
                            };
                            let has_zp = !settings.zapret.install_dir.is_empty();

                            ui.horizontal(|ui| {
                                let w = (ui.available_width() - 36.0).max(120.0);
                                if clickable_path_box(
                                    ui,
                                    theme,
                                    "set_zp_copy",
                                    display_zp,
                                    has_zp,
                                    w,
                                )
                                .clicked()
                                    && has_zp
                                {
                                    copy_to_clipboard(display_zp);
                                    on_copied();
                                }

                                if icon_button(
                                    ui,
                                    theme,
                                    "set_pick_zp",
                                    DrawIcons::folder,
                                    14.0,
                                    theme.text_dim,
                                    theme.text_main,
                                    "Выбрать папку Zapret",
                                )
                                .clicked()
                                {
                                    if let Some(dir) = pick_folder("Выберите папку Zapret")
                                    {
                                        on_zapret_dir_picked(dir.to_string_lossy().to_string());
                                    }
                                }
                            });
                        });

                    ui.add_space(10.0);

                    // 2. Network & VPN Settings Card
                    egui::Frame::NONE
                        .fill(theme.surface)
                        .corner_radius(CornerRadius::same(12))
                        .stroke(Stroke::new(1.0_f32, theme.border))
                        .inner_margin(12)
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.label(
                                egui::RichText::new("Сеть и VPN")
                                    .strong()
                                    .color(theme.text_main),
                            );
                            ui.add_space(8.0);

                            setting_row(
                                ui,
                                theme,
                                "set_tun",
                                "TUN режим (виртуальный адаптер)",
                                &mut settings.vpn.tun_mode,
                            );
                            ui.add_space(6.0);
                            setting_row(
                                ui,
                                theme,
                                "set_ac",
                                "Автоподключение при старте",
                                &mut settings.vpn.auto_connect,
                            );
                            ui.add_space(6.0);
                            setting_row(
                                ui,
                                theme,
                                "set_af",
                                "Автопереключение при сбое (Failover)",
                                &mut settings.vpn.auto_failover,
                            );
                            ui.add_space(6.0);
                            setting_row(
                                ui,
                                theme,
                                "set_dns",
                                "Защита DNS",
                                &mut settings.vpn.dns_protection,
                            );
                            ui.add_space(6.0);
                            setting_row(
                                ui,
                                theme,
                                "set_ks",
                                "Kill Switch",
                                &mut settings.vpn.kill_switch,
                            );
                            ui.add_space(6.0);
                            setting_row(
                                ui,
                                theme,
                                "set_zpn",
                                "Запускать Zapret вместе с VPN",
                                &mut settings.zapret.autostart_with_app,
                            );
                        });

                    ui.add_space(10.0);

                    // 3. Compact Info
                    egui::Frame::NONE
                        .fill(theme.surface)
                        .corner_radius(CornerRadius::same(12))
                        .stroke(Stroke::new(1.0_f32, theme.border))
                        .inner_margin(12)
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal(|ui| {
                                ui.label(
                                    egui::RichText::new(format!(
                                        "CheburNet {}",
                                        env!("CARGO_PKG_VERSION")
                                    ))
                                    .strong()
                                    .color(theme.text_main),
                                );
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        ui.label(
                                            egui::RichText::new("Rust • Xray • Zapret")
                                                .size(11.5)
                                                .color(theme.text_dim),
                                        );
                                    },
                                );
                            });
                        });
                });
        });
    }
}

fn clickable_path_box(
    ui: &mut Ui,
    theme: &Theme,
    id_salt: &str,
    path_text: &str,
    copyable: bool,
    width: f32,
) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, 34.0), Sense::click());
    if resp.hovered() && copyable {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }

    let id = ui.make_persistent_id(id_salt);
    let hov_t = ui
        .ctx()
        .animate_bool_with_time(id.with("h"), resp.hovered() && copyable, 0.12);
    let bg = lerp_color(theme.input_bg, theme.surface_hover, hov_t * 0.65);
    let border = lerp_color(theme.border, theme.accent, hov_t);

    ui.painter().rect(
        rect,
        CornerRadius::same(8),
        bg,
        Stroke::new(1.0_f32, border),
        eframe::egui::StrokeKind::Middle,
    );
    draw_clipped_text(
        ui.painter(),
        Pos2::new(rect.left() + 10.0, rect.center().y),
        Align2::LEFT_CENTER,
        (rect.width() - 20.0).max(20.0),
        path_text,
        FontId::new(12.0, FontFamily::Proportional),
        if copyable {
            theme.text_muted
        } else {
            theme.text_dim
        },
    );

    if copyable {
        resp.on_hover_text("Нажмите, чтобы скопировать путь")
    } else {
        resp
    }
}

fn setting_row(ui: &mut Ui, theme: &Theme, id: &str, label: &str, value: &mut bool) {
    ui.horizontal(|ui| {
        toggle_switch(ui, theme, id, value, theme.accent);
        let resp = ui.add(
            egui::Label::new(egui::RichText::new(label).size(13.0).color(theme.text_main))
                .sense(Sense::click()),
        );
        if resp.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
        if resp.clicked() {
            *value = !*value;
        }
    });
}
