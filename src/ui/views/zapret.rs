use crate::core::system::{copy_to_clipboard, pick_folder};
use crate::core::types::ZapretSettings;
use crate::core::zapret_service::ZapretService;
use crate::ui::draw_icons::DrawIcons;
use crate::ui::theme::Theme;
use crate::ui::widgets::{
    animated_button, draw_progress_wave, icon_button, lerp_color, styled_text_input, toggle_switch,
    BtnStyle,
};
use eframe::egui::{
    self, Color32, CornerRadius, CursorIcon, FontFamily, FontId, Sense, Stroke, Ui, Vec2,
};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug)]
pub struct ZapretTestResult {
    pub script_name: String,
    pub script_path: String,
    pub youtube_ok: bool,
    pub discord_ok: bool,
    pub detail: String,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ZapretListTab {
    GeneralUser,
    ExcludeUser,
}

pub struct ZapretView;

impl ZapretView {
    #[allow(clippy::too_many_arguments)]
    pub fn show(
        ui: &mut Ui,
        theme: &Theme,
        settings: &mut ZapretSettings,
        scripts: &[PathBuf],
        is_running: bool,
        is_downloading: bool,
        is_testing: bool,
        test_progress: &str,
        test_results: &[ZapretTestResult],
        list_tab: &mut ZapretListTab,
        new_zapret_domain: &mut String,
        mut on_toggle: impl FnMut(),
        mut on_download_zapret: impl FnMut(),
        mut on_update_ipset: impl FnMut(),
        mut on_update_hosts: impl FnMut(),
        mut on_test_all: impl FnMut(),
        mut on_stop_test: impl FnMut(),
        mut on_options_changed: impl FnMut(),
        mut on_dir_changed: impl FnMut(String),
        mut on_copied: impl FnMut(),
        mut on_list_modified: impl FnMut(),
    ) {
        ui.vertical(|ui| {
            // Header
            ui.horizontal(|ui| {
                ui.heading(egui::RichText::new("Zapret DPI").color(theme.text_main));

                let (status_text, status_color) = if is_running {
                    ("АКТИВЕН", theme.green)
                } else {
                    ("ОСТАНОВЛЕН", theme.text_dim)
                };

                let (dot_rect, _) = ui.allocate_exact_size(Vec2::new(12.0, 12.0), Sense::hover());
                ui.painter()
                    .circle_filled(dot_rect.center(), 3.5, status_color);
                ui.label(
                    egui::RichText::new(status_text)
                        .size(11.5)
                        .strong()
                        .color(status_color),
                );

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let (btn_text, style) = if is_running {
                        ("Остановить", BtnStyle::Danger)
                    } else {
                        ("Запустить", BtnStyle::Primary)
                    };
                    if animated_button(ui, theme, "zp_main_toggle", btn_text, style, false, 98.0)
                        .clicked()
                    {
                        on_toggle();
                    }
                });
            });

            ui.add_space(10.0);

            if is_downloading {
                draw_progress_wave(ui, theme, "Скачивание Zapret Flowseal...");
                ui.add_space(8.0);
            } else if is_testing {
                draw_progress_wave(ui, theme, test_progress);
                ui.add_space(8.0);
            }

            egui::ScrollArea::vertical()
                .auto_shrink([false; 2])
                .show(ui, |ui| {
                    // 1. Script Selection Card
                    egui::Frame::NONE
                        .fill(theme.surface)
                        .corner_radius(CornerRadius::same(12))
                        .stroke(Stroke::new(1.0_f32, theme.border))
                        .inner_margin(12)
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.label(
                                egui::RichText::new("Сценарий обхода (.bat)")
                                    .strong()
                                    .color(theme.text_main),
                            );
                            ui.add_space(8.0);

                            let current_name = Path::new(&settings.selected_script)
                                .file_name()
                                .map(|s| s.to_string_lossy().to_string())
                                .unwrap_or_else(|| "Выберите скрипт...".to_string());

                            egui::ComboBox::from_id_salt("zapret_scripts_combo")
                                .width(ui.available_width())
                                .truncate()
                                .selected_text(current_name)
                                .show_ui(ui, |ui| {
                                    for s in scripts {
                                        let name = s
                                            .file_name()
                                            .map(|f| f.to_string_lossy().to_string())
                                            .unwrap_or_default();
                                        let path_str = s.to_string_lossy().to_string();
                                        ui.selectable_value(
                                            &mut settings.selected_script,
                                            path_str,
                                            name,
                                        );
                                    }
                                });

                            ui.add_space(10.0);
                            ui.horizontal(|ui| {
                                if is_testing {
                                    if animated_button(
                                        ui,
                                        theme,
                                        "zp_stop_test",
                                        "Остановить тест",
                                        BtnStyle::Danger,
                                        true,
                                        136.0,
                                    )
                                    .clicked()
                                    {
                                        on_stop_test();
                                    }
                                } else if animated_button(
                                    ui,
                                    theme,
                                    "zp_test_all",
                                    "Авто-тест конфигов",
                                    BtnStyle::Secondary,
                                    false,
                                    146.0,
                                )
                                .clicked()
                                    && !scripts.is_empty()
                                {
                                    on_test_all();
                                }

                                if animated_button(
                                    ui,
                                    theme,
                                    "zp_dl",
                                    if scripts.is_empty() {
                                        "Скачать Zapret"
                                    } else {
                                        "Обновить Zapret"
                                    },
                                    BtnStyle::Secondary,
                                    is_downloading,
                                    126.0,
                                )
                                .clicked()
                                    && !is_downloading
                                {
                                    on_download_zapret();
                                }
                            });
                        });

                    ui.add_space(10.0);

                    // 2. Options Card
                    egui::Frame::NONE
                        .fill(theme.surface)
                        .corner_radius(CornerRadius::same(12))
                        .stroke(Stroke::new(1.0_f32, theme.border))
                        .inner_margin(12)
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.label(
                                egui::RichText::new("Фильтры и списки")
                                    .strong()
                                    .color(theme.text_main),
                            );
                            ui.add_space(8.0);

                            ui.horizontal(|ui| {
                                if toggle_switch(
                                    ui,
                                    theme,
                                    "zp_ipset",
                                    &mut settings.ipset_filter,
                                    theme.accent,
                                )
                                .changed()
                                {
                                    on_options_changed();
                                }
                                let lbl_resp = ui.add(
                                    egui::Label::new(
                                        egui::RichText::new("IPSet фильтрация")
                                            .size(13.0)
                                            .color(theme.text_main),
                                    )
                                    .sense(Sense::click()),
                                );
                                if lbl_resp.hovered() {
                                    ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                                }
                                if lbl_resp.clicked() {
                                    settings.ipset_filter = !settings.ipset_filter;
                                    on_options_changed();
                                }

                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if animated_button(
                                            ui,
                                            theme,
                                            "zp_upd_ipset",
                                            "Обновить ipset",
                                            BtnStyle::Secondary,
                                            false,
                                            108.0,
                                        )
                                        .clicked()
                                        {
                                            on_update_ipset();
                                        }
                                    },
                                );
                            });

