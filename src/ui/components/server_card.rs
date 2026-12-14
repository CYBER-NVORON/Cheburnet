use crate::core::types::Profile;
use crate::ui::draw_icons::DrawIcons;
use crate::ui::theme::Theme;
use crate::ui::widgets::{draw_clipped_text, lerp_color};
use eframe::egui::{
    Align2, Color32, CornerRadius, CursorIcon, FontFamily, FontId, Pos2, Rect, Response, Sense,
    Stroke, Ui, Vec2,
};

pub struct ServerCard<'a> {
    profile: Option<&'a Profile>,
    theme: &'a Theme,
}

impl<'a> ServerCard<'a> {
    pub fn new(profile: Option<&'a Profile>, theme: &'a Theme) -> Self {
        Self { profile, theme }
    }

    pub fn show(self, ui: &mut Ui) -> Response {
        let desired_width = ui.available_width();
        let height = 74.0;
        let (rect, response) =
            ui.allocate_exact_size(Vec2::new(desired_width, height), Sense::click());
        response.widget_info(|| {
            eframe::egui::WidgetInfo::labeled(
                eframe::egui::WidgetType::Button,
                ui.is_enabled(),
                "Выбрать сервер",
            )
        });
        if response.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }

        let is_hovered = response.hovered() || response.has_focus();
        let is_pressed = response.is_pointer_button_down_on();

        let id = ui.make_persistent_id("dash_server_card");
        let hover_t = ui
            .ctx()
            .animate_bool_with_time(id.with("h"), is_hovered, 0.12);
        let press_t = ui
            .ctx()
            .animate_bool_with_time(id.with("p"), is_pressed, 0.06);

        let draw_rect = rect.translate(Vec2::new(0.0, press_t * 1.1));
        let painter = ui.painter();
        let bg = lerp_color(self.theme.surface, self.theme.surface_hover, hover_t);
        let bg = lerp_color(bg, self.theme.surface_active, press_t);
        let border = lerp_color(self.theme.border, self.theme.accent, hover_t);

        painter.rect(
            draw_rect,
            CornerRadius::same(12),
            bg,
            Stroke::new(1.0_f32, border),
            eframe::egui::StrokeKind::Middle,
        );

        let icon_box = Rect::from_center_size(
            Pos2::new(draw_rect.left() + 32.0, draw_rect.center().y),
            Vec2::splat(40.0),
        );
        painter.rect_filled(icon_box, CornerRadius::same(9), self.theme.surface_active);
        DrawIcons::globe(painter, icon_box.center(), 17.5, self.theme.accent);

        let chevron_pos = Pos2::new(
            draw_rect.right() - 16.0 + hover_t * 2.0,
            draw_rect.center().y,
        );
        DrawIcons::chevron_right(
            painter,
            chevron_pos,
            13.0,
            lerp_color(self.theme.text_dim, self.theme.text_main, hover_t),
        );

        let mut right_cursor = draw_rect.right() - 32.0;

        if let Some(p) = self.profile {
            if p.custom_routing.as_ref().is_some_and(|r| r.enabled) {
                let rt_pos = Pos2::new(right_cursor - 7.0, draw_rect.center().y);
                DrawIcons::routing(painter, rt_pos, 13.0, self.theme.accent);
                right_cursor -= 20.0;
            }

            let proto_str = p.protocol.to_uppercase();
            let proto_font = FontId::new(10.0, FontFamily::Proportional);
            let proto_galley =
                painter.layout_no_wrap(proto_str.clone(), proto_font.clone(), Color32::WHITE);
            let chip_width = (proto_galley.size().x + 14.0).max(44.0);
            let chip_rect = Rect::from_center_size(
                Pos2::new(right_cursor - chip_width * 0.5, draw_rect.center().y),
                Vec2::new(chip_width, 22.0),
            );
            painter.rect_filled(
                chip_rect,
                CornerRadius::same(6),
                Color32::from_rgb(30, 40, 66),
            );
            painter.rect_stroke(
                chip_rect,
                CornerRadius::same(6),
                Stroke::new(1.0_f32, Color32::from_rgb(50, 65, 102)),
                eframe::egui::StrokeKind::Middle,
            );
            painter.text(
                chip_rect.center(),
                Align2::CENTER_CENTER,
                proto_str,
                proto_font,
                Color32::from_rgb(224, 231, 255),
            );
            right_cursor = chip_rect.left() - 10.0;

            if let Some(ms) = p.latency_ms {
                let dot_color = if ms < 100 {
                    self.theme.green
                } else if ms < 250 {
                    self.theme.amber
                } else {
                    self.theme.red
                };
                let ping_str = format!("{} ms", ms);
                let ping_font = FontId::new(11.0, FontFamily::Proportional);
                let ping_galley =
                    painter.layout_no_wrap(ping_str.clone(), ping_font.clone(), dot_color);
                let ping_w = ping_galley.size().x;

                painter.text(
                    Pos2::new(right_cursor, draw_rect.center().y),
                    Align2::RIGHT_CENTER,
                    ping_str,
                    ping_font,
                    dot_color,
                );
                painter.circle_filled(
                    Pos2::new(right_cursor - ping_w - 7.0, draw_rect.center().y),
                    3.0,
                    dot_color,
                );
                right_cursor -= ping_w + 18.0;
            }
        }

        let text_left = draw_rect.left() + 64.0;
        let max_text_w = (right_cursor - text_left - 8.0).max(40.0);

        if let Some(p) = self.profile {
            draw_clipped_text(
                painter,
                Pos2::new(text_left, draw_rect.center().y - 9.0),
                Align2::LEFT_CENTER,
                max_text_w,
                &p.name,
                FontId::new(13.5, FontFamily::Proportional),
                self.theme.text_main,
            );
            draw_clipped_text(
                painter,
                Pos2::new(text_left, draw_rect.center().y + 10.0),
                Align2::LEFT_CENTER,
                max_text_w,
                &format!("{}:{}", p.host, p.port),
                FontId::new(11.0, FontFamily::Proportional),
                self.theme.text_dim,
            );
        } else {
            draw_clipped_text(
                painter,
                Pos2::new(text_left, draw_rect.center().y - 9.0),
                Align2::LEFT_CENTER,
                max_text_w,
                "Выбрать сервер",
                FontId::new(15.0, FontFamily::Name("heading".into())),
                self.theme.text_main,
            );
            draw_clipped_text(
                painter,
                Pos2::new(text_left, draw_rect.center().y + 10.0),
                Align2::LEFT_CENTER,
                max_text_w,
                "Добавьте конфигурацию или подписку",
                FontId::new(12.0, FontFamily::Proportional),
                self.theme.text_muted,
            );
        }

        response
    }
}
