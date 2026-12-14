use crate::core::logger::{LogEntry, LogSource};
use crate::ui::theme::Theme;
use crate::ui::widgets::{animated_button, lerp_color, BtnStyle};
use eframe::egui::{
    self, Color32, CornerRadius, CursorIcon, FontFamily, FontId, Sense, Stroke, Ui, Vec2,
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum LogFilter {
    All,
    Xray,
    Zapret,
    System,
}

pub struct LogsView;

impl LogsView {
    pub fn show(
        ui: &mut Ui,
        theme: &Theme,
        entries: &[LogEntry],
        filter: &mut LogFilter,
        mut on_copy: impl FnMut(String),
        on_clear: impl FnOnce(),
    ) {
        let filtered: Vec<&LogEntry> = entries
            .iter()
            .filter(|e| match filter {
                LogFilter::All => true,
                LogFilter::Xray => e.source == LogSource::Xray,
                LogFilter::Zapret => e.source == LogSource::Zapret,
                LogFilter::System => e.source == LogSource::System,
            })
            .collect();

        ui.vertical(|ui| {
            // Header
            ui.horizontal(|ui| {
                ui.heading(egui::RichText::new("Журнал").color(theme.text_main));

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if animated_button(
                        ui,
                        theme,
                        "log_clr",
                        "Очистить",
                        BtnStyle::Secondary,
                        false,
                        84.0,
                    )
                    .clicked()
                    {
                        on_clear();
                    }

                    if animated_button(
                        ui,
                        theme,
                        "log_cpy",
                        "Копировать",
                        BtnStyle::Secondary,
                        false,
                        94.0,
                    )
                    .clicked()
                    {
                        let text: String = filtered
                            .iter()
                            .map(|e| e.formatted())
                            .collect::<Vec<_>>()
                            .join("\n");
                        if let Ok(mut cb) = arboard::Clipboard::new() {
                            let _ = cb.set_text(text.clone());
                        }
                        on_copy(text);
                    }
                });
            });

            ui.add_space(8.0);

            // Filter Pills
            ui.horizontal(|ui| {
                filter_pill(ui, theme, filter, LogFilter::All, "Все");
                filter_pill(ui, theme, filter, LogFilter::Xray, "Xray");
                filter_pill(ui, theme, filter, LogFilter::Zapret, "Zapret");
                filter_pill(ui, theme, filter, LogFilter::System, "Система");
            });

            ui.add_space(8.0);

            // Virtualized Log Console (O(1) visible rows)
            egui::Frame::NONE
                .fill(theme.input_bg)
                .corner_radius(CornerRadius::same(10))
                .stroke(Stroke::new(1.0_f32, theme.border))
                .inner_margin(10)
                .show(ui, |ui| {
                    let row_height = 17.0;
                    if filtered.is_empty() {
                        egui::ScrollArea::vertical()
                            .auto_shrink([false; 2])
                            .show(ui, |ui| {
                                ui.label(
                                    egui::RichText::new("Журнал пуст...")
                                        .size(11.5)
                                        .color(theme.text_dim)
                                        .font(FontId::new(11.5, FontFamily::Monospace)),
                                );
                            });
                    } else {
                        egui::ScrollArea::vertical()
                            .stick_to_bottom(true)
                            .auto_shrink([false; 2])
                            .show_rows(ui, row_height, filtered.len(), |ui, row_range| {
                                for entry in &filtered[row_range] {
                                    let color = if entry.level_err {
                                        theme.red
                                    } else if entry.level_warn {
                                        theme.amber
                                    } else {
                                        match entry.source {
                                            LogSource::Zapret => theme.green,
                                            LogSource::System => Color32::from_rgb(165, 180, 252),
                                            LogSource::Xray => theme.text_muted,
                                        }
                                    };

                                    ui.add(
                                        egui::Label::new(
                                            egui::RichText::new(entry.formatted())
                                                .size(11.5)
                                                .color(color)
                                                .font(FontId::new(11.5, FontFamily::Monospace)),
                                        )
                                        .truncate(),
                                    );
                                }
                            });
                    }
                });
        });
    }
}

fn filter_pill(
    ui: &mut Ui,
    theme: &Theme,
    current: &mut LogFilter,
    target: LogFilter,
    label: &str,
) {
    let active = *current == target;
    let font = FontId::new(11.5, FontFamily::Proportional);
    let g = ui
        .painter()
        .layout_no_wrap(label.to_string(), font.clone(), Color32::WHITE);
    let w = (g.size().x + 20.0).max(52.0);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 26.0), Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }

    let id = ui.make_persistent_id(("log_flt", label));
    let act_t = ui.ctx().animate_bool_with_time(id.with("a"), active, 0.12);
    let hov_t = ui
        .ctx()
        .animate_bool_with_time(id.with("h"), resp.hovered(), 0.10);

    let bg = lerp_color(
        lerp_color(theme.surface, theme.surface_hover, hov_t),
        theme.accent,
        act_t,
    );
    let border = lerp_color(theme.border, theme.accent, act_t);
    let text_col = lerp_color(
        theme.text_muted,
        Color32::WHITE,
        (act_t + hov_t * 0.4).min(1.0),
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
        *current = target;
    }
}