                            ui.add_space(8.0);

                            ui.horizontal(|ui| {
                                ui.label(
                                    egui::RichText::new("Игровой фильтр:")
                                        .size(13.0)
                                        .color(theme.text_main),
                                );
                                let prev_gf = settings.game_filter.clone();
                                egui::ComboBox::from_id_salt("game_filter_combo")
                                    .width(90.0)
                                    .selected_text(&settings.game_filter)
                                    .show_ui(ui, |ui| {
                                        ui.selectable_value(
                                            &mut settings.game_filter,
                                            "off".to_string(),
                                            "off",
                                        );
                                        ui.selectable_value(
                                            &mut settings.game_filter,
                                            "tcp".to_string(),
                                            "tcp",
                                        );
                                        ui.selectable_value(
                                            &mut settings.game_filter,
                                            "udp".to_string(),
                                            "udp",
                                        );
                                        ui.selectable_value(
                                            &mut settings.game_filter,
                                            "all".to_string(),
                                            "all",
                                        );
                                    });
                                if settings.game_filter != prev_gf {
                                    on_options_changed();
                                }

                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if animated_button(
                                            ui,
                                            theme,
                                            "zp_upd_hosts",
                                            "Обновить hosts",
                                            BtnStyle::Secondary,
                                            false,
                                            108.0,
                                        )
                                        .clicked()
                                        {
                                            on_update_hosts();
                                        }
                                    },
                                );
                            });
                        });

                    // 3. User Bypass & Exclude Domains Card
                    if !settings.install_dir.is_empty() {
                        ui.add_space(10.0);
                        let root = Path::new(&settings.install_dir);
                        let filename = match list_tab {
                            ZapretListTab::GeneralUser => "list-general-user.txt",
                            ZapretListTab::ExcludeUser => "list-exclude-user.txt",
                        };
                        let mut items = ZapretService::read_user_list(root, filename);

                        egui::Frame::NONE
                            .fill(theme.surface)
                            .corner_radius(CornerRadius::same(12))
                            .stroke(Stroke::new(1.0_f32, theme.border))
                            .inner_margin(12)
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.horizontal(|ui| {
                                    list_pill(
                                        ui,
                                        theme,
                                        *list_tab == ZapretListTab::GeneralUser,
                                        "Обход (user)",
                                        || {
                                            *list_tab = ZapretListTab::GeneralUser;
                                        },
                                    );
                                    list_pill(
                                        ui,
                                        theme,
                                        *list_tab == ZapretListTab::ExcludeUser,
                                        "Исключения",
                                        || {
                                            *list_tab = ZapretListTab::ExcludeUser;
                                        },
                                    );
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            ui.label(
                                                egui::RichText::new(format!("{} шт.", items.len()))
                                                    .size(11.0)
                                                    .color(theme.text_dim),
                                            );
                                        },
                                    );
                                });

                                ui.add_space(8.0);
                                ui.horizontal(|ui| {
                                    let w = (ui.available_width() - 112.0).max(100.0);
                                    let resp = styled_text_input(
                                        ui,
                                        theme,
                                        "zp_dom_in",
                                        new_zapret_domain,
                                        "rutracker.org, x.com...",
                                        w,
                                        false,
                                    );
                                    let enter = resp.lost_focus()
                                        && ui.input(|i| i.key_pressed(egui::Key::Enter));
                                    if animated_button(
                                        ui,
                                        theme,
                                        "zp_dom_add",
                                        "+ Добавить",
                                        BtnStyle::Primary,
                                        false,
                                        94.0,
                                    )
                                    .clicked()
                                        || enter
                                    {
                                        let d = new_zapret_domain.trim().to_lowercase();
                                        if !d.is_empty() && !items.contains(&d) {
                                            items.push(d);
                                            ZapretService::write_user_list(root, filename, &items);
                                            new_zapret_domain.clear();
                                            on_list_modified();
                                        }
                                    }
                                });

                                if !items.is_empty() {
                                    ui.add_space(6.0);
                                    let mut to_rm = None;
                                    for (idx, dom) in items.iter().enumerate() {
                                        ui.horizontal(|ui| {
                                            ui.label(
                                                egui::RichText::new(dom)
                                                    .size(12.5)
                                                    .color(theme.text_main),
                                            );
                                            ui.with_layout(
                                                egui::Layout::right_to_left(egui::Align::Center),
                                                |ui| {
                                                    if icon_button(
                                                        ui,
                                                        theme,
                                                        &format!(
                                                            "zp_rm_{}_{}",
                                                            *list_tab as u8, idx
                                                        ),
                                                        DrawIcons::close,
                                                        11.0,
                                                        theme.text_dim,
                                                        theme.red,
                                                        "Удалить",
                                                    )
                                                    .clicked()
                                                    {
                                                        to_rm = Some(idx);
                                                    }
                                                },
                                            );
                                        });
                                        if idx + 1 < items.len() {
                                            ui.separator();
                                        }
                                    }
                                    if let Some(idx) = to_rm {
                                        items.remove(idx);
                                        ZapretService::write_user_list(root, filename, &items);
                                        on_list_modified();
                                    }
                                }
                            });
                    }

                    if !test_results.is_empty() {
                        ui.add_space(10.0);
                        egui::Frame::NONE
                            .fill(theme.surface)
                            .corner_radius(CornerRadius::same(12))
                            .stroke(Stroke::new(1.0_f32, theme.border))
                            .inner_margin(12)
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.label(
                                    egui::RichText::new("Результаты тестирования")
                                        .strong()
                                        .color(theme.text_main),
                                );
                                ui.add_space(8.0);
                                for res in test_results {
                                    let is_cur = settings.selected_script == res.script_path;
                                    let row_bg = if is_cur {
                                        theme.surface_hover
                                    } else {
                                        Color32::TRANSPARENT
                                    };
                                    egui::Frame::NONE
                                        .fill(row_bg)
                                        .corner_radius(CornerRadius::same(7))
                                        .inner_margin(egui::Margin::symmetric(8, 5))
                                        .show(ui, |ui| {
                                            ui.horizontal(|ui| {
                                                if ui
                                                    .add(
                                                        egui::Label::new(
                                                            egui::RichText::new(&res.script_name)
                                                                .size(12.0)
                                                                .color(if is_cur {
                                                                    theme.accent
                                                                } else {
                                                                    theme.text_main
                                                                }),
                                                        )
                                                        .sense(Sense::click()),
                                                    )
                                                    .clicked()
                                                {
                                                    settings.selected_script =
                                                        res.script_path.clone();
                                                }
                                                ui.with_layout(
                                                    egui::Layout::right_to_left(
                                                        egui::Align::Center,
                                                    ),
                                                    |ui| {
                                                        let dc_col = if res.discord_ok {
                                                            theme.green
                                                        } else {
                                                            theme.red
                                                        };
                                                        let yt_col = if res.youtube_ok {
                                                            theme.green
                                                        } else {
                                                            theme.red
                                                        };
                                                        ui.label(
                                                            egui::RichText::new(
                                                                if res.discord_ok {
                                                                    "DC OK"
                                                                } else {
                                                                    "DC FAIL"
                                                                },
                                                            )
                                                            .size(10.5)
                                                            .strong()
                                                            .color(dc_col),
                                                        );
                                                        ui.label(
                                                            egui::RichText::new(
                                                                if res.youtube_ok {
                                                                    "YT OK"
                                                                } else {
                                                                    "YT FAIL"
                                                                },
                                                            )
                                                            .size(10.5)
                                                            .strong()
                                                            .color(yt_col),
                                                        );
                                                    },
                                                );
                                            });
                                        });
                                }
                            });
                    }

                    ui.add_space(10.0);

                    // 4. Path info: click path to copy, click folder icon to change directory
                    egui::Frame::NONE
                        .fill(theme.surface)
                        .corner_radius(CornerRadius::same(12))
                        .stroke(Stroke::new(1.0_f32, theme.border))
                        .inner_margin(12)
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal(|ui| {
                                ui.label(
                                    egui::RichText::new("Папка:")
                                        .size(12.0)
                                        .color(theme.text_dim),
                                );
                                let dir_lbl = if settings.install_dir.is_empty() {
                                    "Не выбрана"
                                } else {
                                    settings.install_dir.as_str()
                                };
                                let path_resp = ui
                                    .add_sized(
                                        Vec2::new((ui.available_width() - 88.0).max(40.0), 28.0),
                                        egui::Label::new(
                                            egui::RichText::new(dir_lbl)
                                                .size(12.0)
                                                .color(theme.text_muted),
                                        )
                                        .truncate()
                                        .sense(Sense::click()),
                                    )
                                    .on_hover_text(format!(
                                        "{}\nНажмите, чтобы скопировать путь",
                                        dir_lbl
                                    ));
                                if path_resp.hovered() {
                                    ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                                }
                                if path_resp.clicked() && !settings.install_dir.is_empty() {
                                    copy_to_clipboard(&settings.install_dir);
                                    on_copied();
                                }

                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if icon_button(
                                            ui,
                                            theme,
                                            "zp_pick_dir",
                                            DrawIcons::folder,
                                            14.0,
                                            theme.text_dim,
                                            theme.text_main,
                                            "Выбрать другую папку Zapret",
                                        )
                                        .clicked()
                                        {
                                            if let Some(dir) = pick_folder("Выберите папку Zapret")
                                            {
                                                let s = dir.to_string_lossy().to_string();
                                                on_dir_changed(s);
                                            }
                                        }
                                        ui.label(
                                            egui::RichText::new(format!("{} шт.", scripts.len()))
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

fn list_pill(ui: &mut Ui, theme: &Theme, active: bool, label: &str, mut on_click: impl FnMut()) {
    let font = FontId::new(11.5, FontFamily::Proportional);
    let g = ui
        .painter()
        .layout_no_wrap(label.to_string(), font.clone(), Color32::WHITE);
    let w = (g.size().x + 18.0).max(74.0);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 26.0), Sense::click());
    resp.widget_info(|| {
        egui::WidgetInfo::labeled(egui::WidgetType::Button, ui.is_enabled(), label)
    });
    if resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }

    let id = ui.make_persistent_id(("zp_lp", label));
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
    let text_col = lerp_color(
        lerp_color(theme.text_muted, theme.text_main, hov_t),
        theme.bg,
        act_t,
    );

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
    fn long_installation_and_script_paths_fit_the_minimum_window() {
        let context = egui::Context::default();
        let theme = Theme::default();
        theme.apply(&context);
        let mut settings = ZapretSettings::default();
        settings.install_dir = format!("C:\\{}", "long-folder\\".repeat(30));
        settings.selected_script = format!("{}general (long-name).bat", settings.install_dir);
        let scripts = vec![PathBuf::from(&settings.selected_script)];
        let mut tab = ZapretListTab::GeneralUser;
        let mut domain = String::new();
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
                        ZapretView::show(
                            ui,
                            &theme,
                            &mut settings,
                            &scripts,
                            false,
                            false,
                            false,
                            "",
                            &[],
                            &mut tab,
                            &mut domain,
                            || {},
                            || {},
                            || {},
                            || {},
                            || {},
                            || {},
                            || {},
                            |_| {},
                            || {},
                            || {},
                        );
                        assert!(
                            ui.min_rect().right() <= right + 1.0,
                            "Zapret expanded beyond its viewport"
                        );
                    });
            });
        }
    }
}
