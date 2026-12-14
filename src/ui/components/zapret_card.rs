use crate::ui::draw_icons::DrawIcons;
use crate::ui::theme::Theme;
use crate::ui::widgets::{draw_spinner, lerp_color};
use eframe::egui::{
    self, Align2, CornerRadius, CursorIcon, FontFamily, FontId, Pos2, Rect, Sense, Stroke, Ui, Vec2,
};

pub struct ZapretCard<'a> {
    is_running: bool,
    active_script: &'a str,
    busy: bool,
    theme: &'a Theme,
}

impl<'a> ZapretCard<'a> {
    pub fn new(is_running: bool, active_script: &'a str, busy: bool, theme: &'a Theme) -> Self {
        Self {
            is_running,
            active_script,
            busy,
            theme,
        }
    }

    pub fn show(self, ui: &mut Ui, on_toggle: impl FnOnce()) {
        let (rect, card) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), 74.0), Sense::hover());
        let theme = self.theme;
        let painter = ui.painter();
        let active = ui.ctx().animate_bool_with_time(
            ui.make_persistent_id("zapret_running"),
            self.is_running,
            0.25,
        );
        painter.rect(
            rect,
            CornerRadius::same(12),
            theme.surface,
            Stroke::new(1.0_f32, lerp_color(theme.border, theme.green, active * 0.6)),
            eframe::egui::StrokeKind::Middle,
        );
        let icon = Rect::from_center_size(
            Pos2::new(rect.left() + 32.0, rect.center().y),
            Vec2::splat(40.0),
        );
        painter.rect_filled(icon, CornerRadius::same(10), theme.surface_active);
        DrawIcons::shield(
            painter,
            icon.center(),
            20.0,
            lerp_color(theme.text_muted, theme.green, active),
        );
        let left = rect.left() + 64.0;
        painter.text(
            Pos2::new(left, rect.center().y - 10.0),
            Align2::LEFT_CENTER,
            "Zapret",
            FontId::new(15.0, FontFamily::Name("heading".into())),
            theme.text_main,
        );
        let status = if self.busy {
            "Переключение…"
        } else if self.is_running {
            "Работает"
        } else {
            "Выключен"
        };
        let status_color = if self.is_running {
            theme.green
        } else {
            theme.text_muted
        };
        painter.circle_filled(
            Pos2::new(left + 3.0, rect.center().y + 12.0),
            3.0,
            status_color,
        );
        painter.text(
            Pos2::new(left + 12.0, rect.center().y + 11.0),
            Align2::LEFT_CENTER,
            status,
            FontId::new(12.0, FontFamily::Proportional),
            status_color,
        );
        let button = Rect::from_center_size(
            Pos2::new(rect.right() - 66.0, rect.center().y),
            Vec2::new(104.0, 34.0),
        );
        let response = ui.interact(
            button,
            ui.id().with("zapret_btn"),
            if self.busy {
                Sense::hover()
            } else {
                Sense::click()
            },
        );
        let label = if self.busy {
            "Подождите"
        } else if self.is_running {
            "Выключить"
        } else if self.active_script.is_empty() {
            "Настроить"
        } else {
            "Включить"
        };
        response
            .widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, !self.busy, label));
        if response.hovered() && !self.busy {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
        let id = ui.make_persistent_id("zapret_toggle");
        let hover = ui.ctx().animate_bool_with_time(
            id.with("h"),
            response.hovered() || response.has_focus(),
            0.16,
        );
        let press = ui.ctx().animate_bool_with_time(
            id.with("p"),
            response.is_pointer_button_down_on(),
            0.08,
        );
        let fill = if self.is_running {
            lerp_color(theme.surface_active, theme.surface_hover, hover)
        } else {
            lerp_color(theme.accent, theme.accent.gamma_multiply(0.8), press)
        };
        let button = button.translate(Vec2::new(0.0, press));
        painter.rect(
            button,
            CornerRadius::same(8),
            fill,
            Stroke::new(
                1.0_f32,
                if self.is_running {
                    theme.border_hover
                } else {
                    theme.accent
                },
            ),
            eframe::egui::StrokeKind::Middle,
        );
        painter.text(
            button.center(),
            Align2::CENTER_CENTER,
            label,
            FontId::new(12.5, FontFamily::Proportional),
            if self.is_running {
                theme.text_main
            } else {
                theme.bg
            },
        );
        if self.busy {
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(16));
            draw_spinner(
                painter,
                Pos2::new(rect.right() - 136.0, rect.center().y),
                5.0,
                theme.accent,
                ui.input(|i| i.time),
            );
        }
        card.on_hover_text(if self.active_script.is_empty() {
            "Выберите сценарий на вкладке Zapret"
        } else {
            self.active_script
        });
        if response.clicked() && !self.busy {
            on_toggle();
        }
    }
}
